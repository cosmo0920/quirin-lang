# CONF-NESTED-WORKERS-CLOSURE-SPAWN: a leaf closure spawned by a nested worker

Discharges the follow-up CONF-NESTED-WORKERS-SURFACE split off (requirement row
R02). Base `6db2669db`.

**Increment.** A named worker that opens its own scope may now spawn a leaf
closure, on the scoped-task route (`ScopedNestedTasksV1`) and on the composed
std-io route. A closure that itself spawns stays refused at `Q600`.

## What was missing

Only a refusal. The discovery of a closure's parameter types already lowers each
named function that spawns a closure, not the entry alone, and reads each type
from the place captured at that spawn. The route then refused every module in
which such a function was a spawned worker, because nobody had measured it there.

[`source_tasks.rs`](../../../crates/qcore-frontend/src/source_tasks.rs) drops that
refusal. What remains is one named rule, `spawned_worker_may_spawn`: a spawned
worker may spawn on a route that admits nested workers, and only as a named
worker. So every admitted closure's site stands in a function whose own signature
is written, and one pass decides them all.

## Evidence, by kind

**Source route**
([`nested_task_workers/closures.rs`](../../../compiler/tests/nested_task_workers/closures.rs)).
Each program is written twice, with closures and with hand-written workers. Both
spellings emit the same C and give the same reference run, with every nested
creation succeeding and with every one failing.

| Program | What the nested workers' closures capture |
|---|---|
| `SITES` | a place named `x` in two workers, `i32` in one and `i64` in the other; the result of an earlier closure |
| `BUFFERS` | a Buffer moved in and back; a worker's own Buffer lent whole, then leased in halves to two closures at once |
| `RECORDS` | a field copied out of the worker's record parameter; the whole record moved in and back |
| `CELLS` | a stack cell lent to two closures at once, then moved into a third |
| `DEEP_FAULT` | scalars, at the deepest admitted spawn; the closure's arithmetic fault passes up to the entry |

On the composed std-io route, `FOUR_LEVELS` with its deepest worker written as a
closure emits the same C as before and keeps the same line order
([`obs_reordering/nested.rs`](../../../compiler/tests/obs_reordering/nested.rs)).

**Native runs** (Linux and macOS code; run here on Linux only). The closure
spelling of each program equals its reference byte for byte at `-O2`, under UBSan
at `-O0` and `-O2`, and under ASan with UBSan: two plain runs, one with every
nested child started late, and one with every nested creation failing, per build.
Each is clean in one ThreadSanitizer run, which says nothing about other
schedules. `CELLS` is clean in five runs with stack-use-after-return detection on
over pthread workers. The late start uses `thrd_yield`, not `thrd_sleep`, which
the macOS thread layer lacks.

**Refusals**, each beside an admitted control:

| Shape | Refusal |
|---|---|
| a closure in a nested worker that spawns a closure or a named worker, reached or not | `Q600`, leaf functions only |
| a closure whose spawn stands after the worker's `return` | `Q500`, unreachable statements |
| a closure in a worker refused before its lowering reaches the spawn | `Q500`, that worker's own error |
| a closure capturing the worker's own loan, lease or cell borrow, in any of five modes | `Q020`, as its hand-written twin |
| a closure child left unjoined, or a cell dropped while a closure reads it | `Q600` |
| a name of the worker's that the capture list omits | `Q013` |

A module with an undecided closure is never lowered. These controls reach that
through the enclosing function's own error, which the discovery reports first. No
test here reaches the later message "this closure's spawn site was never lowered"
on unmutated code.

**Model theorems** (`QCore.NestedClosureSpawn`, 12 audited besides the 4 vector theorems, no project axiom).
They are about a transcription of the discovery, not about the emitted C.

| Theorem | States |
|---|---|
| `chainAdmitted_iff` | a closure is admitted at the end of a chain of workers and nowhere else |
| `leafClosuresAreDecidedInOnePass` | one pass over the functions decides every closure an admitted module spawns |
| `aClosureWithNoSiteIsNeverDecided` | no number of passes decides a closure that no lowered function spawns |
| `aClosureInAClosureNeedsASecondPass` | the rule is what makes one pass enough |
| `aClosuresParametersAreItsOwnSites` | the parameters come from the closure's own site |
| `aWorkersBorrowIsNotHandedOn` | no closure mode hands on a loan, a lease or a cell borrow |
| `everySpawnLowersAsItsTwin`, `aRefusedSpawnRefusesEveryTwin` | the lift changes no task IR, whichever functions spawn |

**Binding.** 64 shared vectors: 4 for `spawned_worker_may_spawn`, and 60 that
write every chain of at most four workers as a program and lower it on the nested
and on the leaf-only route. The discovery itself is bound by the programs above,
not by vectors.

**Mutations.** [`scripts/mutate.py`](scripts/mutate.py) breaks the rule, its use and
each step of the discovery in turn; all 9 are caught ([log](mutations.log)).

## Verdict movement

A module in which a named worker spawns a leaf closure: `Q600` before, admitted
now when every existing check passes. Two old controls that pinned that refusal
now test a closure that spawns. No pinned verdict, lock, digest, CT stage or
emitted byte of an admitted module moves.

## What stays open

Nothing of this follow-up. A closure that itself spawns is refused today; whether
that is a boundary is the open question of CONF-NESTED-WORKERS-SURFACE, which this
card leaves as it is.

## Row edit for the integrator (not applied)

R02 `remaining_boundary`, in `acceptance_matrix.json` and `acceptance.json`:

- old: `raw pointers, closures and the composed-epoch route stay refused: CONF-NESTED-WORKERS-CLOSURE-SPAWN, CONF-NESTED-WORKERS-SURFACE)`
- new: `and over leaf closures a named nested worker spawns since CONF-NESTED-WORKERS-CLOSURE-SPAWN (QCore.NestedClosureSpawn); raw pointers, closures that themselves spawn and the composed-epoch route stay refused: CONF-NESTED-WORKERS-SURFACE)`

The row's status does not change.

## Files likely to conflict

`source_tasks.rs` (the leaf-worker check), the `ScopedNestedTasksV1` bullet of spec
§L16.4.1, §G02v of the grammars, `nested_task_workers.rs` (helpers of its `native`
module are now visible to the new file), `obs_reordering/nested.rs`, and generated
files.

## Gate

Scoped gate at `49820b208`: `scripts/gate_scope.py --base 6db2669db`, exit 0, 9
steps passed. Logs are under the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy (2) | 0 | |
| lean (all) | 0 | 770 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 839 units, 11,396 passed, 0 failed, 27 ignored |
| probes (2) | 0 | |

An earlier start at `9396e74e7` failed its Python step, because the audit file did
not print the four vector theorems. It was stopped during its Rust suite, and the
audits were added.

Also run: this card's two Lean modules and its audit on 4.35.0 and 4.37.1, exit 0;
Clippy 1.100.0 on `qcore-frontend` and `qcore-compiler`, all targets, with
`-D warnings`, for the host and for `x86_64-pc-windows-msvc`, exit 0. The mutations
ran at `a308f53e2`, before the twin test also checked Buffer counts. The LLP64 scan
exits 1 on `#include` lines in host programs of the native runs: three older ones and
the `threads.h` of the late start. Those runs are not compiled on Windows. Nothing
was run on macOS or Windows.
