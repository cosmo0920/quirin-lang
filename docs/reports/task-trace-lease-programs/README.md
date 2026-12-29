# TASK-TRACE-LOANS-WRITES: range write leases in the source-to-trace theorem

Row R02, task route step 2, last part. Base `7745d77e0`.

**Increment.** The task-route theorem now has range write leases. A program with
`spawn s w(lend x LO..HI)` has no F02 trace (constraint 15n), so it is lowered to
the reference run's own events. For every accepted program and every script of
refused allocations and creations, Lean proves that these events obey a lease
discipline: leases of one Buffer that are out together are disjoint, nobody but
the holder touches a leased byte, and each lease is returned after its borrower's
join. `referenceTrace` refuses each such run by name, at its first lease event
unless the creator read a byte before it. The compiled route is compared with the
Lean lowering on 512 programs with scripts, events and refusal position included.
This is a theorem about Lean definitions plus a measured comparison. It is not a
refinement of the Rust code, and it says nothing about the C.

With the earlier slice ([writes and read loans](../task-trace-loans-writes/README.md))
the follow-up is discharged.

No compiler source, verdict, digest, lock or matrix row changed.

## The fragment

`QCore.SourceTaskLeases.Code` is the program of `QCore.SourceTaskFailures` with
two more statements:

- `match spawn s w(lend x LO..HI) { … }`, for a worker whose parameter is
  `lend<Buffer>`. The creator keeps `x` but may not use it until the join. A
  refused creation opens no lease.
- `let y = qcore_buffer_read(x, I);` in the entry, with a literal `I`.

A lease holder does any list of byte reads and byte writes with literal positions
and values, may try one allocation of its own, and returns `unit`, returns the
byte at its position 0, or raises `WorkerError::Failed`.

The rules are the compiler's: a nonempty range inside the four bytes, at most two
writers of a Buffer at once and disjoint, no read loan of any Buffer while a lease
is out and no lease while a loan is, and every position a worker names inside the
range it is given. Leases of two Buffers at once are allowed.

A program without the two statements has exactly the trace it had
(`lease_free_lowering_is_the_earlier_one`), so the earlier theorems are about the
same lowering and were not touched.

## What was proved

In `proof/QCore/SourceTaskLeases.lean`, for all programs `p`, scripts `s` and
observations `t` with `lower p s = .observation t`:

| Theorem | Statement |
| --- | --- |
| `scripted_observation_is_disciplined` | `disciplined t = true`. |
| `lease_run_is_refused_at_its_first_lease` | If `t` has a lease, first at `i`, and the creator read no byte before `i`, `referenceTrace t` is `unsupportedObservedEvent i`. |
| `refusal_is_a_lease_or_an_owner_byte` | Without that condition: a refusal is by name, at the first refusable event, which opens a lease or is the creator's byte read. |
| `accepted_program_runs`, `refusal_ignores_the_script` | An accepted program has a run under every script; the script does not affect acceptance. |
| `lease_free_lowering_is_the_earlier_one` | The embedding of the earlier fragment. |
| `written_payload_is_an_i32`, `byte_written` | A byte write changes that byte alone and leaves the bits of an `i32`. |
| `defective_leases_are_refused` | Each defect of a lease is refused under every script, beside accepted neighbours. |

In `proof/QCore/TaskLeaseDiscipline.lean`, for every disciplined observation,
whatever produced it:

| Theorem | Statement |
| --- | --- |
| `leases_out_together_are_disjoint` | A second lease of the Buffer before the first is returned shares no byte with it. |
| `no_whole_access_under_a_lease` | No event creates, reads, writes, releases or lends the Buffer while a lease of it is out. |
| `a_leased_byte_has_one_user` | A byte event inside a range that is out is the holder's. |
| `a_byte_access_is_inside_its_lease` | A child's byte event lies in a lease it holds. |
| `a_lease_is_returned_after_the_join` | Every lease is returned, and its holder's join comes before the return. |
| `leasable_is_the_ledgers_rule` | The admission of a lease is that of `QCore.TaskLedger.Ledger.lease`. |
| `defective_runs_are_not_disciplined` | Eight observations with one defect each fail the predicate. |

The ranges, their overlap and the bound on writers come from `QCore.TaskLedger`,
the one Lean ledger. No second ledger was written.

`QCore.TaskTraceLeaseBoundary` was changed in three ways. Its observation alphabet
has the two byte events, its encoder targets `FEvent`, and an error that carries a
Buffer is encodable, as in Rust. Its theorem names are unchanged.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_task_leases.vectors.json` holds 512 rows:
223 refused by the crossing, 47 accepted whose run has no refused event, 30
accepted with a leftover decision, 212 refused by the compiler. It has every pair
of ranges, every position against the range it runs through, every lease holder
under both forms of join, each use of a Buffer under a lease, leases beside loans
and beside other Buffers, random programs with random scripts, one-edit variants
and named cases, the two write-lend fixtures among them.
`scripts/make_vectors.py` is deterministic and transcribes the rules by itself.

- Lean decides every row as a theorem in
  `proof/QCore/Vectors/SourceTaskLeasesVectors.lean`.
- `compiled_lease_runs_match_the_lean_lowering` in
  `compiler/tests/source_task_failure_vectors.rs` renders, compiles and runs each
  row. It compares the decision, every `TaskEvent`, and the index of
  `reference_trace`'s refusal, which `AdmittedCausalOrder::derive` must pass on.
- The refusal codes seen are pinned as Q013, Q020, Q500 and Q600. So is the number
  of rows each lease rule refuses in its own words, so that the loss of a rule
  shows even where another still refuses the row.
- 446 rows are compiled a second time with `?` in place of each arm that only
  raises its error again.
- The rows and pinned counts of the 505, 380 and 266-row tests are unchanged.

The renderer is part of the comparison and is not proved.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes, and ends
with a green baseline. The log is [mutations.log](mutations.log).

| Mutation | Side | What failed |
| --- | --- | --- |
| two leases may overlap | ledger | 43 of 512 rows differ |
| three writers at once | ledger | 1 of 512 rows differs |
| the owner may read a leased Buffer | ledger | 4 of 512 rows differ |
| the owner may alter a leased Buffer | ledger | 2 of 512 rows differ |
| a worker may pass its range by one byte | checker | the reference run refuses row `footprints_4` (byte outside the payload) |
| a lease beside a read loan | checker | 1 of 512 rows differs |
| a lease leaves no event | reference run | 221 of 512 rows differ |
| a lease's return leaves no event | reference run | 221 of 512 rows differ |
| a byte event names the worker's position | reference run | 109 of 512 rows differ |
| a byte write leaves the payload as it was | reference run | 63 of 512 rows differ |
| a lease is encoded as a loan | `reference_trace` | 204 of 512 rows differ |
| the refusal names the next position | `reference_trace` | 204 of 512 rows differ |
| a byte read is encoded as a read | `reference_trace` | 19 of 512 rows differ |
| two leases may overlap | Lean | 4 vector theorems are false |
| three writers at once | Lean | 1 vector theorem is false |
| a lease may pass the payload by one byte | Lean | 1 vector theorem is false |
| the owner may use a leased Buffer | Lean | 1 vector theorem is false |
| a worker may pass its range by one byte | Lean | 1 vector theorem is false |
| a lease beside a read loan | Lean | 2 vector theorems are false |
| a lease leaves no event | Lean | 21 vector theorems are false |
| a lease's return leaves no event | Lean | 21 vector theorems are false |
| a byte write names the worker's position | Lean | 14 vector theorems are false |
| a byte write leaves the payload as it was | Lean | 14 vector theorems are false |
| the refusal names the next position | Lean | 20 vector theorems are false |

All 24 were caught.

## Findings

1. **"At its first lease event" needs a condition.** The follow-up asks for the
   refusal of each lease run at its first lease event. If the creator reads one
   byte before it leases, the refusal is at that read, since byte events are
   refused too. `an_owner_byte_is_refused_before_the_lease` is such a program, and
   the vector `named_owner_byte_first` measures it. The theorem carries the
   condition, and `refusal_is_a_lease_or_an_owner_byte` is the form without it.
2. **The Lean crossing refused one outcome Rust encodes.** The transcription
   refused a worker error that carries a Buffer. Rust has encoded it since the
   task-failure alphabet grew. The Lean side was too strict, never too lax. It is
   corrected.

## What stays a premise

- **Rust and Lean correspond.** Measured on the vectors, not proved.
- **The emitted C.** Nothing here is about it, and no native run was made.
- **The reference schedule.** The reference run executes a child at its join. The
  discipline is about that one sequence of events. It does not order the bytes two
  concurrent children write, which is why the alphabet has no lease.
- **Byte order.** Byte 0 is the lowest byte of the `i32`, as on the little-endian
  hosts the tests run on.
- **Read loans in a program that also leases.** The discipline says that no loan
  of a Buffer opens while a lease of it is out. The loan theorems of
  `QCore.SourceTaskSharing` hold for programs without leases, through the
  embedding; they are not restated for mixed programs.

## Proposed row text (not applied)

R02, three edits inside the parenthesis after "`QCore.SourceTaskFailures`":

- after "and no lent Buffer is altered before its loans return, ": "a program with
  range write leases has no such trace, and its run is proved to keep leased
  ranges disjoint and exclusive, to return each lease after its borrower's join,
  and to be refused by name at the trace boundary, ";
- "on 430, 505 and 380 vectors" becomes "on 430, 505, 380 and 512 vectors";
- "range write leases and backend join failures are outside" becomes "backend join
  failures, and ledger acceptance of programs with leases, are outside".

The status and `full_conformance` do not move.

## Follow-ups

- `TASK-TRACE-LOANS-WRITES` is retired.
- `CONF-SOURCE-TRACE-REFINEMENT` is amended: its split no longer waits for it.
- `TASK-LEDGER-PATHS-BEYOND-FRAGMENT` is amended: the source fragment its lease
  part needs now exists.

## Files

- `proof/QCore/TaskLeaseDiscipline.lean`, `proof/QCore/SourceTaskLeases.lean`: new.
- `proof/QCore/TaskTraceLeaseBoundary.lean`: the byte events and the encoder.
- `proof/QCore/SourceTaskFailures.lean`: three lemmas are no longer private.
- `proof/AuditSourceTaskFailures.lean`: the new theorems and tables. No audit file
  is added, so the matrix needs no registration.
- `proof/QCore/Vectors/SourceTaskLeasesVectors.lean`, `proof/QCore.lean`: generated.
- `crates/qcore-core/tests/vectors/source_task_leases.vectors.json`: the vectors.
- `compiler/tests/source_task_failure_vectors.rs`: the lease test, and lease
  holders, leases and byte reads in the renderer.
- `docs/reports/task-trace-lease-programs/`: this report, its scripts, the mutation
  log and the amendments.

Likely to conflict: `proof/QCore.lean` with any card adding a Lean module
(regenerate it).

## Gate

Scoped gate at `7a9fecacd` against base `7745d77e0`. The commit after it changes only
this report, the amendments' `measured_tip` and the generated index. Logs are
private, under `private/gate/` and `private/logs/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits, 4.35.0 | 0 | 776 audits; this card extends one and adds none |
| Python suite | 0 | 939 tests |
| Rust suite | 0 | 13178 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Clippy 1.100.0 on `qcore-compiler`, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| Lean 4.37.1: the changed modules and their two audits | 0, 0, 0 | |
| LLP64 fixture scan of the changed test | 0 | 0 counted |

A first separate run of the Lean audits was killed at its 12 GB cap (exit 137):
the worktree had few compiled Lean modules and Lake built the rest on every core.
On four cores the same build and audits passed under the same cap.

Not run: the native C of any vector program, the whole project on Lean 4.37.1, and
the full or landing gate.
