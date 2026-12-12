# `PR-BOUNDARY` — Refusal-rule completeness for CT24, CT40, CT43, and CT45

Base: `6eb6191b3` (`main`). Branch: `card/pr-boundary`.

## Increment paragraph

**PR-BOUNDARY** (refusal-rule completeness for CT24, CT40, CT43, and CT45; [report](../../reports/pr-boundary-partial-rows/README.md)). Discharges all four refusal-rule-only partial CT proof rows (**CT24**, **CT40**, **CT43**, **CT45**) with zero changes under `crates/*/src` or `compiler/src` and zero digest, verdict, or stage changes, retiring `CTP8-CT24-CLEANUP-REFUSAL-SCOPE` and `CTP5-LEGACY-C-GATEWAY-PREMISE`. Added `proof/QCore/Ct24RefusalCompleteness.lean` (`proof/AuditCt24RefusalCompleteness.lean`, 9 audited theorems) proving split invariance between the unsplit composed-epoch machine and the split task ledger, non-existence of any admissible epoch-lowered or C-emitted counterpart for CT24 under any epoch plan or post-cleanup continuation (including CT24's own later `join`), and well-accountedness of CT24's exact `plan epoch` on both admitting controls (`after_join.qr`, `independent_owner.qr`). Added `proof/QCore/CtLegacyCRefusalCompleteness.lean` (`proof/AuditCtLegacyCRefusalCompleteness.lean`, 20 audited theorems) proving the §L21.2 four-value verdict join (`Safe < Pending < Unknown < Unsafe`), all-paths fail-closed closure in `QCore.LegacyCAnalyzer` (`pre ++ .unsupported :: post` never certifies `.safe`), and per-unit completeness for CT40 (`Not certified; unsupported lifetime/publication protocol`, including `_Atomic` qualifier invariance), CT43 (`Unknown; no whole-program proof`, including two-function unit join `[on_complete = Safe, subject = Unknown] -> Unknown`), and CT45 (`Require access contract or report unknown`, including the exact contract-required-or-unknown dichotomy). Extended the existing artifact-bound Rust proof legs in `compiler/tests/ct24_proof_leg.rs` and `compiler/tests/ct_legacy_c_proof_legs.rs` (preserving all pinned digests unchanged) to bind the completeness properties and all remaining fixture controls (`plain_pointer.c`, `owned_local.c`, `known_destructor.c`), regenerated `proof/QCore.lean` and `proof/AuditAll.lean`, and updated `docs/reevaluation/ct_manifest.json` (`semantic_profile` for CT24, CT40, CT43, CT45 only). Evidence rule 28's standing trust premises (faithful C extraction, Lean-model-to-Rust correspondence, and declared access contracts as premises) remain stated; no whole-program C proof is claimed.

---

## 1. Per-row probe results

Probed against base `6eb6191b3` before implementation:

| Case | Manifest `scenario` | Manifest `expected` | What the prior leg proved | What was missing | Discharge |
|---|---|---|---|---|---|
| **CT24** | `"Cleanup destroys an owner before child join"` | `"Reject"` | `QCore.Ct24CleanupBeforeJoin` (`CTP-8`): `replay ct24Steps = none`, agreement with `CleanupTaskComposition`, admitting controls (`after_join.qr`, `independent_owner.qr`), digest `9020470589488188681`. | Refusal stopped at `task_ledger_check` before epoch lowering/emission; no proof that refusal is invariant under the epoch split, that no admissible epoch-lowered/emitted counterpart exists (including with the later `join`), or that CT24's own `plan epoch` is well-accounted. | **Full** (`QCore.Ct24RefusalCompleteness`, 9 theorems; `CTP8-CT24-CLEANUP-REFUSAL-SCOPE` retired). |
| **CT40** | `"Atomic pointer points to prematurely freed memory"` | `"Not certified; unsupported lifetime/publication protocol"` | `QCore.CtLegacyCProofLegs` (`CTP-5`): `ct40Decision = .publication`, `publish .safe ct40Decision = .unresolved`, `refuseVerdict released = .unresolved`, digest `17638150617029616420`. | Expected outcome is purely a non-certification/refusal property, but the prior leg only proved `publish .safe`, not fail-closed withdrawal from any base verdict, all-paths closure in `LegacyCAnalyzer`, §L21.2 unit-level join, or `_Atomic` qualifier invariance (`plain_pointer.c` was not bound in Rust). | **Full** (`QCore.CtLegacyCRefusalCompleteness`, 4 CT40 theorems + 11 shared join/path-closure theorems; `plain_pointer.c` bound; `CTP5-LEGACY-C-GATEWAY-PREMISE` retired). |
| **CT43** | `"Unresolved callback may run after API return"` | `"Unknown; no whole-program proof"` | `QCore.CtLegacyCProofLegs` (`CTP-5`): `analyze [.unsupported] = .indeterminate`, single-step `classify (transfer state .unsupported) ≠ .safe`, `direct_call.c` control, digest `9077267280136374620`. | Expected outcome is purely an Unknown/no-whole-program-proof property, but the prior leg did not prove multi-step path closure (`pre ++ .unsupported :: post`) or that CT43's two-function unit (`on_complete = Safe`, `subject = Unknown`) joins to `Unknown` under §L21.2 (`owned_local.c` was not bound in Rust). | **Full** (`QCore.CtLegacyCRefusalCompleteness`, 3 CT43 theorems + 11 shared join/path-closure theorems; `owned_local.c` bound; `CTP5-LEGACY-C-GATEWAY-PREMISE` retired). |
| **CT45** | `"Unknown destructor accesses shared global state"` | `"Require access contract or report unknown"` | `QCore.CtLegacyCProofLegs` (`CTP-5`): `analyze [.unsupported] = .indeterminate`, single-step non-certification, `destructor_contract.qv` control, digest `17638149617023616411`. | Expected outcome is purely a contract-requirement/Unknown property, but the prior leg did not prove all-paths closure, unit-level join, or the iff contract-gating dichotomy (`known_destructor.c` was not bound in Rust). | **Full** (`QCore.CtLegacyCRefusalCompleteness`, 2 CT45 theorems + 11 shared join/path-closure theorems; `known_destructor.c` bound; `CTP5-LEGACY-C-GATEWAY-PREMISE` retired). |

---

## 2. What changed, file by file

Zero files changed under `crates/*/src` or `compiler/src`. No existing digest, verdict, stage, or expected outcome changed.

| File | Change |
|---|---|
| `proof/QCore/Ct24RefusalCompleteness.lean` | New Lean module (9 theorems) over `QCore.Ct24CleanupBeforeJoin` and `QCore.EpochAccounting`: unsplit composed-epoch semantics, split invariance (`split_invariance_refusal`, `split_invariance_admission`), non-existence of any admissible epoch-lowered/emitted counterpart under any epoch plan or suffix (`ct24_has_no_admissible_composed_counterpart`, `ct24_full_ok_arm_with_later_join_still_refuses`), and well-accountedness of CT24's exact `plan epoch` on both admitting controls. |
| `proof/AuditCt24RefusalCompleteness.lean` | New Lean `#print axioms` audit covering all 9 public theorems in `QCore.Ct24RefusalCompleteness`. |
| `proof/QCore/CtLegacyCRefusalCompleteness.lean` | New Lean module (20 theorems) over `QCore.CtLegacyCProofLegs`: §L21.2 four-value verdict join (`UnitVerdict`, `joinVerdict`, `joinAll`), all-paths fail-closed closure in `QCore.LegacyCAnalyzer`, and per-unit completeness theorems for CT40, CT43, and CT45. |
| `proof/AuditCtLegacyCRefusalCompleteness.lean` | New Lean `#print axioms` audit covering all 20 public theorems in `QCore.CtLegacyCRefusalCompleteness`. |
| `proof/QCore.lean`, `proof/AuditAll.lean` | Regenerated via `python3 scripts/gen_lean_roots.py`. |
| `compiler/tests/ct24_proof_leg.rs` | Extended `ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal` (preserving `CT24_LEAN_REFUSAL_DIGEST = 9020470589488188681` unchanged) to bind the full `Ok`-arm sequence including the later `join`, verify both admitting controls produce emitted C and identical `FlatEpochBoundV1` certificates, and verify `case.qr` carries the exact `ct24Epoch` plan proved well-accounted in Lean. |
| `compiler/tests/ct_legacy_c_proof_legs.rs` | Extended `ct40_*`, `ct43_*`, and `ct45_*` executors (preserving all three pinned digests unchanged) with `UnitVerdict` / `join_all` (§L21.2) verification over all per-function statuses and added bindings for `CT40/plain_pointer.c`, `CT43/owned_local.c`, and `CT45/known_destructor.c`. |
| `docs/reevaluation/ct_manifest.json` | Updated `semantic_profile` text for CT24, CT40, CT43, and CT45 only; no stage, verdict, or other case touched. |
| `docs/reports/pr-boundary-partial-rows/README.md` | This report. |
| `docs/reports/pr-boundary-partial-rows/integration-amendments.json` | `quirin-amendments/2` record retiring `CTP8-CT24-CLEANUP-REFUSAL-SCOPE` and `CTP5-LEGACY-C-GATEWAY-PREMISE` and updating `docs/STATUS.md` via `status_edits`. |
| `docs/reports/pr-boundary-partial-rows/gate.json` | Scoped card gate receipt copied from `private/gate/gate.json`. |
| `docs/reports/INDEX.md`, `docs/reports/README.md` | Regenerated via `python3 scripts/build_docs_index.py`. |

---

## 3. Theorems added (29 audited theorems)

All 29 theorems compile with zero warnings under `-DwarningAsError=true`, zero `sorry`/`admit`, and only standard Lean axioms (`propext`, `Quot.sound`).

### `proof/QCore/Ct24RefusalCompleteness.lean` (`AuditCt24RefusalCompleteness.lean`, 9 theorems)

1. `replayComposedFrom_eq_map`: unsplit composed replay is the functorial lift of `Ct24CleanupBeforeJoin.replayFrom`.
2. `split_invariance_refusal`: `replayComposed epoch steps = none ↔ Ct24CleanupBeforeJoin.replay steps = none` for every `epoch` and `steps`.
3. `split_invariance_admission`: `replayComposed epoch steps = some { task := s, epoch } ↔ Ct24CleanupBeforeJoin.replay steps = some s`.
4. `ct24_with_any_suffix_refuses`: `Ct24CleanupBeforeJoin.replay (ct24Steps ++ suffix) = none` for any `suffix`.
5. `ct24_has_no_admissible_composed_counterpart`: `¬ ComposedAdmissible epoch (ct24Steps ++ suffix)` for every `epoch` and `suffix`.
6. `ct24_full_ok_arm_with_later_join_still_refuses`: for CT24's full `Result::Ok` arm (`ct24Steps ++ [.reclaim 1 0 2 1024]`), `replayComposed epoch ct24FullOkArmSteps = none ∧ ¬ ComposedAdmissible epoch ct24FullOkArmSteps`.
7. `ct24_epoch_plan_is_well_accounted`: `EpochWellAccounted ct24Epoch` (CT24's exact `plan epoch` satisfies `Wellformed`, `grantedCredits ≤ allocation`, per-task `demand ≤ credit`, and `epochPeak ≤ allocation`).
8. `ct24_after_join_admits_composed_with_same_epoch`: `ComposedAdmissible ct24Epoch ct24AfterJoinSteps`.
9. `ct24_independent_owner_admits_composed_with_same_epoch`: `ComposedAdmissible ct24Epoch ct24IndependentOwnerSteps`.

### `proof/QCore/CtLegacyCRefusalCompleteness.lean` (`AuditCtLegacyCRefusalCompleteness.lean`, 20 theorems)

1. `joinVerdict_rank_left`, `joinVerdict_rank_right`, `foldl_joinVerdict_monotone`, `foldl_joinVerdict_mem_le`, `foldl_joinVerdict_le_of_all_le`: monotonicity and upper-bound lemmas for the §L21.2 four-value verdict lattice (`safe < pending < unknown < violated`).
2. `joinAll_never_safe_of_mem_unknown`: any unit containing an `unknown` function verdict never joins to `safe`.
3. `joinAll_eq_unknown_of_mem_unknown_no_unsafe`: any unit containing `unknown` and no `violated` (`Unsafe`) joins to `unknown`.
4. `transfer_preserves_imprecision`, `foldl_transfer_preserves_imprecision`, `close_preserves_precise`: once `precise = false`, no subsequent `LegacyCAnalyzer.transfer` instruction or `close` restores precision.
5. `unsupported_anywhere_in_path_never_certifies`: `analyze (pre ++ .unsupported :: post) ≠ .safe` for every `pre`, `post`.
6. `ct40_publication_never_certifies_any_base`: `publish v ct40Decision ≠ .safe` for every base verdict `v`.
7. `ct40_any_path_containing_publication_never_certifies`: every analysis path containing CT40's refused publication never certifies `.safe`.
8. `ct40_unit_joins_to_unknown`: CT40's unit joins to `unknown` on `case.c` and across both release directions (`case.c` and `no_release.c`).
9. `ct40_qualifier_invariance`: CT40's publication decision reads only the four name sets (independent of `_Atomic`, matching `plain_pointer.c`).
10. `ct43_unit_joins_to_unknown`: CT43's two-function unit (`[on_complete = safe, subject = unknown]`) joins to `unknown`.
11. `ct43_safe_sibling_never_rescues_unit`: no `safe` sibling function (`on_complete`) can rescue CT43's unit on any path of `subject` executing the uncontracted `q_register`.
12. `ct43_owned_local_control_never_certifies`: `analyze [.acquire 0, .unsupported] ≠ .safe` (`owned_local.c`).
13. `ct45_contract_required_or_unknown`: CT45's unit joins to `unknown` without a contract, joins to `safe` with a contract, and certifies `safe` iff `hasContract = true`.
14. `ct45_uncontracted_path_never_certifies`: without a contract, every path of `subject` containing `q_destroy` fails closed and never joins to `safe`.

---

## 4. Rust binding, controls, and trust premises

- **CT24** (`compiler/tests/ct24_proof_leg.rs::ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal`): keeps the pinned refusal digest `9020470589488188681`, verifies the full `Ok`-arm sequence including the later `join` (`Reclaim`) still refuses in `replay`, verifies both admitting controls (`after_join.qr`, `independent_owner.qr`) emit C (`c_source.is_some()`) and publish identical `FlatEpochBoundV1` certificates, and verifies `case.qr` declares the exact `ct24Epoch` plan proved well-accounted in Lean.
- **CT40, CT43, CT45** (`compiler/tests/ct_legacy_c_proof_legs.rs`, under `tool_gate: ["clang"]`): keeps all three pinned verdict digests unchanged (`17638150617029616420`, `9077267280136374620`, `17638149617023616411`), transcribes `QCore.CtLegacyCRefusalCompleteness.joinAll` and asserts that the published unit verdict equals the §L21.2 join over all per-function statuses for every case and control, and binds all remaining fixture controls (`CT40/plain_pointer.c`, `CT43/owned_local.c`, `CT45/known_destructor.c`).
- **Standing trust premises (evidence rule 28):** faithful C token/type extraction, Lean-model-to-Rust correspondence, and the fact that a supplied access contract (`destructor_contract.qv`) is a declared premise rather than a proof of an absent C body remain standing repository-wide review premises. No whole-program C proof is claimed or required by CT40, CT43, or CT45's expected outcomes.

---

## 5. Findings

- **No Lean-model / Rust-pipeline disagreement found.** All four cases and all controls (`after_join.qr`, `independent_owner.qr`, `no_publication.c`, `plain_pointer.c`, `no_release.c`, `direct_call.c`, `owned_local.c`, `destructor_contract.qv`, `known_destructor.c`) agree with the Lean completeness models.
- **Follow-ups retired:** `CTP8-CT24-CLEANUP-REFUSAL-SCOPE` and `CTP5-LEGACY-C-GATEWAY-PREMISE`. No new follow-ups opened.

---

## 6. Files likely to conflict with parallel cards

- `docs/reevaluation/ct_manifest.json` (only CT24, CT40, CT43, and CT45 `semantic_profile` strings touched)
- `proof/QCore.lean` and `proof/AuditAll.lean` (regenerated by `python3 scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`)
- `docs/STATUS.md` is **not** edited directly; its edit is carried in `docs/reports/pr-boundary-partial-rows/integration-amendments.json` (`status_edits`), modifying only CT24, CT40, CT43, and CT45's wording on the `CT case-bound proof` row.

---

## 7. Gate table

Measured on implementation commit `dae294d18` against base `6eb6191b3`:

| Step | Command | Exit | Counts / result | Log / receipt |
|---|---|---|---|---|
| Focused Lean build & audit (CT24) | `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.Ct24RefusalCompleteness --audit AuditCt24RefusalCompleteness.lean` | `0` | 1 target built, 1 audit passed (9 theorems, standard axioms only) | `private/gate-slot/20261212T071339Z-979829-lean.json` |
| Focused Lean build & audit (Legacy-C) | `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.CtLegacyCRefusalCompleteness --audit AuditCtLegacyCRefusalCompleteness.lean` | `0` | 1 target built, 1 audit passed (20 theorems, standard axioms only) | `private/gate-slot/20261212T071444Z-981036-lean.json` |
| Focused Rust tests | `sh .../env.sh python3 scripts/gate_slot.py rust-suite -- cargo test -p qcore-compiler --test ct24_proof_leg --test ct_legacy_c_proof_legs --test proof_leg_digests --test ct_corpus --no-fail-fast` | `0` | 16 passed (2 + 3 + 3 + 8), 0 failed | `private/gate-slot/20261212T071550Z-983979-rust-suite.json` |
| Windows-target Clippy | `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct24_proof_leg --test ct_legacy_c_proof_legs -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261212T071724Z-994312-build.json` |
| Scoped card gate (7 steps) | `sh .../env.sh python3 scripts/gate_scope.py --base 6eb6191b3 --out private/gate` | `0` | **7/7 steps passed** | `private/gate/gate.json` (committed copy: `docs/reports/pr-boundary-partial-rows/gate.json`) |
| — `submodules` | `git submodule status --recursive` | `0` | 1 submodule clean | `private/gate/submodules.log` |
| — `fmt` | `cargo fmt --all -- --check` | `0` | clean | `private/gate/slots/fmt.json` |
| — `clippy-qcore-audit` | `cargo clippy -p qcore-audit --test rule_switch_entry_points -- -D warnings` | `0` | 0 warnings | `private/gate/slots/clippy-qcore-audit.json` |
| — `clippy-qcore-compiler` | `cargo clippy -p qcore-compiler --test ct24_proof_leg --test ct_corpus --test ct_legacy_c_proof_legs --test float_ieee_vectors --test proof_leg_digests -- -D warnings` | `0` | 0 warnings | `private/gate/slots/clippy-qcore-compiler.json` |
| — `lean` | `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | `0` | **634** Lean audits passed (including `AuditCt24RefusalCompleteness.lean`, `AuditCtLegacyCRefusalCompleteness.lean`, and `AuditAll.lean`) | `private/gate/slots/lean.json` |
| — `python` | `python3 -m unittest discover -s scripts/tests` | `0` | **918** tests passed, 0 skipped | `private/gate/python.log` |
| — `rust-suite` (scoped) | `run_test_binaries.py --targets ...` (6 targets) | `0` | **6** units, 6 summaries, **23** passed, 0 failed, 0 ignored | `private/gate/rust-suite/summary.json` |
| Amendments check | `python3 scripts/apply_amendments.py docs/reports/pr-boundary-partial-rows/integration-amendments.json --check` | `0` | valid (`quirin-amendments/2`, retires `CTP8-CT24-CLEANUP-REFUSAL-SCOPE` and `CTP5-LEGACY-C-GATEWAY-PREMISE`) | stdout |
| Report hygiene | `python3 scripts/check_report_hygiene.py` | `0` | clean | stdout |
| Docs index | `python3 scripts/build_docs_index.py` | `0` | 10 report index files written | stdout |
