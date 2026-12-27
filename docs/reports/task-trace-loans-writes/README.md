# TASK-TRACE-LOANS-WRITES: writes and shared read loans in the source-to-trace theorem

Row R02, task route step 2. Base `93f777dc8`.

**Increment.** The task-route theorem now covers creator writes and shared read
loans. For every program of the straight-line task fragment, now with
`qcore_buffer_write` and `spawn s w(read x share S)`, and for every script of
refused allocations and creations, Lean proves that the run's trace passes the
order check. It also proves that no Buffer changes while a loan of it is out,
that every read reports the last value written, and that every loan is returned
after its borrower's join. The compiled route is compared with the Lean lowering
on 380 more programs with scripts. This is a theorem about Lean definitions plus
a measured comparison. It is not a refinement of the Rust code, and it says
nothing about the C.

Range write leases, the third part of the card, are **not done**. The follow-up
stays open for them alone.

No compiler source, verdict, digest, lock or matrix row changed.

## The fragment

`QCore.SourceTaskFailures.Program` is extended in place, so its failure-script
theorems cover the additions without exception:

- `let y = qcore_buffer_write(x, V);` in the entry, with an `i32` literal or
  name. It needs every loan of `x` returned.
- `match spawn s w(read x share S) { … }` for a worker whose parameter is
  `borrow<Buffer>`. The entry keeps `x`. It may read it, and may not write,
  release or move it until the borrowers are joined. A refused creation lends
  nothing.
- A borrowing worker reads its parameter any number of times, may try one
  allocation of its own, and returns `unit`, returns the value, or raises
  `WorkerError::Failed`.
- The lending rule is the compiler's: a share from 1 to 1024, at most two
  borrowers of a Buffer at once, at most 1024 between them, and only one Buffer
  lent at a time.

A write by a worker is outside: no fragment worker writes its own Buffer.

`TaskTraceFailureMonitor` is the monitor that gains the events. The follow-up
names `TaskTraceMonitor`, but that one is over F02's base alphabet, which has no
write and no failure. It and `SourceTaskTrace` are untouched, and
`all_success_run_is_the_first_slice` still embeds them.

## What was proved

The theorems of the failure-script card keep their statements and now speak of
the larger fragment. The main ones in `proof/QCore/SourceTaskFailures.lean`:

| Theorem | Statement |
| --- | --- |
| `scripted_trace_is_ordered` | For all programs `p`, scripts `s` and traces `t`: `lower p s = .trace t → checkOrder t = 0`. |
| `scripted_trace_class` | For such a trace, `declare t` is 2 if the trace repeats an event and 0 otherwise. |
| `accepted_program_runs` | An accepted program has a run under every script. |
| `all_success_run_is_the_first_slice` | Unchanged: the first slice is the run that refuses nothing. |

New in `proof/QCore/SourceTaskSharing.lean`:

| Theorem | Statement |
| --- | --- |
| `a_lent_buffer_is_not_altered` | When an event allocates, writes or releases a Buffer, every loan of it opened so far has been returned. |
| `a_read_reports_the_current_value` | A read reports the value of the last allocation or write before it. |
| `a_loan_is_returned_after_the_join` | Every loan is returned, at a position after the borrower's join. |
| `sharing_program_lends_and_takes_back` | A program of CT03's shape, its traces under three scripts written out. |
| `defective_loans_are_refused` | A write, release or move of a lent Buffer, a share of 0 or 1025, an owning worker given a loan, and two Buffers lent at once are refused under every script. |
| `the_order_check_admits_a_write_under_a_loan` | See finding 1. |

`checkOrder` and `declare` are `QCore.TaskTraceFailures`' definitions, unedited.
That alphabet already had the write and the two loan events, so nothing was added
to it. `monitored_closed_trace_is_ordered` holds for arbitrary traces, with
writes and loans.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_task_sharing.vectors.json` holds 380
rows: 236 traced (127 of them with a failure), 24 accepted with a leftover
decision, 120 refused. It has the operands and positions of a write, every
borrowing worker under both forms of join, the share arithmetic, each use of a
Buffer under a loan, random programs with random scripts, one-edit variants and
named cases, CT03's fixture among them. `scripts/make_vectors.py` is
deterministic.

- Lean decides every row as a theorem in
  `proof/QCore/Vectors/SourceTaskSharingVectors.lean`.
- `compiler/tests/source_task_failure_vectors.rs` renders, compiles and runs each
  row, and compares the decision, the whole trace and the trace class with
  Lean's. The refusal codes seen are pinned as Q012, Q013, Q020, Q500 and Q600.
- 298 rows are compiled a second time with `?` in place of each allocation or
  creation arm that only raises its error again.
- The failure-script card's 505 rows and its pinned counts are unchanged.

The renderer is part of the comparison and is not proved.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes, and
ends with a green baseline. The log is [mutations.log](mutations.log).

| Mutation | Side | What failed |
| --- | --- | --- |
| a write leaves the payload as it was | reference run | the trace check refuses row `writes_19` (class 8) |
| a write reports another value | reference run | the trace check refuses row `writes_0` (class 8) |
| a loan leaves no event | reference run | 169 of 380 rows differ |
| a loan's return leaves no event | reference run | the trace check refuses row `borrowers_0` (class 19) |
| the owner may alter a lent Buffer | ledger | **nothing: survived**, see below |
| three borrowers at once | ledger | 1 of 380 rows differs |
| shares may exceed the whole | ledger | 3 of 380 rows differ |
| two Buffers lent at once | checker | 1 of 380 rows differs |
| a write leaves the value as it was | Lean | 10 vector theorems are false |
| the owner may alter a lent Buffer | Lean | 1 vector theorem is false |
| three borrowers at once | Lean | 1 vector theorem is false |
| shares may exceed the whole | Lean | 1 vector theorem is false |
| two Buffers lent at once | Lean | 1 vector theorem is false |
| a borrower releases the Buffer | Lean | 13 vector theorems are false |
| a loan leaves no event | Lean | 13 vector theorems are false |
| a loan's return leaves no event | Lean | 13 vector theorems are false |

15 of 16 were caught. The survivor was run again alone with its refusal messages
printed. With `use_resource` letting the owner alter a lent Buffer, every such row
is still refused: a write by the generation-liveness check
(`NonquiescentDestruction`), a release or move because the join then finds no
loan (`LoanNotOutstanding`). The compiler has a second gate there, and these
vectors compare decisions, not messages, so they cannot see the loss of the
first. The harness exits 1 because of it.

## Findings

1. **The order check does not protect a lent Buffer.** `checkOrder` admits a
   trace in which the creator writes between a loan and its return;
   `the_order_check_admits_a_write_under_a_loan` gives one. A release under a
   loan is not among its conditions either. The compiler refuses such programs
   and `a_lent_buffer_is_not_altered` proves the fragment has no such trace, so
   nothing is wrong today. A native trace checked only by the relation would not
   show this defect.
2. **The vectors corrected the Lean model.** The first lowering let two Buffers
   be lent at once. The compiler refuses that ("at most one outstanding read loan
   at a time"), and 8 random rows differed. The rule is now in
   `State.lendable`, with rows of its own.
3. **`?` on the join of a borrower that can raise is always refused.** The
   entry's Buffer is still live at the error exit. The join must be a `match`.

## What stays a premise

- **Rust and Lean correspond.** The vectors measure this on 380 and 505 programs
  with scripts. It is not proved.
- **The emitted C.** Nothing here is about it, and no native run was made.
- **The predicate.** The theorem is about trace order and the loan rules above,
  not acceptance by `ScopedTaskLedger` (`TASK-TRACE-LEDGER-ACCEPTANCE`).

## What a lease needs

A lease program has no trace in this alphabet: by
[constraint 15n](../../agents/concurrency.md#constraint-15n) `reference_trace` refuses the whole
observation at its first lease event. `QCore.TaskTraceLeaseBoundary` proves that,
and `compiler/tests/trace_alphabet_lease_boundary.rs` runs it. Both are
unchanged. A theorem about lease programs therefore needs:

- a lowering to the observation alphabet, with the byte reads and writes and the
  typed error outcomes `TaskTraceLeaseBoundary.Observed` lacks;
- worker footprints, disjoint ranges, and the Buffer's four bytes as its value;
- a statement of the lease discipline itself, since `checkOrder` cannot be asked;
- the refusal at exactly the first lease event, for every such program.

## Proposed row text (not applied)

R02, replacing "(there, every accepted program's trace is proved to pass the
order check, in the all-success run and under every script of refused allocations
and creations, typed worker errors included; the compiled route is compared with
the Lean lowerings on 430 and 505 vectors, not proved equal to them; backend join
failures are outside)":

> (there, with creator writes and shared read loans, every accepted program's
> trace is proved to pass the order check, in the all-success run and under every
> script of refused allocations and creations, typed worker errors included, and
> no lent Buffer is altered before its loans return; the compiled route is compared
> with the Lean lowerings on 430, 505 and 380 vectors, not proved equal to them;
> range write leases and backend join failures are outside)

The status and `full_conformance` do not move.

## Follow-ups

- `TASK-TRACE-LOANS-WRITES` is amended to its remainder, range write leases.
- `CONF-SOURCE-TRACE-REFINEMENT` is amended to record this step.

## Files

- `proof/QCore/TaskTraceFailureMonitor.lean`,
  `proof/QCore/SourceTaskFailures.lean`: extended in place.
- `proof/QCore/SourceTaskSharing.lean`: new.
- `proof/AuditSourceTaskFailures.lean`: the new theorems and tables.
- `proof/QCore/Vectors/SourceTaskSharingVectors.lean`, `proof/QCore.lean`:
  generated.
- `crates/qcore-core/tests/vectors/source_task_sharing.vectors.json`: the
  vectors.
- `compiler/tests/source_task_failure_vectors.rs`: the second test, and the
  writes and loans in the renderer.
- `docs/reports/task-trace-loans-writes/`: this report, its scripts, the
  mutation log and the amendments.

Likely to conflict: the two extended Lean files, their audit and the Rust test
with `TASK-TRACE-ABORTED-JOIN`; `proof/QCore.lean` with any card adding a Lean
module (regenerate it).

## Gate

Scoped gate at `629c4e240` against base `93f777dc8`. The commit after it changes
only this report, the amendments' `measured_tip` and the generated index. Logs
are private, under `private/gate/` and `private/logs/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 754 audits; this card extends one and adds none |
| Python suite | 0 | 939 tests |
| Rust suite | 0 | 12892 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Clippy 1.100.0 on `qcore-compiler`, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan of the changed test | 0 | 0 counted |

Not run: the native C of any vector program, and the full or landing gate.
