# MUTEX-SOURCE-TRACE-REMAINING-FORMS: waits, growth and nested workers

Row R03. Base `7745d77e0`. Follow-up `MUTEX-SOURCE-TRACE-REMAINING-FORMS`: its first
two forms and the first half of its third.

**Finding, fixed.** The route accepted a program that broke its own crossing rule.
A child that declares `share p under m` reaches `p` and no other payload, but a plain
child block written inside it was lowered without the declaration:

```text
let buf = protected 4;  let other = protected 4;
let m = mutex guards buf;  let n = mutex guards other;
thread scope c share buf under m {
    thread scope d { with lock n as g { read other with g; } }   // accepted; now Q600
}
```

The access holds the right lock, so this was no data race and the certificate was
true of its trace. What failed is the declaration: it did not bound the tasks below
the child. `lower_child_task` now passes the declaration on, at any depth. The change
only refuses more.

**Increment.** The source-to-trace theorem of the mutex route now also covers
announced acquisitions (`wait m;`), protection growth (`grow g guards p;`) and workers
created by workers, to any depth. For every program of the fragment Lean proves that
the checker model runs the lowered trace exactly when the fragment's rule accepts the
program. The compiled Rust route agrees with the Lean lowering on 2,313 programs.

The theorem is about Lean definitions, and the comparison is a measurement. It is not
a refinement of the Rust code and says nothing about the emitted C or about contention.

## Where the model and the checker disagreed

Both times the Lean model was wrong, on the strict side, and the Rust checker right.
The model is corrected; no Rust check changed for these.

| Program (inside `with lock m as g`, unless shown) | Rust | Model before | Why Rust is right |
| --- | --- | --- | --- |
| `wait m; wait m; with lock m as g { }` | accepts | refused | A task waits or it does not. The model kept a list and one acquisition removed one copy, so the mutex could not be destroyed. |
| `let f = fact p1;` … `assert f with g; open g; grow g guards p2; use f; close g; use f;` | accepts | refused at the first `use f` | `f` is about `p1`; the growth changes `p2`. The model's guard kept no fact intervals and ended every fact at a write or a growth. |

`GuardRecord` now keeps each fact with its interval and the list of intervals written
or grown over since `open`, as the checker does. Which facts end:

- at a write or a growth, at once: those about an interval it overlaps;
- at the close: those about an interval the region wrote or grew over, so also a fact
  asserted after that write.

An admitted growth ends no live fact (`an_admitted_growth_ends_no_fact`), because the
interval it adds had no protector and a guard asserts only about protected intervals.

## What the theorem covers now

- **`wait m;`** An accepted program acquires each mutex it announced, afterwards and in
  the same task. One left open stops the mutex from being destroyed. `wait m with g;`
  is stated as `unsupportedConstruct` and refused.
- **`grow g guards p;`** Only the entry grows, in an open region, over a payload no
  mutex guards. The payload is under that mutex from then on, for workers too. The
  growth takes the next invariant identity, from the counter that mutex declarations
  use, and `close g;` names it. `share p under m` accepts the declared payload only,
  not a grown one.
- **Workers in workers.** A worker is a statement of the task that creates it. A raise
  ends that worker only. A worker without a clause reaches what its creator does; a
  second `share` below a declaring worker is refused.

## Theorems

In `proof/QCore/SourceMutexTrace.lean`, for every `program`, unless named otherwise.

| Theorem | Statement |
| --- | --- |
| `lowered_trace_runs_exactly_when_accepted` | `lower program = some out` implies `(runs program.ranks (start program.sizes) out.trace).isSome = out.accepted`. Kept, over the wider fragment. `runs` replays through `runProgram`: `step`, or `stepRanked` under ranks, and `stepGrowProtection` for a growth. |
| `trace_without_a_growth_runs_exactly_when_accepted` | For a trace without a growth the same is stated with `run` and `runRanked`, as the earlier cards had it. |
| `accepted_program_acquires_what_it_announces` | In an accepted trace every `registerWaiter t m` is followed by a `lock t m`. |
| `accepted_ranked_program_nests_in_rank_order` | Restated per acquisition: at each lock of an accepted ranked trace, every mutex the task holds ranks strictly below the acquired one. |
| `a_declared_crossing_bounds_its_subtree` | Every access, borrow, fact and growth lowered from a worker that declares `share r under m`, its sections and all workers below it, names `r`. |
| `error_exit_is_followed_by_cleanup_only` | As before; a worker's exit is followed by its join by the task that created it. |
| `worker_statement_after_a_raise_is_refused`, `worker_enclosing_statement_after_an_inner_raise_is_refused` | As before, now for a worker at any depth (`Within`). |
| `no_fact_is_used_after_a_write`, `a_close_ends_every_overwritten_fact`, `an_admitted_growth_ends_no_fact` (`QCore.MutexInvariant`) | The three fact rules above, for the model. |

Named programs are decided by the kernel: `waiting_program_lowers_to_its_whole_trace`,
`announcements_accepted_and_not`, `growing_program_lowers_to_its_whole_trace`,
`growths_accepted_and_not`, `workers_in_a_worker_lower_to_their_whole_trace`,
`workers_in_a_worker_accepted_and_not`.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json` holds 2,313 programs
(1,568 before): 729 accepted, 954 lowered and refused by the check, 630 not lowered.
Every earlier row is unchanged.

| Table | Rows | What |
| --- | ---: | --- |
| `waits_*` | 208 | accepted programs with one to three announcements put in anywhere |
| `grows_*` | 234 | random programs whose entry grows a mutex, and edits of them |
| `workers_*` | 208 | earlier programs with workers put inside workers |
| `named` | 95 more | 31 on waits, 38 on growth, 26 on nested workers |

`compiler/tests/source_mutex_trace_vectors.rs` compares the lowering event for event,
the decisions of `check_mutex_invariant_program` and `compile_files`, the starting
authority and the ranks. `compiler/tests/ct_mutex_guard_proof_leg.rs`, a Rust
transcription of the Lean model, follows the corrected model.

`a_child_of_a_declaring_child_reaches_the_declared_payload_only`
(`crates/qcore-frontend/tests/mutex_share_cross.rs`) is the control of the finding. It
failed before the fix.

**Census of the fix.** 67 `share … under … { … }` blocks stand in tracked text files
outside the vectors. Three hold an inner `thread scope`, and all three are refusal
tests (one is the new control). No earlier vector row changed.

### Mutations

[scripts/mutations.py](scripts/mutations.py), log in [mutations.log](mutations.log).
36 mutants: 13 of the route or the Rust checker, 18 of the Lean lowering or its rule,
five of the Lean model. All are caught, and green baselines run last.

- `route_lifts_the_declared_crossing_in_a_child` is the finding put back. Seven vector
  rows differ, beside the unit test.
- `lean_crossing_names_a_grown_payload` passes the proofs, as it should, and the
  vectors alone catch it: the checker model does not know crossings.
- Four of the model mutants fail in the model's own module, so they do not show that the
  fragment's proof would catch them. `model_ends_one_of_two_equal_waits` does: it is the
  model as it was, and only the fragment refuses it.
- Eleven Lean mutants did not compile in the first Lean run, for a stale build of a
  model mutant. The order is fixed and they are repeated; the log keeps all runs.

The older mutation scripts of this route name Lean lines this card rewrote; those of
their Lean mutants apply to their own checkpoints only.

## File by file

| File | Change |
| --- | --- |
| `proof/QCore/MutexInvariant.lean` | fact intervals and the written list; a wait ends at the acquisition however often announced; `ProgramEvent`, `runProgram` and `checkProgram` moved here (§17) |
| `proof/QCore/CtMutexGuardProofs.lean`, `proof/QCore/TaskMutexAdmission.lean` | adapted to that record |
| `proof/QCore/SourceMutexTrace.lean` | the three forms, and the proof around `Shape` (what each mutex guards now) |
| `proof/AuditMutexInvariant.lean`, `proof/AuditSourceMutexTrace.lean` | new and renamed theorems, new vector tables |
| `crates/qcore-frontend/src/source_mutex.rs` | the fix: `shared: declared_share.or(frame.shared)` |
| `docs/reports/mutex-source-trace-fragment/scripts/make_vectors.py` | the generator's transcription and the new tables |
| `docs/reports/mutex-source-trace-nested-forms/scripts/mutations.py` | the shared runner runs baselines only for the sides chosen, the model first |
| rule 15o, spec L16.3, grammar G02c | the inherited declaration, and which facts end |

## What it leaves out

The entry stays open for:

- **guard-local children** (`thread scope c under g { … }`). They need the ledger of
  `stepGuardLocalJoin` threaded through `runProgram`: which tasks named a mutex, a guard
  or a fact *anywhere in the trace*, later events included, and what the creator held at
  the spawn. A section line then holds task statements, so the two recursions of the
  lowering become one. A plain child inside a section, always refused, belongs here;
- **`protected TYPE`**;
- a scope-level name bound twice, and a statement that names an enclosing section's
  guard: neither has a form in the Lean syntax. The route refuses both before the check.

This card did not examine whether the checker and `stepGuardLocalJoin` agree. One
difference is visible by reading, outside this fragment: the model's plain `canJoin`
does not ask that the child has joined its own children, and the Rust checker does
(`NonquiescentJoin`). A lexical program cannot reach it.

## Premises

- Rust and Lean correspond. The vectors measure this on 2,313 programs; it is not
  proved ([constraint 28](../../agents/evidence.md#constraint-28)).
- The model's own premises: `DeclaredFootprintShape`, `InvariantPredicateDeclared`,
  unique identities, and pointwise shares read as one abstract total.
- A trace is one serial order. `accepted_program_acquires_what_it_announces` is about
  that order, not about how long a real wait takes or that it ends.

## Moved

- Verdict: a child of a declaring child that reaches another payload, or declares a
  crossing two levels down, accepted to `Q600`. No tracked source, no emitted C.
- No lock, pin or Fluent Bit row.

## Proposed row text (not applied)

R03, in `remaining_boundary`, the clause that starts "no source-to-trace refinement
beyond the fragment":

> no source-to-trace refinement beyond the fragment of `QCore.SourceMutexTrace`
> (any number of payloads, mutexes, declared lock ranks, guard-scoped facts, announced
> acquisitions, protection growths, critical sections nested under those ranks, and
> workers nested to any depth; there, the checker model is proved to run the lowered
> trace exactly when the program is accepted, and the compiled route is compared with
> the Lean lowering on 2313 vectors, not proved equal to it; protected TYPE and
> children created inside a critical section are outside it), and no Rust or native
> refinement, no promotion

In `support.mechanized.test_stage`, `proof/AuditMutexInvariant.lean (122 audited
declarations)` becomes (125). `full_conformance` stays false.

## Follow-ups

Retired: none. Amended: `MUTEX-SOURCE-TRACE-REMAINING-FORMS`, to the list above;
`MUTEX-SHARE-CROSS-MULTI`, whose question of what an inner child inherits is answered
for a child without a clause. Registered: none.

## Files likely to conflict

`docs/reports/INDEX.md`, `docs/reports/README.md`, `docs/agents/concurrency.md`, the
vector JSON and `proof/QCore/Vectors/SourceMutexTraceVectors.lean` (generated);
`docs/QCORE_SPEC_r0_3.md` L16.3; `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` G02c;
`proof/QCore/MutexInvariant.lean` and `proof/QCore/TaskMutexAdmission.lean`, for a card
on the task-mutex route.

## Gate

Scoped gate at `4f1f5690f` against base `7745d77e0`, 8 steps passed. The commit after it
changes only this report and the amendments' `measured_tip`. Logs are private, under
`private/gate/` and `private/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean, scoped | 0 | 21 audits |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 13178 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `check_lean_audits.py`, all | 0 | 776 audits, as at the base; this card adds no audit file |
| the changed modules, their importers and four audits on Lean 4.37.1 | 0 | |
| Clippy 1.100.0, frontend, core and compiler, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan of the changed test files | 0 | 0 counted |

`check_lean_audits.py` was killed twice at its memory cap (12 GB, then 16 GB) before it
passed at 16 GB. The cause is `QCore.ExecutionCoverage`, which this card does not touch:
it peaked at 12.7 GB alone when built from nothing. The new vector module peaks at
2.7 GB.

Not run: the full or landing gate, the provider gate, a Fluent Bit audit, the native C
of any vector program, any test on Windows or macOS.
