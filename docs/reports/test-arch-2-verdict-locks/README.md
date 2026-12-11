# TA-2: Gateway Verdict Locks and Rule-Citation Gate

**Card:** `TEST-ARCH-2-VERDICT-LOCKS` (plan direction C, card 2)  
**Branch:** `card/test-arch-2-verdict-locks`  
**Base:** `97501e6b8` (`main` with `integrate/test-arch-1` landed)  
**Measured tip:** `627bb0b52`  
**Scope:** Tests, test tooling, and validation policy documentation only (no changes under `crates/*/src/`, no CI or push-policy changes).

## Increment paragraph

**`TEST-ARCH-2-VERDICT-LOCKS` (2026-12-11, base `97501e6b8`).** Gateway verdict locks, fail-closed rule-citation gate, and additive side-by-side pilot locks ([report](../../reports/test-arch-2-verdict-locks/README.md)). Adds test-only Rust lock helper `crates/qcore-c-gateway/tests/support/verdict_lock.rs` (canonical LF SHA-256 over C source and contracts, `#[serde(deny_unknown_fields)]`, `QCORE_VERDICT_LOCK_EMIT` sync hook, and 10 in-memory self-checks), `scripts/gateway_verdicts.py` (`check`/`sync` enforcing canonical JSON, schema, `Unknown`/`Pending -> Safe` `rule_citation`, non-`Safe` `source_sha256` `input_rewritten_under`, deleted-case `retired_cases` reasons, frozen 303-suite `LEGACY_UNLOCKED_GATEWAY_TESTS` enrollment per user decision 3, and unlocked-suite verdict-flip detection), `scripts/tests/test_gateway_verdicts.py` (14 tests including 11 fail-closed self-tests on synthetic lock pairs and diffs), and additive `verdict_lock_matches` checks with synced `.verdicts.lock` files across all five R135-2/R135-3 pilot suites (`indirect_chain_access`, `return_position_pointer_leaf`, `cg06_value_connectives`, `return_expression_families`, `slot_move_interior_borrow`: 152 locked cases total, 0 inline assertions deleted, 0 disagreements). Documents the migration policy in `docs/agents/validation.md#gateway-verdict-locks`. Scoped card gate (`gate_scope.py --base 97501e6b8`): 9 steps passed (16 Rust test units, 161 passed / 0 failed; 892 Python tests / 0 skipped); native and `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 38 found`.

## What changed

| File | Role |
|---|---|
| `crates/qcore-c-gateway/tests/support/verdict_lock.rs` | Test-only Rust lock helper (never under `crates/*/src/`): `canonical_lf_sha256`, `canonical_contracts_sha256`, `VerdictLockFile`/`LockedCase`/`RetiredCase` (`#[serde(deny_unknown_fields)]`), `VerdictLockSession` (`verify_or_emit` via `QCORE_VERDICT_LOCK_EMIT`), `require_clang_if_emitting`, and `verdict_lock_helper_self_checks`. |
| `scripts/gateway_verdicts.py` | CLI (`check [--base <rev>]`, `sync --suite <suite> [--rule <id>] [--retire-reason <text>]`) using `scripts/tests/tracked_files.py` (constraint 29) and `scripts/test_link_config.py`; enforces canonical JSON, schema, rule/Lean citation resolution (`docs/agents/rules/<id>.md` or `proof/QCore/<Mod>.lean`), `Unknown`/`Pending -> Safe` rule citation, non-`Safe` `source_sha256` rewrite citation, deleted-case retire reasons, frozen `LEGACY_UNLOCKED_GATEWAY_TESTS` (303 suites from base `97501e6b8`), and unlocked allowlisted verdict-flip detection; fails closed without Clang or on any test failure. |
| `scripts/tests/test_gateway_verdicts.py` | Python meta-test (14 tests) verifying tracked locks, enrollment against `LEGACY_UNLOCKED_GATEWAY_TESTS`, CLI `check`, and 11 fail-closed self-tests on synthetic lock pairs and diffs. |
| `crates/qcore-c-gateway/tests/locks/indirect_chain_access.verdicts.lock` | Synced canonical lock for `indirect_chain_access.rs` (32 cases). |
| `crates/qcore-c-gateway/tests/locks/return_position_pointer_leaf.verdicts.lock` | Synced canonical lock for `return_position_pointer_leaf.rs` (25 cases). |
| `crates/qcore-c-gateway/tests/locks/cg06_value_connectives.verdicts.lock` | Synced canonical lock for `cg06_value_connectives.rs` (54 cases). |
| `crates/qcore-c-gateway/tests/locks/return_expression_families.verdicts.lock` | Synced canonical lock for `return_expression_families.rs` (32 cases). |
| `crates/qcore-c-gateway/tests/locks/slot_move_interior_borrow.verdicts.lock` | Synced canonical lock for `slot_move_interior_borrow/chunk_lifecycle_contracts.rs` (9 cases). |
| `crates/qcore-c-gateway/tests/indirect_chain_access.rs` | Additive `#[path = "support/verdict_lock.rs"]` and `verdict_lock_matches` via `include_str!`; 0 inline assertions deleted. |
| `crates/qcore-c-gateway/tests/return_position_pointer_leaf.rs` | Additive `#[path = "support/verdict_lock.rs"]` and `verdict_lock_matches` via `include_str!`; 0 inline assertions deleted. |
| `crates/qcore-c-gateway/tests/cg06_value_connectives.rs` | Additive `#[path = "support/verdict_lock.rs"]` and `verdict_lock_matches` via `include_str!`; 0 inline assertions deleted. |
| `crates/qcore-c-gateway/tests/return_expression_families.rs` | Additive `#[path = "support/verdict_lock.rs"]` and `verdict_lock_matches` via `include_str!`; 0 inline assertions deleted. |
| `crates/qcore-c-gateway/tests/slot_move_interior_borrow/chunk_lifecycle_contracts.rs` | Additive `#[path = "../support/verdict_lock.rs"]` and `verdict_lock_matches` via `include_str!`; 0 inline assertions deleted. |
| `docs/agents/validation.md` | Added `## Gateway verdict locks` documenting user decision 3 (new gateway integration test files require locks; flipped allowlisted suites must migrate in the same commit) and the `gateway_verdicts.py` gates. |

## Parity evidence (side-by-side additive verification on base `97501e6b8`)

All five locks were generated exclusively by running `scripts/gateway_verdicts.py sync --suite <suite>` on base `97501e6b8` (never hand-written), and then re-verified in normal test mode (without `QCORE_VERDICT_LOCK_EMIT`) beside every existing inline assertion. Zero inline assertions were deleted, zero verdicts moved, and zero disagreements were found.

| Pilot suite | Lock file | Locked cases | Safe | Unsafe | Unknown | Pending | Inline vs lock diffs | Test binary result |
|---|---|---:|---:|---:|---:|---:|---:|---|
| `indirect_chain_access` | `tests/locks/indirect_chain_access.verdicts.lock` | 32 | 21 | 2 | 9 | 0 | 0 | 17 passed, 0 failed |
| `return_position_pointer_leaf` | `tests/locks/return_position_pointer_leaf.verdicts.lock` | 25 | 13 | 2 | 10 | 0 | 0 | 14 passed, 0 failed |
| `cg06_value_connectives` | `tests/locks/cg06_value_connectives.verdicts.lock` | 54 | 32 | 9 | 13 | 0 | 0 | 9 passed, 0 failed |
| `return_expression_families` | `tests/locks/return_expression_families.verdicts.lock` | 32 | 17 | 5 | 10 | 0 | 0 | 13 passed, 0 failed |
| `slot_move_interior_borrow` (`chunk_lifecycle_contracts.rs`) | `tests/locks/slot_move_interior_borrow.verdicts.lock` | 9 | 3 | 1 | 5 | 0 | 0 | 47 passed, 0 failed |
| **Total** | **5 lock files** | **152** | **86** | **19** | **47** | **0** | **0** | **100 passed, 0 failed** |

## Self-tests

- **Rust (`crates/qcore-c-gateway/tests/support/verdict_lock.rs::verdict_lock_helper_self_checks`):**
  Proves (1) canonical LF SHA-256 normalizes CRLF/CR to LF, (2) canonical contracts SHA-256 is order-independent, (3) exact match returns `Ok(())`, and fail-closed `Err` on (4) verdict mismatch, (5) diagnostics mismatch, (6) `source_sha256` mismatch, (7) orphaned locked case, (8) missing locked case, (9) unknown JSON field (`deny_unknown_fields`), and (10) suite name mismatch.
- **Python (`scripts/tests/test_gateway_verdicts.py` — 14 tests):**
  1. `test_tracked_locks_are_canonical_and_valid`, `test_gateway_integration_test_enrollment`, `test_cli_check_passes`: verify live tracked locks, 303-entry frozen allowlist + 5 pilot locks = 308 top-level gateway integration tests, and CLI `check`.
  2. `test_a_unknown_to_safe_without_rule_citation_refused` & `test_a_unknown_to_safe_with_valid_rule_or_lean_accepted`: prove `Unknown -> Safe` fails closed without `rule_citation` and passes with tracked rule ID (`118`, `docs/agents/rules/118.md`) or tracked Lean module (`QCore.BoundUntrackedStoreAndAddress`, `proof/QCore/BoundUntrackedStoreAndAddress.lean`).
  3. `test_b_pending_to_safe_without_rule_citation_refused`: proves `Pending -> Safe` fails closed without `rule_citation`.
  4. `test_c_unresolvable_rule_citation_refused`: proves nonexistent rule IDs, nonexistent `QCore.*` modules, and `README` fail both diff and schema checks.
  5. `test_d_source_sha256_change_on_non_safe_without_input_rewritten_under_refused`: proves `source_sha256` rewrites on `Unknown` and `Unsafe` cases fail closed without a valid `input_rewritten_under` citation and pass with one.
  6. `test_e_non_canonical_json_refused`: proves compact JSON, missing trailing LF, and CRLF fail closed.
  7. `test_f_deleting_locked_case_without_retire_reason_refused`: proves deleting a locked case fails closed unless recorded in `retired_cases` with a non-empty `reason`.
  8. `test_g_new_unenrolled_gateway_test_file_refused`: injects fake suite `"fake_new_gateway_suite"` and proves enrollment fails closed until a lock is added.
  9. `test_h_flipped_verdict_in_allowlisted_suite_without_lock_refused`: proves a synthetic unified diff flipping `"Unknown"` to `"Safe"` in an allowlisted unlocked suite fails closed, while comment-only edits and migrated suites pass.
  10. `test_i_sync_require_clang_fails_closed`: proves `require_clang` raises `RuntimeError` when `PATH` has no `clang`, when `QCORE_CLANG` is empty, or when `QCORE_CLANG` points to a nonexistent binary.
  11. `test_merge_observed_into_lock_preserves_and_enforces`: proves `sync`'s merge logic rejects `Unknown -> Safe` without `--rule` and records `rule_citation` with a valid `--rule`.

## Findings

None. Every observed verdict and diagnostic across all 152 cases in the 5 pilot suites agreed with its existing inline pin on base `97501e6b8`.

## Gate table (measured tip `627bb0b52`, base `97501e6b8`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 97501e6b8 --out .../private/gate` | 0 | 9 steps passed (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; 5 scoped `clippy` targets: ok; `rust-suite`: 16 units, 16 summaries, 161 passed / 0 failed / 0 ignored; `python`: 892 tests / 0 skipped) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test indirect_chain_access --test return_position_pointer_leaf --test cg06_value_connectives --test return_expression_families --test slot_move_interior_borrow` | 0 | 100 passed, 0 failed (9 + 17 + 13 + 14 + 47) | `private/gate-slot/20261211T031157Z-2062756-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --test indirect_chain_access --test return_position_pointer_leaf --test cg06_value_connectives --test return_expression_families --test slot_move_interior_borrow -- -D warnings` | 0 | 0 warnings (after fixing `clippy::too_many_arguments` on `VerdictLockSession::record`; prior probe exited 101) | `private/gate-slot/20261211T031351Z-2077422-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py <6 modified Rust test files>` | 0 | `0 counted, 38 found` | stdout |
| `python3 scripts/gateway_verdicts.py check --base 97501e6b8` | 0 | `OK (5 lock(s), 308 top-level gateway test(s), base=97501e6b8)` | stdout |
| `python3 -m unittest -v scripts/tests/test_gateway_verdicts.py` | 0 | 14 tests, OK | stdout |

## Files likely to conflict

- `docs/reports/INDEX.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- `docs/agents/validation.md` (appended `## Gateway verdict locks` after `<!-- generated:rules:end -->`).
- No Rust or Python implementation file overlaps with TA-3.

## Follow-ups

- **Card 5 (`test-arch-5-matrix-lean-and-parity`):** retire the redundant inline expected tuples in the 5 pilot suites after archiving the combined TA-2/TA-3 pilot parity report (`docs/reports/test-arch-pilot-parity/README.md`).
- Opportunistically migrate the remaining 303 suites in `LEGACY_UNLOCKED_GATEWAY_TESTS` whenever a future card flips one of their pinned verdicts.
