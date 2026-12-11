# TA-CPCA: Migrate `QCore.CellProtocolCloseActual.admissionVectors` to `decision-vectors/1`

**Card:** `TA-CPCA`  
**Branch:** `card/ta-cpca-admission`  
**Base:** `0253d0df8` (`main` `83982c4ef` + `TA-CG06MV` merged)  
**Measured tip:** `5a9bc25d8`  
**Scope:** Tests, test tooling, and Lean vector deduplication for `QCore.CellProtocolCloseActual.admissionVectors` / `rule-38-descriptor-cells::close_actual::ADMISSION_VECTORS` only (no production behaviour change, no verdict moves, no CI or push-policy change). `readingVectors` / `READING_VECTORS` stay untouched.

## Increment paragraph

**`TA-CPCA` (2026-12-12, base `0253d0df8`).** Migrated `QCore.CellProtocolCloseActual.admissionVectors` and `rule-38-descriptor-cells::close_actual::ADMISSION_VECTORS` (10 rows: `ADMITTED` plus 9 single-field departures) to single-source `decision-vectors/1` ([report](../../reports/test-arch-cpca-admission-vectors/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Archived 0-diff baseline parity on `0253d0df8` in `docs/reports/test-arch-pilot-parity/README.md` (`3059b0e6b`) before any deletion (hard invariant 3), then added `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` (`call_style: "struct"`, 10 rows, no generator schema extension needed), generated `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean` and regenerated `proof/QCore.lean`, updated `proof/AuditCellProtocolCloseActual.lean` with `import QCore.Vectors.CellProtocolCloseActualVectors` and `#print axioms QCore.Vectors.CellProtocolCloseActualVectors.admission_vectors_hold`, deleted the hand-written `admissionVectors`/`admission_vectors_hold` from `proof/QCore/CellProtocolCloseActual.lean` and the zero-external-caller `pub const ADMISSION_VECTORS` from `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`, replaced the Rust test loop with a strict zero-dependency `#[cfg(test)]` JSON reader (keeping `Cargo.toml`, `Cargo.lock`, `providers/Cargo.lock`, and workspace layering untouched) plus 4 fail-closed Rust self-tests, kept `close_actual.rs` in `LEGACY_UNMIGRATED_VECTOR_MODULES` because `READING_VECTORS` stays for a follow-up, and added `CellProtocolCloseActual.lean::admissionVectors` (`RETIRED_LEAN_VECTOR_TABLES`) and `close_actual.rs::ADMISSION_VECTORS` (`RETIRED_RUST_VECTOR_CONSTANTS`) guards and fail-closed self-tests in `scripts/tests/test_decision_vectors.py`. Lean audits unchanged at **627 before / 627 after** (`check_lean_audits.py` exit 0). Scoped card gate (`gate_scope.py --base 0253d0df8`): 9 steps passed (`rust-suite`: 605 units, 633 summaries, 8481 passed / 0 failed / 21 ignored; `python`: 910 tests / 0 skipped; `lean`: 627 audits; `fmt`, `clippy`, `clippy-quirin-audit-plugin-measure`, `submodules`, both reevaluation probes exit 0); `rule-38-descriptor-cells` unit tests 34 passed / 0 failed; `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 0 found`.

## Fit check, location, and rule-crate layering decisions

1. **Schema fit (`decision-vectors/1`, no extension required).** `QCore.CellProtocolCloseActual.Site` is a 6-field record (`ruleOn : Bool`, `statement : Statement`, `callee : Callee`, `position : Position`, `kind : Kind`, `actual : Actual`), and `admits : Site → Bool`. Existing `call_style: "struct"` emits `(⟨ruleOn, statement, callee, position, kind, actual⟩, expected)` rows definitionally equal to `admitted` and each `{ admitted with ... }` single-field departure, plus `theorem admission_vectors_hold : admissionVectors.all (fun (i, expected) => admits i == expected) = true := by decide`. Every vector row carries an explicit `id` (`admitted`, `departure_rule_on_false`, …, `departure_actual_other`), and `close_actual::tests::admission_vectors_hold` additionally verifies that row 0 is `ADMITTED` and rows 1..10 are each a single-field departure from `ADMITTED`.
2. **Vector file location.** Placed at `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json`: matched by `scripts/gen_decision_vectors.py::discover_vector_files` (`crates/**/tests/vectors/*.vectors.json`), owned by the rule crate itself (matching `test-arch-plan.md` §2.1), and included via `include_str!` strictly inside `#[cfg(test)]` (zero runtime directory walks, constraint 29).
3. **Rule-crate dependency boundary (zero-dependency `#[cfg(test)]` reader).** Per `compiler/tests/workspace_layering.rs` (`rule_packages_depend_on_the_api_only`) and `crates/gateway-rules/rule-38-descriptor-cells/Cargo.toml`, `rule-38-descriptor-cells` depends on `qcore-gateway-rule-api` only and is also resolved in `providers/Cargo.lock`. Adding `serde`/`serde_json` to `rule-38-descriptor-cells/Cargo.toml` to `#[path]`-include `crates/qcore-c-gateway/tests/support/decision_vectors.rs` would alter the rule crate's manifest and both lockfiles. Instead, `close_actual::tests` embeds a strict, zero-dependency, fail-closed `decision-vectors/1` JSON reader (`include_str!`, exact key checks, duplicate-key rejection, exhaustive enum decoding, unique-ID enforcement), leaving `Cargo.toml` and workspace layering completely untouched.
4. **`ADMISSION_VECTORS` visibility & `LEGACY_UNMIGRATED_VECTOR_MODULES` disposition.** `git grep ADMISSION_VECTORS` confirmed zero external callers outside `close_actual.rs`'s own `#[cfg(test)]` module (plus doc comments in `close_actual.rs` and `src/lib.rs`), so `pub const ADMISSION_VECTORS` was deleted and guarded by `RETIRED_RUST_VECTOR_CONSTANTS`. Because `pub const READING_VECTORS` remains in `close_actual.rs` (out of scope for `TA-CPCA`), `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` stays in `LEGACY_UNMIGRATED_VECTOR_MODULES`.

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Archived `TA-CPCA` baseline parity on `0253d0df8` (commit `3059b0e6b`, prior to any deletion): all 10 `admissionVectors` / `ADMISSION_VECTORS` rows, `Site` fields, expected values, Lean rows, Rust rows, Rust `admits` results, 0 diffs. |
| `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` | Single-source canonical JSON table (`admission`, `call_style: "struct"`, 10 rows: `admitted` + 9 single-field departures). |
| `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean` | Generated standalone Lean module defining `admissionVectors : List (Site × Bool)` and `theorem admission_vectors_hold`. |
| `proof/QCore.lean` | Regenerated via `python3 scripts/gen_lean_roots.py` to import `QCore.Vectors.CellProtocolCloseActualVectors`. |
| `proof/AuditCellProtocolCloseActual.lean` | Added `import QCore.Vectors.CellProtocolCloseActualVectors` and switched `#print axioms` to `QCore.Vectors.CellProtocolCloseActualVectors.admission_vectors_hold`; all other `#print axioms` lines (including `the_admission_set_is_exactly_the_stated_one` and `reading_vectors_hold`) preserved unchanged. |
| `proof/QCore/CellProtocolCloseActual.lean` | Deleted hand-written `def admissionVectors` and `theorem admission_vectors_hold`; updated module doc comment; kept `the_admission_set_is_exactly_the_stated_one`, `readingVectors`, and `reading_vectors_hold`. |
| `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` | Deleted `pub const ADMISSION_VECTORS`; replaced `admission_vectors_hold` with a strict zero-dependency `#[cfg(test)]` JSON reader over `include_str!("../tests/vectors/cell_protocol_close_actual.vectors.json")` plus 4 fail-closed self-tests; kept `the_admission_set_is_exactly_the_stated_one` and `READING_VECTORS`. |
| `crates/gateway-rules/rule-38-descriptor-cells/src/lib.rs` | Updated module doc comment to reference `tests/vectors/cell_protocol_close_actual.vectors.json` instead of deleted `close_actual::ADMISSION_VECTORS`. |
| `scripts/tests/test_decision_vectors.py` | Added `"proof/QCore/CellProtocolCloseActual.lean": ("admissionVectors",)` to `RETIRED_LEAN_VECTOR_TABLES`; added `RETIRED_RUST_VECTOR_CONSTANTS` (`close_actual.rs`: `ADMISSION_VECTORS`), `check_retired_rust_constants`, `test_retired_rust_constants_stay_gone`, and `test_self_check_retired_cpca_reappearance_fails_closed`; kept `close_actual.rs` in `LEGACY_UNMIGRATED_VECTOR_MODULES` while `READING_VECTORS` remains. |

## Parity evidence

Full side-by-side parity was verified on base `0253d0df8` and committed in `docs/reports/test-arch-pilot-parity/README.md` (`3059b0e6b`) before the deletion commit (`5a9bc25d8`):

- **Rows:** 10 before (`proof/QCore/CellProtocolCloseActual.lean::admissionVectors` and `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs::ADMISSION_VECTORS`) / 10 after (`cell_protocol_close_actual.vectors.json` + `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean`), 0 diffs.
- **Lean audits:** **627 before / 627 after** (`check_lean_audits.py` exit 0 in both runs; 0 warnings under `-DwarningAsError=true`; `AuditCellProtocolCloseActual.lean` checks `#print axioms QCore.Vectors.CellProtocolCloseActualVectors.admission_vectors_hold`).
- **Verdicts / locks:** No verdict, vector value, or lock file changed (`git diff 0253d0df8..5a9bc25d8 -- crates/qcore-c-gateway/tests/locks/` empty).

## Self-tests

- **Rust (`crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`):**
  1. `admission_vectors_reader_rejects_unknown_field`: injects an extra `"extra": true` field into `input` and proves `parse_admission_vectors` fails closed naming `extra`.
  2. `admission_vectors_reader_rejects_missing_field`: removes `"rule_on": true,` from `input` and proves `parse_admission_vectors` fails closed naming `rule_on`.
  3. `admission_vectors_reader_rejects_unknown_enum_variant`: replaces `"cellRead"` with `"unknownVariant"` and proves `parse_admission_vectors` fails closed naming `unknownVariant`.
  4. `admission_vectors_reader_rejects_duplicate_id`: duplicates vector ID `"admitted"` and proves `parse_admission_vectors` fails closed naming `duplicate vector id`.
- **Python (`scripts/tests/test_decision_vectors.py`):**
  1. `test_retired_lean_tables_stay_gone`: verifies tracked `proof/QCore/CellProtocolCloseActual.lean` does not contain `def admissionVectors`.
  2. `test_retired_rust_constants_stay_gone`: verifies tracked `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` does not contain `const ADMISSION_VECTORS`.
  3. `test_self_check_retired_cpca_reappearance_fails_closed`: injects synthetic Lean text containing `def admissionVectors` and synthetic Rust text containing `pub const ADMISSION_VECTORS` and proves both guards fail closed naming the symbol and file.

## Findings

None. All 10 rows of `QCore.CellProtocolCloseActual.admissionVectors` and `close_actual::ADMISSION_VECTORS` matched 1:1 with 0 discrepancies.

## Gate table (measured tip `5a9bc25d8`, base `0253d0df8`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline `rule-38-descriptor-cells` (`cargo test -p rule-38-descriptor-cells` on `0253d0df8`) | 0 | 30 passed, 0 failed | `private/gate-slot/20261211T150618Z-2092912-build.json` |
| Baseline Lean audits (`check_lean_audits.py` on `0253d0df8`) | 0 | **627 Lean audits passed** | `private/gate-slot/20261211T150634Z-2093887-lean.json` |
| Baseline `python3 scripts/gen_decision_vectors.py --check` | 0 | `6 vector file(s), 6 generated Lean module(s)` | stdout |
| Migrated `rule-38-descriptor-cells` (`cargo test -p rule-38-descriptor-cells`) | 0 | 34 passed, 0 failed (30 existing + 4 fail-closed self-tests) | `private/gate-slot/20261211T151044Z-2120206-build.json` |
| Linux Clippy (`cargo clippy -p rule-38-descriptor-cells --all-targets -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T151052Z-2120967-build.json` |
| Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p rule-38-descriptor-cells --all-targets -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T151101Z-2123689-build.json` |
| LLP64 fixture scan (`llp64_fixture_scan.py crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs crates/gateway-rules/rule-38-descriptor-cells/src/lib.rs`) | 0 | `0 counted, 0 found` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `7 vector file(s), 7 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 15 tests, OK | stdout |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 0253d0df8 --out .../private/gate` on `5a9bc25d8`) | 0 | **9 steps passed** (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; `clippy`: ok; `clippy-quirin-audit-plugin-measure`: ok; `lean`: **627 audits**; `python`: **910 tests / 0 skipped**; `rust-suite`: **605 units, 633 summaries, 8481 passed / 0 failed / 21 ignored**; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/lean.json` |

## Files likely to conflict

- `proof/QCore.lean` (generated by `python3 scripts/gen_lean_roots.py`; resolve any merge conflict with `TA-VCV` / `TA-SEAV` by rerunning `python3 scripts/gen_lean_roots.py`).
- `docs/reports/test-arch-pilot-parity/README.md` (appended `TA-CPCA` section at end of file).
- `scripts/tests/test_decision_vectors.py` (appended to `RETIRED_LEAN_VECTOR_TABLES`, added `RETIRED_RUST_VECTOR_CONSTANTS`, and appended new tests at end of `DecisionVectorsTests`).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).

## Follow-ups

1. **`readingVectors` / `READING_VECTORS` in `QCore.CellProtocolCloseActual` / `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`**: explicitly out of scope for `TA-CPCA`; migrating it (requires `output_kind` support for parameterized enum constructors such as `.refused .doubleRelease`) will allow removing `close_actual.rs` from `LEGACY_UNMIGRATED_VECTOR_MODULES`.
2. **Other `rule-38-descriptor-cells` modules** (`cells.rs`, `frame.rs`, `initial_member.rs`, `protocol.rs`): remain in `LEGACY_UNMIGRATED_VECTOR_MODULES` for future opportunistic migration.
