# CTP-3: Case-bound Lean proofs for the `mutex_guard` route (`CT26`–`CT34`, `CT46`, `CT48`)

## Increment paragraph

Card **CTP-3** (base `97501e6b8`, measured tip `e58b528f4`, route **b** — new binding pattern through the checked mutex event list) binds all eleven `mutex_guard` CT cases (`CT26`–`CT34`, `CT46`, `CT48`) from their own `case.qr` fixtures to audited Lean theorems in `QCore.CtMutexGuardProofs` (`proof/AuditCtMutexGuardProofs.lean`, 66 audited theorems) over the unedited `QCore.Concurrency.MutexInvariant` and `QCore.MutexShareCross` models. Each case's named test in `compiler/tests/ct_mutex_guard_proof_leg.rs` lowers `case.qr` through `qcore_frontend::source_mutex::lower_source_mutex`, checks it with `check_mutex_invariant_program`, transcribes the lowered `MutexInvariantProgram` total-or-reject into the Lean `MutexProgram` vocabulary, verifies its wrapping-`u64` digest against the Lean-decided `ct<N>_events_digest` pin (cross-checked in both directions by `compiler/tests/proof_leg_digests.rs`), replays the transcribed `runProgram` model (`step`, `stepRanked`, `stepGrowProtection`), and runs opposite-outcome controls. No crate source under `crates/*/src` or `compiler/src` changed, no verdict or existing digest moved, and all mapping-only boundaries (`CT33`, `CT34`, `CT46`) remain explicitly preserved.

## Per-case probe table

All eleven cases were probed directly through `parse_source_program` → `has_source_mutex` → `elaborate_source` → `lower_source_mutex` → `check_mutex_invariant_program`.

| Case | Route | Expected | Prior executed stages | Existing Lean module(s) | Binding route | Outcome | Digest (`mixProgram`) |
|---|---|---|---|---|---|---|---|
| CT26 | `mutex_guard` | Accept | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check`, `mutex_reference_execution`, `c_emission`, `native_execution`, `native_sanitized` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `999107394932924613` |
| CT27 | `mutex_guard` | Reject without a valid composite protocol | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `2427145948759929792` |
| CT28 | `mutex_guard` | Reject | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `3408338593977955664` |
| CT29 | `mutex_guard` | Reject unless restored before unlock | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `14093852257028481752` |
| CT30 | `mutex_guard` | Reject | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `6063228393365410407` |
| CT31 | `mutex_guard` | Reject | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `6949562274363697198` |
| CT32 | `mutex_guard` | Reject in initial profile | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `4722591694399154071` |
| CT33 | `mutex_guard` | Reject rank proof | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` (§12) | (b) checked mutex event list (`runRanked`) | **Bound** (`proof: executed`) | `7564927226733478397` |
| CT34 | `mutex_guard` | Unsupported in fixed-shape profile | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check`, `mutex_reference_execution`*, `c_emission`*, `native_execution`*, `native_sanitized`* (*on control) | `QCore.Concurrency.MutexInvariant` (§16) | (b) checked mutex event list (`stepGrowProtection`) | **Bound** (`proof: executed`) | `10691955771763149692` |
| CT46 | `mutex_guard` | Accept only through verified mutex protocol | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check`, `mutex_reference_execution`, `c_emission`, `native_execution`, `native_sanitized` | `QCore.Concurrency.MutexInvariant`, `QCore.MutexShareCross`, `QCore.Transferability` | (b) checked mutex event list | **Bound** (`proof: executed`) | `1744169200633422751` |
| CT48 | `mutex_guard` | Invalidate/re-establish, never assume | `parse`, `elaborate`, `mutex_lowering`, `mutex_invariant_check` | `QCore.Concurrency.MutexInvariant` | (b) checked mutex event list | **Bound** (`proof: executed`) | `11750004117811620213` |

## Bound cases, theorems, controls, and boundaries

All eleven legs live in `compiler/tests/ct_mutex_guard_proof_leg.rs` and bind to `proof/QCore/CtMutexGuardProofs.lean` (audited in `proof/AuditCtMutexGuardProofs.lean`).

- **CT26 (Accept)** — `ct26_artifact_is_the_lean_proved_same_mutex_sections_shape`:
  - Theorems: `ct26_events_digest`, `ct26_run_admitted`, `ct26_conserves_authority` (via `run_preserves_authority` / `parked_authority_is_conserved`), `ct26_finishes_quiescent`, `ct26_unguarded_read_refused` (via `unguarded_access_to_protected_footprint_is_rejected`).
  - Controls: unguarded read after mutex creation refused in both Rust and Lean.
  - Scope/premises: covers the `CheckedMutexInvariantV1` guard protocol on two sequential critical sections over one generation; `DeclaredFootprintShape`, `InvariantPredicateDeclared`, and Rust–Lean transcription correspondence stay premises (constraint 28).
- **CT27 (Reject)** — `ct27_artifact_is_the_lean_proved_duplicate_protector_refusal`:
  - Theorems: `ct27_events_digest`, `ct27_prefix_admitted`, `ct27_second_mutex_refused` (via `footprint_has_at_most_one_protector`), `ct27_run_refused`, `ct27_disjoint_control_admitted`.
  - Controls: `fixtures/ct/CT27/disjoint_payloads.qr` admitted in both Rust and Lean.
- **CT28 (Reject)** — `ct28_artifact_is_the_lean_proved_guard_affinity_refusal`:
  - Theorems: `ct28_events_digest`, `ct28_prefix_admitted`, `ct28_child_access_refused` (via `guard_is_not_transferable`), `ct28_run_refused`, `ct28_child_unlock_refused` (via `only_holder_can_unlock`), `ct28_own_acquisition_control_admitted`.
  - Controls: `fixtures/ct/CT28/own_acquisition.qr` admitted; `fixtures/ct/CT28/child_unlocks.qr` refused in both Rust and Lean.
- **CT29 (Reject)** — `ct29_artifact_is_the_lean_proved_open_invariant_error_exit_refusal`:
  - Theorems: `ct29_events_digest`, `ct29_prefix_admitted`, `ct29_error_exit_refused` (via `error_exit_requires_closed_invariant`), `ct29_run_refused`, `ct29_restored_control_admitted`.
  - Controls: `fixtures/ct/CT29/restored.qr` admitted in both Rust and Lean.
  - Scope/premises: `InvariantPredicateDeclared` stays a premise.
- **CT30 (Reject)** — `ct30_artifact_is_the_lean_proved_guard_borrow_escape_refusal`:
  - Theorems: `ct30_events_digest`, `ct30_prefix_admitted`, `ct30_unlock_with_live_borrow_refused` (via `guard_borrows_die_at_unlock`), `ct30_run_refused`, `ct30_released_control_admitted`.
  - Controls: `fixtures/ct/CT30/released.qr` admitted in both Rust and Lean.
- **CT31 (Reject)** — `ct31_artifact_is_the_lean_proved_waiter_destruction_refusal`:
  - Theorems: `ct31_events_digest`, `ct31_prefix_admitted`, `ct31_destroy_with_waiter_refused` (via `waited_mutex_rejects_destruction`), `ct31_run_refused`, `ct31_performed_control_admitted`.
  - Controls: `fixtures/ct/CT31/performed.qr` admitted in both Rust and Lean.
- **CT32 (Reject)** — `ct32_artifact_is_the_lean_proved_join_while_guard_held_refusal`:
  - Theorems: `ct32_events_digest`, `ct32_prefix_admitted`, `ct32_join_while_guard_held_refused` (via `join_while_holding_a_guard_is_refused`), `ct32_run_refused`, `ct32_joined_outside_control_admitted`.
  - Controls: `fixtures/ct/CT32/joined_outside.qr` admitted in both Rust and Lean.
- **CT33 (Reject)** — `ct33_artifact_is_the_lean_proved_lock_rank_cycle_refusal`:
  - Theorems: `ct33_events_digest`, `ct33_prefix_admitted`, `ct33_descending_lock_refused` (via `a_non_increasing_acquisition_is_refused`), `ct33_run_refused`, `ct33_ascending_control_admitted`, `ct33_ascending_control_admits_no_cycle` (via `a_rank_respecting_run_admits_no_cycle`).
  - Controls: `fixtures/ct/CT33/ascending_nesting.qr` admitted and proved acyclic in Lean.
  - Boundary: lock-rank acyclicity in the non-blocking model is not a deadlock-freedom proof.
- **CT34 (Reject)** — `ct34_artifact_is_the_lean_proved_protected_growth_refusal`:
  - Theorems: `ct34_events_digest`, `ct34_prefix_admitted`, `ct34_grow_onto_protected_refused` (via `grow_refuses_an_already_protected_interval` and `refused_growth_produces_no_state`), `ct34_run_refused`, `ct34_grow_onto_unprotected_control_admitted`, `ct34_grow_over_own_footprint_refused`.
  - Controls: `fixtures/ct/CT34/growth_onto_unprotected.qr` admitted; `fixtures/ct/CT34/growth_over_own_footprint.qr` refused in both Rust and Lean.
  - Boundary: CT34's native run witnesses bounds and reclamation on its control, not mutex protection of the grown region; the proof leg binds the model's W4 refusal on `case.qr` and W1–W5 admission on `growth_onto_unprotected.qr`.
- **CT46 (Accept)** — `ct46_artifact_is_the_lean_proved_mutex_crossing_shape`:
  - Theorems: `ct46_events_digest`, `ct46_run_admitted`, `ct46_conserves_authority`, `ct46_child_write_holds_protocol` and `ct46_creator_read_holds_protocol` (both instantiated directly from `QCore.MutexShareCross.everyReachAlongAnAdmittedTraceHoldsTheProtocol`), `ct46_unguarded_child_reach_refused`.
  - Controls: `fixtures/ct/CT46/unguarded_reach.qr` refused in both Rust and Lean.
  - Boundary: CT46 has no wrapper type and no claim is made about two threads running concurrently (the emitted C is serial by construction).
- **CT48 (Reject)** — `ct48_artifact_is_the_lean_proved_stale_fact_refusal`:
  - Theorems: `ct48_events_digest`, `ct48_prefix_admitted`, `ct48_stale_fact_refused` (via `use_fact_requires_a_live_guard`), `ct48_run_refused`, `ct48_reasserted_control_admitted`.
  - Controls: `fixtures/ct/CT48/reasserted.qr` admitted in both Rust and Lean.

## Findings

None. `QCore.Concurrency.MutexInvariant` (including §12 lock ranks and §16 protection growth) and `QCore.MutexShareCross` agreed with `CheckedMutexInvariantV1` on all eleven case fixtures and all twelve control fixtures.

## Files likely to conflict with sibling cards

- `docs/reevaluation/ct_manifest.json` (only CT26–CT34, CT46, CT48 `proof` entries edited)
- `compiler/tests/ct_corpus.rs` (`PROOF_GATED_CASES`, `RUNNER_REGISTRY`, `EVIDENCE_FILES`)
- `compiler/tests/proof_leg_digests.rs` (`CASES_WITH_A_DIGEST_PIN` and `lean.len()`/`rust.len()` assertions)
- `docs/reviews/r0_3/acceptance.json` (`derived_from` and generated CT stage summaries, regenerable with `python3 scripts/ct_stage_summary.py --write --check`)
- `scripts/ct_stage_summary.py` (`EVIDENCE_FILES`)
- `proof/QCore.lean` (regenerable with `python3 scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (regenerable with `python3 scripts/build_docs_index.py`)
- `CT-PROOF-F02-CANDIDATES-EXHAUSTED` retirement in `integration-amendments.json` (sibling CTP cards may also retire it; integrator applies once)

## Gate table

| Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `gate_lean.py --module QCore.CtMutexGuardProofs --audit AuditCtMutexGuardProofs.lean` | `0` | 1 Lean target built (0.7s), 1 audit passed (0.2s), 66 audited theorems | `private/gate-slot/20261211T031106Z-2047110-lean.json` |
| `gate_scope.py --base 97501e6b8 --out private/gate` (initial run, before `ct_stage_evidence.json` & `expected.json` updates) | `1` | `submodules` 0, `fmt` 0, `clippy` (3) 0, `lean` 0 (606 audits), `python` 1 (878 tests, 15 failed on missing `ct_stage_evidence.json`), `rust-suite` 101 (61 passed, 2 failed in `ct_corpus` on `expected.json`/`acceptance.json`) | `private/gate/gate.json` |
| `gate_scope.py --base 97501e6b8 --out private/gate-2` (final run on commit `e58b528f4`) | `0` | 9/9 steps passed: `submodules` 0, `fmt` 0, `clippy` (4) 0, `lean` 0 (**606 audits**), `python` 0 (**878 tests, 0 skipped**), `rust-suite` 0 (**14 units, 14 summaries; 90 passed; 0 failed; 0 ignored**) | `private/gate-2/gate.json`, `private/gate-2/rust-suite/summary.json` |
| `cargo clippy --target x86_64-pc-windows-gnu -p qcore-compiler --test ct_mutex_guard_proof_leg --test proof_leg_digests --test ct_corpus -- -D warnings` | `101` | Target `x86_64-pc-windows-gnu` not installed on host | `private/gate-slot/20261211T034119Z-2529422-build.json` |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct_mutex_guard_proof_leg --test proof_leg_digests --test ct_corpus -- -D warnings` | `0` | 0 warnings (40.92s) | `private/gate-slot/20261211T034133Z-2530304-build.json` |
