# R131-INSTANCE-CONSTRUCTORS: all four plugin-instance constructors through `InstanceRegistry`

Card of batch r131, base `79563be2f`. It was held over from r130 by user decision and resumed here. It carries these USER DECISIONS:

- 2026-12-06: "we must include flb_custom_new and flb_output_new, flb_input_new, and flb_filter_new custodies on the hold card of implementation". This authorises the change to the landed `flb_input_new`.
- 2026-12-07, option A. The first run stopped because `fluent_bit/input_instance.qv` cannot reach the trait without an include. Option A authorises a narrow set of Rust, test and Lean edits for that include. None of them changes semantics, the trait or the spec.

## Increment paragraph

**R131-INSTANCE-CONSTRUCTORS** (USER DECISIONS 2026-12-06: all four plugin-instance constructors through the custody trait; 2026-12-07: option A, a same-crate include; [report](../../reports/r131-instance-constructors/README.md)). All four of Fluent Bit's plugin-instance constructors now bind the landed `InstanceRegistry` trait (contract specification C04.23, rule 112), each with its own impl that overrides only `#overwritable` items. There is no new opening and no change to the trait, the spec or the analyser. `flb_custom_new` is declared in `fluent_bit/instance_registry.qv` with `{ list = customs; teardown = flb_custom_exit; }`. The landed, review-held `flb_input_new` in `fluent_bit/input_instance.qv` now uses `quant #via fluent_bit::InstanceRegistry;` with `{ owner_keeper = processor; }`, through `#include "quirin-provider-fluent-bit:fluent_bit/instance_registry.qv";`. Its three `resource_review_pending` clauses are gone: two retained-pointer markers and the held interior result. `flb_output_new` and `flb_filter_new` were re-verified at `1a9b0d532` and are unchanged. Option A's edits are these:

- the trait module is published;
- the fluent-bit crate's include test admits a same-crate include of a published module;
- `cycle19-resource-contracts.json` selects `input_instance.qv` by reference;
- two `contract_inherit_*` expected module lists are updated;
- Lean `instance_registry_impls_resolve` covers the two new impls, with no axioms.

The crate has 417 pinned and 0 flexible. `flb_custom_new` was added at `1a9b0d532` and is in force at `66910c10`, `046accf6` and `6d12f29c` through that identity. `flb_input_new` was re-pinned at `1a9b0d532` and with `--function` at the three live revisions. Behaviour parity at `046accf6` over the 16 defining and calling files (26 configurations) holds. All 26 unit verdicts are identical. Of 677 function rows, exactly one function moves, in both of its configurations: `src/flb_lib.c`'s `flb_input`, from Pending to Unknown. Its held `flb_input_new` call is now `retention-undecided`, as predicted. Held calls go from 40 to 24, and held functions from 16 to 7.

## What changed

**Declarations** (`providers/quirin-provider-fluent-bit/contracts/fluent_bit/`):

| Constructor | Module | Impl | Hand-stated clauses |
|---|---|---|---|
| `flb_output_new` | `instance_registry.qv` | `{ list = outputs; owner_keeper = processor; teardown = flb_output_exit; }` (unchanged) | `output`, `public_only` borrowed |
| `flb_filter_new` | `instance_registry.qv` | `{ list = filters; teardown = flb_filter_exit; }` (unchanged) | `filter` borrowed |
| `flb_custom_new` | `instance_registry.qv` | `{ list = customs; teardown = flb_custom_exit; }` (**new**) | `custom` borrowed |
| `flb_input_new` | `input_instance.qv` | `{ owner_keeper = processor; }` (**converted**) | `input`, `public_only` borrowed |

Each binding lowers (C04.23.4) to the following: `config` borrowed; `data` borrowed and `resource_retained_by(data, config)`; the result `resource_return_interior(config, nullable)`; `resource_registered(InstanceRegistry, config, LIST, TEARDOWN)`, plus the slots `config` / `data` and, for inputs and outputs, `processor`. The bodies were read at `1a9b0d532`, and every cited line was printed by [scripts/citations.py](scripts/citations.py) ([run/citations-1a9b0d532.txt](run/citations-1a9b0d532.txt)).

- **`flb_output_new` / `flb_filter_new` (task 1).** Every citation in the module header is unchanged at `1a9b0d532`: `src/flb_output.c:1221`, `:1313`, `:1365`, `:1485`, `:1488`, `:1495`, `:1084`; `src/flb_processor.c:786`, `:788`; `src/flb_filter.c:447`, `:496`, `:519`, `:528`, `:529`, `:429`. Their pins still hold, and no error was found. Nothing changed.
- **`flb_custom_new` (`src/flb_custom.c:157-223`).** It returns NULL for a NULL `custom` (:166), for no plugin whose name equals `custom` under `strcmp` (:170-180), or for a failed allocation (:182-186). Otherwise it does the following:
  - stores `instance->config = config` (:187);
  - reads `config->customs` for the id (`instance_id`, :35-46);
  - for a non-core plugin, allocates a proxy context; that arm's failure frees only the instance (:200-205);
  - stores `instance->data = data` (:215);
  - links the instance into `config->customs` (:220) and returns it (:222).

  `custom` is only compared. There is no processor and no callback. The teardown is `flb_custom_exit` (:139-155) through `flb_custom_instance_destroy`.
- **`flb_input_new` (`src/flb_input.c:352-717`).** For each matching plugin, it does the following:
  - allocates an instance (:420);
  - stores `config` (:437) and `data` (:525);
  - links the instance into `config->inputs` (:707);
  - creates its processor (:710, `flb_processor_create` keeps `config`).

  It returns the last instance (:716) or NULL. An instance linked by an earlier iteration stays linked when a later iteration returns NULL. The lowering records the retention at the call on both outcomes, which covers that case. The teardown is `flb_input_exit_all` (:2219). The header states the change to the landed declaration and its NOT CLAIMED list. The coroutine and threaded flags that the old held reason mentioned are not custody. They stay NOT CLAIMED, and the thread-entry census reads them from the body (rule 10p).

**NOT CLAIMED** (in the module headers): a non-NULL result; the instance count; which plugin an instance runs, or its flags; a non-NULL processor; that the failure arms release every member; that the list's exit is the only teardown. One source observation about `flb_custom_new` at `1a9b0d532`, not a validated defect: `plugin` (:162) has no initialiser, so with an empty `config->custom_plugins` the check at :178 reads an indeterminate value.

**Option A edits** (none changes semantics, the trait or the spec):

- `providers/quirin-provider-fluent-bit/src/lib.rs`:
  - `PUBLISHED = ["fluent_bit/instance_registry.qv"]`;
  - `every_include_names_a_published_libc_module` now accepts a same-crate include. That include must name one of the crate's own published modules, must resolve, and must not be the module itself. Any other crate is still refused, and at least one libc include must remain.
- `cycle19-resource-contracts.json`: the `input_instance.qv` entry now uses the reference form (`quirin-provider-fluent-bit:fluent_bit/input_instance.qv`). A path entry with trait forms is refused with `QI013`.
- `compiler/tests/contract_inherit_adoption.rs` and `contract_inherit_qcore_provider.rs`: the expected inclusion-evidence keys gain `quirin-provider-fluent-bit:fluent_bit/input_instance.qv`. `contract_inherit_adoption.rs` also pinned the fluent-bit crate's published set as empty; that pin now expects `["fluent_bit/instance_registry.qv"]`. The scoped gate found it (see Gate). `contract_inherit_parity.rs` needed no edit, because it already skips modules that use inclusion.
- `proof/QCore/CustodyTrait.lean`: `inputParams` and `customParams` are added, and `instance_registry_impls_resolve` gains the `flb_input_new` and `flb_custom_new` resolutions. `#print axioms` reports none, and the module has no placeholders.
- Left untouched, as the addendum requires: the `contract_views.rs` registration of `flb_input_new` (`NullDerefBeside`, view `fluent_bit/input_instance.qv`), and the location of `flb_input_new`'s declaration.

## Omissions

None. All four constructors fit the trait. The sealed items (`config`, `config`, `data`, `data`) are the same for each, and the three marked items cover every difference.

## Call sites

[run/probe-call-sites.txt](run/probe-call-sites.txt) ([scripts/call_sites.py](scripts/call_sites.py)). Definitions are excluded, and `1a9b0d532` and `046accf6` have the same shape:

| Function | Calls / files | Data argument |
|---|---|---|
| `flb_custom_new` | 3 / 3 (`flb_config.c`, `flb_help.c`, `fluent-bit.c`) | NULL everywhere |
| `flb_input_new` | 12 / 11 (`flb_config.c`, `flb_help.c`, `fluent-bit.c`, `flb_chunk_trace.c`, `flb_lib.c`, `flb_storage.c`, `stream_processor/flb_sp_stream.c`, `custom_calyptia/calyptia.c` x2, `filter_multiline/ml.c`, `filter_rewrite_tag/rewrite_tag.c`, `filter_log_to_metrics/log_to_metrics.c`) | non-NULL at `flb_lib.c` (`data`, a caller formal), `flb_storage.c:744` (`cio`), `ml.c:122` (`emitter_data`); NULL / 0 elsewhere |
| `flb_output_new` | 6 / 6 | unchanged since R130 |
| `flb_filter_new` | 5 / 5 | unchanged since R130 |

## Prediction

[PREDICTION.md](PREDICTION.md) (`3e2aba15d`) predicted `route system` / `none`, with movement only Pending -> Unknown or Pending -> Safe, and only at callers of `flb_custom_new` / `flb_input_new`. It held on the parity selection. The system route itself was not run, for the reasons R130 gives (it stalls on this host).

## Behaviour parity

The standard `quirin-audit current` route ([scripts/run-current.sh](scripts/run-current.sh), under `gate_slot.py audit`) was run at Fluent Bit `046accf6`:

- **Selection:** [run/selection.json](run/selection.json). R130-INSTANCE-TRAIT's nine files, plus `src/flb_custom.c`, `src/flb_input.c`, `src/flb_storage.c`, `src/stream_processor/flb_sp_stream.c`, `plugins/filter_multiline/ml.c`, `plugins/filter_rewrite_tag/rewrite_tag.c` and `plugins/filter_log_to_metrics/log_to_metrics.c`.
- **Database:** all 26 configurations of those files from the production compile database (R130's `scripts/make_db.py`). Its sha256 is `1e1d0fc1...`.
- **Binary:** the release `quirin-audit` built on the base tree and rebuilt after the change are byte-identical (sha256 `af685420...`). The analyser does not embed the provider contracts. The two sides therefore differ only in the tree they read: `private/base-src` (an export of `79563be2f`) for the base, and this worktree at `b58f91b57` for the change.

| Run | Exit | Units (Safe / Pending / prov. Unsafe / Unknown) | Review holds | Contracts pinned (in force) |
|---|---|---|---|---|
| base | 0 | 0 / 0 / 9 / 17 | 11 declarations, 14 markers (5 must be rewritten); 16 functions, 40 call sites | 1065 (1048) |
| change | 0 | 0 / 0 / 9 / 17 | 10 declarations, 11 markers (3 must be rewritten); 7 functions, 24 call sites | 1067 (1050) |

**Diff.** [run/parity-diff.json](run/parity-diff.json) (R130's `compare_current.py`, exit 1 on any difference) and [run/moved-rows.json](run/moved-rows.json) ([scripts/moved.py](scripts/moved.py)) cover 26 unit rows and 677 function rows. **No unit verdict moved.** **Every moved function row:**

| Unit | Function | Base | Change | Base diagnostic | Change diagnostic |
|---|---|---|---|---|---|
| `src/flb_lib.c` (configuration 0) | `flb_input` | Pending | Unknown | `call to flb_input_new whose declared contract awaits human review` (`:272`) | `a holder retaining data may outlive this function's frame (retention-undecided)` (`:274`, `:277`) |
| `src/flb_lib.c` (configuration 1) | `flb_input` | Pending | Unknown | same | same |

The declaration explains the move. The owner `ctx->config` is a member path, not a tracked holder, and `data` is a caller formal, so rule 12t refuses the retention as `retention-undecided`, never Unsafe. Before, its only open reason was the hold. R130-INSTANCE-TRAIT predicted exactly this move. The line numbers differ because the compile database's line coordinates are the prepared unit's.

**Unit reason counters** (every unit verdict unchanged):

- One "held awaiting human review" call becomes an ordinary reason in each of these units: `calyptia.c` (2 calls), `ml.c`, `rewrite_tag.c`, `flb_chunk_trace.c` (both configurations, 7 -> 6 held), `flb_help.c` (both), `flb_lib.c` (both, 4 -> 3), `flb_storage.c` (both) and `flb_sp_stream.c`.
- Unsupported-operation and unresolved-alias counts move by one or two in those units. Examples: `flb_help.c` 202/112 -> 201/110; `flb_storage.c` 209/15 -> 210/14; `ml.c` 201 -> 202 (the retained `emitter_data`, `retention-undecided`).
- `flb_custom_new`'s callers (`flb_config.c`, `flb_help.c`) show no separate row movement: their NULL `data` discharges. `src/fluent-bit.c` is a gateway Unknown on this route (`-fPIE`).

## Pin and provider checks

- `contracts.py sync` (first run): exit 1. It asks for the pin, as designed: `flb_custom_new` is not in the lock, and `flb_input_new`'s contract text changed.
- `quirin-audit pin --source-root <1a9b0d532> --crate quirin-provider-fluent-bit`: exit 0, 417 pinned and 0 flexible. It added `+ flb_custom_new`. `flb_input_new`'s contract text changed, so its 3 earlier identities were voided: `66910c10`; `046accf6` together with the `90978ac6` export (synthetic commit `34155955`); and `1a9b0d532`. A new identity was recorded at `1a9b0d532`. This is the one existing entry the card changes, as its task names. No other entry changed.
- **Live revisions.** Before the `--function` pins, a read-only `pin --check` showed `flb_custom_new` in force at all three revisions through the `1a9b0d532` identity, because its body is identical ([run/live-revision-bodies.txt](run/live-revision-bodies.txt), [scripts/bodies.py](scripts/bodies.py)). `flb_input_new` was not in force there (`source-changed`). Its body differs only by scalar stores that the older trees lack: `ch_events[0..1]`, `tls_crl_file` (at `66910c10`) and `rate_gate_deferred_routes`. `flb_processor_create` is identical. Custody is unchanged, so `pin --function flb_input_new` was run at each revision (exit 0). After the pins, `pin --check` exits 1 at each revision, with only "not recorded" / "not in force" lines and nothing stale:

  | Revision | Recorded | Through another revision | Not in force | Stale |
  |---|---|---|---|---|
  | `66910c10` | 120 | 280 | 17 | 0 |
  | `046accf6` | 179 | 222 | 16 | 0 |
  | `6d12f29c` | 33 | 368 | 16 | 0 |

  The `90978ac6` export identity is not re-recorded. That export is not one of this batch's live revisions and is not prepared on this host.
- `contracts.py sync` (after the pins): exit 0. Regenerated:
  - `providers/contract-load-path.json`: the published module and its sha256;
  - the fluent-bit `contract-inventory.lock`: `input_instance.qv` goes from 22 to 27 clauses, and `flb_input_new` from `pending_review` to `retaining`; `instance_registry.qv` goes from 2 to 3 declarations and from 22 to 31 clauses.

  `providers/contract-views.lock` is unchanged, because no `#view_of` was added.
- `contracts.py check`: exit 0. `quirin-audit views --check`: exit 0 (78 functions, 82 relations).
- `cargo test -p quirin-provider-fluent-bit`: 4 passed.

## Withheld branch

`r130-flb-new-pending-withheld` holds one commit, `f7bd1a709`. It is the review-pending `flb_output_new` / `flb_filter_new` declarations in `fluent_bit/output_filter_instance.qv`. Both functions are on main in the trait form (`instance_registry.qv`, R130-INSTANCE-TRAIT), and this card completes the other two constructors. **Everything the branch held is now on main in the trait form.** The integrator may delete it after r131 lands. It was not deleted here.

## Files likely to conflict

- `providers/quirin-provider-fluent-bit/contracts.lock`, `contract-inventory.lock`, `src/lib.rs` (`PUBLISHED` and the include test) and `providers/contract-load-path.json`. R131-49, R131-50 and R131-51 add fluent-bit modules too. Rerun `contracts.py sync` on the merged tree.
- `cycle19-resource-contracts.json`: one line changed, in the fluent-bit group.
- `compiler/tests/contract_inherit_adoption.rs`, `contract_inherit_qcore_provider.rs`: the expected inclusion-module lists. Any other card that adds an inclusion or trait module must merge its key in sorted position.
- `proof/QCore/CustodyTrait.lean`: R131-CONST-REFINES-MUT changes the trait mechanism and may touch the same file.
- `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md` (row #46 only) and `docs/reports/INDEX.md`.

## Follow-ups

- **W47-INSTANCE-FLOW-CONTRACT-REVIEW** (amended in the ledger). `flb_input_new`'s three held clauses are discharged by the retention vocabulary their reasons asked for. Four declarations of `input_instance.qv` stay held, as before: `flb_create`, `flb_input`, `flb_service_set` and `flb_config_set_property`. `flb_input`'s `data` marker stays `rewrite_before_acceptance`. Its natural resolution is the same retention vocabulary on the wrapper, because `flb_input` passes `data` to `flb_input_new`. That would move `flb_input`'s callers, so it is a user decision.
- `flb_custom_new`'s uninitialised `plugin` at `1a9b0d532` (:162/:178) is a source observation for upstream, not a validated defect.
- `flb_input_new`'s identity at the `90978ac6` export (synthetic `34155955`) was voided by the contract change and is not re-recorded on this host.

## Gate

| Command | Exit | Counts / notes |
|---|---|---|
| `gate_scope.py --base 79563be2f --out private/gate` (on `b58f91b57`) | 1 | submodules 0, fmt 0, clippy 0 (six scoped runs). rust-suite 101: 3540 passed, **1 failed**, 10 ignored (279 units). The failure was `contract_inherit_adoption::the_real_load_path_reads_and_records_what_the_crates_declare` (`assert!(flb.published.is_empty())`), a pinned expectation of the publish that option A authorises; it is updated in the records-and-fix commit. probes 0, 0. lean 0 (1 audit). python 0 (861 tests). provider package build/verify 0. provider-test 0 (190 passed, 1 ignored). provider fmt/clippy 0. Log `private/gate/gate.json`. |
| Rerun of the affected root binaries after the fix (`cargo test -p qcore-compiler --test contract_inherit_adoption --test contract_inherit_qcore_provider --test contract_inherit_parity --test contract_loader`, under `gate_slot.py rust-suite`) | 0 | 9, 1, 9, 11 passed. `private/adoption-rerun.log`. The scoped gate was not rerun for this one-line test fix. |
| `cargo clippy -p qcore-compiler --all-targets -- -D warnings`, host and `x86_64-pc-windows-msvc`, after the fix; `cargo fmt --all -- --check` | 0, 0; 0 | `private/clippy2.log`, `private/winclippy2.log`, `private/fmt2.log` |
| Windows-target Clippy, root workspace (`CARGO_TARGET_DIR=private/win-target cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings`, via `gate_slot.py build`) | 0 | `private/winclippy.log` |
| Windows-target Clippy, `quirin-provider-fluent-bit` (`--all-targets --locked --offline`) | 0 | `private/winclippy-providers.log` |
| LLP64 fixture scan over the changed test files | 0 | 0 counted (`compiler/tests/contract_inherit_adoption.rs`, `contract_inherit_qcore_provider.rs`) |
| `lake build QCore.CustodyTrait`; `lake env lean AuditCustodyTrait.lean` | 0 | `instance_registry_impls_resolve` depends on no axioms; the rest `propext` or none. `private/lean.log` |
| `cargo test -p quirin-provider-fluent-bit`; `cargo fmt --check` (root, providers) | 0; 0, 0 | 4 passed. `private/crate-test.log` |
| `contracts.py sync` (x2) / `check` | 1 (asks for the pin), 0 / 0 | `private/sync1.log`, `private/sync2.log`, `private/check1.log` |
| `quirin-audit views --check` | 0 | 78 functions, 82 relations |
| `pin` at `1a9b0d532`; `pin --function flb_input_new` at three live revisions; `pin --check` there (before and after) | 0; 0, 0, 0; 1, 1, 1 (only "not recorded" / "not in force") | `private/pin-*.log`, `private/{pre,post}check-*.log` |
| `current` parity runs (base, change) and `compare_current.py` | 0, 0; 1 (one function in two configurations, plus unit reason texts) | `private/parity/run-{base,change}/` (report sha256 `5ff37278...` / `d66fe938...`) |
| `apply_amendments.py --check`, `check_report_hygiene.py` | 0, 0 | `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py`: no generated change beyond the report index |
