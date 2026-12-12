# CG20-LEAN: CG20 result-range transfer proved in Lean

**Card:** `CG20-LEAN` (discharging `CG20-RESULT-RANGE-TRANSFER-LEAN`)  
**Branch:** `card/cg20-range-transfer-lean`  
**Base:** `9bda386d5` (`main`)  
**Measured tip:** `c70427c1b`  
**Scope:** Lean model and proofs (`proof/QCore/CNumericRangeTransfer.lean`, `proof/AuditCNumericRangeTransfer.lean`), single-source `decision-vectors/1` schema extension (`int`, `pair_int`) and 71 transfer vectors (`crates/qcore-c-gateway/tests/vectors/c_numeric_range_transfer.vectors.json`), generated Lean vector module (`proof/QCore/Vectors/CNumericRangeTransferVectors.lean`), and Rust vector-binding + fail-closed self-tests (`crates/qcore-c-gateway/tests/unit/c_numeric.rs`). **Zero changes under `crates/*/src` or `compiler/src`**, zero pinned verdict moves, and `cg20_discharge_is_sound_exhaustively_at_width_eight` is retained unchanged as independent width-8 evidence.

## Increment paragraph

**`CG20-LEAN` (2026-12-12, base `9bda386d5`).** Proved soundness of CG20's C integer result-range transfers (`binary_interval`, `unary_interval`, `convert_interval` in `crates/qcore-c-gateway/src/c_numeric.rs`) for all widths and signednesses in `QCore.CNumericRangeTransfer` and bound the Lean model to the Rust kernel through single-source `decision-vectors/1` vectors, retiring `CG20-RESULT-RANGE-TRANSFER-LEAN` ([report](../../reports/cg20-range-transfer-lean/README.md)). Added `proof/QCore/CNumericRangeTransfer.lean` and `proof/AuditCNumericRangeTransfer.lean` with 12 audited theorems (plus 6 generated vector theorems in `proof/QCore/Vectors/CNumericRangeTransferVectors.lean`, 18 `#print axioms` checks total, standard axioms `propext`/`Classical.choice`/`Quot.sound` only, zero `sorry`, zero warnings under `-DwarningAsError=true`): fallback range soundness (`binary_eval_in_range`), master transfer soundness for every operator, signedness, conversion, and fallback arm (`binary_interval_sound`, `unary_interval_sound`, `convert_interval_sound`), result containment (`binary_interval_within`), and 7 composed discharge-chain theorems connecting transfers to `QCore.CNumeric`'s discharge rules (including `div_rem_seven_add_discharge_sound` for `a / 7 + a % 7`). Extended `decision-vectors/1` backward-compatibly (`scripts/gen_decision_vectors.py`, `crates/qcore-c-gateway/tests/support/decision_vectors.rs`, `scripts/tests/test_decision_vectors.py`) with `int` and `pair_int` kinds plus Python and Rust fail-closed self-tests, added 71 transfer vectors across 3 tables (`binary_interval`: 49, `unary_interval`: 10, `convert_interval`: 12) in `crates/qcore-c-gateway/tests/vectors/c_numeric_range_transfer.vectors.json`, and bound them to the real Rust functions in `crates/qcore-c-gateway/tests/unit/c_numeric.rs::cg20_range_transfer_vectors_match_lean` (0 diffs, retaining `cg20_discharge_is_sound_exhaustively_at_width_eight`). Zero changes under `crates/*/src` or `compiler/src`. Scoped card gate (`gate_scope.py --base 9bda386d5` on `c70427c1b`): 11 steps passed (`submodules`: 1 ok; `fmt`: ok; 6 scoped `clippy` steps: ok; `lean` full `check_lean_audits.py`: **628 audits**, up from 627; `python`: **915 tests / 0 skipped**; `rust-suite`: **15 units, 15 summaries, 1816 passed / 0 failed / 2 ignored**); `x86_64-pc-windows-msvc` Clippy exit 0; LLP64 scan `0 counted, 5 found`.

## 1. Inventory of transfer cases (`crates/qcore-c-gateway/src/c_numeric.rs`)

Every arm of `binary_interval` (`:865–1011`), `unary_interval` (`:1014–1033`), and `convert_interval` (`:1038–1075`) is inventoried below, together with its Lean proof in `QCore.CNumericRangeTransfer` and its binding vector IDs in `c_numeric_range_transfer.vectors.json`.

### `binary_interval(op, ty, a, b)`

| Arm | Condition / Signedness | Returned interval | Lean proof | Vector IDs |
|---|---|---|---|---|
| Constant-constant defined | `a.constant() = Some(x)`, `b.constant() = Some(y)`, `binary(op, ty, x, y) = Ok(v)` | `Interval::point(v)` | `binary_interval_sound` (constant branch) | `const_add_signed_ok`, `const_add_unsigned_wrap`, `const_bitand_signed_neg`, `const_bitor_signed_neg`, `const_bitxor_signed_neg` |
| Constant-constant fault | `a.constant() = Some(x)`, `b.constant() = Some(y)`, `binary(op, ty, x, y) = Err(_)` | `ty.full()` (fallback) | Vacuously defined (`binaryEval = .ok v` impossible); `binary_interval_within` | `const_add_signed_overflow_fallback`, `const_div_by_zero_fallback`, `const_div_min_neg1_fallback` |
| `Add` fits | `[a.lo + b.lo, a.hi + b.hi]` within `ty` (signed or unsigned) | `[a.lo + b.lo, a.hi + b.hi]` | `binary_interval_sound` (`.add`, `within = true`, `wrapU_eq_self` for unsigned) | `add_signed_exact`, `add_unsigned_exact`, `add_64_signed_exact` |
| `Add` fallback | exact interval outside `ty` (signed overflow or unsigned wrap) | `ty.full()` | `binary_eval_in_range` + `binary_interval_sound` | `add_signed_overflow_fallback`, `add_unsigned_wrap_fallback` |
| `Sub` fits | `[a.lo - b.hi, a.hi - b.lo]` within `ty` (signed or unsigned) | `[a.lo - b.hi, a.hi - b.lo]` | `binary_interval_sound` (`.sub`, `within = true`, `wrapU_eq_self` for unsigned) | `sub_signed_exact`, `sub_unsigned_exact` |
| `Sub` fallback | exact interval outside `ty` | `ty.full()` | `binary_eval_in_range` + `binary_interval_sound` | `sub_signed_underflow_fallback`, `sub_unsigned_underflow_fallback` |
| `Mul` nonneg fits | `a.lo >= 0 && b.lo >= 0`, `[0, m]` within `ty` | `[0, a.mag * b.mag]` | `binary_interval_sound` (`.mul`, nonneg branch) | `mul_signed_nonneg_exact`, `mul_unsigned_exact` |
| `Mul` mixed fits | `!(a.lo >= 0 && b.lo >= 0)`, `[-m, m]` within `ty` | `[-m, m]` | `binary_interval_sound` (`.mul`, signed-symmetric branch) | `mul_signed_mixed_exact` |
| `Mul` fallback | product overflows `u128`/`i128` or outside `ty` | `ty.full()` | `binary_eval_in_range` + `binary_interval_sound` | `mul_signed_overflow_fallback`, `mul_unsigned_64_huge_fallback` |
| `Div` divisor has 0 | `b.contains(0)` | `ty.full()` | `binary_eval_in_range` (`.div`) | `div_contains_zero_fallback` |
| `Div` nonneg / pos | `!b.contains(0)`, `a.lo >= 0 && b.lo > 0`, within `ty` | `[0, a.mag / least]` | `binary_interval_sound` (`.div`, nonneg branch) | `div_nonneg_pos_exact`, `div_unsigned_pos` |
| `Div` general | `!b.contains(0)`, other signs, within `ty` | `[-m, m]` | `binary_interval_sound` (`.div`, symmetric branch) | `div_signed_full_by_7`, `div_signed_neg_divisor` |
| `Div` final clamp | `[-m, m]` exceeds `ty` (e.g. `[-128, 0] / [-1, -1]` -> `m = 128`) | `ty.full()` | `clamp_sound` + `binary_eval_in_range` | `div_signed_min_neg1_clamp_fallback` |
| `Rem` divisor has 0 | `b.contains(0)` | `ty.full()` | `binary_eval_in_range` (`.rem`) | `rem_contains_zero_fallback` |
| `Rem` nonneg dividend | `!b.contains(0)`, `a.lo >= 0` | `[0, min(b.mag - 1, a.mag)]` | `binary_interval_sound` (`.rem`, `a.lo >= 0`) | `rem_nonneg_dividend`, `rem_small_dividend_tight` |
| `Rem` nonpos dividend | `!b.contains(0)`, `a.hi <= 0` | `[-m, 0]` | `binary_interval_sound` (`.rem`, `a.hi <= 0`) | `rem_nonpos_dividend` |
| `Rem` mixed dividend | `!b.contains(0)`, `a.lo < 0 < a.hi` | `[-m, m]` | `binary_interval_sound` (`.rem`, mixed branch) | `rem_mixed_dividend` |
| `Shr` nonneg + valid count | `a.lo >= 0 && 0 <= b.lo && b.hi < width` | `[a.lo >> b.hi, a.hi >> b.lo]` | `binary_interval_sound` (`.shr`, monotone division by `2^b`) | `shr_nonneg_exact`, `shr_unsigned_exact` |
| `Shr` fallback | `a.lo < 0` or count out of `[0, width)` | `ty.full()` | `binary_eval_in_range` (`.shr`) | `shr_neg_lhs_fallback`, `shr_bad_count_fallback` |
| `Shl` signed fits | `ty.signed`, `count_ok && a.lo >= 0`, `a.hi << b.hi <= ty.max()` | `[a.lo << b.lo, a.hi << b.hi]` | `binary_interval_sound` (`.shl`, signed monotone branch) | `shl_signed_exact` |
| `Shl` signed fallback | `ty.signed`, overflow / negative lhs / bad count | `ty.full()` | `binary_eval_in_range` (`.shl`, signed) | `shl_signed_overflow_fallback`, `shl_signed_neg_lhs_fallback`, `shl_signed_bad_count_fallback` |
| `Shl` unsigned fallback | `!ty.signed` (always) | `ty.full()` | `binary_eval_in_range` (`.shl`, unsigned `wrap_in_range`) | `shl_unsigned_always_fallback` |
| `And` nonneg | `a.lo >= 0 && b.lo >= 0` | `[0, min(a.hi, b.hi)]` | `binary_interval_sound` (`.bitAnd`, `Nat.and_le_left/right`) | `bitand_nonneg_exact` |
| `And` fallback | `a.lo < 0 || b.lo < 0` | `ty.full()` | `bitwise_and_inRange` (two's complement) | `bitand_signed_neg_fallback` |
| `Or` nonneg | `a.lo >= 0 && b.lo >= 0` | `[0, 2^bitWidth(max(a.hi, b.hi)) - 1]` | `binary_interval_sound` (`.bitOr`, `lt_two_pow_bitWidth` + `Nat.or_lt_two_pow`) | `bitor_nonneg_exact`, `bitor_zero_one_exact` |
| `Or` fallback | `a.lo < 0 || b.lo < 0` | `ty.full()` | `bitwise_or_inRange` (two's complement) | `bitor_signed_neg_fallback` |
| `Xor` nonneg | `a.lo >= 0 && b.lo >= 0` | `[0, 2^bitWidth(max(a.hi, b.hi)) - 1]` | `binary_interval_sound` (`.bitXor`, `lt_two_pow_bitWidth` + `Nat.xor_lt_two_pow`) | `bitxor_nonneg_exact` |
| `Xor` fallback | `a.lo < 0 || b.lo < 0` | `ty.full()` | `bitwise_xor_inRange` (two's complement) | `bitxor_signed_neg_fallback` |

### `unary_interval(op, ty, a)`

| Arm | Condition / Signedness | Returned interval | Lean proof | Vector IDs |
|---|---|---|---|---|
| `UnOp::Plus` | signed or unsigned | `a` | `unary_interval_sound` (`.plus`) | `plus_signed`, `plus_unsigned` |
| `UnOp::Not` signed | `ty.signed` | `[-a.hi - 1, -a.lo - 1]` | `unary_interval_sound` (`.bitNot`, `true`) | `bitnot_signed`, `bitnot_signed_full` |
| `UnOp::Not` unsigned | `!ty.signed` | `[ty.max() - a.hi, ty.max() - a.lo]` | `unary_interval_sound` (`.bitNot`, `false`) | `bitnot_unsigned` |
| `UnOp::Neg` | delegates to `binary_interval(Sub, ty, [0, 0], a)` | exact / wrapped / `ty.full()` | `unary_interval_sound` (`.neg` -> `binary_interval_sound .sub`) | `neg_signed_exact`, `neg_signed_min_overflow_fallback`, `neg_unsigned_zero`, `neg_unsigned_const_wrap`, `neg_unsigned_range_fallback` |

### `convert_interval(to, a, to_bool)`

| Arm | Condition / Signedness | Returned interval | Lean proof | Vector IDs |
|---|---|---|---|---|
| `_Bool` nonzero | `to_bool`, `a.lo > 0 || a.hi < 0` | `[1, 1]` | `convert_interval_sound` (`toBool = true`, nonzero) | `to_bool_strictly_pos`, `to_bool_strictly_neg` |
| `_Bool` zero | `to_bool`, `a.constant() == Some(0)` | `[0, 0]` | `convert_interval_sound` (`toBool = true`, zero) | `to_bool_zero_const` |
| `_Bool` spans zero | `to_bool`, otherwise | `[0, 1]` | `convert_interval_sound` (`toBool = true`, general) | `to_bool_spans_zero` |
| Signed fits | `!to_bool`, `to.signed`, `a.within(to)` | `a` | `convert_interval_sound` (`within = true`) | `signed_fits` |
| Signed fallback | `!to_bool`, `to.signed`, `!a.within(to)` | `to.full()` | `convert_interval_sound` (`s = true`, fallback) | `signed_overflow_fallback`, `signed_const_overflow_fallback` |
| Unsigned fits | `!to_bool`, `!to.signed`, `a.within(to)` | `a` | `convert_interval_sound` (`within = true`) | `unsigned_fits` |
| Unsigned const wrap | `!to_bool`, `!to.signed`, `!a.within(to)`, `a.constant() = Some(v)` | `point(wrap(to, v))` | `convert_interval_sound` (`s = false`, constant) | `unsigned_const_neg_wrap`, `unsigned_const_large_wrap`, `unsigned_64_const_neg_wrap` |
| Unsigned range fallback | `!to_bool`, `!to.signed`, `!a.within(to)`, non-constant | `to.full()` | `convert_interval_sound` (`s = false`, `convert_unsigned_defined`) | `unsigned_range_fallback` |

## 2. What changed, file by file

| File | Role |
|---|---|
| `proof/QCore/CNumericRangeTransfer.lean` | New sibling Lean module modeling `binaryInterval`, `unaryInterval`, and `convertInterval` for all widths and signednesses, with 12 audited soundness and composition theorems. |
| `proof/QCore/Vectors/CNumericRangeTransferVectors.lean` | Generated standalone Lean vector module (`by decide` theorems for all 71 transfer rows and table counts). |
| `proof/AuditCNumericRangeTransfer.lean` | New audit file checking `#print axioms` on all 12 transfer/composition theorems and all 6 generated vector theorems (18 checks total). |
| `proof/QCore.lean` | Regenerated via `python3 scripts/gen_lean_roots.py` / `scripts/gen_decision_vectors.py`. |
| `scripts/gen_decision_vectors.py` | Additive extension of `decision-vectors/1` with `int` and `pair_int` kinds (parenthesizing negative `Int` literals). |
| `scripts/tests/test_decision_vectors.py` | Added `test_self_check_int_and_pair_int_kinds` verifying formatting and fail-closed rejection of invalid `int` and `pair_int` values. |
| `crates/qcore-c-gateway/tests/support/decision_vectors.rs` | Additive support for `int` and `pair_int` kinds (`VectorRow::int`, `expected_int`, `expected_pair_int`, `value_as_i128` covering `i64::MIN..=u64::MAX`). |
| `crates/qcore-c-gateway/tests/vectors/c_numeric_range_transfer.vectors.json` | Canonical single-source `decision-vectors/1` table (71 vectors: 49 `binary_interval`, 10 `unary_interval`, 12 `convert_interval`). |
| `crates/qcore-c-gateway/tests/unit/c_numeric.rs` | Added `cg20_range_transfer_vectors_match_lean` binding all 71 rows to `binary_interval`, `unary_interval`, `convert_interval` via `VectorHarness`, plus fail-closed self-tests `decision_vectors_rejects_invalid_int_field` and `decision_vectors_rejects_invalid_pair_int_expected`. Retained `cg20_discharge_is_sound_exhaustively_at_width_eight`. |
| `docs/reports/cg20-range-transfer-lean/README.md` | This report. |
| `docs/reports/cg20-range-transfer-lean/integration-amendments.json` | `quirin-amendments/2` record retiring `CG20-RESULT-RANGE-TRANSFER-LEAN`. |
| `docs/reports/INDEX.md`, `docs/reports/README.md` | Regenerated via `python3 scripts/build_docs_index.py`. |

No file under `crates/*/src` or `compiler/src` was modified.

## 3. Theorems added (18 audited in `AuditCNumericRangeTransfer.lean`)

In `QCore.CNumericRangeTransfer` (12 theorems, all depending only on `propext`, `Classical.choice`, `Quot.sound`):

1. `binary_eval_in_range`: every defined binary operation (including two's-complement `&`, `|`, `^`) produces a value in `full w s` for all widths `w` and signednesses `s` (proving every fallback to `full w s` is sound).
2. `binary_interval_sound`: master transfer soundness for `binaryInterval` across all 10 operators, all widths `w`, both signednesses, constant fast-path, exact arms, and `full w s` fallbacks.
3. `unary_interval_sound`: master transfer soundness for `unaryInterval` (`+`, `~`, `-`) across all widths and both signednesses.
4. `convert_interval_sound`: master transfer soundness for `convertInterval` (`_Bool`, signed, unsigned, exact, constant wrap, and full-range fallback) across all widths.
5. `binary_interval_within`: whenever `binaryInterval` runs on in-range constant operands (or any non-constant operands), every member of the returned interval lies in `inRange w s`.
6. `binary_transfer_chain_discharge`: general composition — any sound interval discharge predicate applied to `binaryInterval`'s output excludes the fault on the concrete result.
7. `binary_binary_then_add_discharge_sound`: two earlier binary transfers feeding a signed addition whose `add_discharge_sound` premise holds cannot reach `.signedOverflow`.
8. `binary_then_div_discharge_sound`: an earlier binary transfer whose interval excludes `0` feeding a division/remainder divisor cannot reach `.divisionByZero`.
9. `binary_then_convert_discharge_sound`: an earlier binary transfer whose interval fits a signed target type discharges `.signedConversion` (`convert w' true v = .ok v`).
10. `unary_then_convert_discharge_sound`: an earlier unary transfer whose interval fits a signed target type discharges `.signedConversion`.
11. `convert_then_add_discharge_sound`: an earlier conversion feeding a signed addition whose `add_discharge_sound` premise holds cannot reach `.signedOverflow`.
12. `div_rem_seven_add_discharge_sound`: concrete instantiation of the CG20 motivating chain (`a / 7 + a % 7` on 32-bit signed `int`) discharging `.signedOverflow` for every `int` value `a`.

In `QCore.Vectors.CNumericRangeTransferVectors` (6 generated theorems):

13–14. `binary_interval_vectors_hold` & `binary_interval_vectors_count` (49 rows).  
15–16. `unary_interval_vectors_hold` & `unary_interval_vectors_count` (10 rows).  
17–18. `convert_interval_vectors_hold` & `convert_interval_vectors_count` (12 rows).

## 4. Rust binding, controls, and self-tests

- **Vector binding (`crates/qcore-c-gateway/tests/unit/c_numeric.rs::cg20_range_transfer_vectors_match_lean`):** loads `c_numeric_range_transfer.vectors.json` via `include_str!`, evaluates all 49 `binary_interval`, 10 `unary_interval`, and 12 `convert_interval` rows through the real Rust functions, asserts exact `(lo, hi)` equality against the Lean-proved expectations, and enforces exhaustive table coverage via `VectorHarness::finish()`.
- **Independent width-8 control:** `cg20_discharge_is_sound_exhaustively_at_width_eight` stays unchanged and passes.
- **Fail-closed self-tests:**
  - Python (`scripts/tests/test_decision_vectors.py::test_self_check_int_and_pair_int_kinds`): rejects booleans, floats, strings, nulls, and non-2-element arrays for `int` and `pair_int`.
  - Rust (`crates/qcore-c-gateway/tests/unit/c_numeric.rs::decision_vectors_rejects_invalid_int_field`, `decision_vectors_rejects_invalid_pair_int_expected`): verifies fail-closed panics on invalid `int` and `pair_int` JSON payloads.
- **Trust boundary (constraint 28):** the Lean theorems are abstract rule theorems over the Lean model bound to the Rust kernel by 71 single-source vectors (not extraction).

## 5. What stays open and findings

- **What stays open:** Nothing within `CG20-RESULT-RANGE-TRANSFER-LEAN`; every arm of `binary_interval`, `unary_interval`, and `convert_interval` is proved for all widths and bound by vectors. `CG20-RESULT-RANGE-TRANSFER-LEAN` is retired in `integration-amendments.json`.
- **Findings:** None. Every arm of the Rust kernel is sound and agrees 1:1 with the Lean model across all 71 transfer vectors (0 discrepancies).

## 6. Files likely to conflict

- `proof/QCore.lean` (generated; resolve by rerunning `python3 scripts/gen_lean_roots.py`).
- `scripts/gen_decision_vectors.py`, `scripts/tests/test_decision_vectors.py`, and `crates/qcore-c-gateway/tests/support/decision_vectors.rs` (if another card extends `decision-vectors/1`).
- `docs/reports/INDEX.md` and `docs/reports/README.md` (generated; resolve by rerunning `python3 scripts/build_docs_index.py`).

## 7. Gate table (measured tip `c70427c1b`, base `9bda386d5`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| Scoped card gate (`sh .../env.sh python3 scripts/gate_scope.py --base 9bda386d5 --out .../private/gate`) | 0 | **11 steps passed** (`submodules`: 1 ok; `fmt`: ok; 6 scoped `clippy` steps: ok; `lean` full `check_lean_audits.py`: **628 audits**; `python`: **915 tests / 0 skipped**; `rust-suite`: **15 units, 15 summaries, 1816 passed / 0 failed / 2 ignored**) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/slots/lean.json` |
| Targeted Rust unit tests (`sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- cg20 decision_vectors`) | 0 | 55 passed, 0 failed (includes `cg20_range_transfer_vectors_match_lean`, `cg20_discharge_is_sound_exhaustively_at_width_eight`, and both new Rust self-tests) | `private/gate-slot/20261212T000006Z-2958864-build.json` |
| Windows-target Clippy (`sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test -- -D warnings`) | 0 | 0 warnings | `private/gate-slot/20261212T000744Z-3035624-build.json` |
| LLP64 fixture scan (`python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py crates/qcore-c-gateway/tests/support/decision_vectors.rs crates/qcore-c-gateway/tests/unit/c_numeric.rs`) | 0 | `0 counted, 5 found` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `9 vector file(s), 9 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 20 tests, OK | stdout |
| `python3 scripts/apply_amendments.py docs/reports/cg20-range-transfer-lean/integration-amendments.json --check` | 0 | valid `quirin-amendments/2` | stdout |
| `python3 scripts/check_report_hygiene.py` | 0 | clean | stdout |
