# TA-3: Single-Source Decision Vectors & Lean Generator

**Card:** `TEST-ARCH-3-SINGLE-SOURCE-VECTORS` (plan direction A, card 3)  
**Branch:** `card/test-arch-3-single-source-vectors`  
**Base:** `97501e6b8` (`main` with TA-1, TA-4, and GATE-THROUGHPUT landed)  
**Measured tip:** `572a03c52`  
**Scope:** Tests, Lean vector generation, and test tooling only (no production behavior changes, no pinned verdict changes, no deletions of existing `*_VECTORS` tables).

## Increment paragraph

**`TEST-ARCH-3-SINGLE-SOURCE-VECTORS` (2026-12-11, base `97501e6b8`).** Single-source `decision-vectors/1` JSON files, standalone Lean vector module generator, shared Rust harness, additive pilot parity tests, and fail-closed enrollment meta-test ([report](../../reports/test-arch-3-single-source-vectors/README.md)). Adds `scripts/gen_decision_vectors.py` (`--check` fail-closed on missing, stale, or orphaned generated files, schema violations, duplicate IDs, and Lean 4.35 forbidden identifiers `given`/`requires`/`ensures`/`recall`/`monotonicity_by`), `crates/qcore-c-gateway/tests/support/decision_vectors.rs` (`include_str!`, `#[serde(deny_unknown_fields)]`, exhaustive table coverage check), five canonical JSON vector files under `crates/qcore-c-gateway/tests/vectors/` covering the four pilot areas (`custody_free_copy` / `QCore.CustodyFreeCopy` + `const_scalar_cursor` / `QCore.ConstScalarCursor`, `file_scope_scalars` / `QCore.ScalarGlobalAndMemberAddr`, `borrowed_actual_decay_cast` / `QCore.BorrowedActualArrayDecayAndScalarCast`, and `derived_null_premise_literal` / `QCore.DerivedNullPremiseAndLiteralFallback`; 106 total vectors across 11 tables), five generated standalone Lean modules under `proof/QCore/Vectors/*Vectors.lean` with regenerated `proof/QCore.lean` (666 modules) and `#print axioms` bindings in the five corresponding `proof/Audit*.lean` files, additive side-by-side Rust parity unit tests asserting 0-diff agreement with every existing `*_VECTORS` table (66 legacy rows across 6 tables), and `scripts/tests/test_decision_vectors.py` (9 tests including frozen 108-module `LEGACY_UNMIGRATED_VECTOR_MODULES` allowlist and 5 fail-closed self-tests). Scoped card gate (`gate_scope.py --base 97501e6b8`): 8 steps passed (`rust-suite`: 743 units, 789 summaries, 10987 passed / 0 failed / 25 ignored; `lean`: 605 audits; `python`: 887 tests / 0 skipped; `fmt`, `clippy`, `submodules`, both reevaluation probes exit 0); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan 0 hazards.

## What changed

| File | Role |
|---|---|
| `scripts/gen_decision_vectors.py` | Deterministic generator (`decision-vectors/1`) discovering `crates/**/tests/vectors/*.vectors.json` via `scripts/listed_files.py`, validating schema/uniqueness/Lean 4.35 reserved names, emitting standalone `proof/QCore/Vectors/<Module>Vectors.lean`, and regenerating `proof/QCore.lean` via `scripts/gen_lean_roots.py`. `--check` fails closed on missing, stale, or orphaned files. |
| `scripts/tests/test_decision_vectors.py` | Python meta-test using `scripts/tests/tracked_files.py` (constraint 29) verifying generated Lean files, `proof/QCore.lean`, per-audit `import` + `#print axioms` bindings, the frozen 108-module `LEGACY_UNMIGRATED_VECTOR_MODULES` enrollment allowlist, and 5 fail-closed self-tests. |
| `crates/qcore-c-gateway/tests/support/decision_vectors.rs` | Shared Rust harness (`VectorFile::from_json`, `VectorHarness::assert_table`, `VectorHarness::finish`) with `#[serde(deny_unknown_fields)]`, fail-closed schema validation, typed field readers, and exhaustive table coverage enforcement. |
| `crates/qcore-c-gateway/src/lib.rs` | Declares `#[cfg(test)] #[path = "../tests/support/decision_vectors.rs"] pub(crate) mod decision_vectors;` so unit tests share one compiled harness. |
| `crates/qcore-c-gateway/tests/vectors/borrowed_actual_decay_cast.vectors.json` | 25 vectors across 3 tables (`deferred_root`: 8, `void_cast`: 10, `scalar_cast_element`: 7) for `QCore.BorrowedActualArrayDecayAndScalarCast`. |
| `crates/qcore-c-gateway/tests/vectors/derived_null_premise_literal.vectors.json` | 21 vectors across 2 tables (`premised`: 10, `fallback_use`: 11) for `QCore.DerivedNullPremiseAndLiteralFallback`. |
| `crates/qcore-c-gateway/tests/vectors/custody_free_copy.vectors.json` | 20 vectors (`decision`: 20) for `QCore.CustodyFreeCopy`. |
| `crates/qcore-c-gateway/tests/vectors/const_scalar_cursor.vectors.json` | 25 vectors across 2 tables (`use_admitted`: 18, `cursor_admitted`: 7) for `QCore.ConstScalarCursor`. |
| `crates/qcore-c-gateway/tests/vectors/scalar_global_and_member_addr.vectors.json` | 15 vectors across 3 tables (`all_file_scope_scalar`: 6, `admitted_file_scope_scalar`: 7, `eval_null_guarded_member_addr`: 2) for `QCore.ScalarGlobalAndMemberAddr`. |
| `proof/QCore/Vectors/*Vectors.lean` (5 files) | Generated pure Lean definitions + `by decide` `*_vectors_hold` theorems (zero `sorry`, zero custom axioms, zero warnings under `-DwarningAsError=true`). |
| `proof/QCore.lean` | Regenerated via `python3 scripts/gen_lean_roots.py` (666 modules). |
| `proof/AuditBorrowedActualArrayDecayAndScalarCast.lean`, `proof/AuditDerivedNullPremiseAndLiteralFallback.lean`, `proof/AuditCustodyFreeCopy.lean`, `proof/AuditConstScalarCursor.lean`, `proof/AuditScalarGlobalAndMemberAddr.lean` | Additive `import QCore.Vectors.<Module>Vectors` and `#print axioms` checks for all 11 generated `*_vectors_hold` theorems; no existing audit lines weakened or removed. |
| `crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs`, `crates/qcore-c-gateway/src/derived_null_premise_literal.rs`, `crates/qcore-c-gateway/src/file_scope_scalars.rs`, `crates/qcore-c-gateway/tests/unit/custody_free_copy.rs` | Additive `#[cfg(test)]` unit tests checking every JSON vector table side by side with existing `*_VECTORS` tables (0 legacy tables deleted) plus 2 Rust harness fail-closed self-tests. |

## Parity evidence (Phase 1 additive, 0 diffs)

No existing `*_VECTORS` constant or inline Lean vector table was deleted (retirement is Card 5). Every pilot module's single-source JSON reproduces its existing Rust and Lean tables row for row:

| Pilot module | Table | Legacy Rust rows | Legacy Lean rows | JSON / Generated Lean rows | Diffs |
|---|---|---|---|---|---|
| `borrowed_actual_decay_cast` (`QCore.BorrowedActualArrayDecayAndScalarCast`) | `deferred_root` | 8 (`DEFERRED_ROOT_VECTORS`) | 8 (`deferredRootVectors`) | 8 | 0 |
| `borrowed_actual_decay_cast` (`QCore.BorrowedActualArrayDecayAndScalarCast`) | `void_cast` | 10 (`VOID_CAST_VECTORS`) | 10 (`voidCastVectors`) | 10 | 0 |
| `borrowed_actual_decay_cast` (`QCore.BorrowedActualArrayDecayAndScalarCast`) | `scalar_cast_element` | 7 (`SCALAR_CAST_ELEMENT_VECTORS`) | 7 (`scalarCastElementVectors`) | 7 | 0 |
| `derived_null_premise_literal` (`QCore.DerivedNullPremiseAndLiteralFallback`) | `premised` | 10 (`PREMISED_VECTORS`) | 10 (`premisedVectors`) | 10 | 0 |
| `derived_null_premise_literal` (`QCore.DerivedNullPremiseAndLiteralFallback`) | `fallback_use` | 11 (`FALLBACK_USE_VECTORS`) | 11 (`fallbackUseVectors`) | 11 | 0 |
| `custody_free_copy` (`QCore.CustodyFreeCopy`) | `decision` | 20 (`DECISION_VECTORS`) | 20 (`decisionVectors`) | 20 | 0 |
| `custody_free_copy` (`QCore.ConstScalarCursor`) | `use_admitted` | 0 (new) | 0 (new) | 18 | N/A (additive) |
| `custody_free_copy` (`QCore.ConstScalarCursor`) | `cursor_admitted` | 0 (new) | 0 (new) | 7 | N/A (additive) |
| `file_scope_scalars` (`QCore.ScalarGlobalAndMemberAddr`) | `all_file_scope_scalar` | 0 (new) | 0 (new) | 6 | N/A (additive) |
| `file_scope_scalars` (`QCore.ScalarGlobalAndMemberAddr`) | `admitted_file_scope_scalar` | 0 (new) | 0 (new) | 7 | N/A (additive) |
| `file_scope_scalars` (`QCore.ScalarGlobalAndMemberAddr`) | `eval_null_guarded_member_addr` | 0 (new) | 0 (new) | 2 | N/A (additive) |
| **Total** | **11 tables** | **66** | **66** | **106** | **0** |

## Self-tests

- **Python (`scripts/tests/test_decision_vectors.py`):**
  1. `test_self_check_unenrolled_module_fails_closed`: injects synthetic `crates/qcore-c-gateway/src/unmigrated_new_rule.rs` declaring `const *_VECTORS` and proves `check_enrollment` fails naming the file and remediation.
  2. `test_self_check_stale_and_missing_and_orphan_lean_fail_closed`: proves `gen_decision_vectors.check_generated` fails closed on missing generated `.lean`, stale generated `.lean`, and orphaned `OrphanModuleVectors.lean`.
  3. `test_self_check_lean_435_reserved_names_rejected`: proves all 5 Lean 4.35 forbidden names (`given`, `requires`, `ensures`, `recall`, `monotonicity_by`) are rejected in table names, field names, vector IDs, and enum values.
  4. `test_self_check_duplicate_vector_id_and_empty_table_rejected`: proves duplicate vector IDs and empty vector tables raise `VectorSpecError`.
  5. `test_self_check_missing_audit_binding_fails_closed`: proves `validate_audit_bindings` rejects an audit file omitting `import QCore.Vectors.*` or `#print axioms QCore.Vectors.*`.
- **Rust (`crates/qcore-c-gateway/tests/unit/custody_free_copy.rs`):**
  1. `decision_vectors_harness_rejects_unknown_field`: proves `VectorFile::from_json` panics on unknown JSON fields (`#[serde(deny_unknown_fields)]`).
  2. `decision_vectors_harness_rejects_unexercised_table`: proves `VectorHarness::finish` panics if any table in a vector file is skipped.

## Gate table (measured tip `572a03c52`, base `97501e6b8`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 97501e6b8 --out .../private/gate` | 0 | 8 steps passed (`submodules`: 1 ok; `fmt`: ok; `clippy --all-targets`: ok; `lean`: 605 audits; `python`: 887 tests / 0 skipped; `rust-suite`: 743 units, 789 summaries, 10987 passed / 0 failed / 25 ignored; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 605 Lean audits passed (0 warnings under `-DwarningAsError=true`; `AuditAll.lean` standard axioms only) | `private/gate-slot/20261211T031021Z-2033448-lean.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- decision_vectors const_scalar_cursor_vectors scalar_global_and_member_addr_vectors` | 0 | 43 passed, 0 failed (includes all 7 new TA-3 unit/self-tests) | `private/gate-slot/20261211T031217Z-2065966-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy -p qcore-c-gateway --lib --profile test -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261211T031356Z-2077880-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261211T031406Z-2078233-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py crates/qcore-c-gateway/tests/support/decision_vectors.rs crates/qcore-c-gateway/tests/unit/custody_free_copy.rs` | 0 | `0 counted, 0 found` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `5 vector file(s), 5 generated Lean module(s)` | stdout |
| `python3 -m unittest scripts/tests/test_decision_vectors.py` | 0 | 9 tests, OK | stdout |

## Findings

- None. All 66 existing Rust and Lean vector rows across the 6 legacy tables matched 1:1 with 0 discrepancies.

## Files likely to conflict

- `proof/QCore.lean` (generated by `python3 scripts/gen_lean_roots.py`; resolve any merge conflict by rerunning `python3 scripts/gen_lean_roots.py`).
- `crates/qcore-c-gateway/src/lib.rs` (5-line `#[cfg(test)]` module declaration appended at end of file).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (generated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).

## Follow-ups

- **Card 5 (pilot parity retirement):** Delete the now-redundant hand-copied `*_VECTORS` tables in `borrowed_actual_decay_cast.rs`, `derived_null_premise_literal.rs`, and `custody_free_copy.rs` (and their inline Lean `def *Vectors` counterparts) and remove those 3 modules from `LEGACY_UNMIGRATED_VECTOR_MODULES` in `scripts/tests/test_decision_vectors.py`.
- **Opportunistic migration:** Remaining 105 legacy `*_VECTORS` modules stay in the frozen `LEGACY_UNMIGRATED_VECTOR_MODULES` allowlist and migrate opportunistically when touched.
