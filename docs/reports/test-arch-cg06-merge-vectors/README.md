# TA-CG06MV: Move cg06 `mergeVectors` to `decision-vectors/1`

**Card:** `TA-CG06MV` (TA-5 follow-up 2)  
**Branch:** `card/ta-cg06-merge-vectors`  
**Base:** `b58a27459` (`main` with TA-5 and TA-DMRRN landed)  
**Measured tip:** `3daf7df9d`  
**Scope:** Tests, test tooling, and Lean vector deduplication for `QCore.ValueConnectives.mergeVectors` only (no production behaviour change, no verdict moves, no CI or push-policy change).

## Increment paragraph

**`TA-CG06MV` (2026-12-11, base `b58a27459`).** Migrated `QCore.ValueConnectives.mergeVectors` (5 rows) from hand-written Lean text scraping to single-source `decision-vectors/1` ([report](../../reports/test-arch-cg06-merge-vectors/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Extended `decision-vectors/1` backward-compatibly (`scripts/gen_decision_vectors.py`, `crates/qcore-c-gateway/tests/support/decision_vectors.rs`, `scripts/tests/test_decision_vectors.py`) with `call_style: "data"` (data-only tables forbidding `lean_fn`/`lean_input_type`, emitting `def <camel>Vectors` without inventing a theorem, and audited via `#print axioms` on the generated `def`) and `lean_kind: "string"`. Archived 0-diff baseline parity on `b58a27459` in `docs/reports/test-arch-pilot-parity/README.md` Part D (`10bcf965f`) before any deletion (hard invariant 3), then added `crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` (5 rows, stable IDs `lean_merge_vector_1..5`), generated `proof/QCore/Vectors/ValueConnectivesVectors.lean` and regenerated `proof/QCore.lean`, updated `proof/AuditValueConnectives.lean` with `import QCore.Vectors.ValueConnectivesVectors` and `#print axioms QCore.Vectors.ValueConnectivesVectors.mergeVectors`, deleted the hand-written `def mergeVectors` from `proof/QCore/ValueConnectives.lean`, pointed both `cg06_value_connectives.rs` tests at the JSON source (keeping `results.len() == 5`, `session.len() == 54`, and `locks/cg06_value_connectives.verdicts.lock` byte-identical), and added retired-old-side and data-table guards/self-tests in `scripts/tests/test_decision_vectors.py`. Lean audits unchanged at **627 before / 627 after** (`check_lean_audits.py` exit 0). Scoped card gate (`gate_scope.py --base b58a27459`): 11 steps passed (`rust-suite`: 15 units, 15 summaries, 1811 passed / 0 failed / 2 ignored; `python`: 908 tests / 0 skipped; `lean`: 627 audits; `fmt`, 6 scoped `clippy` targets, `submodules` exit 0); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 0 found`.

## Fit check and schema decision

`QCore.ValueConnectives.mergeVectors` is a 5-row `(String × Bool)` table of C snippets and expected route-G `Safe` booleans with no Lean decision function and no Lean theorem referencing it. Rather than inventing a vacuous Lean theorem or bumping the schema version, `decision-vectors/1` is extended backward-compatibly with:

- `call_style: "data"`: forbids `lean_fn` and `lean_input_type` (fail-closed in both Python and Rust), requires `lean_type` on every field, emits `def <camel>Vectors : List (...) := ...` with no `*_vectors_hold` theorem, and requires `import QCore.Vectors.<Module>Vectors` plus `#print axioms QCore.Vectors.<Module>Vectors.<camel>Vectors` in `proof/<lean_audit>`.
- `lean_kind: "string"`: validates JSON strings, escapes Lean 4 string literals (`\`, `"`, `\n`, `\r`, `\t`), and rejects other ASCII control characters fail-closed.

All 5 existing `.vectors.json` files and all checks on `call_style: "struct"` and `call_style: "args"` remain unchanged and unweakened.

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Archived Part D baseline parity on `b58a27459` (commit `10bcf965f`, prior to any deletion): 5 `mergeVectors` rows, route-G results, lock case IDs/verdicts/diagnostics, 0 diffs. |
| `scripts/gen_decision_vectors.py` | Added backward-compatible `call_style: "data"` and `lean_kind: "string"` validation and Lean rendering (emits `def <camel>Vectors` with no theorem for `data` tables). |
| `crates/qcore-c-gateway/tests/support/decision_vectors.rs` | Made `VectorTable::lean_fn` optional (`None` required for `call_style: "data"`, non-empty required for `"struct"`/`"args"`), allowed `lean_kind: "string"`, and added `VectorFile::table`. |
| `crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` | Single-source canonical JSON table (`merge`, 5 rows, IDs `lean_merge_vector_1..5`) matching the retired Lean rows byte-for-byte. |
| `proof/QCore/Vectors/ValueConnectivesVectors.lean` | Generated standalone Lean module defining `QCore.Vectors.ValueConnectivesVectors.mergeVectors : List (String × Bool)`. |
| `proof/QCore.lean` | Regenerated via `python3 scripts/gen_lean_roots.py` to import `QCore.Vectors.ValueConnectivesVectors`. |
| `proof/AuditValueConnectives.lean` | Added `import QCore.Vectors.ValueConnectivesVectors` and `#print axioms QCore.Vectors.ValueConnectivesVectors.mergeVectors`; no existing audit lines weakened or removed. |
| `proof/QCore/ValueConnectives.lean` | Deleted hand-written `def mergeVectors : List (String × Bool)` and updated the module doc comment to reference `value_connectives.vectors.json` / `QCore.Vectors.ValueConnectivesVectors.mergeVectors`. |
| `crates/qcore-c-gateway/tests/cg06_value_connectives.rs` | Replaced both Lean-text scraping loops with `decision_vectors::VectorFile::from_json(include_str!("vectors/value_connectives.vectors.json"))` (`harness.assert_table("merge", ...)` + `results.len() == 5` in `lean_merge_vectors_run_through_route_g`; `merge_vectors.table("merge").vectors` + `session.len() == 54` in `verdict_lock_matches`). |
| `scripts/tests/test_decision_vectors.py` | Updated `validate_audit_bindings` for `call_style: "data"`, raised minimum vector-file count to 6, added `RETIRED_LEAN_VECTOR_TABLES` / `check_retired_lean_tables` / `test_retired_lean_tables_stay_gone`, and added 2 fail-closed self-tests. |

## Parity evidence

Full side-by-side parity was verified on base `b58a27459` and committed in `docs/reports/test-arch-pilot-parity/README.md` Part D (`10bcf965f`) before the deletion commit (`3daf7df9d`):

- **Rows:** 5 before (`proof/QCore/ValueConnectives.lean::mergeVectors`) / 5 after (`crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` + `proof/QCore/Vectors/ValueConnectivesVectors.lean`), 0 diffs.
- **Verdict lock:** `crates/qcore-c-gateway/tests/locks/cg06_value_connectives.verdicts.lock` (54 cases, including `lean_merge_vector_1..5`) is byte-identical (`git diff b58a27459..3daf7df9d -- crates/qcore-c-gateway/tests/locks/` empty; `gateway_verdicts.py check --base b58a27459` exit 0).
- **Lean audits:** **627 before / 627 after** (`check_lean_audits.py` exit 0 in both runs; 0 warnings under `-DwarningAsError=true`; `AuditValueConnectives.lean` checks `#print axioms QCore.Vectors.ValueConnectivesVectors.mergeVectors`).

## Self-tests

- `scripts/tests/test_decision_vectors.py::test_retired_lean_tables_stay_gone`: verifies tracked `proof/QCore/ValueConnectives.lean` does not contain `def mergeVectors`.
- `scripts/tests/test_decision_vectors.py::test_self_check_retired_lean_table_reappearance_fails_closed`: injects synthetic Lean text containing `def mergeVectors : List (String × Bool) := []` and proves `check_retired_lean_tables` fails closed naming `mergeVectors` and `ValueConnectives.lean`.
- `scripts/tests/test_decision_vectors.py::test_self_check_data_table_schema_and_audit_binding`: proves (1) a `call_style: "data"` table renders `def ...Vectors` with no `theorem`, (2) setting `lean_fn` on a `data` table raises `VectorSpecError`, (3) an ASCII control character in a `string` field raises `VectorSpecError`, and (4) `validate_audit_bindings` fails closed when `Audit*.lean` omits `#print axioms QCore.Vectors.<Mod>Vectors.<camel>Vectors`.

## Findings

None. All 5 `mergeVectors` rows reproduced their route-G results, expected booleans, lock case IDs, source hashes, and diagnostics with 0 discrepancies.

## Gate table (measured tip `3daf7df9d`, base `b58a27459`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline `cg06_value_connectives` (`cargo test -p qcore-c-gateway --test cg06_value_connectives` on `b58a27459`) | 0 | 3 passed, 0 failed | `private/gate-slot/20261211T132649Z-1477727-build.json` |
| Baseline Lean audits (`check_lean_audits.py` on `b58a27459`) | 0 | **627 Lean audits passed** | `private/gate-slot/20261211T132739Z-1480434-lean.json` |
| Migrated `cg06_value_connectives` (`cargo test -p qcore-c-gateway --test cg06_value_connectives`) | 0 | 3 passed, 0 failed | `private/gate-slot/20261211T133202Z-1502772-build.json` |
| `qcore-c-gateway` `decision_vectors` unit tests (`cargo test --lib -p qcore-c-gateway -- decision_vectors`) | 0 | 41 passed, 0 failed | `private/gate-slot/20261211T133218Z-1503336-build.json` |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base b58a27459 --out .../private/gate` on `3daf7df9d`) | 0 | **11 steps passed** (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; 6 scoped `clippy` targets: ok; `lean`: **627 audits**; `python`: **908 tests / 0 skipped**; `rust-suite`: **15 units, 15 summaries, 1811 passed / 0 failed / 2 ignored**) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/lean.json` |
| Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test --test cg06_value_connectives -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T133851Z-1532684-build.json` |
| LLP64 fixture scan (`llp64_fixture_scan.py crates/qcore-c-gateway/tests/cg06_value_connectives.rs crates/qcore-c-gateway/tests/support/decision_vectors.rs`) | 0 | `0 counted, 0 found` | stdout |
| `python3 scripts/gateway_verdicts.py check --base b58a27459` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=b58a27459)` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `6 vector file(s), 6 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 13 tests, OK | stdout |

## Files likely to conflict

- `proof/QCore.lean` (generated by `python3 scripts/gen_lean_roots.py`; resolve any conflict by rerunning the generator).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- `docs/reports/test-arch-pilot-parity/README.md` (appended Part D at the end).
- `scripts/tests/test_decision_vectors.py` (if another card also migrates a vector module).

## Follow-ups

1. **`regionVectors`, `exclusiveVectors`, and `controlVectors`** in `proof/QCore/ValueConnectives.lean` (read by `crates/qcore-c-gateway/tests/unit/elaboration.rs`): explicitly out of scope for `TA-CG06MV`; migrate in a follow-up card.
2. **`admissionVectors`, `composedVectors`, and `footprintVectors`** in `proof/QCore/ValueConnectives.lean` (paired with `crates/qcore-c-gateway/src/value_connective.rs` and `connective_footprints.rs`, still in `LEGACY_UNMIGRATED_VECTOR_MODULES`): migrate opportunistically when touched.
