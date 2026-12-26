# CONF-LIFETIME-SOURCE-SHAPES: payload writes on the generation-liveness checker

Requirement row R01. Base `376d81b6d`. Follows
[CONF-LIFETIME-SOURCE-LOWERING](../conf-lifetime-source-lowering/README.md).

**Increment.** A scoped-task module whose creator writes its `i32` Buffers now
reaches `check_concurrent` on every path. Before, one payload write gave up the
whole claim. `full_conformance` stays false.

## Which slice, and why

| Candidate | Finding | Decision |
|---|---|---|
| Creator writes under reconstructed authority | the emitted C already logs each write with its generation | taken |
| Buffer moved at spawn, returned at join | `check_concurrent` does not tie an access to custody, so it would admit a read by the creator after the move; the emitted log has no line for the move into a worker | left open, both facts recorded in the follow-up |

## How a write is authorized

`check_concurrent` is unedited. Its shares are fixed for a whole program, and a
write needs the whole share. A generation that is ever lent therefore never has
a writer, although its creator holds everything again after the joins.

The lowering cuts a generation into **authority phases**, each its own checker
resource. In a phase the root writes in, the root is the only holder. A phase
that is lent is read-only. Changing from one to the other ends the old phase
with the checker's own `Destroy`, which is refused unless every task the phase
was lent to is joined and every access to it is ordered before. A generation
that is never written keeps one phase, with its own number.

The checker does not compare accesses in different phases, and that would hide
one race: a task created before a write and lent the generation after it. The
lowering refuses such a lend (`LendOutsideWindow`). Allocation counts as setting
the payload, so a lend to a task older than the generation is refused too. The
old check admitted that fact list; no source or emitted program produces it.

In a certificate, `destroyed_resources` now lists phases. `authority_phases`
maps each to its generation. A refusal from the checker also names a phase.

## The admitted shape

The predecessor's shape, plus `qcore_buffer_write` by the creator with a scalar
value. Every other form is `NotClaimed` as before: moved Buffers, writes and
allocations by a worker, typed payloads, range write leases, nested workers,
error-raising or multi-block workers, records. An observed write by a task
other than the root still refuses the whole trace.

Of the 27 tracked `.qr` programs that compile as plain scoped-task modules,
nine carry the claim. Four are new: this card's `write.qr`, `CT03/case.qr`,
`CT04/write_after_joins.qr` and `CT05/remainder_fits.qr`. Measured once with a
temporary probe, which found no program refused by the liveness check.

## Evidence, by kind

| Evidence | What it shows |
|---|---|
| Source route | All six paths of `write.qr` carry a `check_concurrent` certificate. The program writes both generations before lending and after joining. CT03's case is now inside the shape (four paths). |
| Native run | The unmodified emission of `write.qr` under ASan, UBSan and (on Linux) LSan, both generations at one address. The observed facts pass the check and equal a checked path, and the F02 relation, which compares payloads, holds. Deleting one emitted write leaves the checked paths. Each thread-creation failure takes another checked path. |
| ThreadSanitizer (Linux) | The same emission is clean unforced and under both forced schedules. |
| Lean model | `QCore.GenerationLiveness`, bound to Rust by 55 decision vectors (20 new). |
| CT mapping | none added |

## Negative controls

| Control | Task checker (unchanged) | Liveness check on the same source | Native run of a mutated emission |
|---|---|---|---|
| Write while lent | `Q600`, `LoanOutstanding` | `NonquiescentDestruction` of a phase of generation 1 | facts refused the same way; TSan reports the write and the read |
| Write after destroy | `Q600`, slot 4 is not an initialized owned buffer | `DeadResource`, a phase of generation 1 | facts refused the same way; ASan reports use-after-poison in `qcore_buffer_write` |

The task checker already refuses both sources, so no program's verdict changes.

## Lean

New in `proof/QCore/GenerationLiveness.lean`, for every fact list:

- `write_waits_for_every_borrower`: an admitted run writes a generation only
  after joining every task it was lent to before.
- `lend_after_write_is_to_a_later_task`: a borrower lent a generation after a
  write was created after that write.
- `read_after_own_join_is_never_admitted`: a joined task reads nothing later.
- `every_read_is_ordered_with_every_write`: a borrower that reads before a write
  is joined before it, and one that reads after it is created after it.

A write is also a *use*, so `use_after_destroy_is_never_admitted` and
`stale_use_after_successor_is_never_admitted` now cover it.

The model keeps one resource per generation and states what ending a phase
decides. That this agrees with the Rust phases is tested by the vectors, not
proved. These are statements about the model, not refinement theorems.

## Mutations

[`scripts/mutate_authority_phases.py`](scripts/mutate_authority_phases.py)
changes one check at a time and requires a test to fail. All
20 were caught, and the unmutated tree passed before and after. The log is
[`mutations.txt`](mutations.txt). The set repeats the predecessor's mutations
of the lowering, which this card rewrote. Dropping the "write before creation"
check is not in it: the lowering itself refuses such a write with the same
code, so that mutation changes nothing.

## What changed

- `crates/qcore-core/src/generation_liveness.rs`: the `Write` fact, the phases,
  the lend ordering check, `authority_phases`, the source and observed write.
- Tests: `crates/qcore-core/tests/unit/generation_liveness.rs`, its vectors,
  `compiler/tests/generation_liveness_source.rs` and three fixtures. The
  out-of-shape control that used CT03 now uses CT07, whose workers write.
- `qr_lexical_selector_census.rs`: tracked sources, 167 to 170.
- Lean: the module, its audit and its generated vectors.
- Text: spec §L16.2 and an appendix to constraint 15n.

The task checker, the frontend, the C emitter and the log format are unchanged,
so no emitted byte moves.

## Proposed text for row R01

For the integrator; the row is not edited here.

- `support.source.note`: "one shape: scoped-task modules whose creator allocates
  `i32` Buffers, reads and writes them, lends them to read-only leaf workers,
  joins and drops them; every path is lowered onto check_concurrent."
- `remaining_boundary`, replacing "Still open: payload writes, moved Buffers,
  worker allocations," with "The creator's payload writes are in that shape
  (CONF-LIFETIME-SOURCE-SHAPES): a write is refused until every borrower is
  joined. Still open: moved Buffers, worker writes, worker allocations,".

## Files likely to conflict

`compiler/tests/qr_lexical_selector_census.rs` (the merged count is the sum of
the additions), `compiler/tests/generation_liveness_source.rs` (the sibling card
CONF-LIFETIME-NATIVE-HANDLE-IDENTITY edits its stale-handle test, and the new
native controls quote emitted `qcore_buffer_write` and `qcore_buffer_drop`
calls), spec §L16.2, `docs/agents/rules/15n.md`, and the generated
`docs/agents/concurrency.md` and `docs/reports/INDEX.md`.

## Gate

Scoped gate `scripts/gate_scope.py --base 376d81b6d` at `10716db6a`, through
`private/toolchain/env.sh`; logs in the card worktree's `private/gate/`. Gate
exit 0. Only records changed after it.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (scoped) | 0 | 1 audit |
| python | 0 | 939 tests |
| rust-suite | 0 | 870 units, 12,777 passed, 0 failed, 28 ignored |
| probes (two) | 0 | |

Also run, all exit 0: `check_lean_audits.py` (744 audits), Clippy for
`x86_64-pc-windows-msvc` on `qcore-core` and `qcore-compiler` (lint only; no
Windows run), the LLP64 fixture scan, `gen_decision_vectors.py --check`,
`apply_amendments.py --check` and `check_report_hygiene.py`.
