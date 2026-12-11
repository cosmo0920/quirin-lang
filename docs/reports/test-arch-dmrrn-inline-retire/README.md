# TA-DMRRN: Retire Inline Verdict Assertions of `declared_member_release_and_registry_nested`

**Card:** `TA-DMRRN` (TA-5 follow-up 1)  
**Branch:** `card/ta-dmrrn-inline-retire`  
**Base:** `89fb56c5d` (`main` with TA-5 landed)  
**Measured tip:** `50aa1c915`  
**Scope:** Tests and parity records only (no production behaviour change, no verdict moves, no lock file edits, no CI or push-policy change).

## Increment paragraph

**`TA-DMRRN` (2026-12-11, base `89fb56c5d`).** Retire redundant inline verdict assertions in `crates/qcore-c-gateway/tests/declared_member_release_and_registry_nested.rs` (TA-5 follow-up 1; [report](../../reports/test-arch-dmrrn-inline-retire/README.md); [parity archive](../../reports/test-arch-pilot-parity/README.md#part-c-ta-dmrrn-verdict-lock-parity-1-suite-7-locked-cases-0-diffs)). Archives 0-diff side-by-side baseline parity on base `89fb56c5d` in `docs/reports/test-arch-pilot-parity/README.md` (`6000aca69`, 7 locked cases: 3 `Safe`, 0 `Unsafe`, 4 `Unknown`, 0 `Pending`; 5 passed / 0 failed) before any deletion (hard invariant 3), then retires the 3 redundant inline verdict test functions and dead `status_of` helper (`50aa1c915`, **-253 net Rust lines**, -220 net lines including the 33-line parity archive). All 7 cases remain pinned by `crates/qcore-c-gateway/tests/locks/declared_member_release_and_registry_nested.verdicts.lock` via `verdict_lock_matches` (retaining `assert_eq!(session.len(), 7)`, `QCORE_CLANG` fail-closed validation, and `check_legacy_safety_certificate` recheck), with 0 remaining duplicated pins in the suite. Scoped card gate (`gate_scope.py --base 89fb56c5d`): 9 steps passed (`rust-suite`: 12 units, 12 summaries, 63 passed / 0 failed / 0 ignored; `python`: 905 tests / 0 skipped; `fmt`, 5 scoped `clippy` targets, `submodules` exit 0); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 0 found`; `gateway_verdicts.py check --base 89fb56c5d` exit 0 (`6 lock(s), 309 top-level gateway test(s)`).

## What changed

| File | Role |
|---|---|
| `docs/reports/test-arch-pilot-parity/README.md` | Appended Part C archiving side-by-side baseline parity for `declared_member_release_and_registry_nested` on base `89fb56c5d` (commit `6000aca69`, prior to any deletion): 7 cases (3 `Safe`, 4 `Unknown`), 0 diffs. |
| `crates/qcore-c-gateway/tests/declared_member_release_and_registry_nested.rs` | Retired the 3 redundant inline verdict test functions (`declared_quant_live_member_releases_admit_reset_body_and_refuse_uncovered`, `nested_pure_data_call_inside_pure_registry_invocation_certifies_and_fails_closed`, `scalar_implicit_cast_admits_return_union_actual_and_refuses_pointer_to_bool`) and the dead `status_of` helper (-253 lines, commit `50aa1c915`). All 7 cases remain pinned by `locks/declared_member_release_and_registry_nested.verdicts.lock`. |
| `docs/reports/test-arch-dmrrn-inline-retire/README.md`, `integration-amendments.json`, `docs/reports/INDEX.md` | Card report, integration amendments (`quirin-amendments/2`), and regenerated report index. |

## Assertion disposition

| Assertion / helper | Status | Reason |
|---|---|---|
| `assert_eq!(st, AnalysisStatus::Safe, "covered reset: {diag}")` (`declared_quant_live_member_releases_admit_reset_body_and_refuse_uncovered`) | **Retired** | Redundant with lock case `declared_member_release_covered_reset` (`Safe`, `diagnostics: []`, plus `source_sha256`, `contracts_sha256`, and certificate recheck). |
| `assert_eq!(st, AnalysisStatus::Unknown, "partial reset: {diag}")` (`declared_quant_live_member_releases_admit_reset_body_and_refuse_uncovered`) | **Retired** | Redundant with lock case `declared_member_release_partial_reset` (`Unknown` + both `member-release-through-formal` diagnostics + digests). |
| `assert_eq!(st, AnalysisStatus::Unknown, "stale reset: {diag}")` (`declared_quant_live_member_releases_admit_reset_body_and_refuse_uncovered`) | **Retired** | Redundant with lock case `declared_member_release_stale_reset` (`Unknown` + both `member-release-through-formal` diagnostics + digests). |
| `assert_eq!(st, AnalysisStatus::Safe, "forwarded: {diag}")` (`nested_pure_data_call_inside_pure_registry_invocation_certifies_and_fails_closed`) | **Retired** | Redundant with lock case `nested_pure_data_call_registry_forwarded` (`Safe`, `diagnostics: []`, digests, and certificate recheck). |
| `assert_eq!(st, AnalysisStatus::Unknown, "unregistered: {diag}")` (`nested_pure_data_call_inside_pure_registry_invocation_certifies_and_fails_closed`) | **Retired** | Redundant with lock case `nested_pure_data_call_registry_unregistered` (`Unknown` + `callback-registry-undecided` diagnostic + digests). |
| `assert_eq!(st, AnalysisStatus::Safe, "conv: {diag}")` (`scalar_implicit_cast_admits_return_union_actual_and_refuses_pointer_to_bool`) | **Retired** | Redundant with lock case `scalar_implicit_cast_conv` (`Safe`, `diagnostics: []`, digests, and certificate recheck). |
| `assert_eq!(st, AnalysisStatus::Unknown, "PointerToBoolean must stay refused fail-closed: {diag}")` (`scalar_implicit_cast_admits_return_union_actual_and_refuses_pointer_to_bool`) | **Retired** | Redundant with lock case `scalar_implicit_cast_conv_ptr_to_bool` (`Unknown` + `indirect memory access` diagnostic + digests). |
| `status_of(...)` helper | **Retired** | Dead code once the 3 inline test functions were removed. |
| `assert!(std::env::var_os("QCORE_CLANG").is_none(), ...)` (`clang_available`) | **Kept** | Guards fail-closed handling of an explicit invalid `QCORE_CLANG` env var (not covered by the verdict lock). |
| `check_legacy_safety_certificate(certificate).expect(...)` (`outcome_for_lock`) | **Kept** | Rechecks every `Safe` certificate before recording into the lock session (strictly stronger than the retired inline `status_of`). |
| `assert_eq!(session.len(), 7)` (`verdict_lock_matches`) | **Kept** | Guards exact case count / lock completeness. |
| `session.verify_or_emit(include_str!("locks/declared_member_release_and_registry_nested.verdicts.lock"))` (`verdict_lock_matches`) | **Kept** | Sole pinned verdict, diagnostic, and input/contract digest verifier for all 7 cases. |

## Parity evidence

Full side-by-side parity was verified on base `89fb56c5d` and committed in `docs/reports/test-arch-pilot-parity/README.md` (`6000aca69`, Part C) prior to any deletion (`50aa1c915`):

- **Before (`89fb56c5d`):** 5 tests passed (3 inline verdict tests covering 7 cases + `verdict_lock_matches` checking the same 7 cases against `locks/declared_member_release_and_registry_nested.verdicts.lock` + `verdict_lock::verdict_lock_helper_self_checks`), 0 failed, 0 diffs between inline pins and lock (3 `Safe`, 0 `Unsafe`, 4 `Unknown`, 0 `Pending`).
- **After (`50aa1c915`):** 2 tests passed (`verdict_lock_matches` verifying all 7 locked cases + `verdict_lock::verdict_lock_helper_self_checks`), 0 failed, 0 lock changes, 0 verdict moves.

## Meta-tests & retired-pilot guard decision

- `scripts/tests/test_gateway_verdicts.py` (14/14 tests, including `test_tracked_locks_are_canonical_and_valid`, `test_gateway_integration_test_enrollment`, and `test_cli_check_passes`) passes.
- `python3 scripts/gateway_verdicts.py check --base 89fb56c5d` exits 0 (`OK (6 lock(s), 309 top-level gateway test(s), base=89fb56c5d)`).
- **Retired-pilot guard check:** The only retired-pilot guard in the repository is `scripts/tests/test_decision_vectors.py::test_retired_pilots_stay_gone`, which guards TA-3 Rust `const *_VECTORS` modules (not TA-2 gateway verdict-lock integration tests). There is no TA-2 retired-pilot list in `scripts/tests/test_gateway_verdicts.py` or elsewhere, so `declared_member_release_and_registry_nested` does not belong in `test_decision_vectors.py`; its lock enrollment and canonical integrity are already enforced by `test_gateway_verdicts.py`.

## Net lines removed & remaining duplicated pins

- Implementation/test diff (`6000aca69..50aa1c915`): **0 insertions, 253 deletions** (**-253 net lines**).
- Cumulative diff from base (`89fb56c5d..50aa1c915`, including the 33-line parity archive): **33 insertions, 253 deletions** (**-220 net lines**).
- **Remaining duplicated pins in this suite:** **None (0)**. Every verdict and diagnostic pin in `declared_member_release_and_registry_nested.rs` is now owned solely by `locks/declared_member_release_and_registry_nested.verdicts.lock`.

## Self-tests

- **Rust (`crates/qcore-c-gateway/tests/support/verdict_lock.rs::verdict_lock_helper_self_checks`, run inside `declared_member_release_and_registry_nested`):** proves fail-closed refusal on verdict mismatch, diagnostics mismatch, `source_sha256` mismatch, orphaned/missing locked cases, unknown JSON fields, and suite-name mismatch.
- **Python (`scripts/tests/test_gateway_verdicts.py`, 14 tests):** proves fail-closed enforcement of canonical lock formatting, schema, enrollment against `LEGACY_UNLOCKED_GATEWAY_TESTS`, `Unknown`/`Pending -> Safe` `rule_citation`, non-`Safe` `source_sha256` `input_rewritten_under`, deleted-case `retired_cases`, and Clang presence in `sync`.

## Findings

None. All 7 inline pins matched `locks/declared_member_release_and_registry_nested.verdicts.lock` with 0 disagreements, and the C/contract strings in the retired inline tests were byte-for-byte identical to those in `verdict_lock_matches`.

## Gate table (measured tip `50aa1c915`, base `89fb56c5d`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Baseline DMRRN suite on `89fb56c5d` (`sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test declared_member_release_and_registry_nested`) | 0 | 5 passed, 0 failed | `private/gate-slot/20261211T115329Z-1226297-build.json` |
| Baseline `gateway_verdicts.py check --base 89fb56c5d` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=89fb56c5d)` | stdout |
| Post-retirement DMRRN suite (`sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test declared_member_release_and_registry_nested`) | 0 | 2 passed, 0 failed | `private/gate-slot/20261211T115533Z-1228839-build.json` |
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 89fb56c5d --out .../private/gate` on `50aa1c915`) | 0 | **9 steps passed** (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; 5 scoped `clippy` targets: ok; `python`: 905 tests / 0 skipped; `rust-suite`: 12 units, 12 summaries, 63 passed / 0 failed / 0 ignored) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json` |
| Windows-target Clippy (`sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --test declared_member_release_and_registry_nested -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261211T120013Z-1237702-build.json` |
| LLP64 fixture scan (`python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py crates/qcore-c-gateway/tests/declared_member_release_and_registry_nested.rs`) | 0 | `0 counted, 0 found` | stdout |
| Post-retirement `gateway_verdicts.py check --base 89fb56c5d` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=89fb56c5d)` | stdout |
| TA-2 meta-test (`sh .../env.sh python3 -m unittest -v scripts/tests/test_gateway_verdicts.py`) | 0 | 14 tests, OK | stdout |

## Files likely to conflict

- `docs/reports/test-arch-pilot-parity/README.md` (appended Part C at EOF).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).

## Follow-ups

- None for `declared_member_release_and_registry_nested.rs`.
- Remaining 303 unlocked gateway integration test suites in `LEGACY_UNLOCKED_GATEWAY_TESTS` (`scripts/gateway_verdicts.py`) continue to migrate opportunistically when touched by verdict-flipping cards.
