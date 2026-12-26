# MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE: the task route's mutex-shared Buffer is a compile route

Card `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`, rows R02 and R03. Base `68ec4a45e`,
branch `worktree-agent-a0e593c898286cbee`.

**Increment.** `compile_files` now selects CONF-12's lowering of a task-route
`own<Buffer>` shared with spawned workers under a checked mutex. The route is
`source.task-mutex.v1`, one row ahead of `source.mutex.guard.v1`, with
execution profile `TaskMutexShareV1`. It publishes one certificate for every
CFG path under every child placement, each rechecked by a second kernel, and it
emits C11. The emitted program runs plainly and under ASan/UBSan (LSan on
Linux) on the normal path and with every allocation and thread creation made to
fail, and each run's output equals the reference execution of that checked
path. A module without a spawn, or with anything outside the grammar, keeps its
earlier route and refusal.

## Kinds of evidence added

These are separate, and none stands in for another.

| Kind | What it is |
|---|---|
| Model theorems | `QCore.TaskMutexEmission` (the emitter's shape gate and control flow) and four theorems in `QCore.RouteSelection`. Neither is a refinement theorem about Rust or C. |
| Source route | `source.task-mutex.v1`, selected by `compile_files`. |
| Native runs | `compiler/tests/task_mutex_route.rs`: plain, sanitized and ThreadSanitizer, one serial order. |
| CT mapping | None added. CT46's record cites the composed leg and its proof leg; no stage moves. |

## What changed, file by file

- `crates/qcore-frontend/src/source_task_mutex.rs`: `selects_task_mutex_route`,
  the driver's selector; `CheckedTaskMutexModule::recheck` (the path plan is
  complete and every certificate rechecks) and `::program` (the paths the
  emitter renders). The lowering records Buffer initial values, the entry's
  result and the functions its paths contain. **Narrowing:** the lowering now
  also refuses a literal outside `i32`, a function no path spawns, any number
  of `concurrency checked;` markers but one, and a function header that is not
  `fn NAME(…)`. Nothing published such a module before.
- `crates/qcore-core/src/task_mutex_share.rs`:
  `recheck_task_mutex_share_certificate`. It derives custody, live generations,
  outstanding shares and every count with its own kernel, reruns the mutex
  model's recheck, then the composed check. It shares only the three
  Lean-bound gates with the checker.
- `crates/qcore-core/src/task_mutex_c_emit.rs` (new): rechecks every
  certificate, admits one shape and renders it; `interpret_task_mutex` is the
  reference execution. Each worker is a C11 thread that takes the mutex itself.
  A turn protocol makes the creator wait for the child it just created, so the
  program realises the checked order. Every fallible call branches to its own
  checked failure path.
- `crates/qcore-verification/src/driver/task_mutex_route.rs` (new): the route.
- `proof/QCore/TaskMutexEmission.lean`, `proof/AuditTaskMutexEmission.lean`
  (new); `proof/QCore/RouteSelection.lean` and its audit.
- `compiler/tests/task_mutex_route.rs`, `tests/support/task_mutex_observation.rs`,
  `crates/qcore-core/tests/unit/task_mutex_c_emit.rs` (new);
  `compiler/tests/ct46_task_buffer_composed_leg.rs`; two diagnostic goldens.
- CT46's record, rule 15o, the specification and the implemented grammars.

### Edits to shared dispatch code

- `driver.rs`: one `mod` line; variant `CheckedSourceModule::TaskMutexShare`
  with one arm in each of the accessor matches, `function_count` and
  `as_task_mutex_share`; variant `SourceExecutionProfile::TaskMutexShareV1`.
- `driver/source_routes.rs`: one table row and the tests that pin the table.
- `crates/qcorec/src/main.rs`: one profile text for `check`.

## Which modules move

Only modules that `source.mutex.guard.v1` refused at their `spawn` (`Q600`) can
move (`the_task_mutex_row_takes_only_from_the_mutex_row`).

- **Refused before, admitted now:** a module in the grammar whose every path
  passes `check_task_mutex_share`. This is the card's purpose.
- **Refused before, refused now at another code:** a module in the grammar that
  a checker refuses. An unguarded worker write was `Q600` at the `spawn` and is
  now `Q611` at the write; a write under a closed invariant is now `Q613`. The
  ledger's and the composition's refusals stay `Q600` with their own message
  and span.
- **Unchanged:** every other module.

The selector is narrower than the card's text, which names
`has_source_task_mutex` alone. With that alone a module outside the grammar
would lose the mutex route's refusal, which the card also requires to be kept,
so the selector adds that some function lowers in the grammar.

## Theorems

`QCore.TaskMutexEmission`:

- `aRunningChildIsAlone`: in a rendered trace, every event between a child's
  spawn and its completion is that child's own section or reach.
- `everyExecutionIsACheckedTrace`: whichever fallible operations fail, one run
  of the modelled program performs exactly the normal trace or exactly the
  failure trace of a site that failed.
- `theUnfailedExecutionIsTheNormalTrace`.
- `everyExecutionIsKernelAdmitted`: so each run is admitted by the custody
  kernel when every published trace is.
- `ct46HasTheRenderedShape`, `ct46EveryExecutionIsKernelAdmitted`: the same,
  decided for CT46's traces, whose Lean literals a test requires to equal the
  lowering's output.

`QCore.RouteSelection`:

- `an_unselected_row_changes_nothing`,
  `outside_the_task_mutex_shape_nothing_moves`: a module the new row does not
  select is dispatched as before the card.
- `the_task_mutex_row_takes_only_from_the_mutex_row`, with
  `later_rows_have_other_names`: a module the new row is chosen for was chosen
  by the mutex row before.

## What stays open

- **One order.** The published certificates cover both child placements; the
  native program realises only the one where each child runs directly after its
  spawn. No run is evidence about contention, another interleaving or the C
  memory model. Registered as
  `MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION`.
- **Payload values.** `write b with g;` names no value, so the emitter stores a
  fixed fill. It makes a write observable and is not a source semantics.
- The correspondence of the Rust selector, shape gate and recheck kernel to
  their Lean twins, and of each C statement to the event it is rendered from,
  is kept by review and by the controls here (constraint 28).

## Findings

- **The lowering ignored what it did not lower.** Six modules were admitted on
  the first version of this route: one with an unspawned worker, one with an
  unspawned function of another type, one with no `concurrency checked;`
  marker, one with two, and ones with a generic worker or entry. CONF-12
  published nothing, so this was harmless there. They are now outside the
  grammar and keep the mutex route's `Q600`
  (`an_unchecked_part_of_a_module_keeps_the_mutex_route`).
- **ThreadSanitizer does not see C11 mutexes.** Its runtime intercepts
  `pthread_mutex_lock` and has no `mtx_lock` interceptor (`nm` on the LLVM 21
  runtime), as `tests/support/thread_sanitizer.rs` already records for
  `thrd_create`. The first run of the new row reported a race on a variable
  every access of which is under one lock. The row binds the C11 mutex calls to
  pthread ones; its control removes the turn lock and requires the race to be
  reported.
- **A fill equal to the initial value hid a dropped store.** CT46 allocates 7
  and the first draft's fill at that event was also 7. Fills now start at 1000.

## Proposed row text

Neither row's status changes, and `full_conformance` stays false. Evidence for
both: this report. In `remaining_boundary`:

- **R02**, replace "check-only and not yet selected by compile_files
  (MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE)." with:

  > and since card MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE compiled on its own route, source.task-mutex.v1 (one rechecked certificate per CFG path and child placement; C11 whose plain, sanitized and failure-injected runs equal the reference execution of the checked path), in one serial order only (MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION).

- **R03**, replace "Still open: composition with the scoped-task ledger reached
  from task-route source by a check-only frontend lowering (CONF-10, CONF-12),
  not yet a compile route (MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE), no contention
  evidence (the checked trace is a total order)," with:

  > Still open: the composition with the scoped-task ledger is a compile route (CONF-10, CONF-12, source.task-mutex.v1) whose native program realises one serial order (MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION), no contention evidence (the checked trace is a total order),

## Files likely to conflict

`crates/qcore-verification/src/driver.rs`, `driver/source_routes.rs`,
`proof/QCore/RouteSelection.lean` (row numbers after 5 shift by one),
`compiler/tests/fixtures/diagnostic_goldens/goldens.json`,
`docs/reevaluation/ct_manifest.json`, `docs/agents/rules/15o.md`, and the
generated `proof/QCore.lean` and `docs/agents/concurrency.md`.

## Mutation log

Each mutation was applied alone, tested and reverted. All 25 were caught.
K is the recheck kernel, P the plan, E the emitted text, F and G the frontend,
D the route table.

| Mutation | Failing test |
|---|---|
| K1 kernel share gate | `the_recheck_kernel_refuses_on_its_own` |
| K2 kernel undeclared reach | `the_recheck_kernel_refuses_on_its_own` |
| K3 kernel release gate of the generation | `the_recheck_kernel_refuses_on_its_own` |
| K4 kernel final state | `the_recheck_kernel_refuses_on_its_own` |
| K5 certificate fields | `an_edited_certificate_is_refused_field_by_field` |
| K6 mutex recheck | `an_edited_certificate_is_refused_field_by_field` |
| K7 composed rerun | `the_recheck_kernel_refuses_on_its_own` |
| P1 plan rechecks failure paths | `an_edited_certificate_is_refused_field_by_field` |
| P2 contiguous child | `an_interleaved_child_is_refused` |
| P3 one failure path per site | `a_missing_failure_path_is_refused` |
| P4 failure edge releases only | `a_failure_path_that_does_more_than_release_is_refused` |
| P5 failure edge prefix | `a_failure_path_that_does_more_than_release_is_refused` |
| P6 initial value | `a_buffer_without_an_initial_value_is_refused` |
| E2 creator does not wait | `the_child_runs_its_own_section_on_its_own_thread` |
| E1 emitted store dropped | `every_path_of_a_wider_module_runs_as_its_reference` and 2 more |
| E3 failure edge skips its first release | `every_path_of_a_wider_module_runs_as_its_reference` and 1 more |
| F1 path plan | `every_logged_mutex_event_follows_its_operation` and 5 more |
| F2 path plan ignored | `incomplete_or_edited_evidence_does_not_recheck` |
| F3 selector without the grammar | `a_shape_outside_the_grammar_keeps_the_mutex_route_and_its_refusal` |
| F4 selector without the spawn | `a_module_without_a_spawn_keeps_the_mutex_route` |
| F5 wide literal wraps | `a_shape_outside_the_grammar_keeps_the_mutex_route_and_its_refusal` |
| D1 route not selected | `a_checkers_refusal_is_published_on_this_route` and 6 more |
| G1 unspawned function ignored | `an_unchecked_part_of_a_module_keeps_the_mutex_route` |
| G2 marker count ignored | `an_unchecked_part_of_a_module_keeps_the_mutex_route` |
| G3 header shape ignored | `an_unchecked_part_of_a_module_keeps_the_mutex_route` |

## Gate

Scoped gate, `scripts/gate_scope.py --base 68ec4a45e` (full scope, because the
diff reaches `qcore-core`). Private log: `private/gate.log`.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt | 0 | |
| Clippy | 101, then 0 | a duplicated lint attribute in the new test |
| Rust suite | 0 | 12,524 passed, 0 failed, 27 ignored, 860 units |
| Lean audits | 0 | 737 |
| Python | 1, then 0 | 939 tests; a placeholder revision and a stale report index |
| reevaluation probes | 0 | |

The two failed steps were fixed and rerun alone, with the one test target whose
source changed (`task_mutex_route`, one attribute removed). The Rust suite was
not rerun after that edit. Windows-target Clippy was run on the same tree as
the reruns.

The LLP64 scan exits 1 with six `host-include` hits, in the new route test and
its observation sink. They are harness text compiled and run natively and never
analysed; `tests/support/mutex_observation.rs` reports the same hazard. There is
no type-spelling hit.

