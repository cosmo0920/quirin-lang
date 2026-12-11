# TA-SEAV: Migrate `QCore.StatementExpressions.admissionVectors` to `decision-vectors/1`

**Card:** `TA-SEAV`  
**Branch:** `card/ta-se-admission`  
**Base:** `0253d0df8` (`main` `83982c4ef` + `TA-CG06MV` merged)  
**Measured tip:** `71ad1306f`  
**Scope:** Tests, test tooling, and Lean vector deduplication for `QCore.StatementExpressions.admissionVectors` / `statement_expression::ADMISSION_VECTORS` only (no production behaviour change, no verdict moves, no CI or push-policy change).

## Increment paragraph

**`TA-SEAV` (2026-12-11, base `0253d0df8`).** Migrated `QCore.StatementExpressions.admissionVectors` and `statement_expression::ADMISSION_VECTORS` (10 rows) from hand-copied Rust/Lean tuples and Lean text scraping to single-source `decision-vectors/1` ([report](../../reports/test-arch-se-admission-vectors/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Verified `call_style: "args"` with `lean_fn: "admit"` reproduces the exact 10-row `List (Bool × Bool × Bool × Bool × Bool × Bool × Bool)` type and `admission_vectors_hold` theorem statement with zero schema changes. Archived 0-diff baseline parity on `0253d0df8` in `docs/reports/test-arch-pilot-parity/README.md` Part F (`fd3863082`) before any deletion (hard invariant 3), then added `crates/qcore-c-gateway/tests/vectors/statement_expressions.vectors.json` (10 rows, stable IDs), generated `proof/QCore/Vectors/StatementExpressionsVectors.lean` and regenerated `proof/QCore.lean`, updated `proof/AuditStatementExpressions.lean` to `import QCore.Vectors.StatementExpressionsVectors` and `#print axioms QCore.Vectors.StatementExpressionsVectors.admission_vectors_hold`, deleted the hand-written Lean `admissionVectors`/`admission_vectors_hold` and `#[cfg(test)]` Rust `ADMISSION_VECTORS` (leaving production `POSITIONS` / `positionTable` intact), pointed `cg07_admission_table` at the JSON source, removed `crates/qcore-c-gateway/src/statement_expression.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES` (105 → 104), and added retired-Lean-table and retired-Rust-constant guards and self-tests in `scripts/tests/test_decision_vectors.py`. Lean audits unchanged at **627 before / 627 after** (`check_lean_audits.py` exit 0). Scoped card gate (`gate_scope.py --base 0253d0df8`, auto-selected full due to `src/statement_expression.rs`): 8 steps passed (`rust-suite`: 756 units, 802 summaries, 10997 passed / 0 failed / 25 ignored; `python`: 910 tests / 0 skipped; `lean`: 627 audits; `fmt`, `clippy`, `submodules`, both reevaluation probes exit 0); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 0 found`.

## Fit check

`proof/QCore/StatementExpressions.lean` defines:

- `def admit (positionOk hygienic automatic usesValue addressTaken lastIsValue : Bool) : Bool`
- `def admissionVectors : List (Bool × Bool × Bool × Bool × Bool × Bool × Bool)` (10 rows)
- `theorem admission_vectors_hold` checking `admit` on all 6 boolean inputs equals the 7th boolean output for every row via `by decide`.

In `decision-vectors/1`, `call_style: "args"` with `name: "admission"`, `lean_fn: "admit"`, `lean_output_type: "Bool"`, `output_kind: "bool"`, and 6 `bool` fields (`position_ok`, `hygienic`, `automatic`, `uses_value`, `address_taken`, `last_is_value`) generates the exact same `List (Bool × Bool × Bool × Bool × Bool × Bool × Bool)` definition `admissionVectors` and theorem `admission_vectors_hold : admissionVectors.all (fun (a0, a1, a2, a3, a4, a5, expected) => admit a0 a1 a2 a3 a4 a5 == expected) = true := by decide`. No schema extension was required, and no identifier touches Lean 4.35 reserved names.

`ADMISSION_VECTORS` in `crates/qcore-c-gateway/src/statement_expression.rs` was `#[cfg(test)]` and referenced only by `crates/qcore-c-gateway/tests/unit/statement_expression.rs`, so it was deleted. `POSITIONS` is production data used by `position_admitted` (and does not match `const *_VECTORS`), so it remains untouched and `crates/qcore-c-gateway/src/statement_expression.rs` was cleanly removed from `LEGACY_UNMIGRATED_VECTOR_MODULES`.

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Archived Part F baseline parity on `0253d0df8` (commit `fd3863082`, prior to any deletion): 10 `admissionVectors` rows, Lean row, Rust row, Rust `admit(...)` result, 0 diffs. |
| `crates/qcore-c-gateway/tests/vectors/statement_expressions.vectors.json` | Single-source canonical JSON table (`admission`, 10 rows, `call_style: "args"`, `lean_fn: "admit"`) matching the retired Lean/Rust rows byte-for-byte with stable IDs. |
| `proof/QCore/Vectors/StatementExpressionsVectors.lean` | Generated standalone Lean module defining `admissionVectors` and `theorem admission_vectors_hold := by decide`. |
| `proof/QCore.lean` | Regenerated via `python3 scripts/gen_lean_roots.py` to import `QCore.Vectors.StatementExpressionsVectors`. |
| `proof/AuditStatementExpressions.lean` | Added `import QCore.Vectors.StatementExpressionsVectors` and replaced `#print axioms QCore.StatementExpressions.admission_vectors_hold` with `#print axioms QCore.Vectors.StatementExpressionsVectors.admission_vectors_hold`; all other audit lines preserved. |
| `proof/QCore/StatementExpressions.lean` | Deleted hand-written `def admissionVectors` and `theorem admission_vectors_hold`; updated module doc comment to reference `statement_expressions.vectors.json` / `QCore.Vectors.StatementExpressionsVectors`. |
| `crates/qcore-c-gateway/src/statement_expression.rs` | Deleted test-only `#[cfg(test)] pub(crate) const ADMISSION_VECTORS`. Production `POSITIONS` and `position_admitted` left unchanged. |
| `crates/qcore-c-gateway/tests/unit/statement_expression.rs` | Pointed `cg07_admission_table` at `statement_expressions.vectors.json` via `crate::decision_vectors` (`assert_eq!(results.len(), 10)` + `harness.finish()`); removed `admissionVectors` Lean-text scraping and unused `booleans` helper while keeping `positionTable` = `POSITIONS` checks intact. |
| `scripts/tests/test_decision_vectors.py` | Removed `crates/qcore-c-gateway/src/statement_expression.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES` (105 → 104), added it to the retired-Rust-module guard (`test_retired_pilots_stay_gone`), added `("admissionVectors",)` for `proof/QCore/StatementExpressions.lean` to `RETIRED_LEAN_VECTOR_TABLES`, and added two fail-closed reappearance self-tests. |

## Parity evidence

Full side-by-side parity was verified on base `0253d0df8` and committed in `docs/reports/test-arch-pilot-parity/README.md` Part F (`fd3863082`) before the deletion commit (`71ad1306f`):

- **Rows:** 10 before (`proof/QCore/StatementExpressions.lean::admissionVectors` and `crates/qcore-c-gateway/src/statement_expression.rs::ADMISSION_VECTORS`) / 10 after (`crates/qcore-c-gateway/tests/vectors/statement_expressions.vectors.json` + `proof/QCore/Vectors/StatementExpressionsVectors.lean`), 0 diffs.
- **Verdict locks:** Unchanged (`gateway_verdicts.py check --base 0253d0df8` exit 0: `6 lock(s), 309 top-level gateway test(s)`).
- **Lean audits:** **627 before / 627 after** (`check_lean_audits.py` exit 0 in both runs; 0 warnings under `-DwarningAsError=true`; `AuditStatementExpressions.lean` checks `#print axioms QCore.Vectors.StatementExpressionsVectors.admission_vectors_hold`).

## Self-tests

- `scripts/tests/test_decision_vectors.py::test_retired_lean_tables_stay_gone` + `test_self_check_retired_statement_expressions_lean_table_fails_closed`: verifies tracked `proof/QCore/StatementExpressions.lean` does not contain `def admissionVectors`, and proves `check_retired_lean_tables` fails closed naming `admissionVectors` and `StatementExpressions.lean` if it reappears.
- `scripts/tests/test_decision_vectors.py::test_retired_pilots_stay_gone` + `test_self_check_retired_statement_expression_rust_constant_fails_closed`: verifies `crates/qcore-c-gateway/src/statement_expression.rs` is neither in `LEGACY_UNMIGRATED_VECTOR_MODULES` nor declaring `const *_VECTORS`, proves `HAND_COPIED_VECTORS_RE` matches `pub(crate) const ADMISSION_VECTORS`, and proves `check_enrollment` fails closed naming `crates/qcore-c-gateway/src/statement_expression.rs` if it reappears.

## Findings

None. All 10 `admissionVectors` rows matched between Lean, Rust, and `admit(...)` with 0 discrepancies.

## Gate table (measured tip `71ad1306f`, base `0253d0df8`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline `statement_expression` unit tests (`cargo test --lib -p qcore-c-gateway -- statement_expression` on `0253d0df8`) | 0 | 6 passed, 0 failed | `private/gate-slot/20261211T143724Z-1595381-build.json` |
| Baseline Lean audits (`check_lean_audits.py` on `0253d0df8`) | 0 | **627 Lean audits passed** | `private/gate-slot/20261211T143839Z-1633063-lean.json` |
| Migrated `statement_expression` unit tests (`cargo test --lib -p qcore-c-gateway -- statement_expression`) | 0 | 6 passed, 0 failed | `private/gate-slot/20261211T144404Z-1844124-build.json` |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 0253d0df8 --out .../private/gate` on `71ad1306f`) | 0 | **8 steps passed** (`mode: full` auto-selected because diff touches `src/statement_expression.rs`; `submodules`: 1 ok; `fmt`: ok; `clippy`: ok; `lean`: **627 audits**; `python`: **910 tests / 0 skipped**; `rust-suite`: **756 units, 802 summaries, 10997 passed / 0 failed / 25 ignored / 152 filtered**; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/lean.json` |
| Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T152723Z-2358507-build.json` |
| LLP64 fixture scan (`llp64_fixture_scan.py crates/qcore-c-gateway/tests/unit/statement_expression.rs`) | 0 | `0 counted, 0 found` | stdout |
| `python3 scripts/gateway_verdicts.py check --base 0253d0df8` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=0253d0df8)` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `7 vector file(s), 7 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 15 tests, OK | stdout |

## Files likely to conflict

- `proof/QCore.lean` (generated by `python3 scripts/gen_lean_roots.py`; resolve any conflict by rerunning the generator).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- `docs/reports/test-arch-pilot-parity/README.md` (appended Part F at the end; parallel card `TA-VCV` also appends here).
- `scripts/tests/test_decision_vectors.py` (parallel card `TA-VCV` also appends to `RETIRED_LEAN_VECTOR_TABLES`, `test_retired_pilots_stay_gone`, and self-tests, and removes its own entry from `LEGACY_UNMIGRATED_VECTOR_MODULES`).

## Follow-ups

1. **`positionTable` = `POSITIONS`** in `proof/QCore/StatementExpressions.lean` / `crates/qcore-c-gateway/src/statement_expression.rs`: `POSITIONS` is production data read by `position_admitted`, so it remains bound in `cg07_lean_vectors_match` and is out of scope for `TA-SEAV`.
2. **`lifetimeVectors`** in `proof/QCore/StatementExpressions.lean` (bound in `elaboration::tests::cg07_lifetime_vectors_match_commutes`): out of scope for `TA-SEAV`; migrate in a follow-up card.
3. **Same-named `admissionVectors` tables in other modules** (`QCore.ValueConnectives.admissionVectors` is `TA-VCV`'s; `QCore.CellProtocolCloseActual.admissionVectors` is a separate module): out of scope for `TA-SEAV`.
