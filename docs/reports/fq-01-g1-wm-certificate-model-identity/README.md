# FQ-01: G1-WM-CERTIFICATE-MODEL-IDENTITY

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `56f0bf31b`, branch `card/fq-01-g1-wm-certificate-model-identity`.
Follow-up `G1-WM-CERTIFICATE-MODEL-IDENTITY` (source
[g1-closure-record](../g1-closure-record/README.md); triage FT-4 Batch B,
effort S, area runtime, no `depends_on`).

## Increment paragraph

**FQ-01 G1-WM-CERTIFICATE-MODEL-IDENTITY** (2026-12-13; base `56f0bf31b`).
The weak-memory checker's one admitted model now has a value,
`qcore_core::weak_memory::C11_N1570_ATOMIC_MODEL` (standard `C11 (N1570)`,
fragment `atomic-fragment`, checker version `qcore-weak-memory-v1`), and
every certificate and verdict built on `check_c11_execution` carries it:
`C11ExecutionCertificate.model`, `CoverageEvidence.memory_model`
(`ProgramVerdict::memory_model`), the composed `AtomicPublicationCertificate`
and `AtomicPublicationVerdict` (Safe and Unknown), the
`quirin-audit atomic-publication` report's `memory_model` object, and
`ReclamationCertificate.handshake_model` when the handshake was decided by
execution coverage. Consumers check it rather than only carry it:
`admits_model` accepts exactly that identity, and the atomic-publication
composition refuses (`ModelIdentityMismatch`, so `Unknown`) unless the
execution certificate and the coverage evidence both name it
(REEVALUATION_SPEC §2: select the same model before comparing verdicts).
`QCore.WeakMemory` gains `ModelIdentity`, `Certificate`, `certify` and
`admitsModel`, with 9 audited theorems (no project axioms), bound to Rust by
a text binding of the identity and `admitsModel` and by running every Lean
litmus vector through the Rust certificate. No verdict, lock or pinned
expectation moves: the admitted identity is the only one the checker
produces. The follow-up is retired.

## 1. Check before building

At base `56f0bf31b` the entry was open in
`docs/reviews/r0_3/acceptance_matrix.json` `named_followups` with the
triage's text. `C11ExecutionCertificate` had fields `event_count`,
`happens_before` and `source_observation` only; no consumer named a fragment
or checker version (`CoverageEvidence.standard` names the standard in prose
only, and `ReclamationCertificate` carried it only inside an assumption
string).

## 2. Review of the earlier session's commit `4a6299397`

An earlier headless session committed the identity type, its propagation,
the Lean model and tests, then stopped on a quota limit without a report.

**Kept.** `MemoryModelIdentity` and `C11_N1570_ATOMIC_MODEL`; the `model`
field on `C11ExecutionCertificate`; `CoverageEvidence.memory_model` and
`ProgramVerdict::memory_model` (an `Unknown` coverage verdict also names the
model it was attempted under); the identity on the composed publication
certificate and on both verdict arms; the audit report's `memory_model`
object; the layering assertion; the Lean `ModelIdentity`, `certify` and six
theorems; tests on every carrier.

**Missing, added in `44913ce76`.**

- The identity was carried but never checked. A consumer that composes two
  weak-memory results (the publication route composes the core model's
  `C11ExecutionCertificate` with the execution-coverage evidence) took the
  certificate's identity without comparing it to the coverage evidence's.
  `composed_model_identity` now refuses the composition with
  `AtomicPublicationRefusal::ModelIdentityMismatch` unless both are equal and
  admitted, so the verdict is `Unknown`, never `Safe` under a mixed or
  foreign model (hard invariant 1).
- `admits_model`, the single admission predicate, bound to the new Lean
  `admitsModel` with a fail-closed theorem.
- `ReclamationCertificate`, the other published consumer of
  `check_program_executions`, carried no identity; it now has
  `handshake_model` (`Some` only when the handshake was decided).

Nothing in `4a6299397` was unsound or reverted.

## 3. What changed, file by file

- `crates/qcore-core/src/weak_memory.rs`: `MemoryModelIdentity`,
  `C11_N1570_ATOMIC_MODEL`, `C11ExecutionCertificate.model`, `admits_model`.
- `crates/qcore-core/src/execution_coverage.rs`:
  `CoverageEvidence.memory_model`, `ProgramVerdict::memory_model`.
- `crates/qcore-core/src/reclamation.rs`:
  `ReclamationCertificate.handshake_model`.
- `crates/qcore-core/src/lib.rs`, `compiler/src/lib.rs`: re-exports.
- `crates/qcore-verification/src/atomic_publication_source.rs`:
  `AtomicPublicationCertificate.memory_model`, `memory_model` on the
  `Unknown` arm, `AtomicPublicationVerdict::memory_model`,
  `ModelIdentityMismatch`, `composed_model_identity`.
- `crates/qcore-audit/src/atomic_publication.rs`: report object
  `memory_model {standard, fragment, checker_version}` (an added key; the
  report is written per run and pinned nowhere).
- `proof/QCore/WeakMemory.lean`, `proof/AuditWeakMemory.lean`: below.
- Tests: `crates/qcore-core/tests/unit/{weak_memory,weak_memory_cg28,execution_coverage,reclamation}.rs`,
  `crates/qcore-core/src/atomic_publication.rs` (unit test),
  `crates/qcore-verification/tests/atomic_publication_source.rs`,
  `compiler/tests/workspace_layering.rs`.

These are changes under `crates/*/src` and `compiler/src`: added fields, an
added refusal and an added predicate. They are not behaviour-preserving
extractions, but no existing outcome changes, because every certificate the
checker issues carries the admitted identity.

## 4. Theorems (`QCore.WeakMemory`, all audited)

| Theorem | Statement |
|---|---|
| `certify_some_iff` | `certify x` is `some` iff `check x = []` |
| `certify_none_iff` | `certify x = none` iff `check x ≠ []` |
| `certified_model_is_c11_n1570` | a certificate's model is `c11N1570AtomicModel` |
| `certified_event_count` | a certificate's event count is the execution's |
| `invalid_execution_obtains_no_certificate` | a refused execution has no certificate |
| `certified_model_fields_nonempty` | the certified identity's three fields are non-empty |
| `admitsModel_iff` | `admitsModel m` iff `m = c11N1570AtomicModel` |
| `foreign_model_refused` | every other identity is refused (fail-closed) |
| `certified_model_admitted` | every certificate's model is admitted |

## 5. Rust binding and controls

- `weak_memory_cg28::fq01_lean_model_identity_matches_rust_constant`: the
  Lean `c11N1570AtomicModel` fields equal `C11_N1570_ATOMIC_MODEL`; the Lean
  `admitsModel` is exactly equality with it; every Lean litmus vector the
  Lean `check` accepts obtains a Rust certificate with that identity, and
  every refused vector obtains none.
- `weak_memory::fq01_certificate_carries_c11_n1570_model_identity`: positive
  (a valid execution's certificate, `admits_model` true) and negative (an
  illegal order gets no certificate; foreign standard, fragment and checker
  version are each not admitted).
- `execution_coverage::fq01_coverage_verdicts_carry_model_identity`:
  RaceFree, Race and Unknown verdicts.
- `atomic_publication_source::fq01_composed_model_identity_refuses_a_foreign_model`:
  the admitted pair composes; each of three foreign identities on the
  certificate side, the coverage side, or both is refused with
  `ModelIdentityMismatch`. Needs no Clang.
- `extracted_release_acquire_source_is_checked_by_the_core_model`,
  `cg19_publication_verdict_gates_on_the_composed_check`,
  `cg19_atomic_publication_route_reports_safe_and_unknown`: the identity on
  Safe and Unknown verdicts and in the audit report.
- `reclamation::hazard_pointer_contract_is_checked_not_trusted`: a decided
  handshake names the model.

## 6. Verdict movement

None. No lock, vector, digest or pinned expectation changed; no fixture was
added (no C fixture, so no LLP64 scan was needed).

## 7. What stays open

Nothing of this follow-up. `Cycle17Certificate` carries the identity through
its `c11: C11ExecutionCertificate` field. No new follow-up is registered.

## 8. Files likely to conflict

`proof/QCore/WeakMemory.lean` and `proof/AuditWeakMemory.lean` (appended at
the end), `crates/qcore-core/src/lib.rs` and `compiler/src/lib.rs` (the
`weak_memory` re-export lists), `crates/qcore-core/src/reclamation.rs`.

## 9. Gate

Scoped gate on `44913ce76` (`gate_scope.py --base 56f0bf31b`, no `--full`,
no `--landing`), logs under the worktree's `private/gate-2/`:

| Step | Exit | Figures |
|---|---|---|
| submodules | 0 | `third_party/libevent` at `d82464a27` |
| fmt | 0 | |
| clippy (workspace, all targets, `-D warnings`) | 0 | |
| lean (`QCore.WeakMemory` and importers) | 0 | 3 targets built, 3 audits |
| python (`scripts/tests`) | 0 | 922 tests |
| rust-suite (workspace) | 0 | 760 units, 11074 passed, 0 failed, 25 ignored |
| probe `reevaluation_probe` | 0 | |
| probe `reevaluation_followup` | 0 | |
| **gate_scope** | **0** | 8 steps passed, `gate.json` written |

Also: `check_lean_audits.py` through `gate_slot.py lean`, exit 0, 652 audits
passed; Windows-target Clippy (`--target x86_64-pc-windows-msvc`, qcore-core,
qcore-verification, qcore-audit, qcore-compiler, all targets, `-D warnings`),
exit 0; `apply_amendments.py --check` exit 0; `check_report_hygiene.py`
exit 0. No C fixture was added, so the LLP64 scan does not apply.
