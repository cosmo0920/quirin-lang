# MISSING-CONTRACTS-46-OVERLAP-PROJECTIONS

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r129). This card covers the remaining items of queue row **#46** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
and the CFL bullet of its section "Existing detailed `.qv` models not yet
projected". Base `10716d0c9`. Contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card adds two provider
contract modules and nothing else: no analyser code, no rule change, no Lean
change, and no Rust edit beyond the two crates' `CONTRACTS` lists.

## Increment

**MISSING-CONTRACTS-46-OVERLAP-PROJECTIONS** (USER DECISION 2026-12-04; queue row #46 remainder and the CFL bullet of "Existing detailed `.qv` models not yet projected"; [report](README.md)). Two new provider modules project to resource contract v1 four functions that already carry a non-`resource_view` model. Each declaration names that model with `quant #view_of`. No model was moved or edited; `providers/contract-views.lock` grows from 54 to 58 multi-module functions and from 58 to 62 checked relations. `quirin-provider-fluent-bit:fluent_bit/overlap_projections.qv` declares `flb_output_net_default` (view of `fluent_bit/null_deref.qv`, relation `null_deref_beside`). It borrows `host`, `port` and `ins`: it copies `host` into an `ins`-owned member SDS only when that member is unset. `quirin-provider-cfl:cfl/overlap_projections.qv` declares `cfl_atomic_store`, `cfl_atomic_load` and `cfl_atomic_compare_exchange` (views of `cfl/atomic.qv`, relation `lifecycle_profiles`). They borrow every argument on every backend (clang, gcc, generic, MSVC), and one pinned identity spans all five definition sites. Nine candidates are omitted fail-closed: `flb_input_instance_exit` and `flb_input_pause` (plugin callbacks with unproven effects); `flb_output_new` and `flb_filter_new` (they retain `config` and `data`: rule 10j); `cfl_list_init` (a header `static inline`); `cfl_hash_64bits_reset`/`_update`/`_digest` (macros for `XXH3_64bits_*`); `cfl_arena_create_with_options` (a caller-supplied `malloc_fn` callback and a retained allocator context; its model also has no `options` parameter). Call sites re-measured at `1a9b0d532`: 24/23, 23/8, 21/6, 8/4, 9/3, 7/3, 7/7 and 6/6 for the row's items. Pinned with 0 flexible (fluent-bit 405 -> 406, cfl 54 -> 57, insertions only), and in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. `contracts.py sync`/`check` and `views --check` exit 0. The prediction is that no fluent-bit-system row moves, because no system unit calls a declared function; it rests on the probe. The system route and opt-in current are left to the integrator's batch measurement.

## Declarations

Each declaration is a `resource_contract_v1` projection of a function that
already has a model in another module. Each one carries
`quant #view_of <that module>;`. `quirin-audit views --sync` records the pair
in `providers/contract-views.lock`, which grows from 54 to 58 multi-module
functions and from 58 to 62 checked relations. No existing model module was
moved or edited.

| Function | Module (crate) | Existing model (relation) | Body (`1a9b0d532`) | Custody |
|---|---|---|---|---|
| `flb_output_net_default` | `fluent_bit/overlap_projections.qv` (`quirin-provider-fluent-bit`) | `fluent_bit/null_deref.qv` (`null_deref_beside`) | `src/flb_output.c:1828-1838` | borrows `host`, `port` and `ins`; returns none |
| `cfl_atomic_store` | `cfl/overlap_projections.qv` (`quirin-provider-cfl`) | `cfl/atomic.qv` (`lifecycle_profiles`) | `lib/cfl/src/cfl_atomic_clang.c:34-37` (gcc `:34-37`, generic `:80-98`, MSVC `:93-106`/`:150-153`) | borrows `storage` and `new_value`; returns none |
| `cfl_atomic_load` | same | `cfl/atomic.qv` (`lifecycle_profiles`) | clang `:39-42` (gcc `:39-42`, generic `:100-121`, MSVC `:108-125`/`:155-158`) | borrows `storage`; returns a scalar |
| `cfl_atomic_compare_exchange` | same | `cfl/atomic.qv` (`lifecycle_profiles`) | clang `:27-32` (gcc `:27-32`, generic `:50-78`, MSVC `:66-91`/`:134-148`) | borrows every argument; returns a scalar |

Why each claim holds:

- **`flb_output_net_default`.** It writes `flb_sds_create(host)` into
  `ins->host.name` only when that member is NULL. `flb_sds_create` copies
  `host` (`src/flb_sds.c:58-90`). It writes the scalar `port` only when
  `ins->host.port` is 0. The member SDS belongs to `ins`, and
  `flb_output_instance_destroy` frees it (`src/flb_output.c:985`). This is
  the same member-write pattern as the landed
  `flb_output_set_property: borrowed(ins)` (`cf_env_kv_parser.qv`). The
  function frees nothing, stores neither pointer argument, and calls no
  callback.
- **The atomics.** The backend is selected by compiler
  (`lib/cfl/src/CMakeLists.txt:36-49`). The prepared build uses Clang.
  - All four backend files agree on custody: none allocates, frees, or keeps
    a caller pointer.
  - The generic and MSVC backends touch only their own static lock and
    status words. On an initialisation or lock failure they return early,
    which changes only the scalar result.
  - The pin records one identity spanning all five definition sites (the
    header and the four backend files).
  - `cfl/atomic.qv` is a conditional own-event model for the gcc and clang
    backends with no `resource_contract_v1` marker. The view claims only
    custody, which holds on every backend. Atomicity, ordering and the value
    effects stay with `cfl/atomic.qv`.

The headers of both modules cite each fact by file:line and carry a NOT
CLAIMED list:

- non-NULL, live or aligned arguments;
- `ins->host.name` being set after the call;
- that member's state;
- atomicity and ordering;
- early-return values.

## Omissions

| Function | Existing model | Reason (fail-closed) |
|---|---|---|
| `flb_input_instance_exit` | `fluent_bit/null_deref.qv` | Runs the plugin's `cb_exit(ins->context, config)` (`src/flb_input.c:2213-2216`) or signals the input thread (`:2206-2209`). These are callbacks with unproven effects; `cb_exit`'s effect on the context is the open FB-PLUGIN-CB-INIT-EXIT-CUSTODY question. |
| `flb_input_pause` | `fluent_bit/null_deref.qv` | Reaches the plugin's pause callback through `flb_input_plugin_pause` (`:3179`) or signals the input thread (`:3168`, `:3175`). These are callbacks with unproven effects. |
| `flb_output_new` | `fluent_bit/null_deref.qv` | Retains `config` (`src/flb_output.c:1313`) and `data` (`:1365`) in the new instance and links it into `config->outputs` (`:1485`). These are retained pointers, which rule 10j leaves undeclared, as with the landed `flb_input_new`, which carries `resource_review_pending` for exactly these. Its failure arms after `flb_net_host_set` (`:1429-1443`) and the singleplex queue (`:1450-1455`) also release different member sets. It calls no plugin callback. |
| `flb_filter_new` | `fluent_bit/null_deref.qv` | Retains `config` (`src/flb_filter.c:496`) and `data` (`:519`) and links the instance into `config->filters` (`:528`). These are retained pointers (rule 10j). It calls no callback. |
| `cfl_list_init` | `cfl/intrusive_list.qv` | A header `static inline` (`lib/cfl/include/cfl/cfl_list.h:75`), so not declarable. |
| `cfl_hash_64bits_reset`, `cfl_hash_64bits_update`, `cfl_hash_64bits_digest` | `cfl/hash_state.qv` | Macros for `XXH3_64bits_reset`/`_update`/`_digest` (`lib/cfl/include/cfl/cfl_hash.h:30-32`), so not declarable. After preprocessing, no call site keeps the `cfl_` name. |
| `cfl_arena_create_with_options` | `cfl/lifetime/arena_lifetime.qv` | Calls the caller-supplied `options->malloc_fn` when it is set (`lib/cfl/src/cfl_arena.c:236-...`) and keeps `allocator_context` and `free_fn` in the arena. That is a callback with unproven effects plus a retained pointer. Separately, its model is `() -> result<own<CflArena>, ...>`, which has no `options` parameter and a result with no ABI category, so `contract_views` could not agree any view signature with it without editing the model, which this card may not do. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt).
Counts are `src/` + `plugins/`, with the queue's `046accf6` figures in
parentheses. Bundled `lib/` calls are listed separately in the probe.

| Function | Calls/files |
|---|---|
| `flb_output_net_default` | 24/23 (25/24) |
| `cfl_atomic_store` | 23/8 (23/8) |
| `cfl_atomic_load` | 21/6 (22/6) |
| `flb_input_instance_exit` | 8/4 (9/4) |
| `cfl_atomic_compare_exchange` | 9/3 (9/3) |
| `flb_input_pause` | 7/3 (8/3) |
| `flb_output_new` | 7/7 (7/7) |
| `flb_filter_new` | 6/6 (6/6) |
| `cfl_list_init` | 79/39 |
| `cfl_hash_64bits_reset` | 5/4 |
| `cfl_hash_64bits_update` | 31/4 |
| `cfl_hash_64bits_digest` | 5/4 |
| `cfl_arena_create_with_options` | 4/4 |

The eight row-#46 items and `cfl_arena_create_with_options` are real
functions. `cfl_list_init` is a `static inline`, and the three hash names are
macros. None of the four declared functions had a `resource_contract_v1`
declaration before; each had only the model named above.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`7e8084679`) before the semantic commit.

[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt). No fluent-bit-system
unit calls a declared function:

- `src/flb_output.c` defines `flb_output_net_default` and `flb_output_new`
  but calls neither.
- The only other references are to omitted functions: `flb_input_pause` in
  `src/flb_input_chunk.c`, and `cfl_list_init` in `src/flb_scheduler.c`.

**Not measured by this card.** Per the batch brief, the fluent-bit-system
route, opt-in current and full-route audits are not run here. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host. No moved row is
claimed.

## Pin and provider checks

- **Pin, fluent-bit.** `quirin-audit pin --source-root <prepared 1a9b0d532
  checkout> --crate quirin-provider-fluent-bit`: exit 0, 406 pinned, 0
  flexible (405 before), `+ flb_output_net_default`. Lock diff: 29
  insertions, 0 deletions.
- **Pin, cfl.** `quirin-audit pin ... --crate quirin-provider-cfl`: exit 0, 57
  pinned, 0 flexible (54 before), `+ cfl_atomic_compare_exchange`,
  `+ cfl_atomic_load`, `+ cfl_atomic_store`. Lock diff: 159 insertions, 0
  deletions. Each atomic's identity lists the header and all four backend
  files.
- **First attempt.** Before any `contracts.py sync`, pin refused with
  `QI014` because the load path did not yet list the module. The first sync
  then exited 1 asking for the pin, as designed.
- **After the pin.**
  - `contracts.py sync`: exit 0. It also ran `views --sync` (58 multi-module
    functions, 62 checked relations).
  - `contracts.py check`: exit 0.
  - `quirin-audit views --check`: exit 0.
  - `contract-inventory.lock` records `fluent_bit/overlap_projections.qv`
    with 1 declaration and `cfl/overlap_projections.qv` with 3, all in the
    loader's `functions` table.
- **Live routes' revisions** (USER DECISION 2026-12-05). I ran `quirin-audit
  pin --source-root <tree> --check --crate <crate>` (read only):

  | Revision | Route | This card's 4 declarations | fluent-bit crate line | cfl crate line |
  |---|---|---|---|---|
  | `66910c10` | corpus / twelve-home | 4 in force through the `1a9b0d532` identity | 117 recorded, 273 via another, 16 not in force, 0 stale | 42 recorded, 15 via another, 0 not in force, 0 stale |
  | `046accf6` | system | 4 in force through the `1a9b0d532` identity | 176 recorded, 215 via another, 15 not in force, 0 stale | 44 recorded, 13 via another, 0 not in force, 0 stale |
  | `6d12f29c` | slice | 4 in force through the `1a9b0d532` identity | 29 recorded, 362 via another, 15 not in force, 0 stale | 0 recorded, 57 via another, 0 not in force, 0 stale |

  Every check exits 1:
  - For fluent-bit, the not-in-force entries are the known ones from r128.
    None of them is this card's.
  - For cfl, the check reports 0 not in force and still exits 1. My guess is
    that `--check` exits nonzero whenever an entry's identity is not recorded
    at the checked revision itself. I did not confirm this in the code.

  No `--function` pin was needed, and this step left the locks unchanged.
  Logs: `private/mc46/check-<rev>-<crate>.log`.
- **Hand-maintained lists.** Both modules are registered by hand, in sorted
  order, in the crates' `src/lib.rs` `CONTRACTS` and in
  `cycle19-resource-contracts.json`, in the module commit `be0e3d362`.
- **Host paths.** None written under `providers/`.

## Files likely to conflict

These files each take sorted insertions that another r129 card also makes:

- `providers/quirin-provider-cfl/{contracts.lock,contract-inventory.lock,src/lib.rs}`
  (#43 adds CFL constructors);
- `providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`
  (#42);
- `providers/contract-load-path.json`;
- `providers/contract-views.lock` (the ChunkIO projections card; its
  `multi_module_functions` and `relation_count` totals conflict and are
  resolved by `quirin-audit views --sync` on the merged tree);
- `cycle19-resource-contracts.json`.

Resolve the generated files by re-running pin, `contracts.py sync` and
`views --sync`. Also expect conflicts in `docs/reports/INDEX.md` (regenerate),
row #46, and the CFL bullet of the queue.

## Follow-ups

- `flb_input_instance_exit` and `flb_input_pause` wait on a rule for plugin
  callbacks (FB-PLUGIN-CB-INIT-EXIT-CUSTODY, raised by r128).
- `flb_output_new` and `flb_filter_new` wait on a retained-pointer mode in v1.
  The landed `flb_input_new` has the same shape and is declared with
  `resource_review_pending`. The integrator may decide whether these two
  should follow that precedent; this card did not.
- `cfl_arena_create_with_options` would need its model in
  `cfl/lifetime/arena_lifetime.qv` to take the `options` parameter before any
  view can be checked against it, and a callback-actual premise for
  `malloc_fn`.
- The queue section's instruction to quarantine models under a subdirectory
  conflicts with the r129 brief ("do not move existing model modules"). The
  queue text now records that the projections link with `#view_of` in place.

## Gate

Every command ran through `private/toolchain/env.sh`, and every build ran
under `scripts/gate_slot.py`. Logs are in the worktree's `private/mc46/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 10716d0c9` (scoped; tree of `be0e3d362`) | 0 | 17 steps passed. Rust suite (selected targets include `neighbours`, `contract_loader`, `qcore_contract_corpus`, `prod_contracts`, `provider_selection`): 279 units, 3,540 passed, 0 failed, 10 ignored, 2,260 s. Python: 861 tests OK. Root fmt and Clippy: 0. Probes: 0. Provider packages built (6,500 s) and verified. Provider workspace tests: 190 passed, 0 failed, 1 ignored, 19,297 s. Provider fmt: 0. Provider Clippy: 0 (6,154 s). |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed |
| `cargo test ... -p quirin-provider-cfl --locked --offline` | 0 | 2 passed |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit views --check` | 0 | 58 multi-module functions, 62 checked relations |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c`, both crates | 1 each | This card's 4 declarations are in force at each revision (see above). |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | `INDEX.md` and `README.md` regenerated |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The scoped gate ran on the module commit `be0e3d362`. It was not rerun for the
records-only commits after it (report, queue row, index, gate table).

Not run, per the batch brief:
- the fluent-bit-system route, opt-in current and the pinned routes;
- Windows-target Clippy: no Rust code changed, apart from the `CONTRACTS`
  entries;
- the LLP64 scan: no fixture changed;
- Lean: no Lean change.
