# TA-1: Shared Adversarial "Must-Never-Be-Safe" Corpus

**Card:** `TEST-ARCH-1-ADVERSARIAL-CORPUS` (plan direction B, card 1)  
**Branch:** `card/test-arch-1-adversarial-corpus`  
**Base:** `3c2a20cb0` (`fix/main-ci-bc3d7de08`)  
**Measured tip:** `e7abacb86`  
**Scope:** Tests and test tooling only (no changes under `crates/*/src/`, no CI or push-policy changes).

## Increment paragraph

**`TEST-ARCH-1-ADVERSARIAL-CORPUS` (2026-12-11, base `3c2a20cb0`).** Shared adversarial "must-never-be-Safe" C11/C99 corpus, test-only rule entry-point registry, and mechanical enrollment meta-test ([report](../../reports/test-arch-1-adversarial-corpus/README.md)). Adds `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` (22 LLP64-safe adversarial cases covering the 2026-12-10 `plain_scalar_copy` and `ConstScalarCursor` soundness incidents plus core `docs/agents/rules/*.md` refusal boundaries, with r135 rules 118–121 tracked in optional `pending_rule_refs`), `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` (mapping all 25 `crates/gateway-rules/registry.toml` rules plus 11 direct gateway rules and running direct unit-level boundary probes on `inout_realloc_slot`, `realloc_co_actual`, and `slot_move_co_actual`), `crates/qcore-c-gateway/tests/adversarial_never_safe.rs` (running every case through `analyze_unrestricted_c11` with synthetic mutation self-checks), and `scripts/tests/test_adversarial_enrollment.py` (freezing the 266 base gateway rules in `LEGACY_BASELINE_GATEWAY_RULES` and failing closed when any post-baseline gateway rule is not enrolled in both the corpus and the entry-point registry). Probing all 22 cases on `3c2a20cb0` surfaced **4 open soundness findings** returning `Safe` on the base (`out-param-indirect-scalar-store`, `cursor-custody-call-arg`, `cursor-mutable-pointee`, `bound-untracked-multi-hop-addr`), preserved verbatim with `"status": "open-finding"` and a tripwire that fails once fixed; the remaining 18 cases return `Unknown` (15) or `Unsafe` (3). Scoped card gate (`gate_scope.py --base 3c2a20cb0`): 9 steps passed (12 Rust test units, 66 passed / 0 failed; 868 Python tests / 0 skipped); native and `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 fixture scan 0 hazards.

## What changed

| File | Role |
|---|---|
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` | Canonical JSON catalog (`schema_version: 1`) of 22 LLP64-safe C11/C99 must-never-be-Safe cases (18 enforced, 4 marked `"status": "open-finding"` with base diagnoses; r135 rule numbers placed in optional `pending_rule_refs`). |
| `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` | Test-only registry (`REGISTERED_RULE_ENTRY_POINTS`) covering all 25 `crates/gateway-rules/registry.toml` rules plus 11 direct admission rules, alignment checker against `qcore_c_gateway::gateway_rules::REGISTRY`, and unit-level boundary probes for `inout_realloc_slot`, `realloc_co_actual`, and `slot_move_co_actual`. |
| `crates/qcore-c-gateway/tests/adversarial_never_safe.rs` | Integration test binary running all 22 cases through `analyze_unrestricted_c11` (reusing `tests/support/clang_gap.rs`, `relational_post.qv`, and `slot_move_borrow.qv`), verifying `rule_entry_points.rs`, and running 3 synthetic fail-closed self-checks. |
| `scripts/tests/test_adversarial_enrollment.py` | Python meta-test using `scripts/tests/tracked_files.py` (constraint 29) to validate corpus schema/references, enforce enrollment for any gateway rule outside the frozen 266-rule `LEGACY_BASELINE_GATEWAY_RULES` allowlist, and run 5 fail-closed self-tests. |

## Parity evidence and base probe verdicts (`3c2a20cb0`)

Direction B is purely additive: zero existing tests, pinned verdicts, locks, or production files under `crates/*/src/` were modified or deleted. Adding one integration test binary leaves `test_gate_scope_census.py` at 727 observed units of 800 (threshold 720.0, margin +7.0).

All 22 candidate cases were probed against `analyze_unrestricted_c11` on base `3c2a20cb0` before writing assertions:

| Case ID | Contracts | Base verdict (`3c2a20cb0`) | Status in corpus | Primary diagnostic / finding |
|---|---|---|---|---|
| `atomic-indirect-scalar-store` | `clang_gap` | `Unknown` | `enforced` | `Unsupported("store through *a without an out-parameter contract")` |
| `out-param-indirect-scalar-store` | `clang_gap` | **`Safe`** | **`open-finding`** | Admitted by scalar statement/deref store route without out-parameter contract or effective-type premise. |
| `file-scope-scalar-read-into-local` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "g" }` |
| `file-scope-pointer-read-into-local` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "g" }`, `UnknownAlias { variable: "p" }` |
| `cursor-uncontracted-call-arg` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "s" }`, `Unsupported("call to uncontracted function u")` |
| `cursor-custody-call-arg` | `clang_gap` | **`Safe`** | **`open-finding`** | `ConstScalarCursor` withholds `p`, then W4 `bind_unresolved_formals` retries with `s` bound owned and certifies `subject` as `resource_released(s)`. |
| `cursor-indirect-fnptr-call-arg` | `clang_gap` | `Unknown` | `enforced` | `Unsupported("call to uncontracted function fn")` |
| `cursor-address-taken` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "s" }`, `Unsupported("unsupported assignment expression")` |
| `cursor-mutable-pointee` | `clang_gap` | **`Safe`** | **`open-finding`** | Admitted via rule 62 formal-copy + scalar deref store through unbound formal `s`. |
| `stack-local-interior-return` | `clang_gap` | `Unknown` | `enforced` | `Unsupported("unmodeled call, aggregate or indirect access in return expression")` |
| `multi-formal-join-derived-return` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "b" }`, `Unsupported("unmodeled call, aggregate or indirect access in return expression")` |
| `bound-untracked-multi-hop-addr` | `clang_gap` | **`Safe`** | **`open-finding`** | `q_observe(&p->a->b)` admitted in `Borrowed` actual on unbound formal `p` without single-hop bound. |
| `bound-untracked-tracked-root-store` | `clang_gap` | `Unsafe` | `enforced` | `Leak { acquisition_line: 13 }` |
| `void-cast-ptr-local-addr` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "p" }`, `Unsupported("call has an unmodeled formal address or borrowed expression")` |
| `void-cast-descriptor-addr` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "fd" }`, `Unsupported("call has an unmodeled formal address or borrowed expression")` |
| `void-cast-scalar-custody-pos` | `clang_gap` | `Unknown` | `enforced` | `Unsupported("arguments do not match resource contract for q_consume")` |
| `volatile-member-access` | `clang_gap` | `Unknown` | `enforced` | `Unsupported("indirect memory access is outside the resource projection")` |
| `tls-written-before-read` | `clang_gap` | `Unknown` | `enforced` | `UnknownAlias { variable: "p" }`, `UnknownAlias { variable: "x" }` |
| `relational-untested-call` | `clang_gap_relational` | `Unknown` | `enforced` | `Unsupported("call to rp_take ... (relational-untested)")` |
| `derived-null-premise-mixed` | `clang_gap` | `Unsafe` | `enforced` | `Leak { acquisition_line: 13 }` |
| `slot-move-co-actual-self` | `clang_gap_slot_move` | `Unknown` | `enforced` | `Unsupported("call to sm_cat with slot & b: slot-move-alias ...")` |
| `inout-realloc-slot-leak-on-null` | `clang_gap` | `Unsafe` | `enforced` | `Leak { acquisition_line: 13 }`, `Unsupported("in-out reallocated slot *slot: inout-realloc-slot-undecided ...")` |

## Self-tests

- **Rust (`crates/qcore-c-gateway/tests/adversarial_never_safe.rs`):**
  1. `self_check_mutation_safe_verdict_fails_harness`: feeds a synthetic `AnalysisStatus::Safe` verdict for an enforced case into `check_verdict` and asserts a `SOUNDNESS REGRESSION` error naming the case ID.
  2. `self_check_open_finding_fixed_triggers_marker_removal`: verifies an `"open-finding"` case passes on `Safe` and fails with `FIXED OPEN FINDING` on `Unknown`.
  3. `self_check_rejects_safe_in_allowed_verdicts`: verifies `allowed_verdicts: ["Safe"]` is rejected fail-closed.
- **Python (`scripts/tests/test_adversarial_enrollment.py`):**
  1. `test_self_check_unenrolled_rule_id_fails_closed`: injects fake rule ID `"999-fake-rule"` and proves `check_enrollment` fails naming `"999-fake-rule"` for both `adversarial_never_safe.json` and `rule_entry_points.rs`.
  2. `test_self_check_enrolled_new_rule_passes`: proves enrolling `"999-fake-rule"` in both files satisfies `check_enrollment`.
  3. `test_self_check_safe_in_allowed_verdicts_fails_closed`: proves `"Safe"` in `allowed_verdicts` fails validation.
  4. `test_self_check_unknown_rule_ref_fails_closed`: proves unknown rule IDs and nonexistent `QCore.*` Lean modules fail validation.
  5. `test_self_check_open_finding_without_diagnosis_fails_closed`: proves `"open-finding"` without a non-empty `diagnosis` fails validation.

## Gate table (measured tip `e7abacb86`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 3c2a20cb0 --out private/gate` | 0 | 9 steps passed (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; 5 scoped `clippy` targets: ok; `rust-suite`: 12 units, 12 summaries, 66 passed / 0 failed / 0 ignored; `python`: 868 tests / 0 skipped) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test adversarial_never_safe -- --nocapture` | 0 | 5 passed, 0 failed (22 corpus cases: 18 enforced non-Safe, 4 open findings) | `private/gate-slot/20261210T182126Z-3915643-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy -p qcore-c-gateway --test adversarial_never_safe -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261210T182141Z-3916111-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --test adversarial_never_safe -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261210T182156Z-3916543-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py crates/qcore-c-gateway/tests/adversarial_never_safe.rs crates/qcore-c-gateway/tests/support/rule_entry_points.rs crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` | 0 | `0 counted, 0 found` | stdout |
| `python3 -m unittest -v scripts/tests/test_adversarial_enrollment.py` | 0 | 7 tests, OK | stdout |

## Files likely to conflict

- `docs/reports/INDEX.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- No implementation file conflicts with TA-4 or any existing file (all four implementation files are new).

## Follow-ups

1. Triage the 4 `"open-finding"` cases (`out-param-indirect-scalar-store`, `cursor-custody-call-arg`, `cursor-mutable-pointee`, `bound-untracked-multi-hop-addr`): either fix the over-admission in `qcore-c-gateway` or, where a W4 summary derivation is intended semantics (e.g., `cursor-custody-call-arg` certifying `resource_released(s)`), clarify the boundary and add a non-wrapper adversarial shape.
2. When `integrate/r135` lands (rules 118, 119, 120a, 121), promote `pending_rule_refs` into `rule_refs` and enroll those rule IDs in `crates/qcore-c-gateway/tests/support/rule_entry_points.rs`.
