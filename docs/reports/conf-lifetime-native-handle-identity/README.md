# CONF-LIFETIME-NATIVE-HANDLE-IDENTITY: a native event names the generation its handle was given

Requirement row R01. Base `376d81b6d`. Discharges the follow-up of the same
name, registered by [CONF-LIFETIME-SOURCE-LOWERING](../conf-lifetime-source-lowering/README.md).

**Increment.** In a module that carries generation-liveness evidence, each
emitted task value now holds the generation its handle was given beside the
pointer. Every Buffer event is logged under that generation. If the object at
the address holds another one, a second event names it. A stale handle whose
address was reused is therefore refused by the event check itself. Before, only
the comparison with the program's checked paths refused it.
`full_conformance` stays false.

## The defect

`qcore_buffer_read` logged `buffer->generation`. After address reuse a stale
handle was logged as its successor, `check_facts` accepted the run, and
AddressSanitizer had nothing to report. The base test
`a_native_stale_handle_after_address_reuse_is_refused` asserted exactly that,
and it passed on the base.

## The change

| Place | What the C does now |
|---|---|
| `struct qcore_task_value` | gains `uint64_t generation`; copying a value into a capture, argument or result copies it too |
| Allocation | sets it once, from the object the same thread has just created |
| Read, write, byte read, byte write, drop | take it and log under it, then log again under the object's generation if that differs |
| Lend, lease and return lines of the creator | the same two lines |
| Result lines | name the handle's generation only; the collector's next use logs both |

The second event matters. With the handle's generation alone, a pointer that
reached another live object would be logged as if it were right, which the old
log did show. A program without a stale or misdirected handle never prints it.

The runtime logs and does not abort. An abort in a worker would lose the
worker's queued events, so the check would have nothing to refuse.

## Which programs move, and why only those

| Variant | Emitted C that moves, of 513 tracked `.qr` files | F02 digests |
|---|---|---|
| Every task module | 65 | both move, on Linux and in the Windows twin |
| Modules with liveness evidence (chosen) | 11 | neither moves |

The two F02 digests (`ROUND_TRIP_C_DIGEST`, `CONCURRENT_C_DIGEST`) are the only
byte pins on this route's emitted C. The Lean legs of the CT cases bind trace
digests, not C bytes, and no trace changes under either variant. The narrow
variant was chosen because the claim and the log that supports it then travel
together, and frozen F02 evidence stays valid. No digest was edited.
One text pin moved on purpose: `scoped_read_loans.rs::emission_consumes_a_moved_capture_and_never_a_lent_one`
expected the loan line to spell `.value.buffer->generation`, and now expects
`.value.generation`, followed by the look at the object.

SHA-256 of the emitted C, first 16 digits:

| Program (under `compiler/tests/fixtures/`) | Before | After |
|---|---|---|
| `ct/CT24/after_join.qr` | `04320c9d0e85c07d` | `2fc266197de76c5b` |
| `ct/CT24/independent_owner.qr` | `903482268d24265f` | `34f022fbd3730c88` |
| `ct/CT25/adopted_then_dropped.qr` | `7bea8758e7e78117` | `423cce8ada36a2d2` |
| `ct/CT25/case.qr` | `7bea8758e7e78117` | `423cce8ada36a2d2` |
| `ct/CT44/drop_after_join.qr` | `5c8b2ee973da59bf` | `0bd03292519ce1b7` |
| `ct/CT44/scalar_capture_drop.qr` | `6c340b541464fe79` | `c56502f3a5531bd4` |
| `ct/CT47/read_share.qr` | `5c8b2ee973da59bf` | `0bd03292519ce1b7` |
| `ct/CT50/case.qr` | `6c61919397847118` | `063900bb15914978` |
| `epoch_credit/CT24_COMPOSITION/after_join.qr` | `04320c9d0e85c07d` | `2fc266197de76c5b` |
| `epoch_credit/CT24_COMPOSITION/independent_owner.qr` | `903482268d24265f` | `34f022fbd3730c88` |
| `generation_liveness/case.qr` | `e9bf417e88d0bdbd` | `df1f8912d2a9f4d3` |

Verdict, profiles and declaration counts of all 513 files are unchanged.

If `CONF-LIFETIME-SOURCE-SHAPES` gives `CT01/case.qr` or
`f02/concurrent_round_trip.qr` a liveness claim, those programs take this
emission too and the F02 pins move then.

## Evidence

| Kind | What it shows |
|---|---|
| Native, sanitized | Five uses through a stale handle at a reused address are each logged under generation 1 and refused by `check_facts`. Read, worker's read and drop: `DeadResource` 1. Lend: `NonquiescentDestruction` 1, because the lend makes a new borrower of a generation already destroyed. Return: `LendOutsideWindow`, because the borrower never held it. For the read, the facts without the handle's event still pass: that is the old log. |
| Native, sanitized | The right generation beside a pointer to another object is refused as `UncreatedGeneration` 9. |
| Native, four builds | `naming_uses_by_handle_changes_no_trace` runs nine modules under this emission: moves, shares, payload writes, leases, error payloads, typed payloads, records and nested workers. Each prints its reference trace. None of them carries a claim today, so this covers forms the claim does not reach yet. |
| Lean model | `QCore.NativeHandleIdentity`, five theorems, below. Two new rows in `generation_liveness.vectors.json` bind the read case to Rust. |

No CT mapping was added. The stale handles are mutations of the emitted C: no
admitted source produces one.

## Lean

`proof/QCore/NativeHandleIdentity.lean`, audited by
`proof/AuditNativeHandleIdentity.lean`:

- `stale_handle_log_is_never_admitted`: once a generation is destroyed, a use
  logged through a handle made for it is in no admitted run, whatever its
  address holds by then.
- `object_log_admits_a_stale_read` and `handle_log_refuses_that_read`: the gap
  and its repair on one run.
- `agreeing_handle_logs_the_same` and `object_log_is_kept`: a good handle
  changes no log, and nothing the old log said is lost.

That the emitted C logs what the model's `handleLog` says is tested, not
proved (`CONF-SOURCE-TRACE-REFINEMENT`).

## What the check still cannot see

A task value copied whole from the wrong **live** slot has a pointer and a
generation that agree. Only `LivenessEvidence::path_of` refuses that run, so
the path comparison stays in every native test. Modules without liveness
evidence keep the plain runtime and make no claim from its log.

## Mutations

[`scripts/mutate_handle_identity.py`](scripts/mutate_handle_identity.py)
changes one part of the emission at a time. All eight mutations were caught,
and the unmutated tree passed before and after. The log is
[`mutations.txt`](mutations.txt).

## Proposed text for row R01

In `remaining_boundary`, replace "the emitted log names a stale handle by the
generation now in memory (CONF-LIFETIME-NATIVE-HANDLE-IDENTITY);" with nothing,
and add after "whose observed generation events the same check decides": "; each
event names the generation its handle was given, so a stale handle over a
reused address is refused by that check
(`compiler/tests/generation_liveness_source.rs`)". The status word is the
integrator's decision.

## Files likely to conflict

`compiler/tests/generation_liveness_source.rs` (the native mutants and the
stale-handle test), `generation_liveness.vectors.json` and its generated Lean
twin, `docs/QCORE_SPEC_r0_3.md` §L16.2, `docs/agents/rules/15n.md`, and the
generated `docs/agents/concurrency.md`, `proof/QCore.lean` and
`docs/reports/INDEX.md`.

## Gate

Scoped gate `scripts/gate_scope.py --base 376d81b6d` at `0fb8c6e9f`, through
`private/toolchain/env.sh`; logs in the card worktree's `private/gate/`. Gate
exit 0.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (`check_lean_audits.py`, all) | 0 | 745 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 870 units, 12,769 passed, 0 failed, 28 ignored |
| probes (two) | 0 | |

Also exit 0: Clippy for `x86_64-pc-windows-msvc` on `qcore-core` and
`qcore-compiler` (lint only; no Windows run),
`gen_decision_vectors.py --check`, `apply_amendments.py --check` and
`check_report_hygiene.py`. The LLP64 fixture scan exits 1 on ten host-include
lines in two edited test files; none is a line this card wrote. The commit
after the gated tip changes this report and its amendments only.
