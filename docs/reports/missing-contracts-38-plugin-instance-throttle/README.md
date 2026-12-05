# MISSING-CONTRACTS-38-PLUGIN-INSTANCE-THROTTLE

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r128, rows #37-#41). Queue row **#38** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `99e33064a`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code and no rule
change; no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-38-PLUGIN-INSTANCE-THROTTLE** (USER DECISION 2026-12-04;
queue row #38; [report](README.md)). New provider module
`quirin-provider-fluent-bit:fluent_bit/plugin_instance_throttle.qv` declares
seven of the ten row-38 candidates in resource contract v1, each body read at
`1a9b0d532` (all defined directly in `src/`, so the module is flat):
`flb_filter_instance_destroy` and `flb_custom_instance_destroy` are element
destroyers (`resource_unpublished(ins, _head)` beside
`resource_released(ins, nullable)`: a `NULL` guard, then each owned member
destroyed when set, `mk_list_del(&ins->_head)` and `flb_free(ins)` on every
non-NULL path), with gateway rule 30's member states naming the members each
frees; neither calls the plugin's `cb_exit` nor touches `ins->context`, so
row 15's deferred `cb_exit` custody does not arise.
`flb_processor_instance_get_property` returns a nullable value borrowed from
`ins`; `flb_input_name_exists`, `flb_output_throttle_admit`,
`flb_output_throttle_snapshot` and `flb_output_throttle_metrics_update` borrow
every argument (the throttle helpers lock and unlock `throttle->lock` inside).
Omitted fail-closed: `flb_input_collector_start` (its failure arm closes the
collector's `fd_event`, which the caller handed over borrowed: a conditional
release), `flb_input_instance_init` (calls the plugin's `cb_init`, may start an
input thread, runs `flb_input_instance_exit` on a processor failure) and
`flb_input_chunk_append_raw` (copies `buf` and never frees it, but dispatches
every matching filter's `cb_filter` and the stream processor: indirect calls
with unproven effects). Call sites re-measured at `1a9b0d532` (8/6, 7/5, 7/3,
7/5, 6/4, 6/3, 6/5, 5/4, 5/5, 5/1; none a macro or static inline). Pinned with 0 flexible (375 pinned); `contracts.py sync`/`check` exit 0.
At the live routes' audited revisions (USER DECISION 2026-12-05, "Pin at
audited revisions"; `pin --check` at `66910c10`, `046accf6`, `6d12f29c`), the
four non-throttle declarations are already in force through the `1a9b0d532`
identity (bodies identical), and the three throttle functions do not exist
(`src/flb_output_throttle.c` and `flb_output_throttle_metrics_update` were
added after those revisions): a revision-specific omission, nothing to pin, no
lock change. The committed prediction (one system row,
`flb_output.c::flb_output_throttle_metrics_update`, Unknown -> Safe) was read
off the `1a9b0d532` tree; the system route audits `046accf6`, where no system
unit calls any declared row-38 function, so that move cannot occur and the
expected system result is no move (correction recorded in the report). The
system route and opt-in current are left to the integrator's batch
measurement.

## Declarations

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_filter_instance_destroy` | `src/flb_filter.c:737-778` | `ins`: `resource_unpublished(ins, _head)`, `resource_released(ins, nullable)`; member states `alias`, `match`, `match_regex`, `config_map`, `cmt`, `metrics` `#released` | none |
| `flb_custom_instance_destroy` | `src/flb_custom.c:344-375` | `ins`: `resource_unpublished(ins, _head)`, `resource_released(ins, nullable)`; member states `alias`, `config_map`, `net_config_map`, `cmt` `#released` | none |
| `flb_input_name_exists` | `src/flb_input.c:792-811` | `name`, `config` borrowed | none |
| `flb_processor_instance_get_property` | `src/flb_processor.c:3235-3240`, `src/flb_kv.c:135-162` | `key`, `ins` borrowed | `resource_return_borrowed_from(ins, nullable)` |
| `flb_output_throttle_admit` | `src/flb_output_throttle.c:97-128` | all borrowed | none |
| `flb_output_throttle_snapshot` | `src/flb_output_throttle.c:221-233` | all borrowed | none |
| `flb_output_throttle_metrics_update` | `src/flb_output.c:294-347` | all borrowed | none |

The destroyers follow `flb_input_instance_destroy` / `flb_output_instance_destroy`
in `fluent_bit/teardown_destroy.qv` (element destroyer plus member states) and
`flb_sched_request_destroy` there (nullable release beside the unlink). Each
named member is destroyed only when set, which the existing modules state as
`#released`; `match_regex`, `metrics` and the filter's `cmt_destroy` are under
`FLB_HAVE_REGEX` / `FLB_HAVE_METRICS`, both defined for `src/flb_filter.c` in
the Linux compile database. The member states are stated rather than left
`#kept` because an unnamed member is read as `#kept` (P-B08-SHALLOW): a caller
that linked an owned string at `ins->alias` would otherwise keep custody of an
object the call freed. The embedded property lists are not member paths. The
module header cites each custody fact by file:line and lists what is NOT
CLAIMED (which list holds `ins`, other holders such as a processor unit's
`pu->ctx`, the untouched plugin context and proxy context, the throttle state
machine, argument nullability beyond the guards).

The existing modules this row touches were read first and nothing was
redeclared: `input_instance.qv` (mentions `flb_input_instance_init` only in a
comment), `input_collector_registration.qv` (the collector setters, whose `fd`
is declared borrowed, which decides the `flb_input_collector_start`
omission), `ra_decoder_regex.qv` (`flb_input_log_append`) and the
`input_chunk_*.qv` modules (no append function).

## Omissions

| Function | Body | Reason |
|---|---|---|
| `flb_input_collector_start` | `src/flb_input.c:2452-2471`, static `collector_start` `:2409-2450` | For an `FLB_COLLECT_FD_EVENT` / `FD_SERVER` collector whose `mk_event_add` fails, `collector_start` calls `mk_event_closesocket(coll->fd_event)` (`:2442`). That descriptor is the one the caller passed to `flb_input_set_collector_event` / `_socket`, which `input_collector_registration.qv` declares borrowed, so the caller still holds it: a release conditional on a registration failure, of a resource not among this function's parameters. Declaring both parameters borrowed would hide it. Omitted fail-closed. |
| `flb_input_instance_init` | `src/flb_input.c:1609-2107` | Calls the plugin's `cb_init(ins, config, ins->data)` (`:2085`), or for a threaded input starts the thread that calls it (`flb_input_thread_instance_init`, `:2051`); on a processor failure after `cb_init` succeeded it runs `flb_input_instance_exit` (`:2098`, the plugin's `cb_exit`). Indirect calls with unproven effects and a deferred plugin-context custody. Omitted fail-closed. |
| `flb_input_chunk_append_raw` | `src/flb_input_chunk.c:3723-3746`; static `input_chunk_append_raw` `:3158-3534`, `append_to_ring_buffer` `:3549-3647`, `destroy_chunk_raw` `:3536-3547`; `flb_filter_do` `src/flb_filter.c:122` | `buf` itself is never taken: the threaded path copies it into a fresh `input_chunk_raw` (`flb_malloc` + `memcpy`, `:3590-3603`; the copy and the tag copy are freed on every failure arm and, after the ring-buffer hand-off, by the collector, `:3711`); the direct path writes it into the chunk (`flb_input_chunk_write`) and frees only a filter output that differs from `buf` (`:3371-3373`, `:3396-3399`; `flb_filter_do` likewise frees only intermediate buffers, `src/flb_filter.c:236-238`). But the direct path passes `buf` and `tag` to every matching filter plugin's `cb_filter` (`src/flb_filter.c:205`) and, under `FLB_HAVE_STREAM_PROCESSOR`, to `flb_sp_do` (`:3458`): indirect calls with unproven effects (filters such as `rewrite_tag` re-enter ingestion). Omitted fail-closed. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses; definitions and prototypes
excluded): `flb_input_collector_start` 8/6 (9/6), `flb_filter_instance_destroy`
7/5 (8/5), `flb_output_throttle_snapshot` 7/3 (8/4),
`flb_output_throttle_admit` 7/5 (8/6), `flb_custom_instance_destroy` 6/4 (7/4),
`flb_output_throttle_metrics_update` 6/3 (7/3), `flb_input_chunk_append_raw`
6/5 (7/6), `flb_input_name_exists` 5/4 (6/5), `flb_input_instance_init` 5/5
(6/5), `flb_processor_instance_get_property` 5/1 (6/2). Every candidate is a
real external function in `src/` with one prototype in `include/fluent-bit/`;
none is a macro or static inline, and none was already declared under
`providers/*/contracts`.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / one move),
committed before the semantic commit.
[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt): unlike rows 27-36,
three fluent-bit-system units call declared candidates: `src/flb_output.c`
(9 calls besides the `flb_output_throttle_metrics_update` definition),
`src/flb_engine.c` (4) and `src/flb_engine_dispatch.c` (2); the
`src/flb_input_chunk.c` hit is the omitted candidate's definition. Every
calling row except `flb_output_throttle_metrics_update` also calls an
undeclared function (`flb_output_throttle_publish` / `_success`,
`flb_sched_timer_cb_create`, `flb_task_retry_get`, `flb_task_route_resume`, or
the engine/flush bodies' many others), so only that row is predicted to move.

**Correction (after the semantic commit; PREDICTION.md left as committed).**
The probe above was run on the `1a9b0d532` tree. The fluent-bit-system route
audits `046accf6`, and at `046accf6` (as at `66910c10` and `6d12f29c`) the
three throttle functions do not exist and no system unit calls any of them
([scripts/live_revisions.sh](scripts/live_revisions.sh) ->
[run/probe-live-revisions.txt](run/probe-live-revisions.txt)). None of the
eight system units calls the four other declared functions at `1a9b0d532`
either. So the predicted move
`flb_output.c::flb_output_throttle_metrics_update Unknown -> Safe` cannot
occur; the expected system result is no move (`route system` / `none`), and
the arbiter will report the committed line as missing. Live routes that audit
`1a9b0d532`-era sources (none today) are where the throttle declarations can
act.

**Not measured by this card.** Per the batch brief the fluent-bit-system
route, opt-in current and full-route audits are not run here (the system
route stalls on this host over these inputs, r126); the integrator measures
the batch once. Pinned routes (`quirin-audit measure --declared`) cannot run
on this host. No moved row and no Unknown -> Safe move is claimed.

Where a move could appear beyond the prediction: units calling the seven
(`src/flb_help.c`, `src/flb_processor.c`, `src/flb_config.c`,
`src/fluent-bit.c`, `src/flb_filter.c`, `src/flb_custom.c`,
`src/flb_output_thread.c`, `src/stream_processor/flb_sp_stream.c`,
`out_s3`, `filter_multiline`, `filter_rewrite_tag`, `filter_log_to_metrics`,
`processor_metrics_selector`). The two destroyers release their formal: a
caller that uses or releases the instance again can expose a provisional
`Unsafe`, and a caller holding it as borrowed from a registry refuses
(`Unknown`).

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 375 pinned, 0 flexible, the seven new
  entries added, no existing entry changed (the `contracts.lock` diff has 203
  insertions and no deletion). The first pin attempt, before any sync,
  refused with `QI014` (the module was not yet in
  `providers/contract-load-path.json`, which `contracts.py sync` writes); the
  first sync then exited 1 asking for the pin, as designed.
- `python3 providers/contracts.py sync` then `check`: exit 0 and exit 0.
  `contract-inventory.lock`: module `fluent_bit/plugin_instance_throttle.qv`,
  7 declarations, 39 clauses; the five borrow-only declarations load into the
  `functions` table (`flb_processor_instance_get_property`'s result derived
  borrowed from parameter 1, nullable); the two destroyers load into the
  `retaining` table, exactly as `flb_input_instance_destroy` and
  `flb_sched_request_destroy` do.
- The module is registered in `providers/quirin-provider-fluent-bit/src/lib.rs`
  (`CONTRACTS`, sorted) and selected in `cycle19-resource-contracts.json`
  beside `plugin_ctx_slist_upstream.qv`, in the same commit. No host path in
  `providers/`.

## Pin at the live routes' revisions

USER DECISION 2026-12-05 ("Pin at audited revisions"; W45-CONTRACT-REVISION-MODE
withholds a pinned contract wherever the audited sites match no reviewed
identity). `quirin-audit pin --source-root <tree> --check --crate
quirin-provider-fluent-bit` (read only) at each live route's tree
([run/pin-check-live-revisions.txt](run/pin-check-live-revisions.txt), the
crate summary line and this module's seven lines per revision):

| Revision (route) | Crate summary | Row-38 declarations in force | Not in force |
|---|---|---|---|
| `66910c10` (corpus / twelve-home) | exit 1; 82 recorded, 242 in force through another revision, 51 not in force, 0 stale | 4 (`flb_filter_instance_destroy`, `flb_custom_instance_destroy`, `flb_input_name_exists`, `flb_processor_instance_get_property`, through the `1a9b0d532` identity) | 3 throttle functions (source-changed) |
| `046accf6` (system) | exit 1; 147 recorded, 184 in force through another revision, 44 not in force, 0 stale | the same 4 | the same 3 |
| `6d12f29c` (slice) | exit 1; 0 recorded, 331 in force through another revision, 44 not in force, 0 stale | the same 4 | the same 3 |

The crate-wide exit 1 and the other "not in force" entries belong to other
modules' declarations and are unchanged by this card.

Decisions, per declaration not in force: `flb_output_throttle_admit`,
`flb_output_throttle_snapshot` and `flb_output_throttle_metrics_update` do not
exist at any of the three revisions (`src/flb_output_throttle.c` and
`include/fluent-bit/flb_output_throttle.h` are absent, and `src/flb_output.c`
defines no `flb_output_throttle_metrics_update`;
[run/probe-live-revisions.txt](run/probe-live-revisions.txt)). There is no
body to read and nothing to pin: a revision-specific omission at `66910c10`,
`046accf6` and `6d12f29c`, fail-closed (a call to them cannot occur in those
trees). The four in force have whitespace-normalised bodies identical to
`1a9b0d532` at all three revisions, so no `--function` pin was needed. No pin
was written, so `contracts.lock` is unchanged by this step (the card's lock
diff stays insertions only), and no file under `providers/` changed after
`contracts.py sync`/`check` exited 0 at `22246bdf9`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (one
sorted insertion each, or generated: resolve by re-running pin and sync; the
cycle19 manifest is hand-edited and every r128 card inserts one line in the
Fluent Bit block), `docs/reports/INDEX.md` (regenerate) and the queue row #38
line of `missing-contracts-queue.md`. No hook point in any analyser crate.

## Follow-ups

- `flb_input_chunk_append_raw` stays uncontracted until filter-callback
  effects can be stated (or a caller-side model of `flb_filter_do` exists).
  The already-landed `flb_input_log_append` (`fluent_bit/ra_decoder_regex.qv`,
  every argument borrowed) reaches the same filter dispatch through
  `flb_input_chunk_append_raw` (`src/flb_input_log.c:1593`) and also runs the
  input's processors; whether that declaration should be held to this card's
  standard is a decision for the integrator, recorded here, not changed.
- `flb_input_collector_start` could be declared if the vocabulary could state
  a release conditional on the call's failure of a descriptor held by the
  collector; until then its eight callers keep the call `Unknown`.
- `flb_input_instance_init` stays uncontracted with the other plugin-callback
  entry points (`cb_init` / `cb_exit`).

## Gate

Every command through `private/toolchain/env.sh`, heavy steps under
`scripts/gate_slot.py`; logs under the worktree's `private/mc38/` and
`private/gate/`. The gate ran on tip `22246bdf9` (the semantic commit; later
commits touch only `docs/`).

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 99e33064a --out private/gate` | stopped (143) | every step before the provider workspace tests passed (below). The `provider-test` step (`cargo test --manifest-path providers/Cargo.toml --workspace`, rust-suite class) queued 70 min at position 3 behind another worktree's provider-workspace job holding the rust-suite slot for over 1 h 50 min in its EXCLUSIVE phase (builds closed); I stopped my run (only my own PIDs) rather than hold the queue. The remaining steps (that test, then provider fmt/Clippy) did not run in the gate |
| of which submodules, fmt, Clippy (root and four per-crate runs) | 0 | |
| of which rust-suite | 0 | 279 units, 3,536 passed, 0 failed, 10 ignored |
| of which `contract_loader` / `qcore_contract_corpus` / `contract_view_census` | 0 | 11 / 6 / 2 passed |
| of which `neighbours` / `prod_contracts` | 0 | 20 / 14 passed |
| of which `provider_selection` / `source_contract_config` | 0 | 17 / 12 passed |
| of which Python suite | 0 | 861 tests OK |
| of which `reevaluation_probe` / `reevaluation_followup` | 0 / 0 | |
| of which provider package build / verify / verify-all | 0 / 0 / 0 | 5 packages verified |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` (rust-suite slot) | 0 | 4 passed (doc-tests 0) |
| `rustfmt --check --edition 2021 providers/quirin-provider-fluent-bit/src/lib.rs` (the only Rust file changed) | 0 | stands in for the provider fmt step the gate did not reach |
| provider workspace tests, provider workspace Clippy | not run | see the stopped gate run; the integrator's full gate runs them |
| `providers/contracts.py sync` (after pin) / `check` | 0 / 0 | |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid |
| `scripts/check_report_hygiene.py` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |
| LLP64 fixture scan | not run | no test path changed |

No Rust code changed beyond the generated-style `CONTRACTS` entry in
`src/lib.rs`, so Windows-target Clippy was not run. The fluent-bit-system
route, opt-in current and pinned routes were not run (batch brief). No Lean
change.
