# CONF-LIFETIME-SOURCE-SHAPES: Buffers moved into a worker

Requirement row R01. Base `6db2669db`. Second slice of the card; the first is
[payload writes by the creator](../conf-lifetime-source-shapes/README.md).

**Increment.** A scoped-task module that moves an `i32` Buffer into a worker now
reaches `check_concurrent` on every path. The worker may read, write, destroy or
return it. Before, one move gave up the whole claim. `full_conformance` stays
false.

## How custody is decided

`check_concurrent` is unedited, and it ties no access to custody: it would admit
a read by the creator after a move. The lowering therefore gives each custodian
an authority phase of its own.

- **A move** ends the creator's phase with the checker's `Destroy`, which needs
  every borrower joined, and opens a phase whose only holder is the worker. The
  checker's `TransferCustody` hands it over.
- **The return** is a second `TransferCustody`. The creator's next use ends the
  worker's phase, which needs the worker joined.
- **The synchronization edge is derived, never assumed.** The checker takes the
  flag on trust. A move is synchronized only as part of its worker's creation,
  and a return only when the join is the next fact.

A creator's use in between is then an access without a share, or a destruction
by the wrong custodian. A borrower created before a return is refused, as one
created before a write is.

## The observation

The emitted log has no line for a move, and none was added.
`facts_of_trace` derives the move from what only an owner does: a child that
releases a generation or returns it owned it. A loan of the same generation to
the same child denies the move. A child that only reads or writes a generation
it was not lent counts as unauthorized. The derivation reads the run, not the
source, so the comparison with the module's checked paths stays beside it.

## The admitted shape

The first slice's shape, plus single-block workers with owned `i32` parameters
that read, write and drop them and return a scalar or one of them. A moved name
stands for nothing after the return.

`NotClaimed` as before: an allocation by a worker, a typed payload, an
error-raising or multi-block worker, records, a range write lease, a nested
worker, and std-io composed around such forms.

Of the 28 tracked `.qr` programs that compile as plain scoped-task modules, 17
carry the claim; nine did. New are this card's `move.qr` and seven that existed:
`CT01/case.qr`, `CT02/read_before_move.qr`, `CT12/case.qr`, `CT14/case.qr`,
`CT20/case.qr`, `CT47/move_transfer.qr` and `f02/concurrent_round_trip.qr`.
Measured with a temporary probe over all 542 tracked programs of the base: none
changed between accepted and refused.

## What moves

No verdict and no printed byte. **Emitted C moves** for the seven programs above
and for `examples/threads/core_context.qr` and `owned_buffer.qr`: a module with
the claim is emitted with every Buffer use named by its handle
(CONF-LIFETIME-NATIVE-HANDLE-IDENTITY).

| Pin | Before | After |
|---|---|---|
| F02 round trip, in `f02_trace_relation.rs` and `windows_threads.rs` | `bfa572914cb96413` | `47863fb261c12ed5` |
| F02 concurrent, in the same two files | `9cbe67a70a420d52` | `4979b4bf9c3f2f75` |
| Modules without the claim in `nested_task_workers.rs` | 8 | 7 (CT01) |
| Tracked sources in `qr_lexical_selector_census.rs` | 170 | 171 |

The F02 trace files are unchanged and the relation ran again on Linux. The
Windows row holds the values measured on Linux: **no Windows run was made**.

## Evidence, by kind

| Evidence | What it shows |
|---|---|
| Source route | All six paths of `move.qr` carry a certificate: moved, written and returned, moved again and destroyed there, then a second generation lent. A program that moves two Buffers at one creation has four. |
| Native run | The unmodified emission under ASan, UBSan and (on Linux) LSan, both generations at one address, is the checked path. The F02 relation, which compares payloads, holds. Deleting the worker's emitted write leaves the checked paths. Each thread-creation failure takes another checked path, on which the creator still destroys the Buffer. |
| ThreadSanitizer (Linux) | The same emission is clean unforced and under both forced schedules. |
| Lean model | `QCore.GenerationLiveness`, bound to Rust by 97 decision vectors (40 new). |
| Differential run | 600,000 generated fact lists, three seeds, decided alike by the Rust check and the Lean `decideFacts`; 55,350 of the last 200,000 were admitted. Run once; its first pass found one classification mismatch in the Lean model (a return by the root), fixed. |
| CT mapping | none added |

## Negative controls

| Control | Task checker (unchanged) | Liveness check on the same source |
|---|---|---|
| Creator reads or writes after the move | `Q600`, slot 11 is not an initialized owned buffer | `UnauthorizedAccess` |
| Creator drops after the move | the same | `WrongCustodian` |
| Creator reads or drops what the worker destroyed | `Q600`, slot 14 | `DeadResource` |
| Worker neither returns nor destroys | `Q600`, return discards an owned buffer | `UndestroyedGeneration(1)` |

Mutated emissions, refused by the observed facts: a creator read (also reported
by ThreadSanitizer) and a creator write before the join; a creator read after
the worker's release (also reported by ASan); a write and a logged release by a
worker that was only lent the Buffer, which no sanitizer reports.

## Lean

New in `proof/QCore/GenerationLiveness.lean`, for every fact list:

- `creator_use_after_move_waits_for_the_return`: any use by the creator after a
  move comes after the worker returned the generation and was joined.
- `move_waits_for_every_borrower`, and `worker_write_needs_custody`: a worker
  writes only what it was moved.
- `every_access_is_ordered_with_every_write`: for a write by the root or by a
  worker, any other worker that reads or writes the generation is joined before
  it or created after it. `every_read_is_ordered_with_every_write` is now its
  corollary, with its statement unchanged.
- `lend_after_write_is_to_a_later_task` covers a worker's write too.

The model puts the root's share where custody is, so `holders` lists borrowers
only.

**Narrowed.** `LivenessMonitor.monitored_iff_admitted` and
`LivenessPhases.admitted_iff_certified` now ask for a `Plain` list, one without
a move. The old alphabet had no move, so they cover what they covered. For a
moved generation the Rust phases are tied to the model by the vectors and the
differential run, not by a proof. `SourceLivenessTrace` keeps its fragment and
proves that its paths are plain (`path_is_plain`).

These are statements about the model, not refinement theorems.

## Mutations

[`scripts/mutate_custody_phases.py`](scripts/mutate_custody_phases.py) changes
one check at a time and requires a test to fail. All 38 are caught. Two survived
the full run, a return that orders nothing and a worker's write that does not
count as its first act. Neither check was idle: without the first, a borrower
created between a worker's write and the return reads unordered with it. Each
now has a decision vector, and the script was run again for those two only. The log is
[`mutations.txt`](mutations.txt). The set repeats those of the two earlier
slices at their new anchors, so the first slice's script no longer applies.

## Proposed text for row R01

For the integrator; the row is not edited here.

- `support.source.note`: "one shape: scoped-task modules whose creator allocates
  `i32` Buffers, reads and writes them, lends them to read-only leaf workers,
  moves them into leaf workers that read, write, destroy or return them, joins
  and drops them; every path is lowered onto check_concurrent."
- `remaining_boundary`, replacing "Still open: moved Buffers, worker writes,
  worker allocations," with "A Buffer moved into a leaf worker is in that shape
  too: the creator's next use waits for the return and the join, and only the
  worker it was moved into writes it meanwhile. Still open: worker
  allocations,"; and replacing "for exactly that shape, QCore.SourceLivenessTrace"
  with "for that shape without moved Buffers, QCore.SourceLivenessTrace".

## Follow-ups

`CONF-LIFETIME-SOURCE-SHAPES` and `LIVENESS-SOURCE-TRACE-WIDER-SHAPES` are
amended to what remains. `LIVENESS-PHASES-CUSTODY-PROOF` is registered: the
phase program and the monitor for lists with a move.

## Files likely to conflict

`compiler/tests/qr_lexical_selector_census.rs` (the merged count is the sum of
the additions), `compiler/tests/f02_trace_relation.rs` and
`compiler/tests/windows_threads.rs` (digests), `compiler/tests/nested_task_workers.rs`,
spec §L16.2, `docs/agents/rules/15n.md`, and the generated
`docs/agents/concurrency.md`, `proof/QCore.lean` and `docs/reports/INDEX.md`.

## Gate

Scoped gate `scripts/gate_scope.py --base 6db2669db` at `01f58d2e3`, through
`private/toolchain/env.sh`; logs in the card worktree's `private/gate/`. Gate
exit 0. Only records changed after it.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (scoped) | 0 | 4 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 888 units, 13,066 passed, 0 failed, 28 ignored |
| probes (two) | 0 | |

Also run, all exit 0: `check_lean_audits.py` (769 audits, Lean 4.35.0), before
the last two vectors were added; the changed modules and four audits on Lean
4.37.1, at the same point; Clippy for `x86_64-pc-windows-msvc` on `qcore-core`
and `qcore-compiler` (lint only; no Windows run);
`gen_decision_vectors.py --check`, `apply_amendments.py --check` and
`check_report_hygiene.py`. The LLP64 fixture scan exits 1 on three `#include`
lines of `nested_task_workers.rs` that the base has too; this card adds no hit.
