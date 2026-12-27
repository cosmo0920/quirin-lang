# MUTEX-SOURCE-TRACE-WIDER-FRAGMENT: payloads, mutexes and facts

Row R03. Base `b21383924`.

**Increment.** The source-to-trace theorem of the mutex route now covers any
number of payloads and mutexes, guard-scoped facts, declarations anywhere in the
entry, and declared crossings (`share p under m`). For every program of that
fragment Lean proves that the checked mutex model runs the lowered trace exactly
when the fragment's rule accepts the program. The compiled Rust route agrees with
the Lean lowering on 989 generated programs. On the way the Lean model of a close
was corrected to keep a fact when nothing was written, as the Rust checker does.

This is a theorem about Lean definitions plus a measured comparison. It is not a
refinement of the Rust code, and it says nothing about the emitted C. No Rust
source, verdict, lock, digest or matrix row changed.

## What the theorem covers

A program is the statement list of the entry's `thread scope`, in any order:

```text
let p = protected BYTES;   let m = mutex guards p;   let f = fact p;
read p;  write p;  use f;                       -- naming no guard
with lock m as g { … }                          -- a critical section
thread scope c { … }                            -- a leaf worker
thread scope c share p under m { … }
```

- A worker holds critical sections and statements that name no guard.
- A section is a straight line of `open`, `close`, `close … unchanged`, guarded
  reads and writes, borrows, drops, `assert f with g;` and `use f;`, and may end
  in `raise E::V;`.
- No list has a length bound. A mutex may be declared after a section or a
  worker, and a payload may be used bare until a mutex guards it.

## What it leaves out

- `protected TYPE`, `wait`, `grow`, lock ranks, nested sections, nested workers
  and guard-local children (`MUTEX-SOURCE-TRACE-NESTED-FORMS`). Since no nested
  section entered, the refusal of an enclosing section's statement after an inner
  raise is still tested in the frontend suite and not modelled.
- Names. A payload, mutex or fact is its declaration number, so a program that
  binds one scope-level name twice cannot be written in the Lean syntax. Borrow
  names inside a section are real binders, and reuse is refused.
- A program with no mutex is in the theorem, but such a module does not select
  this route. Only the lowering and the check are compared for it (two rows).
- Tokens, the emitted C, native runs, contention and deadlock.

## Theorems

All in `proof/QCore/SourceMutexTrace.lean`, for every `program`. `sizes` are the
declared byte lengths, `ids n` is `1 … n`.

| Theorem | Statement |
| --- | --- |
| `lowered_trace_runs_exactly_when_accepted` | `lower program = some out` implies `(run (start program.sizes) out.trace).isSome = out.accepted`. |
| `accepted_program_trace_runs` | An accepted trace runs to a state with only the entry active, no live guard or mutex, no custody, and exactly the declared mutexes and payloads destroyed. |
| `refused_program_trace_is_refused` | The model refuses the trace of every program the rule refuses. |
| `accepted_program_is_certified` | `check` issues `checkedMutexInvariantV1`, retiring `ids program.mutexes` and `ids program.sizes.length`. |
| `error_exit_is_followed_by_cleanup_only` | After an error exit of the entry the trace is exactly the scope exit of every declared mutex and then every payload, latest first. After a worker's, that worker's join is next. |
| `entry_statement_after_a_raise_is_refused`, `worker_statement_after_a_raise_is_refused` | `lower` is `none` when any statement of the task, a declaration included, follows its raising section. |
| `two_mutex_program_lowers_to_its_whole_trace`, `fact_program_lowers_to_fresh_identities`, and two kept from before | Whole traces, written out. |
| `fact_lifetimes`, `defective_programs_are_not_accepted`, `unstatable_programs_are_refused` | Named one-defect programs. |

The acceptance rule reads source facts only: which mutex was declared over which
payload, whether the region is open, which borrow names are live, and which facts
this section asserted. Two parts are not restatements of the model. The rule asks
whether *this section* established a fact *name*, while the model asks whether
some live guard carries a fact *identity*; the proof shows that they agree across
re-assertion, sections and tasks. The rule asks whether `mutex guards p` was
declared, while the model searches overlapping byte intervals and parked shares.

`worker_program_lowers_to_its_own_task` is replaced by the two-mutex trace, which
holds a worker's section too.

## The model correction

`QCore.Concurrency.MutexInvariant.closeEffect` cleared the guard's facts at every
close. The Rust checker ends only the facts that a write inside the open region
overlapped, as [remaining-t02](../remaining-t02/README.md) states and as
`a_fact_invalidated_by_a_write_while_open_cannot_be_used` pins. So for
`assert f; open; read; close; use f;` Rust accepted and the model refused. The
model now ends the facts exactly when the region was written.

- It is a change of a Lean definition towards the implementation. The model
  accepts more traces than before; Rust accepts what it did.
- A guard record in the model has no fact footprint. For a mutex with several
  footprints (`grow`), a disjoint write still ends every fact there, so the model
  stays stricter than Rust, not weaker.
- `a_written_close_ends_every_fact` and `an_unwritten_close_keeps_the_facts` are
  new. One proof step of `QCore.TaskMutexAdmission` names the new effect; no
  other theorem or proof changed.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json` holds 989
programs: 214 accepted, 393 lowered and refused by the check, 382 not lowered.
They are every section of at most three statements over the fact-free alphabet,
every one with a fact statement over a second alphabet, 78 random accepted
programs, 182 one-edit variants and the named cases. The generator is still
`docs/reports/mutex-source-trace-fragment/scripts/make_vectors.py`. All rows were
regenerated, since the program encoding changed; the earlier named programs are
kept.

Lean decides every row. `compiler/tests/source_mutex_trace_vectors.rs` renders
each row to source and compares the lowering event for event, the decisions of
`check_mutex_invariant_program` and `compile_files`, and the starting shares and
custody. The Rust reader stops at 128 JSON levels, so no row's trace exceeds 48
events.

### Mutations

[scripts/mutations.py](scripts/mutations.py), log in
[mutations.log](mutations.log). 26 mutants: 11 of the route
or the Rust checker, 12 of the Lean lowering or its rule, 3 of the Lean model.
All are caught, and a green baseline runs last.

- In the first run one mutant survived: removing only the rule that a parked
  interval cannot be parked again. The next rule, that the declaring task must
  still hold the whole share, refuses the same program. The mutant now removes
  both, and `two_mutexes_over_one_payload` catches it. The log keeps both runs.
- `lean_shares_under_any_mutex` passes the proofs, as it should: the theorem
  relates the rule to the model, and a crossing adds no event. The vectors alone
  catch it.
- The three model mutants fail in the model's own module, so they do not show
  that the fragment's proof would catch them.

The mutation scripts of the two earlier cards name Lean lines that this card
rewrote. Their Lean mutants apply to those cards' checkpoints only.

## Findings

1. **A fact can be used after its payload was overwritten.** In
   `assert f with g; open g; write p with g; use f; close g;` the use is accepted,
   by the Rust checker, `compile_files` and the Lean model alike. The write ends
   the fact only at `close`; the same use after `close g;` is refused (`Q616`).
   Reproduction: vector `fact_used_after_a_write_in_the_open_region`, and
   as a file, where `quirin check` exits 0 (moving the use after `close g;`
   gives `Q616`):

   ```text
   #import std.concurrency;
   fn main() -> unit { thread scope s {
       let buf = protected 4;  let m = mutex guards buf;  let f = fact buf;
       with lock m as g { assert f with g; open g; write buf with g; use f; close g; }
   } }
   ```

   The spec asks that facts end across release and reacquisition and does not
   speak of this window, so whether this is a wrong acceptance is a decision. The
   lowering emits no code that depends on the fact: a use is one log line. The
   route is unchanged. Follow-up `MUTEX-FACT-USE-AFTER-OPEN-WRITE`.
2. **A declaring child may assert a fact about a payload it was not lent.** Under
   `share p1 under m1`, a read of `p2` is refused, but
   `with lock m2 as g { assert f2 with g; use f2; }` with `f2` about `p2` is
   accepted (vector `share_asserts_a_fact_about_another_payload`). No memory is
   reached and the guard is the right one, so nothing unsound was found; the
   comment on `Frame::admits_reach` says that every resource-resolution site
   applies the rule, and `lower_assert_fact` does not. Follow-up
   `MUTEX-SHARE-CHILD-FACT-REACH`.

## Premises

- Rust and Lean correspond. The vectors measure this on 989 programs; it is not
  proved ([constraint 28](../../agents/evidence.md#constraint-28)). The renderer
  and the event mapping of the test are part of that comparison.
- The model's own premises: `DeclaredFootprintShape`,
  `InvariantPredicateDeclared`, unique identities, and pointwise shares read as
  one abstract total.
- A trace is one serial order.

## Proposed row text (not applied)

R03, in `remaining_boundary`, replacing the clause that starts "no
source-to-trace refinement beyond the one-payload, one-mutex straight-line
fragment":

> no source-to-trace refinement beyond the flat fragment of
> `QCore.SourceMutexTrace` (any number of payloads, mutexes, guard-scoped facts,
> flat critical sections and leaf workers; there, the checker model is proved to
> run the lowered trace exactly when the program is accepted, and the compiled
> route is compared with the Lean lowering on 989 vectors, not proved equal to
> it; `protected TYPE`, waits, growth, ranks, nested sections, nested workers and
> guard-local children are outside it), and no Rust or native refinement

In `support.mechanized`, "118 audited declarations" becomes 120.
`full_conformance` stays false.

## Follow-ups

`MUTEX-SOURCE-TRACE-WIDER-FRAGMENT` is retired. Registered:
`MUTEX-SOURCE-TRACE-NESTED-FORMS`, `MUTEX-FACT-USE-AFTER-OPEN-WRITE`,
`MUTEX-SHARE-CHILD-FACT-REACH`.

## Files likely to conflict

`docs/reports/INDEX.md` and `docs/reports/README.md` (generated). The vector JSON
and `proof/QCore/Vectors/SourceMutexTraceVectors.lean` are generated too; rerun
`make_vectors.py` and `scripts/gen_decision_vectors.py`.

## Gate

Scoped gate at `a88f420e6` against base `b21383924`, 8 steps passed. The commit
after it changes only this section and the amendments' `measured_tip`. Logs are
private, under `private/gate/` and `private/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean, scoped | 0 | 24 targets, 20 audits |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 13001 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `check_lean_audits.py`, all | 0 | 764 audits; this card adds no audit file |
| Clippy 1.100.0, compiler, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Not run: the full or landing gate, the provider gate, the native C of any vector
program, any test on Windows or macOS.
