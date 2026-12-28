# MUTEX-SOURCE-TRACE-NESTED-FORMS: ranked nested sections, and what a declaring child may assert

Row R03. Base `6db2669db`. Two follow-ups: `MUTEX-SOURCE-TRACE-NESTED-FORMS`
(first slice) and `MUTEX-SHARE-CHILD-FACT-REACH` (whole).

**Increment.** The source-to-trace theorem of the mutex route now covers declared
lock ranks and critical sections nested to any depth. For every program of the
fragment Lean proves that the checked mutex model, under the program's ranks, runs
the lowered trace exactly when the fragment's rule accepts the program. The
compiled Rust route agrees with the Lean lowering on 1,568 generated programs.
Separately, a child that declared `share p under m` may no longer assert a fact
about another payload (`Q600`); it was already refused a read or a borrow of one.

The theorem is about Lean definitions, and the comparison is a measurement. It is
not a refinement of the Rust code and says nothing about the emitted C. A passing
rank check is not a deadlock-freedom proof.

## What the theorem covers now

```text
let m = mutex rank N guards p;                  -- new
with lock m as g { … with lock n as h { … } … } -- new, to any depth
```

on top of the flat fragment of
[the wider-fragment card](../mutex-source-trace-wider-fragment/README.md). A
section body is a list of lines, each a plain statement or a section.

- A program that declares a rank runs under `runRanked`; one that declares none
  runs under `run`, as before. `runs program.ranks` is that choice, with the Rust
  checker's rule that every mutex of a ranked program has a rank.
- Without a rank a nested section is stated as the event `unsupportedConstruct`
  and refused, as the route does (`Q622`). Only its names are looked at.
- A nested section spoils the read-only reading of the region around it, so
  `close g unchanged;` is refused after one.

## Theorems

All in `proof/QCore/SourceMutexTrace.lean`, for every `program`.

| Theorem | Statement |
| --- | --- |
| `lowered_trace_runs_exactly_when_accepted` | `lower program = some out` implies `(runs program.ranks (start program.sizes) out.trace).isSome = out.accepted`. |
| `ranked_trace_runs_exactly_when_accepted` | The same with a rank declared: every created mutex has a rank and `runRanked` accepts, exactly when the rule does. |
| `unranked_trace_runs_exactly_when_accepted` | The same with none: plain `run`, the statement the earlier cards proved. |
| `accepted_ranked_program_nests_in_rank_order` | Every `(held, acquired)` edge of an accepted ranked trace strictly increases in rank. |
| `error_exit_is_followed_by_cleanup_only` | After an error exit come unlocks of sections the task had entered before, then the scope exit of every mutex and payload (the entry) or that worker's join. |
| `entry_statement_after_a_raise_is_refused`, `worker_statement_after_a_raise_is_refused` | `lower` is `none` when a statement follows a section that raises, or that holds one that does at any depth. |
| `enclosing_statement_after_an_inner_raise_is_refused`, `worker_enclosing_statement_after_an_inner_raise_is_refused` | `lower` is `none` when, inside a section of a ranked program and at any depth, a statement follows an inner section that raised. The enclosing section's own `raise` is such a statement. |
| `accepted_program_trace_runs`, `refused_program_trace_is_refused`, `accepted_program_is_certified` | As before, over the wider fragment. |

The three obligations of the follow-up:

1. *No statement of an enclosing section after an inner raise*: the two
   `enclosing_statement` theorems. It was tested only.
2. *Cleanup covers the enclosing unlocks*: `error_exit_is_followed_by_cleanup_only`,
   and `inner_raise_unwinds_the_enclosing_sections` as a whole trace. That *every*
   enclosing section unlocks is part of `accepted_program_trace_runs`: an accepted
   trace ends with no live guard.
3. *A fact use may rest on an enclosing guard*: the rule accepts `use f` when this
   section or one around it established `f`, and the main theorem shows that this
   agrees with the model, which asks whether some live guard of the task carries
   the fact's identity.

The proof needs one fact that the flat case did not: an inner section never ends or
renames a fact that an outer section keeps, because the payload the fact is about
is guarded by the outer mutex and a payload has one mutex.

`nested_sections_accepted_and_not` and `nesting_follows_the_declared_ranks` decide
named one-defect programs.

## The reach of an assertion

`Frame::admits_reach` is documented as applied at every resource-resolution site.
`lower_assert_fact` did not call it. It does now, and so does `lowerAct` in Lean.

| Under `thread scope c share p1 under m1` | Before | Now |
| --- | --- | --- |
| `with lock m2 as g { assert f2 with g; use f2; }`, `f2` about `p2` | accepted | `Q600` |
| `with lock m1 as g { assert f2 with g; }` | refused by the checker | `Q600` from the lowering |
| `with lock m1 as g { assert f1 with g; use f1; }` | accepted | accepted |
| the first row without the `share` clause | accepted | accepted |

`use f` needs no such call: a use rests on an assertion made in a section of the
same task, and that assertion is now held to the crossing. Locking another mutex
stays allowed, since it names no payload.

**Census before the change.** One tracked program relied on the acceptance: the
vector `share_asserts_a_fact_about_another_payload`, which was written to record
this gap.

| Looked at | Inputs | Relying on it |
| --- | ---: | --- |
| `share … under … { … }` blocks in all tracked text files | 59 | 0 hold an `assert` or a `use` |
| old vector programs | 994 | 1 accepted (above); `edited_7` was refused already |

Both vectors now lower to nothing. No other old row changed its expected result.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json` holds 1,568
programs (994 before): 433 accepted, 631 lowered and refused by the check, 504 not
lowered. New tables: `nested_*` (208, one nested section with every kind of
statement around it, 52 accepted, 104 refused, 52 not lowered), `ranked_*` (104
random accepted programs up to three sections deep), `reranked_*` (208 one edit
away) and 54 named rows. The generator is still
`docs/reports/mutex-source-trace-fragment/scripts/make_vectors.py`; every earlier
program is kept, in the new encoding.

`compiler/tests/source_mutex_trace_vectors.rs` renders each row and compares the
lowering event for event, the decisions of `check_mutex_invariant_program` and
`compile_files`, the starting authority and now the declared ranks.

The vector theorems are decided by the kernel (`decide +kernel`). The elaborator's
own evaluation of the recursion through nested sections passed 4 GB on one small
program. `scripts/gen_decision_vectors.py` takes `"lean_decide": "kernel"` per
table for this; it adds no axiom.

### Mutations

[scripts/mutations.py](scripts/mutations.py), log in [mutations.log](mutations.log).
24 mutants: 11 of the route or the Rust checker, 12 of the Lean lowering or its
rule, one of the Lean model. All are caught, and green baselines run last.

- Two Lean mutants pass the proofs, as they should, and the vectors alone catch
  them: a nested section that keeps the outer region read-only, and an assertion
  under a crossing that reaches any payload. Both are refusals of the lowering that
  the checker model does not share.
- `lean_enclosing_section_raises_after_a_raise` was at first caught by the proofs
  only. No vector had the middle one of three sections raise after the innermost;
  that row is added. One mutant did not parse at first and is repaired. The log
  keeps all three runs.
- The model mutant fails in the model's own module, so it does not show that the
  fragment's proof would catch it.

The older mutation scripts of this route name Lean lines that this card rewrote;
those of their Lean mutants apply to their own checkpoints only.

## What it leaves out

`protected TYPE`, `wait`, `grow`, nested workers, guard-local children, and a
scope-level name bound twice: `MUTEX-SOURCE-TRACE-REMAINING-FORMS`. A statement
that names an enclosing section's guard has no form in the Lean syntax; the route
refuses it at `Q600`.

## Premises

- Rust and Lean correspond. The vectors measure this on 1,568 programs; it is not
  proved ([constraint 28](../../agents/evidence.md#constraint-28)).
- The model's own premises: `DeclaredFootprintShape`,
  `InvariantPredicateDeclared`, unique identities, and pointwise shares read as one
  abstract total.
- A trace is one serial order. Ranks are declared, not checked to be meaningful.

## Moved

- Verdict: a declaring child's assertion about another payload, accepted to `Q600`.
  Two vectors, no tracked source, no emitted C.
- No lock, pin or Fluent Bit row.

## Proposed row text (not applied)

R03, in `remaining_boundary`, the clause that starts "no source-to-trace refinement
beyond the flat fragment":

> no source-to-trace refinement beyond the fragment of `QCore.SourceMutexTrace`
> (any number of payloads, mutexes, declared lock ranks, guard-scoped facts,
> critical sections nested under those ranks, and leaf workers; there, the checker
> model is proved to run the lowered trace exactly when the program is accepted,
> and the compiled route is compared with the Lean lowering on 1,568 vectors, not
> proved equal to it; `protected TYPE`, waits, growth, nested workers and
> guard-local children are outside it), and no Rust or native refinement, no
> promotion

In `support.source.test_stage`, `--test source_mutex (75)` becomes (81).
`full_conformance` stays false.

## Follow-ups

Retired: `MUTEX-SOURCE-TRACE-NESTED-FORMS`, `MUTEX-SHARE-CHILD-FACT-REACH`.
Registered: `MUTEX-SOURCE-TRACE-REMAINING-FORMS`, exactly what the first one still
listed.

## Files likely to conflict

`docs/reports/INDEX.md`, `docs/reports/README.md`, `docs/agents/concurrency.md`,
the vector JSON and `proof/QCore/Vectors/SourceMutexTraceVectors.lean` (generated);
`docs/QCORE_SPEC_r0_3.md` L16.3; `scripts/gen_decision_vectors.py` and
`crates/qcore-c-gateway/tests/support/decision_vectors.rs` (one optional key).

## Gate

Scoped gate at `2589c1ebd` against base `6db2669db`, 8 steps passed. The commit
after it changes only this report and the amendments' `measured_tip`. Logs are
private, under `private/gate/` and `private/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean, scoped | 0 | 2 targets, 1 audit |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 13054 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `check_lean_audits.py`, all | 0 | 769 audits; this card adds no audit file |
| the card's modules and audit on Lean 4.37.1 | 0 | 138 declarations |
| Clippy 1.100.0, frontend, gateway and compiler, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan | 0 | 0 counted |

`AuditSourceMutexTrace.lean` prints 138 declarations (88 before), with no axiom
outside `propext`, `Classical.choice` and `Quot.sound` on either version.

Not run: the full or landing gate, the provider gate, a Fluent Bit audit, the
native C of any vector program, any test on Windows or macOS.
