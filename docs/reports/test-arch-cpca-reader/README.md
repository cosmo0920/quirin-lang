# TA-CPCA-READER: Retire Rule 38's Hand-Written `CellProtocolCloseActual` JSON Reader

**Card:** `TA-CPCA-READER`  
**Branch:** `card/ta-cpca-reader`  
**Base:** `13be7f2d2` (`main`)  
**Measured tip:** `6d372a4da`  
**Scope:** Tests and test tooling only (no production behaviour change, no visibility change, no verdict moves, no data or Lean changes, no manifest or lockfile changes).

## Increment paragraph

**`TA-CPCA-READER` (2026-12-12, base `13be7f2d2`).** Retired the duplicate 492-line zero-dependency JSON parser and decision-vectors reader (`JsonValue`, `JsonParser`, `parse_json`, `parse_admission_vectors`) in `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` in favor of the shared serde-based harness `crates/qcore-c-gateway/tests/support/decision_vectors.rs`, hosted in `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` ([report](../../reports/test-arch-cpca-reader/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Chose Route (a) (host the check in `qcore-c-gateway`) over Route (b) (add `serde`/`serde_json` dev-dependencies and a cross-crate `#[path]` to `rule-38-descriptor-cells`) because all required `rule_38_descriptor_cells::close_actual` types and `admits`/`ADMITTED` were already `pub`, leaving `Cargo.toml`, `Cargo.lock`, `providers/Cargo.lock`, and `compiler/tests/workspace_layering.rs` completely untouched while avoiding a second compiled copy of `decision_vectors.rs`. Archived 0-diff side-by-side parity on `13be7f2d2` in `docs/reports/test-arch-pilot-parity/README.md` Part H (`95072f3a5`) before deleting the legacy reader (`6d372a4da`, hard invariant 3). Ported the `ADMITTED` check, the 9 single-field-departure checks, all 4 legacy reader self-tests, and added fail-closed self-tests for JSON drift, bad `schema_version`, and bad field type alongside the shared harness's existing top-level unknown-field and unexercised-table checks. Left `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` and `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean` byte-identical (`gen_decision_vectors.py --check`: 9 vector files, 9 Lean modules), kept `close_actual.rs` in `LEGACY_UNMIGRATED_VECTOR_MODULES` while `READING_VECTORS` remains, and added `RETIRED_HAND_WRITTEN_JSON_READERS` plus a fail-closed self-test in `scripts/tests/test_decision_vectors.py`. Net Rust code change: **-315 lines** (`+177 / -492`); `rule-38-descriptor-cells` unit tests **34 before / 29 after** (the 5 moved tests are replaced by 8 tests in `qcore-c-gateway::rule_hosts::tests`). Scoped card gate (`gate_scope.py --base 13be7f2d2` on `6d372a4da`): 8 steps passed (`rust-suite`: 607 units, 634 summaries, 8490 passed / 0 failed / 21 ignored; `python`: 917 tests / 0 skipped; `fmt`, `clippy`, `clippy-quirin-audit-plugin-measure`, `submodules`, both reevaluation probes exit 0); `x86_64-pc-windows-msvc` Clippy exit 0 for both `rule-38-descriptor-cells` and `qcore-c-gateway --lib --profile test`; LLP64 scan `0 counted, 0 found`.

## Route choice: Route (a) vs Route (b)

| Criterion | Route (a): Move check to `qcore-c-gateway` (`tests/unit/rule_hosts.rs`) — **Chosen** | Route (b): Reuse shared harness in `rule-38-descriptor-cells` |
|---|---|---|
| Production / visibility changes | **None.** `rule_38_descriptor_cells::close_actual::{Site, Statement, Callee, Position, Kind, Actual, ADMITTED, admits}` are already `pub`. | None. |
| Manifest & lockfile churn | **None.** `rule-38-descriptor-cells/Cargo.toml`, `Cargo.lock`, `providers/Cargo.lock`, and `workspace_layering.rs` stay untouched. | Edits `rule-38-descriptor-cells/Cargo.toml` (`[dev-dependencies]`) and root `Cargo.lock` (forcing full-workspace `gate_scope.py` on the card). |
| Harness compilation & layering | Reuses `qcore-c-gateway`'s single compiled `crate::decision_vectors` module; no reverse cross-crate `#[path]` from a rule package into `qcore-c-gateway`. | Compiles a second copy of `decision_vectors.rs` via a reverse `#[path = "../../../qcore-c-gateway/tests/support/decision_vectors.rs"]` inside a rule package. |
| Verdict lock / test binary impact | Zero new top-level `tests/*.rs` binary (`tests/unit/rule_hosts.rs` is already compiled into `qcore-c-gateway::lib`). | Zero new test binary. |
| Data & Lean impact | `cell_protocol_close_actual.vectors.json` and `CellProtocolCloseActualVectors.lean` stay untouched (read via `include_str!` in `#[cfg(test)]`). | Same. |

Route (a) strictly dominates Route (b): it eliminates the duplicate parser with zero manifest, lockfile, visibility, or cross-crate `#[path]` impact, and establishes a clean pattern for any future rule-crate `decision-vectors/1` table whose pure decision function is already hosted by `qcore-c-gateway`.

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Appended Part H (`95072f3a5`, before any deletion): side-by-side verification commands, 10-row `Site`/`admits`/single-departure parity table, and 8-row self-test/rejected-input mapping (0 diffs). |
| `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` | Added `check_cpca_admission_vectors` using `crate::decision_vectors` over `include_str!("../../../gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json")`, plus 1 vector test and 7 fail-closed self-tests (`+174` lines). |
| `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` | Deleted the hand-written `JsonValue`, `JsonParser`, `parse_json`, `expect_*`, `check_exact_keys`, `decode_*`, `parse_admission_vectors`, `fields_differing_from_admitted`, `admission_vectors_hold`, and 4 legacy reader self-tests; left a 3-line pointer comment and kept `the_admission_set_is_exactly_the_stated_one`, `reading_vectors_hold`, `the_cell_view_is_total`, and `only_a_live_cell_is_staled` (`+3 / -492` lines). |
| `scripts/tests/test_decision_vectors.py` | Added `RETIRED_HAND_WRITTEN_JSON_READERS`, `check_retired_hand_written_json_readers`, `test_retired_hand_written_json_readers_stay_gone`, and `test_self_check_retired_cpca_json_reader_reappearance_fails_closed` (`+56` lines). Kept `close_actual.rs` in `LEGACY_UNMIGRATED_VECTOR_MODULES` while `READING_VECTORS` remains. |

Unchanged: `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json`, `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean`, `Cargo.toml`, `Cargo.lock`, `providers/Cargo.lock`, `compiler/tests/workspace_layering.rs`.

## Parity evidence

Full side-by-side parity was executed on base `13be7f2d2` and archived in `docs/reports/test-arch-pilot-parity/README.md` Part H (`95072f3a5`) prior to the deletion commit (`6d372a4da`):

- **Rows:** 10 before (`close_actual::tests::parse_admission_vectors`) / 10 after (`rule_hosts::tests::check_cpca_admission_vectors`), identical decoded `Site` values, identical `admits(site)` results, identical `ADMITTED` row-0 check, and identical single-field-departure check on rows 1..10 (0 diffs).
- **Self-tests & rejected inputs:** All 4 legacy rejected inputs fail closed on the shared-harness path, plus 4 additional harness checks (JSON drift, bad `schema_version`, bad field type, and unused table).
- **Vector data & Lean:** `cell_protocol_close_actual.vectors.json` and `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean` are byte-identical (`gen_decision_vectors.py --check` exit 0: `9 vector file(s), 9 generated Lean module(s)`).

## Self-tests and coverage mapping

- **Rust (`crates/qcore-c-gateway/tests/unit/rule_hosts.rs` + `custody_free_copy.rs`):**
  1. **Unknown field:** `cell_protocol_close_actual_vectors_rejects_unknown_field` (injects `"extra": true` in `input`, panics via `VectorFile::from_json` field-set check with `field mismatch`) + `custody_free_copy::tests::decision_vectors_harness_rejects_unknown_field` (`#[serde(deny_unknown_fields)]` at struct level).
  2. **Missing field:** `cell_protocol_close_actual_vectors_rejects_missing_field` (removes `"rule_on": true,\n`, panics via `VectorFile::from_json` with `field mismatch`).
  3. **Unknown enum variant:** `cell_protocol_close_actual_vectors_rejects_unknown_enum_variant` (replaces `"cellRead"` with `"unknownVariant"`, panics in `decode_cpca_actual` naming `unknownVariant`).
  4. **Duplicate vector ID:** `cell_protocol_close_actual_vectors_rejects_duplicate_id` (replaces `"departure_rule_on_false"` with `"admitted"`, panics via `VectorFile::from_json` naming `duplicate vector id`).
  5. **JSON-drift mutation:** `cell_protocol_close_actual_vectors_rejects_json_drift` (flips `"expected": true` to `"expected": false`, panics via `VectorHarness::assert_table` naming `decision vector mismatch`).
  6. **Schema version:** `cell_protocol_close_actual_vectors_rejects_bad_schema_version` (mutates `"schema_version": 1` to `99`, panics via `VectorFile::from_json` naming `unsupported decision-vectors schema_version`).
  7. **Bad field type:** `cell_protocol_close_actual_vectors_rejects_bad_field_type` (mutates `"rule_on": true` to `"rule_on": "true"`, panics via `VectorRow::bool` naming `missing or non-bool field`).
  8. **Unused table:** `check_cpca_admission_vectors` calls `harness.finish()`, guarded by `custody_free_copy::tests::decision_vectors_harness_rejects_unexercised_table`.
- **Python (`scripts/tests/test_decision_vectors.py`):**
  1. `test_retired_hand_written_json_readers_stay_gone`: verifies tracked `close_actual.rs` contains none of `struct JsonParser`, `enum JsonValue`, `fn parse_admission_vectors`.
  2. `test_self_check_retired_cpca_json_reader_reappearance_fails_closed`: injects each retired symbol synthetically and proves `check_retired_hand_written_json_readers` fails closed naming both symbol and file.

## Measurements

- **Line counts (code changes `13be7f2d2..6d372a4da`):**
  - `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`: `+3 / -492` (`-489` net)
  - `crates/qcore-c-gateway/tests/unit/rule_hosts.rs`: `+174 / -0` (`+174` net)
  - **Net Rust change:** **`-315` lines** (`+177 / -492`)
  - `scripts/tests/test_decision_vectors.py`: `+56 / -0`
  - `docs/reports/test-arch-pilot-parity/README.md`: `+48 / -0`
  - **Total code + parity diff:** **`-211` lines** (`+281 / -492`)
- **Test counts:**
  - `rule-38-descriptor-cells` unit tests: **34 before / 29 after** (`-5`: `admission_vectors_hold` and 4 legacy reader self-tests retired).
  - `qcore-c-gateway::rule_hosts::tests`: **3 before / 11 after** (`+8`: `cell_protocol_close_actual_admission_vectors_hold` + 7 fail-closed self-tests; net **+3** Rust unit tests).
  - `scripts/tests/test_decision_vectors.py`: **20 before / 22 after** (`+2`: retired-reader guard + fail-closed self-test).

## Findings

None. All 10 parsed rows, `admits` outcomes, single-field-departure checks, and rejected-input self-tests matched 1:1 between the legacy reader and the shared `decision_vectors` harness.

## Gate table (measured tip `6d372a4da`, base `13be7f2d2`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline `rule-38-descriptor-cells` (`cargo test -p rule-38-descriptor-cells` on `13be7f2d2`) | 0 | 34 passed, 0 failed | `private/gate-slot/20261212T034955Z-3826124-build.json` |
| Side-by-side gateway CPCA tests (`cargo test --lib -p qcore-c-gateway -- rule_hosts::tests::cell_protocol_close_actual`) | 0 | 8 passed, 0 failed | `private/gate-slot/20261212T035037Z-3827160-build.json` |
| Shared harness existing self-tests (`cargo test --lib -p qcore-c-gateway -- custody_free_copy::tests::decision_vectors_harness`) | 0 | 2 passed, 0 failed | `private/gate-slot/20261212T035132Z-3829290-build.json` |
| Post-deletion `rule-38-descriptor-cells` (`cargo test -p rule-38-descriptor-cells`) | 0 | 29 passed, 0 failed | `private/gate-slot/20261212T035250Z-3829491-build.json` |
| Post-deletion `qcore-c-gateway` `rule_hosts` (`cargo test --lib -p qcore-c-gateway -- rule_hosts::tests`) | 0 | 11 passed, 0 failed | `private/gate-slot/20261212T035251Z-3829768-build.json` |
| Windows-target Clippy `rule-38-descriptor-cells` (`cargo clippy --target x86_64-pc-windows-msvc -p rule-38-descriptor-cells --all-targets -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261212T035310Z-3830227-build.json` |
| Windows-target Clippy `qcore-c-gateway` (`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261212T035322Z-3830568-build.json` |
| `cargo fmt --all -- --check` | 0 | clean | stdout |
| LLP64 fixture scan (`llp64_fixture_scan.py crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs crates/qcore-c-gateway/tests/unit/rule_hosts.rs`) | 0 | `0 counted, 0 found` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `9 vector file(s), 9 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 22 tests, OK | stdout |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 13be7f2d2 --out .../private/gate` on `6d372a4da`) | 0 | **8 steps passed** (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; `clippy`: ok; `clippy-quirin-audit-plugin-measure`: ok; `python`: **917 tests / 0 skipped**; `rust-suite`: **607 units, 634 summaries, 8490 passed / 0 failed / 21 ignored**; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/rust-suite.json` |

## Files likely to conflict

- `docs/reports/test-arch-pilot-parity/README.md` (appended Part H at end of file).
- `scripts/tests/test_decision_vectors.py` (added `RETIRED_HAND_WRITTEN_JSON_READERS`, helper, and 2 tests).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).

## Follow-ups

1. **`readingVectors` / `READING_VECTORS` in `QCore.CellProtocolCloseActual` / `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`**: already noted as `TA-CPCA` follow-up 1 (not registered in `acceptance_matrix.json#named_followups`). Migrating it requires `output_kind` support for parameterized enum constructors (e.g., `.refused .doubleRelease`), after which `close_actual.rs` can be removed from `LEGACY_UNMIGRATED_VECTOR_MODULES`.
