# TA-1: Shared Adversarial "Must-Never-Be-Safe" Corpus

**Card:** `TEST-ARCH-1-ADVERSARIAL-CORPUS` (plan direction B, card 1)  
**Branch:** `card/test-arch-1-adversarial-corpus`  
**Base:** `4cf544a12` (`main` with `integrate/r135` landed)  
**Measured tip:** `024a4ba6e`  
**Scope:** Tests and test tooling only (no changes under `crates/*/src/`, no CI or push-policy changes).

## Increment paragraph

**`TEST-ARCH-1-ADVERSARIAL-CORPUS` (2026-12-11, base `4cf544a12`).** Shared adversarial "must-never-be-Safe" C11/C99 corpus, Safe-by-design pin list, test-only rule entry-point registry, and mechanical enrollment meta-test ([report](../../reports/test-arch-1-adversarial-corpus/README.md)). Adds `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` (22 LLP64-safe enforced adversarial cases covering the 2026-12-10 `plain_scalar_copy` and `ConstScalarCursor` soundness incidents plus core `docs/agents/rules/*.md` refusal boundaries, including post-baseline r135 rules 118–121; 0 open findings remaining), `crates/qcore-c-gateway/tests/fixtures/safe_by_design_pins.json` (the 4 triaged Safe-by-design cases moved byte-identically with renamed IDs pinning rules 10k(5), 4/4b/62, 62+10k(5), and 10n(1)), `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` (mapping all 25 `crates/gateway-rules/registry.toml` rules plus 15 direct gateway rules including 118–121, and running direct unit-level boundary probes on `inout_realloc_slot`, `realloc_co_actual`, and `slot_move_co_actual`), `crates/qcore-c-gateway/tests/adversarial_never_safe.rs` (running all 22 adversarial cases and 4 Safe pins through `analyze_unrestricted_c11` plus 3 synthetic fail-closed self-checks), and `scripts/tests/test_adversarial_enrollment.py` (keeping the 266 pre-r135 base gateway rules frozen in `LEGACY_BASELINE_GATEWAY_RULES` so rules 118–121 must be enrolled in both the corpus and `rule_entry_points.rs`). Probing all 22 adversarial cases on `4cf544a12` yields 19 `Unknown` and 3 `Unsafe` (0 `Safe`, 0 open findings), and all 4 Safe-by-design pins return `Safe`. Scoped card gate (`gate_scope.py --base 4cf544a12`): 9 steps passed (12 Rust test units, 67 passed / 0 failed; 869 Python tests / 0 skipped); native and `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 fixture scan 0 hazards.

## What changed

| File | Role |
|---|---|
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` | Canonical JSON catalog (`schema_version: 1`) of 22 LLP64-safe C11/C99 must-never-be-Safe cases (all 22 enforced; 0 open findings; r135 rules 118, 119, 120, 121 promoted into `rule_refs` and `pending_rule_refs` dropped). |
| `crates/qcore-c-gateway/tests/fixtures/safe_by_design_pins.json` | Companion JSON catalog (`schema_version: 1`) of the 4 triaged Safe-by-design cases with byte-identical C sources, renamed IDs, and governing rule / Lean module citations. |
| `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` | Test-only registry (`REGISTERED_RULE_ENTRY_POINTS`) covering all 25 `crates/gateway-rules/registry.toml` rules plus 15 direct admission rules (including 118, 119, 120, 121), alignment check against `qcore_c_gateway::gateway_rules::REGISTRY`, and unit-level boundary probes for `inout_realloc_slot`, `realloc_co_actual`, and `slot_move_co_actual`. |
| `crates/qcore-c-gateway/tests/adversarial_never_safe.rs` | Integration test binary running all 22 adversarial cases and 4 Safe-by-design pins through `analyze_unrestricted_c11` (reusing `tests/support/clang_gap.rs`, `relational_post.qv`, and `slot_move_borrow.qv`), verifying `rule_entry_points.rs`, and running 3 synthetic fail-closed self-checks (retaining the `open-finding` mechanism and its self-test for future findings). |
| `scripts/tests/test_adversarial_enrollment.py` | Python meta-test using `scripts/tests/tracked_files.py` (constraint 29) to validate both JSON catalogs, keep the 266-rule `LEGACY_BASELINE_GATEWAY_RULES` allowlist frozen so post-baseline rules (118–121) must be enrolled in both `adversarial_never_safe.json` and `rule_entry_points.rs`, and run 5 fail-closed self-tests. |

## Triage outcome: Safe-by-design pins (`safe_by_design_pins.json`)

The four initial `open-finding` cases from base `3c2a20cb0` were triaged as **sound by design** under QCore's `c.resource` custody property: each took a different, Lean-backed admission path than its original ID claimed. All four were moved byte-identically into `crates/qcore-c-gateway/tests/fixtures/safe_by_design_pins.json` (asserted `Safe` by `safe_by_design_pins_are_safe`) and replaced in `adversarial_never_safe.json` by targeted inputs hitting the intended fail-closed boundaries:

| New pin ID (former ID) | Governing rule(s) & Lean module(s) | Probed verdict (`4cf544a12`) | Triage summary |
|---|---|---|---|
| `standalone-scalar-out-store-10k5` (`out-param-indirect-scalar-store`) | Rule 10k(5) (`docs/agents/rules/10k.md`); `QCore.OutParameterBodySummary` (`scalar_store_preserves_custody`) | `Safe` | Standalone non-atomic, non-volatile scalar store `*out_size = n` attaches `RefusedWrites::Sparing` and creates/transfers no custody; Rule 11r(7) applies only when sparing a live pointer out-slot `*X`. |
| `w4-free-wrapper-after-cursor-withhold` (`cursor-custody-call-arg`) | Rules 4, 4b, 62 (`docs/agents/rules/62.md`); `QCore.ConstScalarCursor` (`store_or_custody_refused`), `QCore.CustodyFreeCopy` (`withheld_keeps_the_report`) | `Safe` | `ConstScalarCursor` withholds `p`, leaving `UnknownAlias("s")` so W4 `bind_unresolved_formals` certifies `subject` as a validated `resource_released(s, nonnull)` wrapper. |
| `rule62-formal-copy-mutable-scalar-store` (`cursor-mutable-pointee`) | Rule 62 `FormalCopy` + Rule 10k(5); `QCore.CustodyFreeCopy` (`a_copy_is_admitted_exactly_on_a_read`), `QCore.OutParameterBodySummary` | `Safe` | Unstepped `char *p = s; *p = 'a';` is admitted by Rule 62 `FormalCopy` + Rule 10k(5) scalar store without consulting `ConstScalarCursor`. |
| `never-bound-multi-hop-member-addr-10n1` (`bound-untracked-multi-hop-addr`) | Rule 10n(1) (`docs/agents/rules/10n.md`); `QCore.TypedAccessPathPositionResiduals` (`an_address_with_every_hop_discharged_adds_no_diagnostic`) | `Safe` | Formal `p` is never bound in `subject`, so `&p->a->b` at `Borrowed` `q_observe` is admitted under Rule 10n(1) and never enters Rule 11d/118's bound-untracked path. |

## Parity evidence and base probe verdicts (`4cf544a12`)

Direction B is purely additive: zero existing tests, pinned verdicts, locks, or production files under `crates/*/src/` were modified or deleted. All 22 adversarial cases (including the 4 triage replacements) were probed on `4cf544a12` (`0` returned `Safe`, `19` `Unknown`, `3` `Unsafe`):

| Case ID | Contracts | Probed verdict (`4cf544a12`) | Rule refs | Primary diagnostic |
|---|---|---|---|---|
| `atomic-indirect-scalar-store` | `clang_gap` | `Unknown` | `11h`, `QCore.ScalarGlobalAndMemberAddr` | `Unsupported("store through *a without an out-parameter contract")` |
| `out-slot-char-store-poisons-frame` *(replacement)* | `clang_gap` | `Unknown` | `11r`, `QCore.OutParameterScalarFramePremise` | `Unsupported("owned result of resource API q_alloc stored through *buf without an out-parameter contract")` |
| `file-scope-scalar-read-into-local` | `clang_gap` | `Unknown` | `54`, `62`, `QCore.ScalarGlobalAndMemberAddr` | `UnknownAlias { variable: "g" }` |
| `file-scope-pointer-read-into-local` | `clang_gap` | `Unknown` | `54`, `62` | `UnknownAlias { variable: "g" }`, `UnknownAlias { variable: "p" }` |
| `cursor-uncontracted-call-arg` | `clang_gap` | `Unknown` | `62`, `QCore.ConstScalarCursor` | `UnknownAlias { variable: "s" }`, `Unsupported("call to uncontracted function u")` |
| `cursor-stepped-custody-release` *(replacement)* | `clang_gap` | `Unknown` | `62`, `QCore.ConstScalarCursor` | `UnknownAlias { variable: "p" }`, `UnknownAlias { variable: "s" }` |
| `cursor-indirect-fnptr-call-arg` | `clang_gap` | `Unknown` | `62`, `QCore.ConstScalarCursor` | `Unsupported("call to uncontracted function fn")` |
| `cursor-address-taken` | `clang_gap` | `Unknown` | `62`, `QCore.ConstScalarCursor` | `UnknownAlias { variable: "s" }`, `Unsupported("unsupported assignment expression")` |
| `cursor-mutable-pointee-step-return` *(replacement)* | `clang_gap` | `Unknown` | `62`, `QCore.ConstScalarCursor` | `UnknownAlias { variable: "p" }`, `UnknownAlias { variable: "s" }` |
| `stack-local-interior-return` | `clang_gap` | `Unknown` | `10k`, `11h`, `119` | `Unsupported("unmodeled call, aggregate or indirect access in return expression")` |
| `multi-formal-join-derived-return` | `clang_gap` | `Unknown` | `10k`, `10l`, `119` | `UnknownAlias { variable: "b" }`, `Unsupported("unmodeled call, aggregate or indirect access in return expression")` |
| `bound-untracked-multi-hop-addr` *(replacement)* | `clang_gap` | `Unknown` | `11d`, `118`, `QCore.BoundUntracked`, `QCore.BoundUntrackedStoreAndAddress` | `Unsupported("indirect memory access is outside the resource projection")` |
| `bound-untracked-tracked-root-store` | `clang_gap` | `Unsafe` | `11d`, `118`, `QCore.BoundUntracked`, `QCore.BoundUntrackedStoreAndAddress` | `Leak { acquisition_line: 13 }` |
| `void-cast-ptr-local-addr` | `clang_gap` | `Unknown` | `10l`, `62`, `121` | `UnknownAlias { variable: "p" }`, `Unsupported("call has an unmodeled formal address or borrowed expression")` |
| `void-cast-descriptor-addr` | `clang_gap` | `Unknown` | `10l`, `62`, `121` | `UnknownAlias { variable: "fd" }`, `Unsupported("call has an unmodeled formal address or borrowed expression")`, `Unsupported("nullable resource fd used by a non-null contract")` |
| `void-cast-scalar-custody-pos` | `clang_gap` | `Unknown` | `10l`, `62`, `121` | `Unsupported("arguments do not match resource contract for q_consume")` |
| `volatile-member-access` | `clang_gap` | `Unknown` | `11h`, `35`, `54`, `62`, `121`, `QCore.StorageDuration` | `Unsupported("indirect memory access is outside the resource projection")` |
| `tls-written-before-read` | `clang_gap` | `Unknown` | `54`, `QCore.ThreadLocalRead` | `UnknownAlias { variable: "p" }`, `UnknownAlias { variable: "x" }` |
| `relational-untested-call` | `clang_gap_relational` | `Unknown` | `11r`, `QCore.RelationalPost` | `Unsupported("call to rp_take ... (relational-untested)")` |
| `derived-null-premise-mixed` | `clang_gap` | `Unsafe` | `14n`, `11d`, `120` | `Leak { acquisition_line: 13 }` |
| `slot-move-co-actual-self` | `clang_gap_slot_move` | `Unknown` | `12x`, `QCore.SlotMoveCoActual` | `Unsupported("call to sm_cat with slot & b: slot-move-alias ...")` |
| `inout-realloc-slot-leak-on-null` | `clang_gap` | `Unsafe` | `117`, `QCore.InOutReallocSlot` | `Leak { acquisition_line: 13 }`, `Unsupported("in-out reallocated slot *slot: inout-realloc-slot-undecided ...")` |

## Rule 118–121 enrollment evidence

`LEGACY_BASELINE_GATEWAY_RULES` in `scripts/tests/test_adversarial_enrollment.py` remains frozen at the original 266 pre-r135 gateway rules from `3c2a20cb0`.
- **Before enrolling 118–121 on rebased tip `6d23c8eb6`:** `python3 -m unittest -v scripts/tests/test_adversarial_enrollment.py` exited **1** (`FAILED (failures=2)`), reporting all 8 missing enrollment entries (`118`, `119`, `120`, `121` each missing from `adversarial_never_safe.json` and `rule_entry_points.rs`).
- **After enrolling 118–121 in both files:** `python3 -m unittest -v scripts/tests/test_adversarial_enrollment.py` exited **0** (`Ran 8 tests ... OK`).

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

## Gate table (measured tip `024a4ba6e`, base `4cf544a12`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 4cf544a12 --out .../private/gate-2` | 0 | 9 steps passed (`mode: scoped`; `submodules`: 1 ok; `fmt`: ok; 5 scoped `clippy` targets: ok; `rust-suite`: 12 units, 12 summaries, 67 passed / 0 failed / 0 ignored; `python`: 869 tests / 0 skipped) | `private/gate-2/gate.json`, `private/gate-2/rust-suite/summary.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test adversarial_never_safe -- --nocapture` | 0 | 6 passed, 0 failed (22 enforced adversarial cases: 19 `Unknown`, 3 `Unsafe`, 0 open findings; 4 Safe-by-design pins: 4 `Safe`) | `private/gate-slot/20261210T234611Z-1086135-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --test adversarial_never_safe -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261210T234656Z-1088896-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py crates/qcore-c-gateway/tests/adversarial_never_safe.rs crates/qcore-c-gateway/tests/support/rule_entry_points.rs crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json crates/qcore-c-gateway/tests/fixtures/safe_by_design_pins.json` | 0 | `0 counted, 0 found` | stdout |
| `python3 -m unittest -v scripts/tests/test_adversarial_enrollment.py` | 0 | 8 tests, OK (after failing with 8 errors before enrolling rules 118–121) | stdout |

## Files likely to conflict

- `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerated by `python3 scripts/build_docs_index.py`; resolve by rerunning the generator).
- No implementation file conflicts with TA-4 or any existing file (all five implementation files are new on this branch).

## Follow-ups

- None open from TA-1; all four initial findings are resolved as Safe-by-design pins with targeted adversarial replacements, and r135 rules 118–121 are enrolled.
