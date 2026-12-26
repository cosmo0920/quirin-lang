# MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION: the task-mutex program without its turn protocol

Card `MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION`, rows R02 and R03.
Base `376d81b6d`, branch `worktree-agent-acdb1aac73523a682`.

**Increment.** `source.task-mutex.v1` has a second emission,
`qcore_core::task_mutex_interleaving::emit_task_mutex_concurrent_c11`, whose
tasks run together. It is emitted only after every interleaving of every path
was enumerated and admitted by the composed checker. In native, ASan/UBSan and
ThreadSanitizer runs on Linux two tasks contend for one generation, each task
holding it first in turn, and each run replays to one of the checked
interleavings. Two controls with a lock removed are reported by
ThreadSanitizer. The serial emission, its text and its evidence are unchanged,
and `compile_files` still publishes the serial program only.

## Which interleavings the checked model covers

The published certificates did not cover what this program does: each is about
one order, and a module has two orders per path. So this card checks the rest
before it emits.

Take one path: the normal exit, or the failure path of one allocation or
spawn. Each task has the events the path gives it, in its own order. An
interleaving is any merge of those sequences in which

- a child performs nothing before its `Spawn`;
- a `Lock` is performed only while no guard holds the generation;
- a `Join` is performed only after the child's `Complete`.

`covered_interleavings` enumerates all of them and hands each one to the
unedited `check_task_mutex_share`: the scoped-task ledger, the composition
rules, and the mutex checker with its happens-before race check. It refuses

- when any interleaving is refused (`Refused`);
- when some order reaches a point where no task can continue (`Stuck`);
- when a program has more than 20,000 interleavings (`OverBound`);
- when the serial backend's own gate refuses (`Program`).

| Module | Interleavings of the normal path | Of each failure path |
|---|---|---|
| CT46 (one worker, one creator read) | 5 | 1 |
| Two workers and a creator read (`TRIO`) | 469 | 1 |

**What this does not cover.** It is a statement about event orders. That the C
program performs only those orders is a premise, resting on C11's guarantee for
programs without data races and on each statement performing the event it is
rendered from. A waiting task performs no event, so waiting time and fairness
are outside the model. "No stuck point" is about one finite set of orders and is
not a deadlock-freedom result, which stays out of scope by decision (CONF-13).

## Kinds of evidence added

| Kind | What it is |
|---|---|
| Model theorems | `QCore.TaskMutexInterleaving`. About the enumeration, not a refinement theorem about Rust or C. |
| Checked enumeration | `covered_interleavings`, per program, by the existing checkers. |
| Native observations | `compiler/tests/task_mutex_contention.rs`. Each run is one schedule on one host. |
| Source route | None. The new emission is a library call on the program a compiled module publishes. |
| CT mapping | None. |

## The contended runs

The Linux harness binds `mtx_t` to `pthread_mutex_t`, as the serial row does.
The first task to take the generation keeps it until another task's
`pthread_mutex_trylock` has failed; that task then blocks in
`pthread_mutex_lock`. The harness counts the failed attempts, and a run with
none fails the test. Its own variables are relaxed atomics, so they give
ThreadSanitizer no ordering that the program does not have. The harness picks
which task goes first, so CT46 runs in both orders and `TRIO` in three.

- Every run logged at least one failed attempt, in all three builds.
- ThreadSanitizer reported no race in the five contended programs.
- `realised_interleaving` maps each run's lines to an interleaving and requires
  every value read to be the one that interleaving gives. Each was in the
  enumerated set.
- **Control for the witness:** the serial program under the same harness logs
  no failed attempt.
- **Control for the detector:** CT46's text with every lock of the generation
  removed, and with only the creator's removed. ThreadSanitizer reports a race
  between the child and the creator in both.

Free runs of every path, with each allocation and creation made to fail, are
replayed the same way, plainly and under ASan/UBSan. They have no harness, so
they also run on macOS and Windows; those hosts were not run by this card.

## What changed, file by file

- `crates/qcore-core/src/task_mutex_interleaving.rs` (new): the enumeration,
  the gate, the emission's entry point and the replay.
- `crates/qcore-core/src/task_mutex_c_emit.rs`: the renderer takes a task
  order. `Turns` is the serial program; its text for the unit tests' program
  was compared with the base's and is byte-identical; `Free` omits the
  turn protocol and logs an unlock before it performs it. The reference
  execution's line for one event is now a function both modules use.
- `proof/QCore/TaskMutexInterleaving.lean`,
  `proof/AuditTaskMutexInterleaving.lean` (new).
- `compiler/tests/task_mutex_contention.rs`,
  `crates/qcore-core/tests/unit/task_mutex_interleaving.rs` (new).
- `tests/support/task_mutex_native.rs` (new): the failure injection, native
  build and mutex binding, moved from `compiler/tests/task_mutex_route.rs`.
- Rule 15o, the specification and the implemented grammars.

## Theorems

- `explored_iff_runs`: the enumeration is exactly the interleavings.
- `everyInterleavingIsExplored`, `everyExploredOrderIsAnInterleaving`: the same
  for one checked path, each direction.
- `everyInterleavingIsAdmitted`: a check that admits every enumerated order
  admits every interleaving.
- `aReachablePointIsNotStuck`: when the enumeration found no dead end, every
  reachable point is the end or allows a next event.
- `acquisitionsAreSeparatedByARelease`: two acquisitions of one generation have
  the first section's release between them.
- `ct46InterleavingOrders`: CT46's five orders, which a Rust test requires to
  equal the Rust enumeration of the lowered module.
- `ct46EveryInterleavingIsAdmitted`: the custody kernel and the mutex model
  admit every interleaving of CT46's normal path and of its spawn failure.
- `ct46IsNeverStuck`, `ct46TasksContend`: no point is stuck, and some point has
  one task holding the generation the other is about to acquire.

The Lean mutex model has no happens-before clocks. The race check is the Rust
checker's, run on each interleaving.

## Findings

- **A serial certificate can hide a stuck order.** Two tasks that take two
  generations in opposite orders pass the serial backend's gate, because each
  serial order is admitted, and an interleaving of them deadlocks. The source
  grammar refuses nested sections, so no `.qr` module reaches this; the gate
  refuses it as `Stuck` (`an_order_no_certificate_covers_is_refused`).
- **No program was found for which an interleaving is refused and the
  certificates are not.** The `Refused` arm is driven by an injected check. A
  theorem that it cannot happen for this grammar would remove the bound.
- **An unlock logged after it is performed misorders the log.** Another task's
  lock line can come first. The serial backends log after the operation, which
  is safe only because nothing else runs.

## What stays open

Registered as `TASK-MUTEX-CONCURRENT-EMISSION-REACH`: modules over the bound,
publication by `compile_files`, and the fixed fill a source write stores.

## Proposed row text

Neither row's status changes, and `full_conformance` stays false. Evidence for
both: this report. In `remaining_boundary`:

- **R02**, replace "in one serial order only
  (MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION)" with:

  > published in one serial order; since card MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION a second emission without the turn protocol is rendered when every interleaving of every path was enumerated (at most 20,000) and admitted by the composed checker, and its Linux runs contend for one generation (TASK-MUTEX-CONCURRENT-EMISSION-REACH)

- **R03**, replace "whose native program realises one serial order
  (MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION), no contention evidence
  (the checked trace is a total order)," with:

  > whose published program realises one serial order; a second emission without the turn protocol covers every enumerated interleaving, and plain, sanitized and ThreadSanitizer runs of it on Linux contend for one generation, which is an observation of those schedules and not a proof about C (MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION; open: TASK-MUTEX-CONCURRENT-EMISSION-REACH),

## Merge note

Visual Studio at `/W4 /WX` refuses a thread handle that only a call through its
address sets (C4701, C4703). The integrator initializes the serial program's
handles on another branch. This card leaves that shared line alone and
initializes the concurrent program's in `start_handles`, which changes nothing
once the shared line has its initializer and can then be removed.

## Files likely to conflict

`docs/agents/rules/15o.md`, `docs/QCORE_SPEC_r0_3.md`,
`docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`, `crates/qcore-core/src/lib.rs`, and
the generated `proof/QCore.lean` and `docs/agents/concurrency.md`.

## Mutation log

Measured once, harness not shipped. Each mutation was applied alone, tested and
reverted. S is the synchronization model, C the coverage gate, R the replay, E
the emitted text. Where many tests failed, one is named.

| Mutation | Failing test |
|---|---|
| S1 a held generation can be locked | `the_enumeration_is_every_legal_merge` |
| S2 a join does not wait | `the_enumeration_is_every_legal_merge` |
| S3 a child may start early | `the_enumeration_is_every_legal_merge` |
| S4 an unlock does not free the generation | `the_enumeration_is_every_legal_merge` |
| S5 only the first enabled task moves | `the_enumeration_is_every_legal_merge` |
| C1 a refusal is ignored | `one_refused_interleaving_refuses_the_program` |
| C2 a stuck point is ignored | `an_order_no_certificate_covers_is_refused` |
| C3 the bound is ignored | `a_program_over_the_bound_is_refused` |
| C4 failure paths are not checked | `one_refused_interleaving_refuses_the_program` |
| C5 the serial gate is skipped | `an_edited_certificate_is_refused` |
| C6 the check is not consulted | `every_interleaving_of_every_path_is_admitted` |
| R1 the replay ignores synchronization | `a_run_replays_to_the_interleaving_it_logged` |
| R2 the replay accepts an unfinished run | `a_run_replays_to_the_interleaving_it_logged` |
| R3 a creation is not placed early | `a_creation_logged_late_is_placed_before_the_childs_first_line` |
| E1 the unlock is logged after it | `the_concurrent_text_has_no_turn_protocol` |
| E2 the turn protocol is kept | `the_concurrent_text_has_no_turn_protocol` |
| E3 the emitted lock is dropped, its log kept | `two_tasks_contend_for_one_generation` |
| E4 the emitted store is dropped | `every_free_run_is_a_checked_interleaving` |

C5 survived the first run, because the renderer repeats the serial gate. The
control now also calls the coverage gate directly.

## Gate

Scoped gate, `scripts/gate_scope.py --base 376d81b6d`, on `b335b4e6c` (full
scope, because the diff reaches `qcore-core`). Private log: `private/gate.log`.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, Clippy | 0 | |
| Lean audits | 0 | 745 |
| Python | 0 | 939 tests |
| Rust suite | 0 | 12,784 passed, 0 failed, 28 ignored, 871 units |
| reevaluation probes | 0 | |

An earlier gate was stopped while it waited for the Rust suite, to initialize
the thread handles; its other steps had passed. Windows-target Clippy exits 0
on `qcore-core` at the tip and on the two task-mutex test targets, whose files
have not changed since. No program was compiled by MSVC.

The LLP64 scan exits 1 with eight `host-include` hits, in the native harness
text of the new test and of the moved support file. That text is compiled and
run natively and never analysed. There is no type-spelling hit.
