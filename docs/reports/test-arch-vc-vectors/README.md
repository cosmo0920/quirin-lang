# TA-VCV: Migrate the remaining `QCore.ValueConnectives` vector tables to `decision-vectors/1`

**Card:** `TA-VCV` (TA-CG06MV follow-ups)  
**Branch:** `card/ta-vc-vectors`  
**Base:** `0253d0df8` (`main` `83982c4ef` + `TA-CG06MV`)  
**Measured tip:** `8db7cf65b`  
**Scope:** Tests, test tooling, and Lean vector deduplication for the six remaining tables in `QCore.ValueConnectives` (`admissionVectors`, `composedVectors`, `footprintVectors`, `regionVectors`, `exclusiveVectors`, `controlVectors`) only (no production behaviour change, no verdict moves, no CI or push-policy change).

## Increment paragraph

**`TA-VCV` (2026-12-11, base `0253d0df8`).** Migrated the six remaining vector tables in `QCore.ValueConnectives` (`admissionVectors`, `composedVectors`, `footprintVectors`, `regionVectors`, `exclusiveVectors`, `controlVectors`; 39 rows total) to single-source `crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` and generated `proof/QCore/Vectors/ValueConnectivesVectors.lean` ([report](../../reports/test-arch-vc-vectors/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Extended `decision-vectors/1` backward-compatibly (`scripts/gen_decision_vectors.py`, `crates/qcore-c-gateway/tests/support/decision_vectors.rs`, `scripts/tests/test_decision_vectors.py`) with `lean_kind: "option_bool"` (`null` → `none`, `bool` → `some true`/`some false`, fail-closed on any other value), optional table `expected_count` (validated fail-closed in Python and Rust, emitting `theorem <name>_vectors_count : <camel>Vectors.length = <N> := by decide` and requiring `#print axioms` in `Audit*.lean`), and `VectorFile::assert_table` / `VectorRow::opt_bool` / `VectorRow::expected_nat` for multi-consumer vector files. Archived 0-diff baseline parity on `0253d0df8` in `docs/reports/test-arch-pilot-parity/README.md` Part E (`6bfd3c5bb`) before any deletion (hard invariant 3), then added all 6 tables (39 rows; 44 rows total including `merge`) to `value_connectives.vectors.json`, regenerated `proof/QCore/Vectors/ValueConnectivesVectors.lean` and `proof/QCore.lean`, updated `proof/AuditValueConnectives.lean` to `#print axioms` the generated `admission_vectors_hold`, `composed_vectors_hold`, `footprint_vectors_count`, and data defs (`footprintVectors`, `regionVectors`, `exclusiveVectors`, `controlVectors`, alongside `mergeVectors`), deleted the hand-written Lean tables/theorems from `proof/QCore/ValueConnectives.lean` and the test-only `ADMISSION_VECTORS`, `COMPOSED_VECTORS`, `ComposedVector`, and `FOOTPRINT_VECTORS` constants from `src/value_connective.rs` and `src/connective_footprints.rs`, pointed `tests/unit/value_connective.rs`, `tests/unit/connective_footprints.rs`, `tests/unit/elaboration.rs`, and `tests/cg06_value_connectives.rs` at the JSON (keeping `transparent` = `TRANSPARENT` and all 6 verdict locks byte-identical), shrunk `LEGACY_UNMIGRATED_VECTOR_MODULES` from 105 to 103, and extended `RETIRED_LEAN_VECTOR_TABLES` and `RETIRED_RUST_VECTOR_MODULES` with fail-closed self-tests. Lean audits unchanged at **627 before / 627 after** (`check_lean_audits.py` exit 0). Scoped card gate (`gate_scope.py --base 0253d0df8` on `8db7cf65b`): 8 steps passed (`rust-suite`: 756 units, 802 summaries, 10999 passed / 0 failed / 25 ignored / 152 filtered; `python`: 910 tests / 0 skipped; `lean`: 2 scoped audits; `fmt`, `clippy --all-targets`, `submodules`, both reevaluation probes exit 0); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 8 found`.

## Fit check and schema decisions

| Table | Representation in `value_connectives.vectors.json` | Generated Lean in `QCore.Vectors.ValueConnectivesVectors` | Strength vs hand-written |
|---|---|---|---|
| `admissionVectors` (8 rows) | `call_style: "args"`, `lean_fn: "admit"`, fields `(bool, bool, bool, option_bool) -> bool` | `def admissionVectors` + `theorem admission_vectors_hold` | Identical statement over `admit` and all 8 rows |
| `composedVectors` (10 rows) | `call_style: "args"`, `lean_fn: "admitComposed"`, fields `(bool, bool, bool, option_bool, option_bool) -> bool` | `def composedVectors` + `theorem composed_vectors_hold` | Identical statement over `admitComposed` and all 10 rows |
| `footprintVectors` (8 rows) | `call_style: "data"`, `expected_count: 8`, fields `(string) -> bool` | `def footprintVectors` + `theorem footprint_vectors_count : footprintVectors.length = 8 := by decide` | Identical count theorem plus `#print axioms` on `footprintVectors` and `footprint_vectors_count` |
| `regionVectors` (5 rows) | `call_style: "data"`, fields `(string, string, nat, nat) -> nat` | `def regionVectors : List (String × String × Nat × Nat × Nat)` | Identical tuple shape plus `#print axioms` on `regionVectors` |
| `exclusiveVectors` (4 rows) | `call_style: "data"`, fields `(string) -> bool` | `def exclusiveVectors : List (String × Bool)` | Identical tuple shape plus `#print axioms` on `exclusiveVectors` |
| `controlVectors` (4 rows) | `call_style: "data"`, fields `(string, string) -> bool` | `def controlVectors : List (String × String × Bool)` | Identical tuple shape plus `#print axioms` on `controlVectors` |

Backward-compatible extensions to `decision-vectors/1`:

- `lean_kind: "option_bool"`: JSON `null` → `none`, `true` → `some true`, `false` → `some false`; any other JSON value fails closed (`VectorSpecError` in Python; panic in Rust `VectorRow::opt_bool`).
- Optional `expected_count` (positive integer) on a table: validated fail-closed against `len(vectors)` in Python and Rust, emits `theorem <name>_vectors_count : <camel>Vectors.length = <N> := by decide`, and requires `#print axioms QCore.Vectors.<Mod>Vectors.<name>_vectors_count` in `proof/<lean_audit>`.
- `VectorFile::assert_table` and `VectorRow::expected_nat` in `crates/qcore-c-gateway/tests/support/decision_vectors.rs` so multi-consumer vector files can be exercised across separate test modules without disabling `VectorHarness::finish` for single-consumer files.

None of `ADMISSION_VECTORS`, `COMPOSED_VECTORS`, or `FOOTPRINT_VECTORS` was used by production code (all three were `#[cfg(test)]`), so all three were deleted cleanly. `TRANSPARENT` / `transparent` is not a vector table and remains bound in `tests/unit/value_connective.rs`.

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Archived Part E baseline parity on `0253d0df8` (commit `6bfd3c5bb`, prior to any deletion): 6 tables, 39 rows, Lean and Rust results, 0 diffs. |
| `scripts/gen_decision_vectors.py` | Added backward-compatible `lean_kind: "option_bool"` and optional table `expected_count` validation + `<name>_vectors_count` theorem emission. |
| `crates/qcore-c-gateway/tests/support/decision_vectors.rs` | Added `expected_count` validation, `option_bool` support, `VectorRow::opt_bool`, `VectorRow::expected_nat`, and `VectorFile::assert_table`. |
| `crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` | Added the 6 tables (`admission`, `composed`, `footprint`, `region`, `exclusive`, `control`; 39 new rows, 44 total including `merge`) byte-for-byte matching the retired tables. |
| `proof/QCore/Vectors/ValueConnectivesVectors.lean` | Regenerated standalone Lean module carrying all 7 `def ...Vectors`, `admission_vectors_hold`, `composed_vectors_hold`, and `footprint_vectors_count`. |
| `proof/AuditValueConnectives.lean` | Updated `#print axioms` to check generated `admission_vectors_hold`, `composed_vectors_hold`, `footprint_vectors_count`, and all 5 data defs (`mergeVectors`, `footprintVectors`, `regionVectors`, `exclusiveVectors`, `controlVectors`). |
| `proof/QCore/ValueConnectives.lean` | Deleted the 6 hand-written vector tables and their 3 hand-written theorems; updated doc comments to reference `value_connectives.vectors.json` and `QCore.Vectors.ValueConnectivesVectors`. |
| `crates/qcore-c-gateway/src/value_connective.rs` | Deleted test-only `ADMISSION_VECTORS`, `COMPOSED_VECTORS`, and `ComposedVector`; updated doc comment. |
| `crates/qcore-c-gateway/src/connective_footprints.rs` | Deleted test-only `FOOTPRINT_VECTORS`. |
| `crates/qcore-c-gateway/tests/unit/value_connective.rs` | Replaced Lean-text scraping and constant loops with `value_connectives.vectors.json` (`admission`, `composed`), retained `transparent` = `TRANSPARENT`, verified the 7-table inventory, and added Rust fail-closed self-tests for `expected_count` and `option_bool`. |
| `crates/qcore-c-gateway/tests/unit/connective_footprints.rs` | Replaced `FOOTPRINT_VECTORS` and Lean-text scraping with `value_connectives.vectors.json` (`footprint`, `expected_count == Some(8)`). |
| `crates/qcore-c-gateway/tests/unit/elaboration.rs` | Replaced Lean-text scraping for `controlVectors`, `regionVectors`, and `exclusiveVectors` with `value_connectives.vectors.json`. |
| `crates/qcore-c-gateway/tests/cg06_value_connectives.rs` | Switched `lean_merge_vectors_run_through_route_g` from `harness.finish()` to `file.assert_table("merge", ...)` for multi-consumer compatibility (`results.len() == 5`, `session.len() == 54` unchanged). |
| `scripts/tests/test_decision_vectors.py` | Enforced `#print axioms ..._vectors_count` when `expected_count` is set, removed `value_connective.rs` and `connective_footprints.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES` (105 → 103), extended `RETIRED_LEAN_VECTOR_TABLES` (all 7 tables) and `RETIRED_RUST_VECTOR_MODULES` (5 modules), and added fail-closed self-tests. |

## Parity evidence

Full side-by-side parity was verified on base `0253d0df8` and committed in `docs/reports/test-arch-pilot-parity/README.md` Part E (`6bfd3c5bb`) before the deletion commit (`8db7cf65b`):

- **Rows:** 39 before (`proof/QCore/ValueConnectives.lean` + Rust constants/scrapers) / 39 after (`crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` + `proof/QCore/Vectors/ValueConnectivesVectors.lean`), 0 diffs.
- **Verdict locks:** `git diff 0253d0df8..8db7cf65b -- crates/qcore-c-gateway/tests/locks/` is empty; `python3 scripts/gateway_verdicts.py check --base 0253d0df8` exits 0 (`6 lock(s), 309 top-level gateway test(s)`).
- **Lean audits:** **627 before / 627 after** (`check_lean_audits.py` exit 0 in both runs; 0 warnings under `-DwarningAsError=true`; `AuditValueConnectives.lean` audits all 3 generated theorems and all 5 generated data defs).

## Self-tests

- `scripts/tests/test_decision_vectors.py::test_retired_lean_tables_stay_gone` & `test_self_check_retired_lean_table_reappearance_fails_closed`: verifies all 7 retired tables in `proof/QCore/ValueConnectives.lean` stay absent and proves `check_retired_lean_tables` fails closed naming each table and file if any reappears.
- `scripts/tests/test_decision_vectors.py::test_retired_pilots_stay_gone` & `test_self_check_retired_rust_module_reappearance_fails_closed`: verifies all 5 retired Rust modules (`borrowed_actual_decay_cast.rs`, `connective_footprints.rs`, `custody_free_copy.rs`, `derived_null_premise_literal.rs`, `value_connective.rs`) neither declare `const *_VECTORS` nor appear in `LEGACY_UNMIGRATED_VECTOR_MODULES`, and proves `check_retired_rust_modules` fails closed on both drifts.
- `scripts/tests/test_decision_vectors.py::test_self_check_option_bool_and_expected_count`: proves `option_bool` renders `none`/`some true`/`some false` and rejects non-bool/non-null, proves `expected_count` emits `theorem ..._vectors_count` and rejects mismatched/zero/negative/bool counts, and proves `validate_audit_bindings` fails closed when `#print axioms ..._vectors_count` is omitted from `Audit*.lean`.
- `crates/qcore-c-gateway/tests/unit/value_connective.rs::decision_vectors_rejects_expected_count_mismatch` & `decision_vectors_rejects_invalid_option_bool`: Rust-side fail-closed panic self-tests on count mismatch and invalid `option_bool` payloads.

## Findings

None. All 39 rows across the 6 migrated tables reproduced their Lean and Rust decisions with 0 discrepancies.

## Gate table (measured tip `8db7cf65b`, base `0253d0df8`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline unit tests (`cargo test --lib -p qcore-c-gateway -- value_connective connective_footprints cg06_region_vectors_match_the_elaborator` on `0253d0df8`) | 0 | 10 passed, 0 failed | `private/gate-slot/20261211T143143Z-1569507-build.json` |
| Baseline Lean audits (`check_lean_audits.py` on `0253d0df8`) | 0 | **627 Lean audits passed** | `private/gate-slot/20261211T143245Z-1571815-lean.json` |
| Migrated unit tests (`cargo test --lib -p qcore-c-gateway -- value_connective connective_footprints cg06_region_vectors_match_the_elaborator decision_vectors`) | 0 | 53 passed, 0 failed | `private/gate-slot/20261211T143812Z-1624685-build.json` |
| Migrated `cg06_value_connectives` (`cargo test -p qcore-c-gateway --test cg06_value_connectives`) | 0 | 3 passed, 0 failed | `private/gate-slot/20261211T143841Z-1635871-build.json` |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 0253d0df8 --out .../private/gate` on `8db7cf65b`) | 0 | **8 steps passed** (`submodules`: 1 ok; `fmt`: ok; `clippy --all-targets`: ok; `lean`: 2 scoped audits; `python`: **910 tests / 0 skipped**; `rust-suite`: **756 units, 802 summaries, 10999 passed / 0 failed / 25 ignored / 152 filtered**; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/lean.json` |
| Post-migration Lean audits (`check_lean_audits.py` on `8db7cf65b`) | 0 | **627 Lean audits passed** (0 change) | `private/gate-slot/20261211T145003Z-1864122-lean.json` |
| Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test --test cg06_value_connectives -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T145039Z-1873877-build.json` |
| LLP64 fixture scan (`llp64_fixture_scan.py` on all 5 changed Rust test files) | 0 | `0 counted, 8 found` | stdout |
| `python3 scripts/gateway_verdicts.py check --base 0253d0df8` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=0253d0df8)` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `6 vector file(s), 6 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 15 tests, OK | stdout |

## Files likely to conflict

- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- `docs/reports/test-arch-pilot-parity/README.md` (appended Part E at the end).
- `scripts/tests/test_decision_vectors.py` (if another card also migrates a vector module and shrinks `LEGACY_UNMIGRATED_VECTOR_MODULES` or extends `RETIRED_*`).
- `scripts/gen_decision_vectors.py` and `crates/qcore-c-gateway/tests/support/decision_vectors.rs` (if another card extends `decision-vectors/1`).

## Follow-ups

Out-of-scope same-named tables in other Lean modules (untouched by this card):

1. `QCore.StatementExpressions.admissionVectors` (`crates/qcore-c-gateway/src/statement_expression.rs`, `tests/unit/statement_expression.rs`).
2. `QCore.CellProtocolCloseActual.admissionVectors` (`crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`).
3. `QCore.ElaboratorCallFootprints.footprintVectors` (`crates/qcore-c-gateway/tests/unit/elaborator_call_footprints.rs`).
