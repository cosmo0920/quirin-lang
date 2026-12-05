# FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT

Date: 2026-12-05. Base `99e33064a`. User decisions of 2026-12-05: audit
Fluent Bit's plugin and chunk lifecycle, with the scope "Census + wire into
new path". New gateway rule [110](../../agents/rules/110.md).

## Increment

**FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT** (user decisions of 2026-12-05; new gateway
rule 110; orchestration only, no Lean change). The census of Fluent Bit's
plugin lifecycle (eight steps) and chunk lifecycle (nine steps) is in
[census.md](census.md). It lists, for each step, the implementing functions
at `046accf6`/`1a9b0d532`, the contracts in force with their pins, the rules,
which of four routes runs each analysis, and what nothing models. The
`--function-linker` route, the `prepare --run` default since 2026-12-04,
skipped five things the standard route applies:

- the standard per-unit publication gates (certificate recheck, enumeration
  gate, withheld `Pending`, dependency-binding fold);
- the run folds;
- the unit preconditions;
- typed re-analysis under the refutation table;
- one unit per compile configuration. The base linker refuses any selection
  whose database configures a file twice ("duplicate function in link
  plan").

On the measured lifecycle selection the base linker published 2 functions
better than the standard route: `flb_output_task_flush` and
`flb_output_task_singleplex_enqueue` were `Unknown` on the linker against
provisional `Unsafe` on the standard route, because the linker relinked them
from tokens after their declarations were refuted. Rule 110 floors every
linked verdict by the standard row. With it, the linker matches the standard
route on all 8 units (single configuration) and all 14 units (every
configuration), and no function is better on the linker. 8 functions (13 over
all configurations) stay worse on the linker. In each, a call's callee reads
the member `cio_options.log_cb`, whose closure the linker cannot close because
it reads no run member facts (rule 12n).

## Census summary

Full tables: [census.md](census.md).

The census tables define the four route letters used below: (a) the standard
`current` route, (b) the `--function-linker` route, (c) the pinned corpus
route, (d) the chunk-lifecycle composition.

- **Plugin lifecycle.**
  - Collector registration and operations (P4) and the engine thread's
    start/stop/destroy (P4, P7, P8) are modelled. They use rules 10p, 10q and
    12n, `loop_owner.qv`, `input_collector_registration.qv`,
    `lib_engine_thread.qv` and `teardown_destroy.qv`, and they run on (a) and
    (c).
  - The census facts (`sync_prepass`) are on (a) and (c) only. On (b) every
    loop-owner and thread-sync call refuses.
  - Create and configure (P1, P2) are review-held, or pinned only at
    `1a9b0d532`.
  - `cb_init`/`cb_exit` context custody (P3, P7) is deliberately omitted.
  - Filter, processor and custom plugins have no contract at any step.
  - `flb_filter_do` and `flb_processor_run` (P5), `flb_input_pause_all`, and
    pause/resume custody (P6) are unmodelled.
- **Chunk lifecycle.**
  - Destroy and close (C7), up/down residency (C8, partly at `1a9b0d532`
    only), the route-mask queries (C3), task users and retry neutrality (C5,
    C6) and the backlog checked specifications (C9) are declared.
  - Create and get (C1) are undeclared by design (class c).
  - Append (C2), task create (C4), dispatch (C5), `flb_task_route_*`
    (`1a9b0d532`) and `flb_storage_*` have no contract.
  - The nine-leg lifecycle composition (W42/W43: 0 Safe / 96 Unknown) runs
    only from tests (d), never on (a), (b) or (c).
- **Threads.** The only modelled crossings are collector registration and
  the engine thread (10p, 10q). The output thread pool flush handoff and
  input-thread appends are not modelled.
- **Revision drift.** `task_users.qv` keeps a `1a9b0d532` identity for
  `flb_output_thread_pool_flush`. That revision changed the function to one
  `struct flb_output_dispatch *` formal, while the contract declares three.
  This is a follow-up; provider locks were not touched (PIN-LIVE-ROUTE-REVISIONS
  runs beside this card).

## Path-gap measurement

**Inputs.** Fluent Bit at `046accf6`
(`private/fb-046accf6/fluent-bit-clang-source`, read only). The selection is
[`path-gap/selection.json`](path-gap/selection.json): `src/flb_input_chunk.c`,
`src/flb_input.c`, `src/flb_filter.c`, `src/flb_output.c`, `src/flb_task.c`,
`src/flb_engine_dispatch.c`, `plugins/in_tail/tail.c` and
`lib/chunkio/src/cio_chunk.c`.

**Binaries.** Each comparison runs one binary in both modes on the same
database.

| Binary | Built from | SHA-256 |
|---|---|---|
| base | `git archive 99e33064a`, its own target directory | `cbaf983b…` |
| tip | `2ed6ccd1a`'s tree | `b281e8de…` |

**Databases.**

| Database | Entries | SHA-256 |
|---|---|---|
| The selected units' entries from the prepared database (every configuration) | 14 | `04cd70ab…` |
| The first configuration of each selected file | 8 | `573a21d5…` |

**Runs.**

| Run | Standard | Linker | Result |
|---|---|---|---|
| base, whole prepared database (1,412 entries) | Stopped by `gate_slot` after 2 h with no output or I/O. One core spun after `member facts pre-pass: 1412 unit(s), 1064 read, 2 unread`, peak 8.0 GB | Not reached | This is the host stall the brief anticipated. It is why the comparison uses the restricted databases |
| base, 14 entries | exit 0, 4:33, 4.95 GB; 0 / 0 / 4 / 10 (Safe / Pending / provisional Unsafe / Unknown) | **exit 1**: `duplicate function in link plan: fb-lifecycle/src/flb_input_chunk.c::append_to_ring_buffer` | The base linker cannot run a database that configures a file twice |
| base, 8 entries | exit 0, 3:36 | exit 0, 1:44 | Units 8 same. Functions: 248 same, **2 linker_better**, 8 linker_worse, 2 unpublished on both ([json](path-gap/base-single-configuration.json)) |
| tip, 8 entries | exit 0, 3:36; rows identical to base's | exit 0, 3:31 (two phases) | Units 8 same. Functions: 250 same, **0 linker_better**, 8 linker_worse, 2 unpublished ([json](path-gap/tip-single-configuration.json)) |
| tip, 14 entries | exit 0, 4:01 | exit 0, 3:53 | Units 14 same. Functions: 463 same, **0 linker_better**, 13 linker_worse, 4 unpublished ([json](path-gap/tip-all-configurations.json)) |

[`scripts/compare_routes.py`](scripts/compare_routes.py) produces the
comparison. It works on the four-value lattice and exits 1 on any
`linker_better`. Its exit codes were 1 (base), 0 and 0 (tip).

**Rows that differ.**

- **`linker_better`, base only.** `flb_output_task_flush` and
  `flb_output_task_singleplex_enqueue` (`flb_output.c`) are provisional
  `Unsafe` on the standard route and `Unknown` on the base linker. Their own
  bodies refute their declarations, so the standard route reanalyses every
  unit under the refutation table. The base linker instead relinked their SCCs
  from tokens without headers, and that analysis refused. Rule 110's two
  phases give `Unsafe` on the tip linker, matching the standard route.
- **`linker_worse`, base and tip.** The linker publishes `Unknown` where the
  standard route publishes `Safe` or `Pending`:
  - `cio_chunk_lock` (Safe), `cio_chunk_sync` (Pending) and
    `cio_chunk_tx_commit` (Safe) in `cio_chunk.c`;
  - `flb_input_chunk_down`, `flb_input_chunk_get_real_size`,
    `flb_input_chunk_set_up` and `flb_input_chunk_set_up_down` (Safe) and
    `get_input_chunk_record_count` (Pending) in `flb_input_chunk.c`;
  - the same five functions again in the second `flb_input_chunk.c`
    configuration, when every configuration is measured.

  Each is refused on the linker as "the callbacks stored in
  `cio_options.log_cb` are not a closed set of functions (no store into
  `cio_options.log_cb` in this unit names a function)". The standard route
  decides the member over the run's member facts. Those come from the
  rule 12n pre-pass, which here reads the restricted database. The linker
  reads none, so it is more conservative and never better.
- **Unpublished on both.** `sb_get_releasable_output_queue_space` and
  `sb_release_output_queue_space` are not projected on the standard route
  and absent from the linker manifest. Their definitions are the
  `#else` stubs of `#ifdef FLB_HAVE_IN_STORAGE_BACKLOG`
  (`flb_input_chunk.c:430-453`). The build defines the macro, so only the
  `extern` declarations are compiled, while the raw scan still sees the stub
  definitions.

Pinned routes: `quirin-audit measure --declared` was not run, because it
cannot run on this host (brief). No `measure` figure is claimed.

## What was wired (rule 110)

`crates/qcore-audit/src/linker_parity.rs` (new) is wired in at these hook
points:

- **`current_route.rs`, `run_function_linker_route`.** It refuses opt-in
  selections and checker plugins, refuses each unit's preconditions,
  supplies the parity context and gate digest in the task digest, labels a
  repeated configuration `#n`, runs two phases under the refutation table,
  and replaces the in-process extraction with `extract_gated`.
- **`link_audit.rs`, isolated worker.** `UnitExtractRequest.parity`; with
  it, the worker uses the standard adapter and runs `extract_gated`.
- **`projection.rs`.** `project_prepared_unit_observed` hands the analysis
  result to an observer. The public entry calls it with a no-op.
- **`function_fragment.rs`.** It adds `UnitGate`, `UnitGateRecord`, the
  manifest's `unit_gate`, `extract_prepared_unit_gated`, `apply_gate` and
  `typed_results_from`. `FRAGMENT_SCHEMA_VERSION` is now 4.
- **`function_linker.rs`.** The unit floor joins the fold. The token-only
  relink joins the typed floor and exports no summary unless it is Safe.
  `LinkAuditReport.refutation_table` and `LinkedUnitSummary.gate_reason` are
  new.

Tests:

- `linker_parity::tests`: 4 tests.
- `function_fragment::gate_tests::a_gate_floors_every_defined_function`.
- `tests/function_linker.rs::rule_110_gates_floor_linked_verdicts`.

Lean: unchanged. The change is pure orchestration. It routes existing
per-unit verdicts through the existing lattice join (`Safe < Pending <
Unknown < Unsafe`, §L21.2). It adds no modelled function, kernel decision or
verdict rule.

Not wired, recorded as follow-ups:

- **Run member facts on the linker** (the 8/13 rows above). This needs the
  rule 12n pre-pass's facts to be serialisable for the isolated workers.
  The pre-pass is the RAM cost the linker skipped on purpose.
- **The `10p`/`10q` census on the linker.** A first draft computed it once
  per run. The base whole-database standard run shows the run stalling after
  the member pre-pass, in the phase where the census runs
  (SYNC-PREPASS-WALL-TIME), so the draft was withdrawn before it was
  measured. The linker keeps the per-unit refusal.
- **Cross-unit link standing** (rule 40) on the linker: homes only, never
  above the Stage 1 row.

## Prediction against measured

[PREDICTION.md](PREDICTION.md) was committed (`8090e2cc1`) before the
implementation commit.

| Predicted | Measured |
|---|---|
| No measured route moves (`measure-prediction`: none) | Not measurable here (no `measure --declared` on this host). The standard route's rows are identical between the base and tip binaries on the 8-entry database, which agrees |
| Base: at least one `linker_better` unit or function row; possible duplicate-label refusal | 2 `linker_better` functions, 0 units; duplicate-label refusal confirmed (exit 1 on 14 entries) |
| Tip: `linker_better = 0` | 0 (units and functions, both databases) |
| `linker_worse` 0-5 functions from the member/result-state floor | **8 (13 over every configuration), from a different cause**: the per-unit analysis refuses `cio_options.log_cb` without run member facts (rule 12n), not the floor. The prediction undercounted the existing member-fact gap |
| Data-only units: `Unknown` on the linker | None in the selection |
| Stage 1 time within 10 % of base | **Missed**: the linker took 3:31 against 1:44, because the two refutation phases re-extract every unit (2 declarations refuted). A single phase costs about the same as base |

## Gate

All three checks below passed:

- **Scoped gate.** `python3 scripts/gate_scope.py --base 99e33064a` passed
  all 7 steps:
  - fmt;
  - Clippy;
  - the Rust suite: 733 units, 10,801 passed, 0 failed, 25 ignored;
  - both reevaluation probes;
  - the Python suite: 861 tests.

  Lean was out of scope, and the provider gate was not selected.
- **Windows Clippy.** The `x86_64-pc-windows-msvc` run with
  `--all-targets -D warnings` exited 0 with no warnings.
- **LLP64 fixture scan.** 0 counted.

## Files

- `crates/qcore-audit/src/linker_parity.rs` (new)
- `crates/qcore-audit/src/{current_route,link_audit,projection,lib}.rs`
- `crates/qcore-audit/tests/link_audit_cli.rs`
- `crates/qcore-c-gateway/src/{function_fragment,function_linker}.rs`
- `crates/qcore-c-gateway/tests/function_linker.rs`
- `docs/agents/rules/110.md`, plus the generated `docs/agents/gateway.md` and
  `docs/agents/README.md`
- this directory: `census.md`, `PREDICTION.md`, `path-gap/`, `scripts/`,
  `integration-amendments.json`

## Follow-ups

Registered in [integration-amendments.json](integration-amendments.json):

- LINKER-RUN-MEMBER-FACTS
- LINKER-SYNC-CENSUS
- LINKER-LINK-STANDING
- FB-PLUGIN-CB-INIT-EXIT-CUSTODY (needs a user decision)
- FB-FILTER-PROCESSOR-CUSTOM-LIFECYCLE
- FB-CHUNK-APPEND-TASK-DISPATCH-CONTRACTS
- FB-STORAGE-LIFECYCLE-CONTRACTS
- FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT
- CHUNK-LIFECYCLE-COMPOSITION-ON-ROUTES
