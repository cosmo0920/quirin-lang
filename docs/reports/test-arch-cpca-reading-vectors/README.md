# TA-CPCA-READING: Migrate `QCore.CellProtocolCloseActual.readingVectors` to `decision-vectors/1`

**Card:** `TA-CPCA-READING`  
**Branch:** `card/ta-cpca-reading`  
**Base:** `05c74f310` (`main`)  
**Measured tip:** `63afd40c1`  
**Discharges:** `TA-CPCA-READING-VECTORS`  
**Scope:** Tests, test tooling, and Lean vector deduplication for `QCore.CellProtocolCloseActual.readingVectors` / `rule-38-descriptor-cells::close_actual::READING_VECTORS` only (no production behaviour change, no verdict moves, no CI or push-policy change).

## Increment paragraph

**`TA-CPCA-READING` (2026-12-12, base `05c74f310`).** Migrated `QCore.CellProtocolCloseActual.readingVectors` (`proof/QCore/CellProtocolCloseActual.lean`) and `rule-38-descriptor-cells::close_actual::READING_VECTORS` (10 rows: 2 `fact` values × 5 `Cell` states) to single-source `decision-vectors/1`, discharging `TA-CPCA-READING-VECTORS` ([report](../../reports/test-arch-cpca-reading-vectors/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Extended `decision-vectors/1` additively with a general fail-closed parameterized constructor (`ctor`) kind (tagged string `"stale"` or `{"ctor": "refused", "args": ["doubleRelease"]}`, supporting nested constructors, optional `output_ctor_arities`/`ctor_arities`, cross-row arity consistency, Lean 4.35 forbidden-name checks, and unknown-key/non-identifier rejection) in `scripts/gen_decision_vectors.py` and `crates/qcore-c-gateway/tests/support/decision_vectors.rs`, leaving all existing generated Lean modules byte-identical (`gen_decision_vectors.py --check`: 9 vector files, 9 Lean modules). Added a second `reading` table (`call_style: "args"`, `output_kind: "ctor"`, `expected_count: 10`) to the existing `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` (no second file needed because `decision-vectors/1` supports multiple tables with distinct signatures in one file), generated `readingVectors`, `reading_vectors_hold`, and `reading_vectors_count` in `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean`, and wired the Rust check into `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` through the shared `decision_vectors` harness (`harness.finish()` exercises both `admission` and `reading`). Archived 0-diff side-by-side parity on `05c74f310` in `docs/reports/test-arch-pilot-parity/README.md` Part I (`68a339955`) before deleting the legacy copies (`63afd40c1`, hard invariant 3): deleted Lean `readingVectors`/`reading_vectors_hold` from `proof/QCore/CellProtocolCloseActual.lean`, updated `proof/AuditCellProtocolCloseActual.lean` to audit `CellProtocolCloseActualVectors.reading_vectors_hold` and `reading_vectors_count`, deleted `pub const READING_VECTORS` and `reading_vectors_hold` from `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` (keeping `the_admission_set_is_exactly_the_stated_one`, `the_cell_view_is_total`, and `only_a_live_cell_is_staled`), removed `close_actual.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES` (**102 → 101**), added it to `RETIRED_RUST_VECTOR_MODULES`, and added `readingVectors`/`READING_VECTORS` to `RETIRED_LEAN_VECTOR_TABLES`/`RETIRED_RUST_VECTOR_CONSTANTS` with fail-closed self-tests in `scripts/tests/test_decision_vectors.py`. Net code + parity diff: **+917 lines** (`+1013 / -96`; rule crate `src/` **-23 lines**, hand-written Lean **-20 lines**). Lean audits unchanged at **631 before / 631 after** (`check_lean_audits.py` exit 0). Scoped card gate (`gate_scope.py --base 05c74f310` on `63afd40c1`): 9 steps passed (`rust-suite`: 607 units, 635 summaries, 8495 passed / 0 failed / 21 ignored; `python`: 918 tests / 0 skipped; `lean`: 1 scoped audit; `fmt`, `clippy`, `clippy-quirin-audit-plugin-measure`, `submodules`, both reevaluation probes exit 0); `rule-38-descriptor-cells` unit tests 28 passed / 0 failed; `qcore-c-gateway::rule_hosts::tests` 16 passed / 0 failed; `x86_64-pc-windows-msvc` Clippy exit 0 for both `rule-38-descriptor-cells` and `qcore-c-gateway --lib --profile test`; LLP64 scan `0 counted, 0 found`.

## Design decisions

1. **General `ctor` kind (additive schema extension).** Both `ALLOWED_FIELD_KINDS` and `ALLOWED_OUTPUT_KINDS` in `scripts/gen_decision_vectors.py` (and `VectorFile::from_json` in `crates/qcore-c-gateway/tests/support/decision_vectors.rs`) now accept `"ctor"`. A `ctor` value is either an identifier string `"stale"` (0-arg constructor, rendered `.stale`) or `{"ctor": "refused", "args": ["doubleRelease"]}` (rendered `.refused .doubleRelease`, parenthesized when nested, e.g. `(.inner true .leaf)`). Optional `output_ctor_arities` (on tables) and `ctor_arities` (on fields) declare exact allowed constructor names and arities; even without declared arities, cross-row arity consistency is enforced at every path including nested constructors. All 9 existing vector files generate byte-identical Lean before adding the `reading` table.
2. **Single vector file (`cell_protocol_close_actual.vectors.json`).** `decision-vectors/1` allows multiple tables with distinct `call_style`, `fields`, and `output_kind` in one file, so `reading` was added as a second table in `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` rather than creating a second file.
3. **Rule-crate layering preserved.** Following `TA-CPCA-READER`, the Rust vector check runs in `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` through `crate::decision_vectors`, keeping `rule-38-descriptor-cells/Cargo.toml`, `Cargo.lock`, `providers/Cargo.lock`, and `compiler/tests/workspace_layering.rs` untouched.

## What changed

| File | Net lines | Role |
|---|---:|---|
| `scripts/gen_decision_vectors.py` | `+156 / -3` | Added `"ctor"` to `ALLOWED_FIELD_KINDS` and `ALLOWED_OUTPUT_KINDS`, `validate_ctor_arities`, `format_lean_ctor` (nested ctors, arity checking, unknown-key/non-identifier/Lean-4.35-keyword rejection), and optional `output_ctor_arities` / `ctor_arities` validation. |
| `crates/qcore-c-gateway/tests/support/decision_vectors.rs` | `+290 / -1` | Added `CtorValue`, `VectorRow::ctor`, `VectorRow::expected_ctor`, `output_ctor_arities` / `ctor_arities`, and fail-closed `validate_ctor_value` / `parse_ctor_value` in `VectorFile::from_json`. |
| `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` | `+127 / -0` | Added the 10-row `reading` table (`call_style: "args"`, `output_kind: "ctor"`, `expected_count: 10`, `output_ctor_arities: {"gate": 0, "refused": 1, "stale": 0}`). |
| `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean` | `+19 / -0` | Regenerated via `gen_decision_vectors.py`: added `readingVectors`, `reading_vectors_hold`, and `reading_vectors_count`. |
| `proof/QCore/CellProtocolCloseActual.lean` | `+3 / -23` | Deleted hand-written `readingVectors` and `reading_vectors_hold`; updated module doc comment; kept all non-vector theorems. |
| `proof/AuditCellProtocolCloseActual.lean` | `+2 / -1` | Replaced `#print axioms QCore.CellProtocolCloseActual.reading_vectors_hold` with `#print axioms QCore.Vectors.CellProtocolCloseActualVectors.reading_vectors_hold` and `#print axioms QCore.Vectors.CellProtocolCloseActualVectors.reading_vectors_count`; kept all other audit lines. |
| `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` | `+4 / -26` | Deleted `pub const READING_VECTORS` and `tests::reading_vectors_hold`; updated comments; kept `the_admission_set_is_exactly_the_stated_one`, `the_cell_view_is_total`, and `only_a_live_cell_is_staled`. |
| `crates/gateway-rules/rule-38-descriptor-cells/src/lib.rs` | `+1 / -2` | Updated module doc comment to drop deleted `close_actual::READING_VECTORS`. |
| `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` | `+181 / -14` | Extended `check_cpca_vectors` to exercise both `admission` and `reading` tables through `harness.assert_table` + `harness.finish()`, plus 5 new Rust self-tests (reading JSON drift, unknown ctor key, wrong ctor arity, non-identifier ctor, nested/field ctor accessors). |
| `scripts/tests/test_decision_vectors.py` | `+201 / -26` | Added `test_self_check_ctor_kind_and_failure_modes`; removed `close_actual.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES` (102 → 101); added `close_actual.rs` to `RETIRED_RUST_VECTOR_MODULES`; added `readingVectors` to `RETIRED_LEAN_VECTOR_TABLES` and `READING_VECTORS` to `RETIRED_RUST_VECTOR_CONSTANTS`; extended `test_self_check_retired_cpca_reappearance_fails_closed`. |
| `docs/reports/test-arch-pilot-parity/README.md` | `+29 / -0` | Appended Part I (`68a339955`, committed before any deletion): 10-row side-by-side parity inventory and baseline commands (0 diffs). |

**Total code + parity diff (`05c74f310..63afd40c1`):** **+917 net lines** (`+1013 / -96`).

## Parity evidence

Full side-by-side parity was executed on base `05c74f310` and committed in `docs/reports/test-arch-pilot-parity/README.md` Part I (`68a339955`) prior to the deletion commit (`63afd40c1`):

- **Rows:** 10 before (`proof/QCore/CellProtocolCloseActual.lean::readingVectors` and `close_actual::READING_VECTORS`) / 10 after (`cell_protocol_close_actual.vectors.json::reading` + `CellProtocolCloseActualVectors.readingVectors`), 0 diffs.
- **Lean audits:** **631 before / 631 after** (`check_lean_audits.py` exit 0 in both runs; 0 warnings; `AuditCellProtocolCloseActual.lean` audits both `reading_vectors_hold` and `reading_vectors_count`).
- **Existing generated Lean modules:** Byte-identical (`gen_decision_vectors.py --check` exit 0 before and after adding the `reading` table).
- **Verdicts / locks:** No verdict, lock, or vector value moved (`git diff 05c74f310..63afd40c1 -- crates/qcore-c-gateway/tests/locks/` empty).

## Self-tests

- **Python (`scripts/tests/test_decision_vectors.py`):**
  1. `test_self_check_ctor_kind_and_failure_modes`: verifies rendering of 0-arg string/object ctors, negative ints, bools, and nested ctors as both field and output kinds, and proves fail-closed `VectorSpecError` on unknown ctor keys, missing `args`, wrong arity against `output_ctor_arities` and field `ctor_arities`, undeclared constructors, cross-row arity mismatch (top-level and nested), non-identifier names, Lean 4.35 forbidden names (`given`), unsupported arg types (`None`, `1.5`, `["x"]`), and `output_ctor_arities` on non-`ctor` kinds.
  2. `test_self_check_retired_cpca_reappearance_fails_closed`: proves fail-closed rejection if `admissionVectors` or `readingVectors` reappears in `CellProtocolCloseActual.lean`, if `ADMISSION_VECTORS` or `READING_VECTORS` reappears in `close_actual.rs`, or if `close_actual.rs` re-declares `const *_VECTORS` (asserting `len(LEGACY_UNMIGRATED_VECTOR_MODULES) == 101`).
- **Rust (`crates/qcore-c-gateway/tests/unit/rule_hosts.rs`):**
  1. `cell_protocol_close_actual_reading_vectors_rejects_json_drift`: mutates `"doubleRelease"` to `"undecided"` and proves `VectorHarness::assert_table` panics with `decision vector mismatch`.
  2. `cell_protocol_close_actual_reading_vectors_rejects_unknown_ctor_key`: injects `"extra": 1` into a `ctor` object and proves `VectorFile::from_json` panics with `unknown ctor key`.
  3. `cell_protocol_close_actual_reading_vectors_rejects_wrong_ctor_arity`: empties `"args"` on `"refused"` and proves `VectorFile::from_json` panics with `expects 1 arg(s), got 0`.
  4. `cell_protocol_close_actual_reading_vectors_rejects_non_identifier_ctor`: replaces `"doubleRelease"` with `"123bad"` and proves `VectorFile::from_json` panics with `not a valid Lean identifier`.
  5. `decision_vectors_ctor_nested_and_field_accessors_work`: exercises `row.ctor(...)`, `expected_ctor()`, `arg_ctor(...)`, `arg_bool(...)`, `arg_int(...)`, and `arg_str(...)` on nested constructors in both input and expected positions.

## Findings

None. All 10 rows of `QCore.CellProtocolCloseActual.readingVectors` and `close_actual::READING_VECTORS` matched 1:1 with 0 discrepancies.

## Gate table (measured tip `63afd40c1`, base `05c74f310`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline `rule-38-descriptor-cells` (`cargo test -p rule-38-descriptor-cells` on `05c74f310`) | 0 | 29 passed, 0 failed | `private/gate-slot/20261212T050226Z-90759-build.json` |
| Baseline Lean audits (`check_lean_audits.py` on `05c74f310`) | 0 | **631 Lean audits passed** | `private/gate-slot/20261212T050243Z-91744-lean.json` |
| Post-deletion `rule-38-descriptor-cells` (`cargo test -p rule-38-descriptor-cells`) | 0 | 28 passed, 0 failed (`reading_vectors_hold` moved to gateway) | `private/gate-slot/20261212T051042Z-117554-build.json` |
| Post-deletion `qcore-c-gateway` `rule_hosts` (`cargo test --lib -p qcore-c-gateway -- rule_hosts::tests`) | 0 | 16 passed, 0 failed (11 existing + 5 new) | `private/gate-slot/20261212T051047Z-117832-build.json` |
| Windows-target Clippy `rule-38-descriptor-cells` (`cargo clippy --target x86_64-pc-windows-msvc -p rule-38-descriptor-cells --all-targets -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261212T051059Z-118253-build.json` |
| Windows-target Clippy `qcore-c-gateway` (initial probe before fixing 3 Clippy lints in `decision_vectors.rs`) | 101 | 2 `type_complexity` + 1 `collapsible_if` fixed | `private/gate-slot/20261212T051110Z-118600-build.json` |
| Windows-target Clippy `qcore-c-gateway` (`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261212T051213Z-119100-build.json` |
| `cargo fmt --all -- --check` | 0 | clean | stdout |
| LLP64 fixture scan (`llp64_fixture_scan.py` on all 4 modified Rust files) | 0 | `0 counted, 0 found` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `9 vector file(s), 9 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 23 tests, OK | stdout |
| Post-deletion full Lean audits (`check_lean_audits.py`) | 0 | **631 Lean audits passed** | `private/gate-slot/20261212T051253Z-119202-lean.json` |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 05c74f310 --out .../private/gate` on `63afd40c1`) | 0 | **9 steps passed** (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; `clippy`: ok; `clippy-quirin-audit-plugin-measure`: ok; `lean`: 1 scoped audit ok; `python`: **918 tests / 0 skipped**; `rust-suite`: **607 units, 635 summaries, 8495 passed / 0 failed / 21 ignored**; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/rust-suite.json` |

## Files likely to conflict

- `docs/reports/test-arch-pilot-parity/README.md` (appended Part I at end of file).
- `scripts/tests/test_decision_vectors.py` (updated `RETIRED_*`, removed `close_actual.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES`, appended `test_self_check_ctor_kind_and_failure_modes`).
- `scripts/gen_decision_vectors.py` and `crates/qcore-c-gateway/tests/support/decision_vectors.rs` (additive `ctor` kind).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).

## Follow-ups

None new. Discharges `TA-CPCA-READING-VECTORS` (retired in `integration-amendments.json`). Other `rule-38-descriptor-cells` modules (`cells.rs`, `frame.rs`, `initial_member.rs`, `protocol.rs`) remain in `LEGACY_UNMIGRATED_VECTOR_MODULES` (now 101 modules) for future opportunistic migration.
