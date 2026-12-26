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
  result and the functions its paths contain. **Narrowing:** a literal outside
  `i32` is refused; nothing published it before.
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

- **ThreadSanitizer does not see C11 mutexes.** Its runtime intercepts
  `pthread_mutex_lock` and has no `mtx_lock` interceptor (`nm` on the LLVM 21
  runtime), as `tests/support/thread_sanitizer.rs` already records for
  `thrd_create`. The first run of the new row reported a race on a variable
  every access of which is under one lock. The row binds the C11 mutex calls to
  pthread ones; its control removes the turn lock and requires the race to be
  reported.
- **A fill equal to the initial value hid a dropped store.** CT46 allocates 7
  and the first draft's fill at that event was also 7. Fills now start at 1000.

@@GATE@@
