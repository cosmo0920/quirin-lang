# CONF-LIFETIME-SOURCE-LOWERING: a source program on the generation-liveness checker

Requirement row R01, conformance queue rank 17. Base `68ec4a45e`.

**Increment.** Source programs of one shape on the scoped-task route now reach
`qcore_core::concurrency::check_concurrent`. The new module
`qcore_core::generation_liveness` turns every path of such a program into
create, spawn, lend, read, join, return and destroy facts and hands them to the
unedited checker. A native run of the same program is read into the same facts
and checked by the same function. `full_conformance` stays false.

## The gap, re-verified

On the base, `check_concurrent` had one caller outside tests,
`research_closure`, which takes an explicit program and is not a source route.
`condvar_join::publication_trace` builds a `ConcurrentProgram` in its own unit
tests only. The follow-up was open as stated.

## Which route, and why

| Candidate | Destroy and access events | Concurrency | Decision |
|---|---|---|---|
| Scoped tasks | Buffer allocation, read and drop, already logged by the emitted C with a generation | two borrowers run at the same time | chosen |
| Mutex (`source.mutex.guard.v1`) | mutex generations, checked by `CheckedMutexInvariantV1` | the emitted crossing is serial by construction (constraint 15o) | not chosen: no two threads ever overlap |

CT50 is the nearest existing case, but it has no second task.

## The admitted shape

- The creator allocates one or more `i32` Buffers from literals, reads them,
  lends them (`read PLACE share N`), joins the borrowers and drops the Buffers.
- A borrower is one block that only reads its loans and returns a scalar.
- Every allocation and every thread creation may fail. Each outcome is its own
  path, and all paths are checked (at most 256).

Everything else keeps its verdict and its refusal codes, and
`CheckedTaskModule::generation_liveness` says `NotClaimed` with the reason.
That includes payload writes, moved Buffers, worker allocations, typed
payloads, nested workers and range write leases.

Of the 48 tracked `.qr` programs that compile on the scoped-task or composed
task route, five carry the claim: this card's case, `CT50/case.qr`,
`CT47/read_share.qr` and two CT44 controls. This was measured once with a
temporary probe. None of the 48 is refused by the new check.

## What is checked, and by which evidence

| Evidence | What it shows |
|---|---|
| Source route | `compiler/tests/generation_liveness_source.rs`: the six paths of `case.qr` each carry a `check_concurrent` certificate. `check_task_module` runs the check after its own, so it is an additional obligation; a refusal would be `Q600`. |
| Native run | The emitted C of `case.qr`, unmodified, under ASan, UBSan and (on Linux) LSan. Both generations sit at one address. The observed facts pass the check, equal one of the checked paths, and agree with the allocator's own record. Each of the three thread-creation failures takes another checked path. |
| ThreadSanitizer (Linux) | The same emission is clean unforced and under both forced schedules. |
| Lean model | `QCore.GenerationLiveness`, for every fact list, bound to Rust by 35 decision vectors. |
| CT mapping | none added |

The lowering derives one of the checker's two premises. Unique lifetime
identities are checked: a generation created twice is refused. Initial
authority is computed from the lends as equal shares; how much may be lent at
once is still decided by `ScopedTaskLedger`.

## Negative controls

| Control | Task checker (unchanged) | Liveness check on the same source | Native run of a mutated emission |
|---|---|---|---|
| Access after destroy | `Q600`, slot 4 is not an initialized owned buffer | `DeadResource` 1 | facts refused, `DeadResource` 1; ASan reports use-after-poison |
| Destroy without quiescence | `Q600`, `LoanOutstanding` | `NonquiescentDestruction` 1 | facts refused, `NonquiescentDestruction` 1; TSan reports the reader's read |
| Stale generation after address reuse | `Q600`, slot 4 is not an initialized owned buffer | `DeadResource` 1, while generation 2 is live | see below |

The task checker already refuses all three sources, so no program's verdict
changes. The liveness check is run on the unchecked module to show that it
decides by itself.

**Finding: the emitted log cannot name a stale handle.** The emitted read takes
the generation from the object. After the address is reused, a stale handle
reads its successor's generation, so the logged facts pass the check, and ASan
has nothing to report because the address is live again. What refuses that run
is the comparison with the program's checked paths. When the same read is
logged under the generation the handle was given, the check refuses it as
`DeadResource` 1. Both are tested.
`CONF-LIFETIME-NATIVE-HANDLE-IDENTITY` tracks this.

An address used as the identity is also a control: the clean run, read by
address, is refused as one generation created twice.

## Lean

`proof/QCore/GenerationLiveness.lean`, audited by
`proof/AuditGenerationLiveness.lean`:

- `use_after_destroy_is_never_admitted`: once a generation is destroyed, no
  later read, lend, return or second destroy of it is admitted, whatever
  happens in between.
- `stale_use_after_successor_is_never_admitted`: the same with a successor
  generation created in between.
- `reused_identity_is_never_admitted` and
  `address_as_identity_is_never_admitted`: an identity created twice is
  refused, so naming generations by address fails closed at the first reuse.
- `destroy_waits_for_every_borrower`: an admitted run destroys a generation
  only after joining every task it was lent to.
- `admitted_generations_are_destroyed`: an admitted run leaves none alive.

These are statements about the model. They are not refinement theorems: that
the source and the emitted C produce these facts is tested, not proved
(`CONF-SOURCE-TRACE-REFINEMENT`). The model also computes "ordered before" from
joins where Rust uses vector clocks, and it leaves out two Rust refusals:
identities beyond 32 bits, and more holders than read shares.

## Mutations

[`scripts/mutate_generation_liveness.py`](scripts/mutate_generation_liveness.py)
changes one check at a time and requires a test to fail. All 21
mutations were caught, and the unmutated tree passed before and after. The log is [`mutations.txt`](mutations.txt).

No mutation covers the case where `check_task_module` calls the obligation but
drops its refusal at the call site. No known source could catch it: each
one the liveness check refuses is refused earlier by the task checker.

## What changed

- `crates/qcore-core/src/generation_liveness.rs` (new): facts, lowering, path
  enumeration, observed-trace reader.
- `crates/qcore-core/src/task_execution.rs` (shared): one private field, one
  accessor, one private function and one call in `check_task_module`.
- `crates/qcore-core/src/lib.rs` (shared): the module declaration.
- Tests: `compiler/tests/generation_liveness_source.rs` with fixtures under
  `compiler/tests/fixtures/generation_liveness/`,
  `crates/qcore-core/tests/unit/generation_liveness.rs`, one test in
  `task_execution/tests.rs`, and `generation_liveness.vectors.json`.
- `qr_lexical_selector_census.rs`: the tracked-source count, 163 to 167.
- Lean: the module, its audit, its generated vectors and `proof/QCore.lean`.
- Text: spec §L16.2, and an appendix to constraint 15n.

`compile_files` route selection, the driver, the frontend and the C emitter are
unchanged, so no emitted byte moves.

## Proposed text for row R01

For the integrator; the row is not edited here.

- `support.source`: `executed`. "One shape: scoped-task modules whose creator
  allocates `i32` Buffers, lends them to read-only leaf workers, joins and drops
  them; every path is lowered onto `check_concurrent`
  (`compiler/tests/generation_liveness_source.rs`)."
- `support.observation`: `executed`. "The native run's observed generation
  events pass the same check over a reused address, under ASan/UBSan and, on
  Linux, TSan."
- `remaining_boundary`, replacing the text from "Still open:": "One source shape
  reaches `check_concurrent` (CONF-LIFETIME-SOURCE-LOWERING): scoped-task
  modules whose creator allocates `i32` Buffers and lends them to read-only leaf
  workers, with a native run whose observed generation events the same check
  decides. Still open: payload writes, moved Buffers, worker allocations, typed
  payloads, nested workers and leases make no liveness claim
  (CONF-LIFETIME-SOURCE-SHAPES); the emitted log names a stale handle by the
  generation now in memory (CONF-LIFETIME-NATIVE-HANDLE-IDENTITY); no
  source-to-trace or trace-to-native refinement theorem
  (CONF-SOURCE-TRACE-REFINEMENT); no arbitrary-source extraction and no general
  callback lifetime proof."

The row's status word is the integrator's decision; this card does not propose
"full".

## Files likely to conflict

`crates/qcore-core/src/task_execution.rs`, `crates/qcore-core/src/lib.rs`,
`docs/QCORE_SPEC_r0_3.md` §L16.2, `docs/agents/rules/15n.md`,
`compiler/tests/qr_lexical_selector_census.rs` (any card adding a task fixture
moves the same number; the merged value is the sum of the additions), and the generated
`docs/agents/concurrency.md`, `proof/QCore.lean` and `docs/reports/INDEX.md`.

## Gate

Scoped gate `scripts/gate_scope.py --base 68ec4a45e` at `9e6c70f50`, through
`private/toolchain/env.sh`; logs in the card worktree's `private/gate/`. Gate
exit 1, from one step.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (`check_lean_audits.py`, all) | 0 | 737 audits |
| python | 0 | 939 tests |
| rust-suite | 101 | 860 units, 12,518 passed, 1 failed, 27 ignored |
| probes (two) | 0 | |

The failure was a pin this card had to move.
`qr_lexical_selector_census::every_tracked_selector_word_stands_where_pinned`
counts tracked sources whose effect row says `spawn, join`; the four new
fixtures take it from 163 to 167. The pin now says so, and that test binary
passes alone. The gate was not rerun after that one-file test change.

Also run, all exit 0: Clippy for `x86_64-pc-windows-msvc` on `qcore-core` and
`qcore-compiler` (lint only; no Windows run), the LLP64 fixture scan,
`gen_decision_vectors.py --check`, `apply_amendments.py --check` and
`check_report_hygiene.py`.
