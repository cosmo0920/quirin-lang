-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

/-!
# A checked right-shift measure with non-negativity precondition
(card W45-FB-MEASURE-SHIFT-PRECONDITION)

The abstract right-shift termination/progress measure rule extending
`crates/qcore-c-gateway/src/loop_measure.rs` (gateway rule 44) for `while (v)`
and `while (v > 0)` loops (such as `ipow` in `flb_scheduler.c:237`) where `v`
is unconditionally right-shifted by a constant `k` (`1 ≤ k < width`) on every
iteration with no other writes to `v` in the loop.

## What is proved

* **Termination in at most `w` steps (and `ceil(w / k)` steps in general).**
  For any `n : Nat` with `n < 2 ^ w`, iterating `n ↦ n / 2` reaches `0` in at
  most `w` steps (`halving_terminates_in_width`, `halving_run_bounded`,
  `shift_run_32_bounded`). More generally, for any shift amount `k ≥ 1`,
  iterating `n ↦ n / 2 ^ k` reaches `0` in at most `shiftBoundSteps w k =
  (w + k - 1) / k` steps (`shift_terminates_in_div_ceil`, `shift_run_bounded`).
* **Strict decrease.** While `n > 0` and `k ≥ 1`, `n / 2 ^ k < n`
  (`shift_step_strictly_decreases`).
* **Signed negative counterexample (necessity of `v >= 0`).** Under
  two's-complement arithmetic right shift (`Int.shiftRight`), `(-1 : Int) >>> k
  = -1` for every `k : Nat`, so `while (v)` starting at `-1` never reaches `0`
  (`neg_one_arith_shift_fixed`, `neg_one_shift_never_terminates`). Without a
  checked `v >= 0` precondition for signed `v`, the rule stays refused
  fail-closed.
* **Other refusals are necessary.** A zero shift (`k = 0`) never decreases a
  positive counter (`zero_shift_never_terminates`); a body write resetting `v`
  or a `continue` skipping the shift never exits
  (`written_shift_counter_never_exits`, `skipped_shift_never_exits`).
* **The decision.** `decideShift` mirrors the Rust rule's precedence; an
  admitted shape satisfies every premise the semantic theorems use
  (`an_admitted_shift_shape_meets_the_premises`), each refusal shape is
  refused, and `shiftDecideVectors` is shared with the Rust table
  `SHIFT_DECIDE_VECTORS` (`shift_decide_vectors_hold`).
-/

namespace QCore.ShiftMeasure

/-! ## Non-negative right-shift iteration -/

/-- One right shift by `k` bits on a non-negative integer: `n / 2 ^ k`. -/
def shiftStep (k n : Nat) : Nat := n / 2 ^ k

/-- `shiftStep k` applied `m` times. -/
def iterShift (k : Nat) : Nat → Nat → Nat
  | 0, n => n
  | m + 1, n => shiftStep k (iterShift k m n)

/-- Ceiling division `ceil(w / k)`: the exact maximum number of iterations for
a `w`-bit non-negative integer shifted right by `k ≥ 1` bits per iteration. -/
def shiftBoundSteps (w k : Nat) : Nat := (w + k - 1) / k

theorem shift_bound_steps_one (w : Nat) : shiftBoundSteps w 1 = w := by
  unfold shiftBoundSteps
  omega

theorem pow_two_pos (e : Nat) : 0 < 2 ^ e :=
  Nat.pow_pos (by omega)

theorem shift_step_strictly_decreases {k n : Nat} (hk : 1 ≤ k) (hn : 0 < n) :
    shiftStep k n < n := by
  unfold shiftStep
  have h2 : 2 ≤ 2 ^ k := by
    calc 2 = 2 ^ 1 := by simp
    _ ≤ 2 ^ k := Nat.pow_le_pow_right (by omega) hk
  exact Nat.div_lt_self hn (by omega)

theorem iterShift_eq_div (k m n : Nat) : iterShift k m n = n / 2 ^ (k * m) := by
  induction m with
  | zero =>
    simp [iterShift]
  | succ m ih =>
    simp only [iterShift, shiftStep, ih]
    rw [Nat.div_div_eq_div_mul, ← Nat.pow_add, Nat.mul_succ]

theorem shift_terminates_in_bound {w k m n : Nat} (hn : n < 2 ^ w)
    (hkm : w ≤ k * m) : iterShift k m n = 0 := by
  rw [iterShift_eq_div]
  have hpow : 2 ^ w ≤ 2 ^ (k * m) := Nat.pow_le_pow_right (by omega) hkm
  exact Nat.div_eq_of_lt (Nat.lt_of_lt_of_le hn hpow)

/-- For any `n : Nat` with `n < 2 ^ w`, iterating `n ↦ n / 2` reaches `0` in at
most `w` steps. -/
theorem halving_terminates_in_width {w n : Nat} (hn : n < 2 ^ w) :
    iterShift 1 w n = 0 :=
  shift_terminates_in_bound hn (by omega)

theorem width_le_mul_shiftBoundSteps {w k : Nat} (hk : 1 ≤ k) :
    w ≤ k * shiftBoundSteps w k := by
  unfold shiftBoundSteps
  have hdiv := Nat.div_add_mod (w + k - 1) k
  have hmod := Nat.mod_lt (w + k - 1) (by omega : 0 < k)
  omega

theorem shift_terminates_in_div_ceil {w k n : Nat} (hk : 1 ≤ k) (hn : n < 2 ^ w) :
    iterShift k (shiftBoundSteps w k) n = 0 :=
  shift_terminates_in_bound hn (width_le_mul_shiftBoundSteps hk)

/-! ## Runs -/

/-- A run of `steps` iterations from `n0`: at each test `j < steps`, the
counter `iterShift k j n0` is still positive (non-zero). -/
def ShiftRun (k n0 steps : Nat) : Prop :=
  ∀ j, j < steps → 0 < iterShift k j n0

theorem shift_run_prefix {k n0 steps m : Nat} (h : ShiftRun k n0 steps)
    (hm : m ≤ steps) : ShiftRun k n0 m := by
  intro j hj
  exact h j (Nat.lt_of_lt_of_le hj hm)

theorem shift_run_bounded_by {w k m n0 steps : Nat} (hn : n0 < 2 ^ w)
    (hkm : w ≤ k * m) (h : ShiftRun k n0 steps) : steps ≤ m := by
  exact Nat.le_of_not_lt fun hm => by
    have hpos := h m hm
    have hzero := shift_terminates_in_bound hn hkm
    omega

theorem shift_run_bounded {w k n0 steps : Nat} (hk : 1 ≤ k) (hn : n0 < 2 ^ w)
    (h : ShiftRun k n0 steps) : steps ≤ shiftBoundSteps w k :=
  shift_run_bounded_by hn (width_le_mul_shiftBoundSteps hk) h

theorem halving_run_bounded {w n0 steps : Nat} (hn : n0 < 2 ^ w)
    (h : ShiftRun 1 n0 steps) : steps ≤ w :=
  shift_run_bounded_by hn (by omega) h

theorem shift_run_32_bounded {n0 steps : Nat} (hn : n0 < 2 ^ 32)
    (h : ShiftRun 1 n0 steps) : steps ≤ 32 :=
  halving_run_bounded hn h

theorem shift_run_64_bounded {n0 steps : Nat} (hn : n0 < 2 ^ 64)
    (h : ShiftRun 1 n0 steps) : steps ≤ 64 :=
  halving_run_bounded hn h

theorem no_iteration_when_zero {k steps : Nat} (h : ShiftRun k 0 steps) :
    steps = 0 := by
  cases steps with
  | zero => rfl
  | succ m =>
    have hpos := h 0 (Nat.zero_lt_succ m)
    simp [iterShift] at hpos

/-! ## Necessity of refusals: counterexamples that never terminate -/

/-- `f` applied `m` times to an integer. -/
def iterInt (f : Int → Int) : Nat → Int → Int
  | 0, x => x
  | m + 1, x => f (iterInt f m x)

/-- Arithmetic right shift of `-1` by any `k : Nat` stays `-1`. -/
theorem neg_one_arith_shift_fixed (k : Nat) : ((-1 : Int) >>> k) = -1 := by
  change Int.negSucc (0 >>> k) = Int.negSucc 0
  simp

/-- Without the `v >= 0` precondition, a signed `while (v)` loop starting at
`-1` stays at `-1` (non-zero) after every number of arithmetic right shifts and
never terminates. -/
theorem neg_one_shift_never_terminates (k m : Nat) :
    iterInt (fun x => x >>> k) m (-1) = -1 ∧
    iterInt (fun x => x >>> k) m (-1) ≠ 0 := by
  induction m with
  | zero =>
    simp [iterInt]
  | succ m ih =>
    simp [iterInt, ih.1, neg_one_arith_shift_fixed]

/-- Shifting by `k = 0` leaves every positive value unchanged and never
terminates. -/
theorem zero_shift_never_terminates {n0 : Nat} (hn : 0 < n0) (m : Nat) :
    iterShift 0 m n0 = n0 ∧ 0 < iterShift 0 m n0 := by
  rw [iterShift_eq_div]
  simp [hn]

/-- A body write that resets `v` to `n0 > 0` prevents termination. -/
theorem written_shift_counter_never_exits {n0 : Nat} (hn : 0 < n0) (m : Nat) :
    iterInt (fun _ => (n0 : Int)) m n0 ≠ 0 := by
  cases m with
  | zero => simp [iterInt]; omega
  | succ _ => simp [iterInt]; omega

/-- A `continue` skipping the shift leaves `v` at `n0 > 0` on every iteration. -/
theorem skipped_shift_never_exits {n0 : Nat} (hn : 0 < n0) (m : Nat) :
    iterInt id m n0 ≠ 0 := by
  induction m with
  | zero => simp [iterInt]; omega
  | succ m ih => simpa [iterInt] using ih

/-! ## The decision -/

inductive ShiftRefusal where
  | notShiftLoop
  | counterNotLocalInteger
  | counterAddressTaken
  | opaqueControl
  | labelInLoop
  | counterWrittenInLoop
  | continueBeforeShift
  | shiftAmountOutOfRange
  | missingNonNegativePrecondition
  deriving DecidableEq, Repr

/-- The codes the Rust shift decision spells (`ShiftRefusal::code`). -/
def ShiftRefusal.code : ShiftRefusal → String
  | .notShiftLoop => "not-shift-loop"
  | .counterNotLocalInteger => "counter-not-local-integer"
  | .counterAddressTaken => "counter-address-taken"
  | .opaqueControl => "opaque-control"
  | .labelInLoop => "label-in-loop"
  | .counterWrittenInLoop => "counter-written-in-loop"
  | .continueBeforeShift => "continue-before-shift"
  | .shiftAmountOutOfRange => "shift-amount-out-of-range"
  | .missingNonNegativePrecondition => "missing-non-negative-precondition"

/-- The shift loop, abstracted as the Rust `ShiftShape`. -/
structure ShiftShape where
  isWhile : Bool
  conditionTestsVar : Bool
  unconditionalShift : Bool
  counterLocalInteger : Bool
  counterAddressTaken : Bool
  opaqueControl : Bool
  labelInLoop : Bool
  counterWrittenElsewhere : Bool
  continueBeforeShift : Bool
  shiftAmountInRange : Bool
  unsignedOrNonNegative : Bool
  deriving DecidableEq, Repr

/-- `none`: admitted with bit-width bound `ceil(width / k)`; otherwise the
first refusal in the Rust precedence. -/
def decideShift (s : ShiftShape) : Option ShiftRefusal :=
  if !s.isWhile || !s.conditionTestsVar || !s.unconditionalShift then some .notShiftLoop
  else if !s.counterLocalInteger then some .counterNotLocalInteger
  else if s.counterAddressTaken then some .counterAddressTaken
  else if s.opaqueControl then some .opaqueControl
  else if s.labelInLoop then some .labelInLoop
  else if s.counterWrittenElsewhere then some .counterWrittenInLoop
  else if s.continueBeforeShift then some .continueBeforeShift
  else if !s.shiftAmountInRange then some .shiftAmountOutOfRange
  else if !s.unsignedOrNonNegative then some .missingNonNegativePrecondition
  else none

theorem an_admitted_shift_shape_meets_the_premises {s : ShiftShape}
    (h : decideShift s = none) :
    s.isWhile = true ∧ s.conditionTestsVar = true ∧ s.unconditionalShift = true ∧
      s.counterLocalInteger = true ∧ s.counterAddressTaken = false ∧
      s.opaqueControl = false ∧ s.labelInLoop = false ∧
      s.counterWrittenElsewhere = false ∧ s.continueBeforeShift = false ∧
      s.shiftAmountInRange = true ∧ s.unsignedOrNonNegative = true := by
  obtain ⟨w, c, u, li, ca, oc, ll, cw, cb, sr, nn⟩ := s
  unfold decideShift at h
  cases w <;> cases c <;> cases u <;> cases li <;> cases ca <;> cases oc <;>
    cases ll <;> cases cw <;> cases cb <;> cases sr <;> cases nn <;>
    simp_all

/-- The base admitted shift shape. -/
def admittedShift : ShiftShape :=
  { isWhile := true, conditionTestsVar := true, unconditionalShift := true,
    counterLocalInteger := true, counterAddressTaken := false,
    opaqueControl := false, labelInLoop := false,
    counterWrittenElsewhere := false, continueBeforeShift := false,
    shiftAmountInRange := true, unsignedOrNonNegative := true }

theorem a_missing_nonneg_precondition_is_refused :
    decideShift { admittedShift with unsignedOrNonNegative := false } =
      some .missingNonNegativePrecondition := by
  rfl

theorem a_body_write_to_shift_counter_is_refused :
    decideShift { admittedShift with counterWrittenElsewhere := true } =
      some .counterWrittenInLoop := by
  rfl

theorem a_continue_before_shift_is_refused :
    decideShift { admittedShift with continueBeforeShift := true } =
      some .continueBeforeShift := by
  rfl

theorem an_out_of_range_shift_amount_is_refused :
    decideShift { admittedShift with shiftAmountInRange := false } =
      some .shiftAmountOutOfRange := by
  rfl

theorem an_address_taken_shift_counter_is_refused :
    decideShift { admittedShift with counterAddressTaken := true } =
      some .counterAddressTaken := by
  rfl

/-! ## Shared vectors -/

def shiftShapeOf : List Bool → ShiftShape
  | [w, c, u, li, ca, oc, ll, cw, cb, sr, nn] =>
      ⟨w, c, u, li, ca, oc, ll, cw, cb, sr, nn⟩
  | _ =>
      ⟨false, false, false, false, false, false, false, false, false, false, false⟩

def shiftOutcomeCode : Option ShiftRefusal → String
  | none => "admitted"
  | some r => r.code

/-- Identical to the Rust `SHIFT_DECIDE_VECTORS`. -/
def shiftDecideVectors : List (List Bool × String) := [
  ([true, true, true, true, false, false, false, false, false, true, true], "admitted"),
  ([false, true, true, true, false, false, false, false, false, true, true], "not-shift-loop"),
  ([true, false, true, true, false, false, false, false, false, true, true], "not-shift-loop"),
  ([true, true, false, true, false, false, false, false, false, true, true], "not-shift-loop"),
  ([true, true, true, false, false, false, false, false, false, true, true], "counter-not-local-integer"),
  ([true, true, true, true, true, false, false, false, false, true, true], "counter-address-taken"),
  ([true, true, true, true, false, true, false, false, false, true, true], "opaque-control"),
  ([true, true, true, true, false, false, true, false, false, true, true], "label-in-loop"),
  ([true, true, true, true, false, false, false, true, false, true, true], "counter-written-in-loop"),
  ([true, true, true, true, false, false, false, false, true, true, true], "continue-before-shift"),
  ([true, true, true, true, false, false, false, false, false, false, true], "shift-amount-out-of-range"),
  ([true, true, true, true, false, false, false, false, false, true, false], "missing-non-negative-precondition")
]

theorem shift_decide_vectors_hold :
    shiftDecideVectors.all (fun (g, code) => shiftOutcomeCode (decideShift (shiftShapeOf g)) == code) = true := by
  decide

end QCore.ShiftMeasure
