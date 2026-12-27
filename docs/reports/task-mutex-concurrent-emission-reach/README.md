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

Measured once, harness not shipped. G is `check_discipline`, C the coverage and
the emitter's entry points, O the option, the recheck and the CLI. All 49
mutations were compiled into one build behind a switch and turned on one at a
time; with none on, every test passed. Where several tests failed, one is
named.

| Mutation | Failing test |
|---|---|
| G01 a nested section | `each_premise_refuses_its_own_path` |
| G02 a generation not in the environment | `each_premise_refuses_its_own_path` |
| G03 a use of another guard | `each_premise_refuses_its_own_path` |
| G04 an invariant opened twice | `each_premise_refuses_its_own_path` |
| G05 a close with another invariant | `each_premise_refuses_its_own_path` |
| G06 an unchanged close after a write | `each_premise_refuses_its_own_path` |
| G07 a close while closed | `an_edited_path_is_admitted_only_when_every_order_is` |
| G08 a guard of another generation | `each_premise_refuses_its_own_path` |
| G09 a write while closed | `each_premise_refuses_its_own_path` |
| G10 a write is not remembered | `each_premise_refuses_its_own_path` |
| G11 an unlock while open | `each_premise_refuses_its_own_path` |
| G12 a completion inside a section | `each_premise_refuses_its_own_path` |
| G13 events after the completion | `each_premise_refuses_its_own_path` |
| G14 a reach outside the guard | `each_premise_refuses_its_own_path` |
| G15 a child that never completes | `each_premise_refuses_its_own_path` |
| G16 no custody | `each_premise_refuses_its_own_path` |
| G17 a protected Buffer | `each_premise_refuses_its_own_path` |
| G18 a scope that is not innermost | `each_premise_refuses_its_own_path` |
| G19 an identity used twice | `each_premise_refuses_its_own_path` |
| G20 an exit before the join | `each_premise_refuses_its_own_path` |
| G21 the child is not read | `each_premise_refuses_its_own_path` |
| G22 a join of no child | `each_premise_refuses_its_own_path` |
| G23 a release of no generation | `each_premise_refuses_its_own_path` |
| G24 a release before the join | `each_premise_refuses_its_own_path` |
| G25 the creator completes | `each_premise_refuses_its_own_path` |
| G26 a child created twice | `each_premise_refuses_its_own_path` |
| G27 a creation in another scope | `each_premise_refuses_its_own_path` |
| G28 two shares of one Buffer | `each_premise_refuses_its_own_path` |
| G29 a share of another Buffer | `an_edited_path_is_admitted_only_when_every_order_is` |
| G30 a guard taken twice | `each_premise_refuses_its_own_path` |
| G31 a task that is not created | `each_premise_refuses_its_own_path` |
| G32 a join inside a section | `each_premise_refuses_its_own_path` |
| G33 the path ends inside a section | `each_premise_refuses_its_own_path` |
| G34 a Buffer left | `each_premise_refuses_its_own_path` |
| G35 a generation left | none: equivalent, see below |
| G36 a scope left | `each_premise_refuses_its_own_path` |
| G37 a child left | none: equivalent, see below |
| C01 the gate is not consulted for coverage | `an_undisciplined_program_needs_the_whole_enumeration` |
| C02 the enumeration is skipped | `a_disciplined_path_over_the_bound_is_covered_without_enumeration` |
| C03 a refused order of a disciplined path is ignored | `one_refused_interleaving_refuses_the_program` |
| C04 the budget is not shared | `a_disciplined_path_over_the_bound_is_covered_without_enumeration` |
| C06 only the normal path is read by the option | `an_undisciplined_failure_path_is_refused` (added for it) |
| C05 the option accepts an undisciplined path | `an_order_no_certificate_covers_is_refused` |
| C07 the text says enumerated when it was not | `a_wide_program_is_emitted_on_the_discipline` |
| O01 another route keeps its program | `the_concurrent_option_refuses_what_the_discipline_does_not_admit` |
| O02 the serial text is kept | `the_concurrent_option_publishes_its_coverage` |
| O03 the coverage is not published | `the_concurrent_option_publishes_its_coverage` |
| O04 an edited coverage rechecks | `the_concurrent_option_publishes_its_coverage` |
| O05 the flag is ignored | `cli_selects_the_concurrent_task_program_or_refuses` |

47 of 49 are caught. The two others cannot change an answer. A generation
left at the end (G35) still has its Buffer in custody, because a protected
Buffer cannot be dropped, and a child left (G37) still has its scope open; the
custody and scope checks refuse both. The checks stay because Lean's
`disciplined` has them.

C06 survived the first run. The serial gate admits a failure path only as a
prefix of the normal path and its release, so no program reaches the difference
through the public function. The check is now a function with its own test. The
first run also predates that split; C05 and C06 were run again after it.

## Gate

Scoped gate, `scripts/gate_scope.py --base 93f777dc8`, on `fcfa07493`. **It
exited 1**: one test failed.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, Clippy | 0 | |
| Lean audits | 0 | 756 |
| Python | 0 | 939 tests |
| Rust suite | 101 | 12,900 passed, 1 failed, 28 ignored, 878 units |
| reevaluation probes | 0 | |

The failure was `contention::a_removed_lock_is_reported`, a control of the
earlier card that this card had not changed: ThreadSanitizer did not report the
race that a removed lock leaves. Run directly, the same program reported nothing
in 1 of 300 runs. In that run the two accesses were logged side by side, which
fits a race missed because both accesses check the shadow memory at once; that
cause is inferred and not shown. The control now starts the child 50 ms late,
through a sleep that ThreadSanitizer does not intercept. Both of its programs
then reported the race in 2,000 of 2,000 runs. The change is confined to that
test, and the whole suite was not run again after it:

| Scoped gate, `--base fcfa07493`, on `1722d41e8` | Exit | Counts |
|---|---|---|
| submodules, fmt, Clippy | 0 | |
| Python | 0 | 939 tests |
| Rust, the five test targets the change reaches | 0 | 22 passed, 0 failed |

Clippy on the five changed crates, all targets, also exits 0 for
`x86_64-pc-windows-msvc`, and again on that test after its change. No program was
compiled by MSVC, and nothing ran on macOS or Windows.

**Default output.** `quirin emit` and `quirin check`, built at the base and at
the tip, gave the same bytes and exit code for all 516 tracked `.qr` files (1,032
runs) and for the three task-mutex modules in the tests. Four of these programs
are serial task-mutex programs.

The LLP64 scan exits 1 with five `host-include` hits, all in the native harness
text the earlier card reported. That text is run natively and never analysed.
