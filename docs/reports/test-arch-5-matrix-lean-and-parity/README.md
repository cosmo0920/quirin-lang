# TA-5: Matrix Lean-Count Relation & Pilot Parity Retirement

**Card:** `TEST-ARCH-5-MATRIX-LEAN-AND-PARITY` (plan direction D part 2 + §3.1 phase 2, card 5)  
**Branch:** `card/test-arch-5-matrix-lean-and-parity`  
**Base:** `1ed54d354` (`main` with TA-2, TA-3, and CT proof-leg batch landed)  
**Measured tip:** `8560ee0a7`  
**Scope:** Tests, test tooling, Lean vector deduplication, and validation documentation only (no production behaviour change, no verdict moves, no CI or push-policy change).

## Increment paragraph

**`TEST-ARCH-5-MATRIX-LEAN-AND-PARITY` (2026-12-11, base `1ed54d354`).** Landing-gated acceptance-matrix Lean-count relation and TA-2/TA-3 pilot parity retirement ([report](../../reports/test-arch-5-matrix-lean-and-parity/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md)). Exports `QUIRIN_LANDING_GATE=1` from `scripts/gate_scope.py --landing` (user decision 4), gating exact `acceptance_matrix.json` Lean-audit equality in `scripts/tests/test_build_matrix_sections.py` on `QUIRIN_LANDING_GATE=1` while preserving `QUIRIN_CARD_GATE_BASE` drift bounds and enforcing always-true self-consistency and subset relations (plus 3 fail-closed self-tests for stale, self-inconsistent, and dropped-audit matrices) outside landing mode, documented in `docs/agents/validation.md`. Archives 0-diff side-by-side baseline parity in `docs/reports/test-arch-pilot-parity/README.md` (`e0631d3b4`) before any deletion (hard invariant 3), then retires redundant inline verdict assertions across the 5 TA-2 pilot suites (`indirect_chain_access`, `return_position_pointer_leaf`, `cg06_value_connectives`, `return_expression_families`, `slot_move_interior_borrow/chunk_lifecycle_contracts.rs`: 152 locked cases, leaving `declared_member_release_and_registry_nested.rs` untouched) and retires hand-copied Rust `*_VECTORS` constants and inline Lean vector tables/theorems across the TA-3 pilot modules (`borrowed_actual_decay_cast`, `derived_null_premise_literal`, `custody_free_copy`, shrinking `LEGACY_UNMIGRATED_VECTOR_MODULES` from 108 to 105 and pointing `ag2_unresolved_alias.rs` at the single source): net **-1,938 lines** across code/proof/test files (-1,714 lines including the 222-line parity archive). Lean audit count unchanged at **627 before / 627 after** (`check_lean_audits.py` exit 0). Scoped card gate (`gate_scope.py --base 1ed54d354`): 8 steps passed (`rust-suite`: 756 units, 802 summaries, 11000 passed / 0 failed / 25 ignored; `python`: 905 tests / 0 skipped; `lean`: 3 scoped audits; `fmt`, `clippy`, `submodules`, both reevaluation probes exit 0); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 23 found`.

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Archived side-by-side parity evidence on base `1ed54d354` (commit `e0631d3b4`, prior to any deletion): 152 locked gateway cases across 5 TA-2 pilot suites (0 diffs), 66 legacy Rust/Lean vector rows across 6 TA-3 tables (0 diffs), baseline 627 Lean audits. |
| `scripts/gate_scope.py` | Added `LANDING_GATE_ENV = "QUIRIN_LANDING_GATE"`, passed `landing=args.landing` to `steps_for`, and exported `QUIRIN_LANDING_GATE=1` to the Python step on `--landing`. |
| `scripts/tests/test_build_matrix_sections.py` | Added `check_committed_lean_audit_relation` (exact equality on `QUIRIN_LANDING_GATE=1`, preserved `QUIRIN_CARD_GATE_BASE` drift bound, always-true self-consistency + subset relations otherwise) and `MatrixLeanCountRelationSelfTests` (3 fail-closed self-tests). |
| `scripts/tests/test_gate_scope_precise.py` | Added assertions that `steps_for(..., landing=True)` exports `QUIRIN_LANDING_GATE=1` and that `LANDING_GATE_ENV` matches `test_build_matrix_sections.py`. |
| `docs/agents/validation.md` | Documented `QUIRIN_LANDING_GATE=1` and the landing vs non-landing matrix Lean-audit relations where `--landing` is described. |
| `crates/qcore-c-gateway/tests/indirect_chain_access.rs` | Retired 15 redundant inline verdict test functions (-355 lines); all 32 cases remain pinned by `locks/indirect_chain_access.verdicts.lock`. |
| `crates/qcore-c-gateway/tests/return_position_pointer_leaf.rs` | Retired 12 redundant inline verdict test functions and dead helpers (-409 lines); all 25 cases remain pinned by `locks/return_position_pointer_leaf.verdicts.lock`. |
| `crates/qcore-c-gateway/tests/cg06_value_connectives.rs` | Retired 6 redundant inline verdict test functions (-253 lines); all 54 cases remain pinned by `locks/cg06_value_connectives.verdicts.lock`. Kept `lean_merge_vectors_run_through_route_g` (checks `QCore.ValueConnectives.mergeVectors`). |
| `crates/qcore-c-gateway/tests/return_expression_families.rs` | Retired 11 redundant inline verdict test functions and dead helpers (-288 lines); all 32 cases remain pinned by `locks/return_expression_families.verdicts.lock`. |
| `crates/qcore-c-gateway/tests/slot_move_interior_borrow/chunk_lifecycle_contracts.rs` | Retired 5 redundant inline gateway verdict test functions (-106 lines); all 9 gateway cases remain pinned by `locks/slot_move_interior_borrow.verdicts.lock`. Kept `the_declaration_is_a_borrowed_instance_and_a_parent_borrowed_result` (contract-loader structure check not covered by the verdict lock). |
| `crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs` | Deleted hand-copied `DEFERRED_ROOT_VECTORS`, `VOID_CAST_VECTORS`, `SCALAR_CAST_ELEMENT_VECTORS` and redundant legacy tests (-312 net lines); renamed `decision_vectors_match_legacy_tables` to `decision_vectors_hold` against `borrowed_actual_decay_cast.vectors.json`. |
| `crates/qcore-c-gateway/src/derived_null_premise_literal.rs` | Deleted hand-copied `PREMISED_VECTORS`, `FALLBACK_USE_VECTORS`, `const LEAN`, `lean_name` helpers, and legacy string-scraping Lean parity tests (-210 net lines); renamed `decision_vectors_match_legacy_tables` to `decision_vectors_hold` against `derived_null_premise_literal.vectors.json`. |
| `crates/qcore-c-gateway/src/custody_free_copy.rs` | Deleted hand-copied `DECISION_VECTORS` (-25 net lines). |
| `crates/qcore-c-gateway/tests/unit/custody_free_copy.rs` | Removed redundant `the_decision_table_is_the_vectors` and renamed `decision_vectors_match_legacy_table` to `decision_vectors_hold`, keeping the exhaustive `ALL_USES` Cartesian-product check against `custody_free_copy.vectors.json`. |
| `crates/qcore-c-gateway/tests/ag2_unresolved_alias.rs` | Pointed `the_lean_decision_vectors_match_the_shared_table` at `custody_free_copy.vectors.json` and generated `proof/QCore/Vectors/CustodyFreeCopyVectors.lean`, and added assertions that retired `DECISION_VECTORS` and inline Lean `def decisionVectors` stay gone. |
| `proof/QCore/BorrowedActualArrayDecayAndScalarCast.lean`, `proof/QCore/DerivedNullPremiseAndLiteralFallback.lean`, `proof/QCore/CustodyFreeCopy.lean` | Deleted hand-copied inline Lean `*Vectors` defs and `*_vectors_hold` theorems (-113 lines total); generated `proof/QCore/Vectors/*Vectors.lean` carry the audited replacements. |
| `proof/AuditBorrowedActualArrayDecayAndScalarCast.lean`, `proof/AuditDerivedNullPremiseAndLiteralFallback.lean`, `proof/AuditCustodyFreeCopy.lean` | Removed the 6 duplicate `#print axioms` lines for the deleted inline vector theorems while keeping all semantic theorem checks and all `#print axioms QCore.Vectors.*_vectors_hold` checks. |
| `scripts/tests/test_decision_vectors.py` | Removed the 3 retired pilot modules from `LEGACY_UNMIGRATED_VECTOR_MODULES` (108 -> 105) and added `test_retired_pilots_stay_gone` proving they neither declare `const *_VECTORS` nor remain allowlisted. |

## Parity evidence

Full side-by-side parity was verified on base `1ed54d354` and committed in `docs/reports/test-arch-pilot-parity/README.md` (`e0631d3b4`) prior to any deletion (`008d2696e`, `8560ee0a7`):

- **TA-2 pilots:** 152 locked cases across 5 pilot suites (86 Safe, 19 Unsafe, 47 Unknown, 0 Pending), 0 diffs between inline pins and lock files; 100 passed / 0 failed across the 5 binaries on base.
- **TA-3 pilots:** 66 legacy Rust/Lean vector rows across 6 tables reproduced row for row by 5 single-source JSON files (11 tables, 106 rows total) and 5 generated Lean modules, 0 diffs; 19 passed / 0 failed on base.
- **Lean audits:** **627 before / 627 after** (`check_lean_audits.py` exit 0 in both runs). Zero `Audit*.lean` files were deleted.
- **Parity-test disposition (requirement 4):** Old-vs-new Rust comparison assertions were removed with the retired `*_VECTORS` tables, and `test_decision_vectors.py::test_retired_pilots_stay_gone` plus `ag2_unresolved_alias.rs::the_lean_decision_vectors_match_the_shared_table` enforce that the retired hand-copied tables stay gone.

## Net lines removed

- Implementation + test + Lean diff (`e0631d3b4..8560ee0a7`, excluding report archive and index): **255 insertions, 2,193 deletions** (**-1,938 net lines**).
- Cumulative diff from base `1ed54d354..8560ee0a7` (including the 222-line parity archive and regenerated index): **480 insertions, 2,194 deletions** (**-1,714 net lines**).

## Self-tests

- `scripts/tests/test_build_matrix_sections.py::MatrixLeanCountRelationSelfTests`:
  1. `test_synthetic_stale_matrix_passes_without_landing_var_and_fails_with_it`: proves a synthetic matrix lagging by 1 audit passes when `landing=False` and fails naming the missing audit when `landing=True` (`QUIRIN_LANDING_GATE=1`).
  2. `test_self_inconsistent_matrix_fails_in_both_modes`: proves `lean_audits != len(lean_audit_files)` fails closed in both modes.
  3. `test_dropped_audit_fails_in_both_modes`: proves a committed audit absent from disk fails closed naming the dropped audit in both modes.
- `scripts/tests/test_gate_scope_precise.py::CardGateBaseEnv`: proves `steps_for(..., landing=True)` exports `QUIRIN_LANDING_GATE=1` and that `LANDING_GATE_ENV` agrees between `gate_scope.py` and `test_build_matrix_sections.py`.
- `scripts/tests/test_decision_vectors.py::test_retired_pilots_stay_gone`: proves the 3 retired pilot modules neither re-introduce `const *_VECTORS` nor remain in `LEGACY_UNMIGRATED_VECTOR_MODULES`.

## Findings

- `crates/qcore-c-gateway/tests/ag2_unresolved_alias.rs` contained a legacy string-scraping test (`the_lean_decision_vectors_match_the_shared_table`) comparing `proof/QCore/CustodyFreeCopy.lean`'s `def decisionVectors` directly against `src/custody_free_copy.rs`'s `DECISION_VECTORS`. Caught by the first scoped gate run (`008d2696e`, exit 1); updated in `8560ee0a7` to compare `custody_free_copy.vectors.json` against generated `proof/QCore/Vectors/CustodyFreeCopyVectors.lean` and assert both legacy tables stay gone.
- Zero disagreements between existing pins and single-source locks/vectors.

## Gate table (measured tip `8560ee0a7`, base `1ed54d354`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline TA-2 pilot parity (`cargo test` 5 pilot suites on `1ed54d354`) | 0 | 100 passed, 0 failed | `private/gate-slot/20261211T091157Z-251422-build.json` |
| Baseline TA-3 pilot parity (`cargo test --lib` 4 pilot modules on `1ed54d354`) | 0 | 19 passed, 0 failed | `private/gate-slot/20261211T091207Z-252555-build.json` |
| Baseline Lean audits (`check_lean_audits.py` on `1ed54d354`) | 0 | **627 Lean audits passed** | `private/gate-slot/20261211T091217Z-253325-lean.json` |
| First scoped gate attempt (`gate_scope.py --base 1ed54d354 --out .../private/gate` on `008d2696e`) | 1 | `rust-suite`: 10999 passed / 1 failed (`ag2_unresolved_alias`); `python`: 904 passed / 1 failed (stale `docs/reports/INDEX.md`); other 6 steps passed | `private/gate/gate.json` |
| Clean scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 1ed54d354 --out .../private/gate-clean` on `8560ee0a7`) | 0 | **8 steps passed** (`submodules`: 1 ok; `fmt`: ok; `clippy --all-targets`: ok; `lean`: 3 scoped audits; `python`: 905 tests / 0 skipped; `rust-suite`: 756 units, 802 summaries, 11000 passed / 0 failed / 25 ignored; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate-clean/gate.json`, `private/gate-clean/rust-suite/summary.json` |
| Post-retirement Lean audits (`sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` on `8560ee0a7`) | 0 | **627 Lean audits passed** (627 before / 627 after) | `private/gate-slot/20261211T094202Z-507420-lean.json` |
| Retired pilot integration tests + `ag2_unresolved_alias` (`cargo test -p qcore-c-gateway ...`) | 0 | 66 passed, 0 failed (15 + 3 + 2 + 2 + 2 + 42) | `private/gate-slot/20261211T094212Z-513491-build.json` |
| Retired pilot unit tests (`cargo test --lib -p qcore-c-gateway -- borrowed_actual_decay_cast derived_null_premise_literal custody_free_copy file_scope_scalars`) | 0 | 13 passed, 0 failed | `private/gate-slot/20261211T094256Z-520901-build.json` |
| Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test --test ... -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T094246Z-520451-build.json` |
| LLP64 fixture scan (`llp64_fixture_scan.py` on all 7 modified Rust test files) | 0 | `0 counted, 23 found` | stdout |
| `python3 scripts/gateway_verdicts.py check --base 1ed54d354` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=1ed54d354)` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `5 vector file(s), 5 generated Lean module(s)` | stdout |

## Files likely to conflict

- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- `docs/agents/validation.md` (edited the `CARD-GATE-NEW-AUDIT-MATRIX-COUNT` paragraph).
- `scripts/gate_scope.py` (added `LANDING_GATE_ENV` and `landing` parameter to `steps_for`).

## Follow-ups (remaining duplicated pins not retired here)

1. **`declared_member_release_and_registry_nested.rs`**: already has a `.verdicts.lock` (7 cases) but was explicitly out of scope for TA-5 pilot retirement; its inline assertions can be retired in a future cleanup after archiving its parity.
2. **`cg06_value_connectives.rs::lean_merge_vectors_run_through_route_g` / `proof/QCore/ValueConnectives.lean`**: retains its 5-row `mergeVectors` table in Lean (not a TA-3 pilot); migrating `QCore.ValueConnectives` to `decision-vectors/1` will retire that table.
3. **Remaining 303 unlocked gateway integration test suites** in `LEGACY_UNLOCKED_GATEWAY_TESTS` (`scripts/gateway_verdicts.py`): migrate opportunistically whenever a card flips one of their pinned verdicts.
4. **Remaining 105 legacy `const *_VECTORS` Rust modules** in `LEGACY_UNMIGRATED_VECTOR_MODULES` (`scripts/tests/test_decision_vectors.py`) and their corresponding hand-copied Lean `*Vectors` tables: migrate opportunistically when touched.
