# TASK-MUTEX-CONCURRENT-EMISSION-REACH: the concurrent task-mutex program without a bound, and an option that publishes it

Card `TASK-MUTEX-CONCURRENT-EMISSION-REACH`, rows R02 and R03. Base `93f777dc8`.

**Increment.** A path of `source.task-mutex.v1` that passes a per-task check,
`check_discipline`, is admitted by the checker models in every interleaving,
whatever its size. That is a Lean theorem. The Rust gate reads the same premises,
so the concurrent program no longer needs its orders enumerated. The option
`--concurrent-tasks` publishes that program with its coverage and refuses any
module the gate does not admit. The default output is unchanged.

The theorem is about event orders in models of the checkers. It is not a
refinement theorem about Rust or C.

## The statement in the follow-up is false

It asked for: with non-nested sections, every reach under a guard of its own
generation, and joins before release, one admitted order implies all of them.

```text
creator: acquire b; enter s; spawn w (no share); protect b under m;
         join w; unprotect m; exit s; drop b
child w: lock m; unlock m; complete
```

With the child's section after `protect`, the order is admitted. With it before,
the lock names no generation and is refused. Sections are not nested, nothing is
reached outside a guard, and the join precedes the release
(`oneAdmittedOrderIsNotEnough`).

The missing premise is that a child locks only generations its creation
declares. The source grammar cannot write the counterexample, because a worker
reaches a mutex only through its captures. So no `.qr` module was affected.

## What is proved instead

`disciplined path` reads the path once, task by task, and compares no orders:

- a child's events are sections over the generations its creation declares,
  then its completion;
- a section holds one guard, reaches only its own generation's Buffer, writes
  only while the invariant is open, and closes it before the unlock;
- the creator follows the same rule for its sections, and otherwise reaches only
  Buffers it holds that no generation protects;
- a generation is released after every child that shares it was joined, a scope
  is left after its children were joined, and nothing is left at the end;
- identities, guards included, are fresh.

| Theorem | Statement |
|---|---|
| `everyOrderOfADisciplinedPathIsAdmitted` | `disciplined path` and `Interleaving path tr` imply `admits tr`, with no size bound. |
| `aDisciplinedPathIsNeverStuck` | Every point that such an order reaches is the end or allows a next event. |
| `oneAdmittedOrderIsNotEnough` | The counterexample above. |
| `eachPremiseIsNeeded` | A reach outside its guard, a release before a join and a guard of another generation each fail `disciplined` and have a refused order. |
| `ct46IsDisciplined`, `aWideFanIsAdmittedInEveryOrder` | CT46's paths, and a path of eight children with four sections each. |

`admits` runs four models and requires each to end with nothing outstanding: the
custody kernel, the rest of the scoped-task ledger, the mutex model, and vector
clocks for the happens-before check. The clocks are new. The earlier card's Lean
model had none.

"Never stuck" is about the orders of one finite path. It is not a
deadlock-freedom result, which stays out of scope (CONF-13).

## How the gate and the theorem are bound

- **Decision vectors.** 269 paths, 49 of them chosen by hand. Lean decides
  `(disciplined, admits)` for each and Rust must return the same pair. They
  found one mismatch: the Lean ledger accepted a creation that declares one
  Buffer twice, which Rust refuses. The Lean model was corrected.
- **Agreement with the enumeration**, which shares no code with the gate:

| Paths | Gate admits, all orders admitted | Gate admits, undecided at the bound | Gate refuses, some order refused or stuck | Gate refuses, all orders admitted | Gate admits, some order refused |
|---|---:|---:|---:|---:|---:|
| Family of 536 disciplined paths, bound 300 | 87 | 449 | 0 | 0 | 0 |
| 2,624 paths one edit from three programs, bound 2,000 | 228 | 0 | 2,383 | 13 | 0 |

At the bound, the first 300 orders were admitted and the rest were not looked at.
Run once with a bound of 1,000, the family gave 140 decided and 396 undecided,
again with no refusal. The test keeps 300 because the larger bound took over 40
seconds.

The gate is sufficient and not necessary. Of the 13 paths it refuses although
every order is admitted, 11 nest one section in another and 2 lock an undeclared
generation that is live in every order.

In 5 vector rows the gate admits a path whose listed order is refused. By the
theorem that listing is not itself an interleaving; the gate reads each task's
own events and not the order of the listing.

## The gate in the emitter

- `emit_task_mutex_concurrent_c11` accepts a path on the discipline or on a whole
  enumeration, and records which (`Ground`). An undisciplined path over the bound
  is refused, as before.
- A disciplined path that fits 20,000 orders is enumerated too. If the two
  disagree, the program is refused.
- As before, the bound is one budget for all paths of a program. A disciplined
  path that does not fit in what is left is not enumerated.
- A program with a path that was not enumerated says so in its header comment.

## The option

`compile_files_with_concurrent_tasks`, `CompiledModule::with_concurrent_tasks`
and `quirin check|emit --concurrent-tasks` replace the serial program by the
concurrent one and store one coverage entry per path beside the certificates.
`recheck` recomputes the coverage.

- **It accepts the discipline only**, also where an enumeration would succeed.
- **It never falls back.** A module of another route and a module the gate
  refuses are `Q600`, with the route or the broken premise named, and the CLI
  writes no output.
- **It is not a field of `CompileOptions`.** Tests build that struct field by
  field in dozens of places. The option acts on a compiled module, so the
  default compilation does not pass through it.
- `--concurrent-tasks` and `--contract-load-path` exclude each other.

## Native observations

`compiler/tests/task_mutex_contention.rs` adds `CROWD`: two generations, five
workers and a creator with three sections. Its normal path has 81 events and
more than 20,000 orders, so it is emitted on the discipline alone.

- Every path ran freely, plainly and under ASan/UBSan. Each run logged an order
  that the checkers admit.
- On Linux, with the mutex bound to pthread, the creator and each of the three
  workers created before its first section was in turn first to take its
  generation, and held it until another task had failed to take it. All 12 runs
  (plain, ASan/UBSan, ThreadSanitizer) had 1 to 4 failed attempts, and
  ThreadSanitizer reported no race.
- The other two workers do not exist until the creator's first section is over,
  so they cannot go first and were not made to.

**These are observations of those schedules on one host, not a proof about C.**
For this program they are a tiny part of the orders. That C performs only the
modelled orders remains a premise.

## Kinds of evidence

| Kind | What it is |
|---|---|
| Model theorems | `QCore.TaskMutexDiscipline`, `QCore.TaskMutexAdmission`. |
| Vectors and comparison | Rust gate and checkers against Lean, and against the enumeration. Samples, not a proof of correspondence. |
| Source route | The option, on `source.task-mutex.v1`. |
| Native observations | The runs above. |
| CT mapping | None. |

## What stays open

`TASK-MUTEX-CONCURRENT-EMISSION-REACH` keeps part (3): a source write names no
value, so both programs store a fixed fill. That is a language decision.

## Proposed row text

Neither row's status changes, and `full_conformance` stays false. In
`remaining_boundary`:

- **R02**, replace "is rendered when every interleaving of every path was
  enumerated (at most 20,000) and admitted by the composed checker, and its Linux
  runs contend for one generation (TASK-MUTEX-CONCURRENT-EMISSION-REACH)" with:

  > is rendered when every path passes the task-mutex discipline, which QCore.TaskMutexAdmission.everyOrderOfADisciplinedPathIsAdmitted shows to admit every interleaving in the checker models at any size, or was enumerated in full (at most 20,000); --concurrent-tasks publishes it with its coverage for disciplined modules and refuses the rest, and its Linux runs contend for a generation (open: a source spelling for the written value, TASK-MUTEX-CONCURRENT-EMISSION-REACH)

- **R03**, replace "a second emission without the turn protocol covers every
  enumerated interleaving, and" with:

  > a second emission without the turn protocol, published by --concurrent-tasks, covers every interleaving of a path that passes the task-mutex discipline (a theorem about the checker models, happens-before included, not about C), and

## Files likely to conflict

`compiler/src/lib.rs`, `compiler/src/driver.rs`, `crates/qcorec/src/main.rs`,
`crates/qcorec/tests/cli.rs`, `crates/qcore-core/src/lib.rs`,
`docs/agents/rules/15o.md`, `docs/QCORE_SPEC_r0_3.md`,
`docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`, and the generated `proof/QCore.lean`
and `docs/agents/concurrency.md`.

## Mutation log

@@MUT@@

## Gate

@@GATE@@
