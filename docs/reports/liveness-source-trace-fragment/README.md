# LIVENESS-SOURCE-TRACE-FRAGMENT: a source-to-trace theorem on the generation-liveness route

Row R01. Base `93f777dc8`.

**Increment.** Lean now has a lowering `lower` for the scoped-task source grammar
that `qcore_core::generation_liveness` checks. It is proved, for every program of
that grammar, that every path of an accepted program passes
`QCore.Concurrency.check`, and with it `Lifetime.run`: no path uses a destroyed
generation, and each generation is destroyed only after every child it was lent to
is joined. The converse holds for the lifetime rules and fails for acceptance as
a whole; four programs show it. The compiled route agrees with `lower` on 603
programs.

These are theorems about Lean definitions plus a measured comparison. That Rust
and Lean correspond stays a premise, and nothing is claimed of the emitted C. No
compiler source, verdict, digest, lock or matrix row changed, and the admitted
grammar is not widened.

## The fragment

The entry has no parameters and returns `i32` or `unit`. A block holds, in any
order and at any nesting depth:

```text
let x = qcore_buffer_new(LIT)?;          match qcore_buffer_new(LIT) { Ok => {…} Err => {…} }
let y = qcore_buffer_read(x);            let y = qcore_buffer_write(x, V);     drop x;
let y = V;                               thread scope s { … }
let h = spawn s w(ARGS)?;                match spawn s w(ARGS) { Ok => {…} Err => {…} }
let y = join move h?;    let r = join move h;    join move h;    let y = r?;
return V;    return;    raise e;    raise E::V;
```

`ARGS` are `copy n` and at most one `read x share N`. A worker is one block of
Buffer reads and scalar copies. Names are lexical: a block may shadow an outer
name and may not bind one twice.

Outside `lower`: literal values, effect rows (the renderer declares every effect),
the route's budgets of 256 paths and 1024 facts, and every form the route answers
with `NotClaimed`. The scalar types besides `unit` and `i32` are numbered in Lean;
the vectors use `bool` and `u8`.

## What was proved

`proof/QCore/LivenessMonitor.lean`, `LivenessPhases.lean`, `SourceLivenessTrace.lean`:

| Theorem | Statement |
| --- | --- |
| `monitored_iff_admitted` | A monitor that reads one fact at a time, without the facts to come, decides exactly what `GenerationLiveness.decideFacts` decides, for every fact list. |
| `admitted_iff_certified` | For every fact list: `decideFacts` admits it exactly when it is inside the windows, reads only what was lent, and its authority-phase program passes the unedited `Concurrency.check`. `QCore.GenerationLiveness` said this was bound by vectors and not proved. |
| `path_sound_iff_admitted` | Every path of every program the frontend takes: the ledger's lifetime rules hold exactly when `decideFacts` admits the events. |
| `accepted_program_is_certified` | Every path of an accepted program gets a certificate, and `Lifetime.run` takes its events. |
| `accepted_program_has_no_use_after_destroy`, `accepted_program_destroys_quiescent`, `accepted_program_destroys_every_generation` | The three readings of that in terms of events. |
| `sound_iff_certified`, `unsound_program_has_refused_path` | The converse for the lifetime rules. |
| `refused_program` | What a refusal means: a path the checker refuses, or every path admitted and one that breaks a share or join-Result rule. |
| `accepted_iff_admitted` | Among programs that keep the share and Result rules, acceptance is exactly admission of every path. |
| `acceptance_is_stricter` | The plain converse is false. |

`lower` keeps an ownership ledger (live Buffers, loans out, unjoined children,
held Results) and never consults the checker, so the theorems relate two separate
definitions. `lower` answers `none` for a program the frontend refuses.

### Why the plain converse fails

Each of these is refused, and every path of it passes the event checker:

| Program | The rule |
| --- | --- |
| `thirdReader` | at most two readers of one Buffer at a time |
| `oversubscribed` | shares of 1024 and 1 exceed the full share |
| `twoBuffersLent` | at most one Buffer lent at a time |
| `leakedResult` | `let r = join move h;` with `r` never unwrapped |

The fact alphabet has no share and no Result, so this is a difference in what is
stated, not a wrong acceptance: the route refuses more than the checker asks.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_liveness_trace.vectors.json` holds 846
rows, written by `scripts/make_vectors.py` (deterministic, and a third reading of
the rules in another shape). Lean decides every row in
`proof/QCore/Vectors/SourceLivenessTraceVectors.lean`.

- **603 programs**: 168 accepted, 251 refused by a lifetime rule, 27 refused by
  a share or Result rule only, 157 refused by the frontend. They are every
  sequence of at most three statements in a reader's success arm and on two
  Buffers outside a scope (of those the frontend refuses, one in four), 48 random
  accepted programs, 96 one-edit variants and 76 named cases.
- **243 event lists** for the authority phases.

`compiler/tests/source_liveness_trace_vectors.rs` renders each program to source
and compares: whether `lower_source_tasks` takes it; the paths of `check_module`
on the unchecked module, in order, choice for choice and fact for fact; the first
refused path; `check_facts` on every path; and what `compile_files` accepts. For
the event lists it compares `lower_facts`: events, shares and custody.

The renderer and the event mapping are part of the comparison and are not proved.
A larger run that is not committed, 8232 programs and 2751 event lists from
another seed, also had no difference; Lean did not decide those rows.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes and ends
with a green baseline: [mutations.log](mutations.log). The first run used 600
programs. In it `checker_destroys_under_a_loan` survived: every row that destroyed
a lent phase also had a later read of it, so another rule refused the program.
Three rows with a reader that reads nothing were added, and that mutant was run
again and caught. The other lines were not rerun; the rows they failed are all
still in the file.

| Mutation | What failed |
| --- | --- |
| `lowering_a_loan_states_no_event` | 263 of 600 programs |
| `lowering_a_join_returns_no_loan` | 239 of 600 programs |
| `lowering_a_child_reads_as_the_root` | 221 of 600 programs |
| `lowering_a_failed_allocation_takes_a_number` | 11 of 600 programs |
| `phases_a_write_after_a_loan_keeps_the_phase` | 30 of 600 programs, and the event lists |
| `phases_a_loan_after_a_write_keeps_the_phase` | 6 of 600 programs, and the event lists |
| `checker_destroys_under_a_loan` | 1 of 603 programs (0 of 600 in the first run) |
| `checker_takes_a_leaked_generation` | 45 of 600 programs |
| `ledger_takes_any_number_of_readers` | 1 of 600 programs |
| `lean_reads_a_destroyed_generation` | the proofs, and 3 vector theorems |
| `lean_writes_under_a_loan` | the proofs, and 4 vector theorems |
| `lean_drops_under_a_loan` | the proofs, and 1 vector theorem |
| `lean_leaves_a_live_buffer` | the proofs, and 8 vector theorems |
| `lean_leaves_an_unjoined_child` | the proofs, and 1 vector theorem |
| `lean_takes_any_number_of_readers` | the proofs, and 1 vector theorem |
| `lean_forgets_a_held_result` | the proofs, and 8 vector theorems |
| `lean_write_after_a_loan_keeps_the_phase` | the proofs, and 5 vector theorems |
| `lean_monitor_destroys_under_a_loan` | the proofs only |

## Findings

No wrong acceptance was found, and no accepted program whose trace the checker
refuses. `windows_are_not_implied` records that `Concurrency.check` alone takes a
list the windows refuse (a child created before the Buffer it is lent), so
`check_windows` is needed and not redundant.

## What stays a premise

- **Rust and Lean correspond.** The vectors sample this. Neither the frontend,
  `module_paths`, `lower_facts` nor `check_concurrent` is proved equal to its Lean
  definition ([constraint 28](../../agents/evidence.md#constraint-28)).
- **The clocks.** The Lean phase program carries the answers the Rust vector
  clocks give for this event shape: the only edges are the root's creations and
  joins, and conflicting accesses by two tasks are refused outright.
- **Unique lifetime identities**, the checker model's own assumption.
- **The source text.** The theorem starts at a syntax tree, not at tokens.
- **Execution.** Nothing here is about the emitted C, a native run or a schedule.

## Proposed row text (not applied)

R01, in `remaining_boundary`, replacing "no source-to-trace or trace-to-native
refinement theorem (CONF-SOURCE-TRACE-REFINEMENT)":

> for exactly that shape, `QCore.SourceLivenessTrace` proves that every path of an
> accepted program passes the checker model, and that a program breaks no lifetime
> rule exactly when every path passes; the compiled route is compared with the
> Lean lowering on 603 programs, not proved equal to it
> (LIVENESS-SOURCE-TRACE-FRAGMENT); no source-to-trace theorem outside that shape
> and no Rust or trace-to-native refinement (CONF-SOURCE-TRACE-REFINEMENT)

`full_conformance` stays false.

## Follow-ups

`LIVENESS-SOURCE-TRACE-FRAGMENT` is retired: each part of its discharge line is
delivered. `CONF-SOURCE-TRACE-REFINEMENT` is amended to say so. One entry is
registered, `LIVENESS-SOURCE-TRACE-WIDER-SHAPES`: when
`CONF-LIFETIME-SOURCE-SHAPES` admits another form, `lower` must follow.

## Files

- `proof/QCore/LivenessMonitor.lean`, `proof/QCore/LivenessPhases.lean`,
  `proof/QCore/SourceLivenessTrace.lean`, `proof/AuditLivenessMonitor.lean`,
  `proof/AuditSourceLivenessTrace.lean`
- `proof/QCore/GenerationLiveness.lean`: one comment, no definition
- `proof/QCore/Vectors/SourceLivenessTraceVectors.lean`, `proof/QCore.lean`:
  generated
- `crates/qcore-core/tests/vectors/source_liveness_trace.vectors.json`
- `compiler/tests/source_liveness_trace_vectors.rs`
- `docs/reports/liveness-source-trace-fragment/`, `docs/reports/INDEX.md`,
  `docs/reports/README.md`

Likely to conflict: `proof/QCore.lean`, `docs/reports/INDEX.md` and
`docs/reports/README.md`, all generated. Rerun their generators.

## Gate

Scoped gate at `9e0ffdc92` against base `93f777dc8`. The commit after it changes
only this report and the amendments. Logs are private, under `private/gate/` and
`private/logs/`. An earlier start of the gate was stopped while its Rust suite was
queued: its Python suite had refused a placeholder revision in the amendments.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 756 audits; this card adds 2 files |
| Python suite | 0 | 939 tests |
| Rust suite | 0 | 12893 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Clippy 1.100.0 on `qcore-compiler`, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Not run: the native C of any vector program, and the full or landing gate.
