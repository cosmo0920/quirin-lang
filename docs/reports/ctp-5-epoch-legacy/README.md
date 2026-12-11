# `CTP-5` — CT case-bound proof legs for `epoch`, `composed_epoch`, and `legacy_c` routes

Base: `97501e6b8` (`main`). Branch: `card/ctp-5-epoch-legacy`.

## Increment paragraph

**CTP-5** (CT proof legs for `epoch`, `composed_epoch`, and `legacy_c`; [report](../../reports/ctp-5-epoch-legacy/README.md)). Binds all 10 active CTP-5 cases via route (b) (three new non-F02 binding patterns) to audited Lean theorems with bidirectional digest cross-checks (`compiler/tests/proof_leg_digests.rs`, 5 → 15 Lean digest theorems, 6 → 16 Rust constants): `epoch` (`CT35`, `CT36`, `CT38`, `CT39`) via `proof/QCore/CtEpochProofLegs.lean` (`AuditCtEpochProofLegs.lean`) and `compiler/tests/ct_epoch_proof_legs.rs` over `QCore.EpochAccounting` carrying all four `FlatEpochBoundV1` premises explicitly in both theorem statements and digests; `composed_epoch` (`CT22`, `CT23`, `CT25`; `CT24` remains withdrawn per constraint 25 and is untouched) via `proof/QCore/CtComposedEpochProofLegs.lean` (`AuditCtComposedEpochProofLegs.lean`) and `compiler/tests/ct_composed_epoch_proof_legs.rs` over `QCore.EpochSourceLowering`, `QCore.RegionCreditJoins`, and `QCore.RegionJoinsLoan`; and `legacy_c` (`CT40`, `CT43`, `CT45`, tool-gated on `clang`) via `proof/QCore/CtLegacyCProofLegs.lean` (`AuditCtLegacyCProofLegs.lean`) and `compiler/tests/ct_legacy_c_proof_legs.rs` over `QCore.PublicationCustody` and `QCore.LegacyCAnalyzer`, scoped strictly to the gateway refusal rule bound to each case's own verdict and diagnostic inventory (never a whole-program proof). No `crates/*/src` or `compiler/src` files changed; no case verdict, mapping, or prior digest moved. Proof stage moves `5/50 → 15/50` on this branch (per-case artifact evidence, never language conformance, constraint 23).

## 1. Per-case probe table

`CT24` is **WITHDRAWN** (constraint 25) and was not touched.

| Case | Route | Expected | Prior executed stages | Existing Lean module(s) | Binding route & outcome |
|---|---|---|---|---|---|
| `CT35` | `epoch` | Count 4096 once | `parse`, `elaborate`, `epoch_lowering`, `epoch_bound_check` | `QCore.EpochAccounting` | **Bound** (route b: wholesale `EpochBoundCertificate` figures + 4 `FlatEpochBoundV1` premises) |
| `CT36` | `epoch` | Bound at least 8192 plus modeled overhead | `parse`, `elaborate`, `epoch_lowering`, `epoch_bound_check` | `QCore.EpochAccounting` | **Bound** (route b: wholesale `EpochBoundCertificate` figures + 4 `FlatEpochBoundV1` premises) |
| `CT38` | `epoch` | Reject | `parse`, `elaborate`, `epoch_lowering`, `epoch_bound_check` | `QCore.EpochAccounting` | **Bound** (route b: lowered `FlatEpochProgram` + `Q637` `CreditsExceedAllocation` refusal) |
| `CT39` | `epoch` | Reject unsupported claim | `parse`, `elaborate`, `epoch_lowering`, `epoch_bound_check` | `QCore.EpochAccounting` | **Bound** (route b: well-accounted `EpochBoundCertificate` + `Q639` `WallClockUnavailable` refusal) |
| `CT22` | `composed_epoch` | Accept | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `epoch_lowering`, `epoch_bound_check`, `c_emission`, `native_execution`, `native_sanitized` | `QCore.EpochSourceLowering`, `QCore.RegionCreditJoins` | **Bound** (route b: published credit split + parent-local duty-free remainder + after-joins span check) |
| `CT23` | `composed_epoch` | Reject | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `epoch_lowering`, `epoch_bound_check` | `QCore.EpochSourceLowering` | **Bound** (route b: `Q635` `CreditAbandonedAtErrorArm` refusal + admitting/minted controls) |
| `CT25` | `composed_epoch` | Accept | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `epoch_lowering`, `epoch_bound_check`, `c_emission`, `native_execution`, `native_sanitized` | `QCore.EpochSourceLowering`, `QCore.RegionJoinsLoan`, `QCore.ReadLoan` | **Bound** (route b: published credit split + read-loan expiry + adopted owner cleanup) |
| `CT40` | `legacy_c` | Not certified; unsupported lifetime/publication protocol | `parse`, `legacy_c_twin` (`tool_gate: ["clang"]`) | `QCore.PublicationCustody`, `QCore.LegacyCAnalyzer` | **Bound** (route b: gateway publication-refusal rule bound to case verdict & diagnostics; never whole-program proof) |
| `CT43` | `legacy_c` | Unknown; no whole-program proof | `parse`, `legacy_c_twin` (`tool_gate: ["clang"]`) | `QCore.LegacyCAnalyzer` | **Bound** (route b: gateway uncontracted-call refusal rule bound to case verdict & diagnostics; never whole-program proof) |
| `CT45` | `legacy_c` | Require access contract or report unknown | `parse`, `legacy_c_twin` (`tool_gate: ["clang"]`) | `QCore.LegacyCAnalyzer` | **Bound** (route b: gateway uncontracted-destructor refusal rule + contracted-control admission; never whole-program proof) |

## 2. Bound legs, theorems, controls, and scope boundaries

### 2.1 Epoch route (`CT35`, `CT36`, `CT38`, `CT39`)

- **Lean module & audit:** `proof/QCore/CtEpochProofLegs.lean`, `proof/AuditCtEpochProofLegs.lean` (over `QCore.EpochAccounting`).
- **Rust leg:** `compiler/tests/ct_epoch_proof_legs.rs`.
- **Premises carried explicitly:** `Premises` (`declaredRuntimeOverhead`, `declaredTaskFootprints`, `disjointSharedStorageCells`, `noScheduleModel`) and `FlatEpochBoundV1Premises` are hypotheses on the bound theorems and encoded directly into `certFigures` / `wallClockRefusalFigures` so dropping any premise breaks the digest.
- **Cases & controls:**
  - `CT35` (`ct35_artifact_is_the_lean_proved_shared_union_epoch_shape`): binds `ct35_shared_cell_counted_once`, `ct35_residency_bounded`, `ct35_all_running_attains_peak`, `ct35_cert_digest = 13223280224764068708`. Controls: `two_cells.qr` (union 8192, peak 11008, distinct digest), `repeated_entry.qr` (refused at `Q630`).
  - `CT36` (`ct36_artifact_is_the_lean_proved_summed_peaks_epoch_shape`): binds `ct36_peaks_summed_not_maximized`, `ct36_all_running_exceeds_max_plus_overhead`, `ct36_residency_bounded`, `ct36_cert_digest = 9665270271716356014`. Controls: `summed_allocation.qr` (admits at 8192, distinct digest), `maximized_allocation.qr` (refused at `[Q637, Q638]`; proved exceeding allocation in `ct36_maximized_control_exceeds_allocation`).
  - `CT38` (`ct38_artifact_is_the_lean_proved_credits_exceed_allocation_refusal`): binds `ct38_each_task_fits_its_own_credit`, `ct38_credits_exceed_allocation`, `ct38_refusal_digest = 11862442871576823146`. Control: `split_within_total.qr` (4096 + 4096 = 8192 admitted; `ct38_control_credits_fit_allocation`).
  - `CT39` (`ct39_artifact_is_the_lean_proved_wall_clock_unavailable_refusal`): binds `ct39_epoch_itself_is_well_accounted`, `ct39_same_work_different_finish_times`, `ct39_no_wall_clock_bound_from_work`, `ct39_refusal_digest = 3131034886892928688`. Control: `work_bound_only.qr` (admitted with identical certificate figures, `work_total.effort = 800`, and `NoScheduleModel`).
- **Scope boundary:** covers declared-shape accounting under the four `FlatEpochBoundV1` premises (constraint 28); does not prove allocator, OS stack, or native execution behavior.

### 2.2 Composed-epoch route (`CT22`, `CT23`, `CT25`)

- **Lean module & audit:** `proof/QCore/CtComposedEpochProofLegs.lean`, `proof/AuditCtComposedEpochProofLegs.lean` (over `QCore.EpochSourceLowering`, `QCore.RegionCreditJoins`, `QCore.RegionJoinsLoan`, `QCore.ReadLoan`).
- **Rust leg:** `compiler/tests/ct_composed_epoch_proof_legs.rs`.
- **Cases & controls:**
  - `CT22` (`ct22_artifact_is_the_lean_proved_parent_local_credit_discard_shape`): binds `ct22_credit_split_conserved`, `ct22_no_child_live_at_opening`, `ct22_opening_discards_parent_local_remainder`, `ct22_region_erases`, `ct22_composed_digest = 5741356749819928269`. Controls: `spent_out.qr` (abandons 0), `before_join.qr` (refused at `Q600`; `ct22_before_join_control_has_live_child`).
  - `CT23` (`ct23_artifact_is_the_lean_proved_abandoned_credit_error_arm_refusal`): binds `ct23_abandoning_plan_refused`, `ct23_refusal_digest = 805180191349546109`. Controls: `restored.qr` (`ct23_restored_control_admitted`), `partial.qr` (`ct23_partial_control_conserved`), `minted.qr` (refused at `Q636`; `ct23_minted_control_refused`).
  - `CT25` (`ct25_artifact_is_the_lean_proved_post_loan_owner_cleanup_shape`): binds `ct25_credit_split_conserved`, `ct25_loan_refuses_release_and_join_restores_destruction`, `ct25_composed_digest = 9348389816890820980`. Controls: `adopted_then_dropped.qr` (`released = []`; `ct25_adopted_then_dropped_control_erases_duty`), `live_share_drop.qr` (refused at `Q600`).
- **Scope boundary:** covers the composed epoch credit split, parent-local region cleanup, and read-loan custody models; native execution and sanitizer checks remain separate observations (`run_composed_native`), and `CT24` remains withdrawn.

### 2.3 Legacy-C route (`CT40`, `CT43`, `CT45`)

- **Lean module & audit:** `proof/QCore/CtLegacyCProofLegs.lean`, `proof/AuditCtLegacyCProofLegs.lean` (over `QCore.PublicationCustody`, `QCore.LegacyCAnalyzer`).
- **Rust leg:** `compiler/tests/ct_legacy_c_proof_legs.rs` (`tool_gate: ["clang"]`, matching the `legacy_c` route).
- **Cases & controls:**
  - `CT40` (`ct40_artifact_is_the_lean_proved_publication_gateway_refusal`): binds `ct40_publication_is_refused`, `ct40_refusal_withdraws_certificate`, `ct40_both_release_directions_unresolved`, `ct40_verdict_digest = 17638150617029616420`. Controls: `no_publication.c` (`Safe`; `ct40_no_publication_control_is_safe`), `no_release.c` (`Unknown`).
  - `CT43` (`ct43_artifact_is_the_lean_proved_uncontracted_callback_gateway_refusal`): binds `ct43_uncontracted_registration_is_indeterminate`, `ct43_registration_never_certifies`, `ct43_verdict_digest = 9077267280136374620`. Control: `direct_call.c` (`Safe`; `ct43_direct_call_control_is_safe`).
  - `CT45` (`ct45_artifact_is_the_lean_proved_uncontracted_destructor_gateway_refusal`): binds `ct45_uncontracted_destructor_is_indeterminate`, `ct45_uncontracted_destructor_never_certifies`, `ct45_contracted_destructor_control_is_safe`, `ct45_verdict_digest = 17638149617023616411`. Control: same `case.c` bytes with `destructor_contract.qv` (`Safe`).
- **Scope boundary (partial coverage disclosed, registered as `CTP5-LEGACY-C-GATEWAY-PREMISE`):** these proof rows prove the **gateway refusal rules** in the abstract Lean models bound to each case's own verdict and diagnostic inventory from `analyze_unrestricted_c11`. They are **never** whole-program proofs of the C translation units; faithful C token/type extraction and Lean-model-to-Rust correspondence remain constraint-28 review premises.

## 3. Findings

- `compiler/tests/ct_corpus.rs::derive_legacy_stage_plan` previously hardcoded `proof` to `unassessed`, and `proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture` previously hardcoded `case.qr` (excluding `legacy_c` `.c` fixtures). Both were updated minimally so `legacy_c` proof legs carry `tool_gate: ["clang"]` and verify `include_str!("fixtures/ct/<ID>/case.c")` fail-closed.
- No Lean model disagreed with the Rust pipeline on any of the 10 cases.

## 4. Files likely to conflict with parallel CTP / TA cards

- `docs/reevaluation/ct_manifest.json` (only our 10 cases' `proof` stage entries touched)
- `docs/reviews/r0_3/acceptance.json` (regenerated by `scripts/ct_stage_summary.py --write` + `derived_from` entry)
- `scripts/ct_stage_summary.py` (`EVIDENCE_FILES` append)
- `compiler/tests/ct_corpus.rs` (`PROOF_GATED_CASES`, `RUNNER_REGISTRY`, `EVIDENCE_FILES`, `derive_legacy_stage_plan`, `proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture`)
- `compiler/tests/proof_leg_digests.rs` (`CASES_WITH_A_DIGEST_PIN`, `lean.len()` / `rust.len()` assertions)
- `proof/QCore.lean` (generated by `scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (generated by `scripts/build_docs_index.py`)

## 5. Gate table

Measured on implementation commit `2aabcfd9f` against base `97501e6b8`:

| Step | Command | Exit | Counts / result | Log / receipt |
|---|---|---|---|---|
| Scoped card gate (9 steps) | `sh .../env.sh python3 scripts/gate_scope.py --base 97501e6b8 --out private/gate` | `0` | 9/9 steps passed | `private/gate/gate.json` (committed copy: `docs/reports/ctp-5-epoch-legacy/gate.json`) |
| — `submodules` | `git submodule status --recursive` | `0` | 1 submodule clean | `private/gate/submodules.log` |
| — `fmt` | `cargo fmt --all -- --check` | `0` | clean | `private/gate/slots/fmt.json` |
| — `clippy-*` (4 crates) | `cargo clippy -p <pkg> --test ... -- -D warnings` | `0` | 0 warnings across 4 test-reached crates | `private/gate/slots/clippy-*.json` |
| — `lean` | `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | `0` | **608** Lean audits passed (including `AuditAll.lean` and 3 new audits) | `private/gate/slots/lean.json` |
| — `python` | `python3 -m unittest discover -s scripts/tests` | `0` | **878** tests passed, 0 skipped | `private/gate/python.log` |
| — `rust-suite` (scoped) | `run_test_binaries.py --targets ...` (19 targets) | `0` | **19** units, 19 summaries, **118** passed, 0 failed, 0 ignored | `private/gate/rust-suite/summary.json` |
| Windows-target Clippy | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct_epoch_proof_legs --test ct_composed_epoch_proof_legs --test ct_legacy_c_proof_legs --test proof_leg_digests --test ct_corpus -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261211T031456Z-2083958-build.json` |
| Amendments check | `python3 scripts/apply_amendments.py docs/reports/ctp-5-epoch-legacy/integration-amendments.json --check` | `0` | valid (`quirin-amendments/2`) | stdout |
| Report hygiene | `python3 scripts/check_report_hygiene.py` | `0` | passed | stdout |
| Docs index | `python3 scripts/build_docs_index.py` | `0` | 10 index files written | stdout |
