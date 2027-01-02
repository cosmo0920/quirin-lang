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

import QCore.CNumeric

/-!
# C integer arithmetic fail-closed boundary (card CG20-NUMERIC-CORPUS-CENSUS)

Formalizes the fail-closed conformance boundary of the C integer arithmetic
property (`crates/qcore-c-gateway/src/c_numeric.rs` and
`crates/qcore-c-gateway/src/c_numeric_obligations.rs`):

* Every operation site emits one `Obligation` per reachable `Fault` case with
  status `discharged`, `open_`, or `violated`.
* `functionVerdict` certifies `NumericVerdict.safe` **if and only if** no
  construct was refused (`refused = []`) and every obligation at every site is
  `Status.discharged`. Any `open_` or `violated` obligation, or any refusal,
  yields `NumericVerdict.unknown` (never `NumericVerdict.safe`).

## Boundary

1. **Unguarded signed addition (`a + b` on arbitrary `int`)**:
   both operands have the full signed interval `[lo w true, hi w true]`; the
   exact sum interval overflows the type, leaving `Fault.signedOverflow` with
   status `Status.open_` and the function verdict `NumericVerdict.unknown`.
2. **Unguarded division/modulo (`a / b`, `a % b` on arbitrary `int`)**:
   the divisor's full signed interval contains `0` and `-1`, leaving
   `Fault.divisionByZero` and `Fault.quotientOverflow` with status
   `Status.open_` and the function verdict `NumericVerdict.unknown`.
3. **Unguarded left shift (`x << s` on arbitrary `int`)**:
   the shift count's full signed interval is neither non-negative nor `< w`,
   leaving `Fault.shiftCount`, `Fault.negativeLeftShift`, and
   `Fault.signedOverflow` with status `Status.open_` and the function verdict
   `NumericVerdict.unknown`.
4. **Constant signed overflow (`2147483647 + 1`), constant division by zero
   (`1 / 0`), and constant invalid shift (`1 << 32`)**:
   each reaches a fault on the constant operand pair, yielding
   `Status.violated` and `NumericVerdict.unknown` (never `NumericVerdict.safe`).
5. **Constant / guarded in-range arithmetic (`int x = 10 + 20; return x / 5;`)**:
   `10 + 20` discharges `Fault.signedOverflow`, and `x / 5` (with `x` in full
   32-bit `int` and divisor `5 ∉ {0, -1}`) discharges both
   `Fault.divisionByZero` and `Fault.quotientOverflow`, certifying
   `NumericVerdict.safe`; by `QCore.CNumeric`'s discharge soundness theorems,
   no concrete execution reaches any fault.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.NumericArithmeticBoundary

open QCore.CNumeric

/-- Function-level verdict of the C integer arithmetic property
(`c_numeric_obligations::NumericVerdict`). -/
inductive NumericVerdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Standing of a single fault obligation at a site (`c_numeric::Status`). -/
inductive Status where
  | discharged
  | open_
  | violated
  deriving DecidableEq, Repr

/-- One fault case and its standing (`c_numeric::Obligation`). -/
structure Obligation where
  fault : Fault
  status : Status
  deriving DecidableEq, Repr

/-- One operation site and its emitted obligations (`c_numeric_obligations::Site`). -/
structure Site where
  obligations : List Obligation
  deriving DecidableEq, Repr

/-- Whole-function summary of the numeric walker
(`c_numeric_obligations::FunctionNumeric`). -/
structure FunctionAnalysis where
  sites : List Site
  refused : List String
  deriving DecidableEq, Repr

/-- Combine `none` (no value in range faults) and `all` (every value faults)
into an `Obligation` (`c_numeric::decide`). -/
def decideObligation (fault : Fault) (none all : Bool) : Obligation :=
  let status :=
    if none then Status.discharged
    else if all then Status.violated
    else Status.open_
  ⟨fault, status⟩

/-- Fail-closed function verdict (`c_numeric_obligations::report`): `safe` iff
nothing was refused and every obligation of every site is `discharged`. -/
def functionVerdict (fn : FunctionAnalysis) : NumericVerdict :=
  if fn.refused.isEmpty &&
      fn.sites.all (fun s => s.obligations.all (fun o => o.status == Status.discharged)) then
    NumericVerdict.safe
  else
    NumericVerdict.unknown

theorem functionVerdict_eq_safe_iff (fn : FunctionAnalysis) :
    functionVerdict fn = .safe ↔
      fn.refused = [] ∧
        ∀ s ∈ fn.sites, ∀ o ∈ s.obligations, o.status = .discharged := by
  unfold functionVerdict
  cases href : fn.refused with
  | nil =>
    simp only [List.isEmpty_nil, Bool.true_and, true_and]
    by_cases h : (fn.sites.all fun s => s.obligations.all fun o => o.status == Status.discharged) = true
    · simp only [h, ↓reduceIte, true_iff]
      simp only [List.all_eq_true, beq_iff_eq] at h
      exact h
    · simp only [h, Bool.false_eq_true, ↓reduceIte, reduceCtorEq, false_iff]
      intro hall
      apply h
      simp only [List.all_eq_true, beq_iff_eq]
      exact hall
  | cons r rs =>
    simp only [List.isEmpty_cons, Bool.false_and, ↓reduceIte, reduceCtorEq, false_iff, not_and]
    intro h
    cases h

theorem refused_nonempty_yields_unknown (fn : FunctionAnalysis) (h : fn.refused ≠ []) :
    functionVerdict fn = .unknown := by
  cases href : fn.refused with
  | nil => exact (h href).elim
  | cons r rs => simp [functionVerdict, href]

theorem non_discharged_obligation_yields_unknown (fn : FunctionAnalysis)
    (s : Site) (hs : s ∈ fn.sites) (o : Obligation) (ho : o ∈ s.obligations)
    (hne : o.status ≠ .discharged) :
    functionVerdict fn = .unknown := by
  cases hv : functionVerdict fn with
  | unknown => rfl
  | safe =>
    have ⟨_, hall⟩ := (functionVerdict_eq_safe_iff fn).mp hv
    exact (hne (hall s hs o ho)).elim

theorem open_obligation_not_safe (fn : FunctionAnalysis)
    (s : Site) (hs : s ∈ fn.sites) (o : Obligation) (ho : o ∈ s.obligations)
    (hopen : o.status = .open_) :
    functionVerdict fn ≠ .safe := by
  have hu := non_discharged_obligation_yields_unknown fn s hs o ho (by rw [hopen]; decide)
  rw [hu]
  decide

theorem violated_obligation_not_safe (fn : FunctionAnalysis)
    (s : Site) (hs : s ∈ fn.sites) (o : Obligation) (ho : o ∈ s.obligations)
    (hviol : o.status = .violated) :
    functionVerdict fn ≠ .safe := by
  have hu := non_discharged_obligation_yields_unknown fn s hs o ho (by rw [hviol]; decide)
  rw [hu]
  decide

/-! ## Interval helpers mirroring `c_numeric::Interval` and `binary_interval` -/

/-- Full representable range of a `w`-bit integer type (`CType::full`). -/
def fullInterval (w : Nat) (s : Bool) : Interval :=
  ⟨lo w s, hi w s⟩

/-- Singleton interval for a known constant (`Interval::point`). -/
def pointInterval (v : Int) : Interval :=
  ⟨v, v⟩

/-- Decidable point membership in an interval (`Interval::contains`). -/
def intervalContainsB (i : Interval) (v : Int) : Bool :=
  decide (i.lo ≤ v ∧ v ≤ i.hi)

/-- Decidable containment of an interval inside a C type (`Interval::within`). -/
def intervalWithinB (w : Nat) (s : Bool) (i : Interval) : Bool :=
  decide (lo w s ≤ i.lo ∧ i.hi ≤ hi w s)

/-- Constant extraction (`Interval::constant`). -/
def intervalConst? (i : Interval) : Option Int :=
  if i.lo == i.hi then some i.lo else none

/-- Signed addition obligation (`c_numeric::binary_interval` for `BinOp::Add`,
signed). -/
def signedAddObligations (w : Nat) (a b : Interval) : List Obligation :=
  match intervalConst? a, intervalConst? b with
  | some x, some y =>
    let hit := decide (reaches .add w true .signedOverflow x y)
    [decideObligation .signedOverflow (!hit) hit]
  | _, _ =>
    let fits := intervalWithinB w true ⟨a.lo + b.lo, a.hi + b.hi⟩
    [decideObligation .signedOverflow fits false]

/-- Signed division / remainder obligations (`c_numeric::binary_interval` for
`BinOp::Div` / `BinOp::Rem`, signed). -/
def signedDivObligations (w : Nat) (a b : Interval) : List Obligation :=
  match intervalConst? a, intervalConst? b with
  | some x, some y =>
    let hitZero := decide (reaches .div w true .divisionByZero x y)
    let hitQuot := decide (reaches .div w true .quotientOverflow x y)
    [ decideObligation .divisionByZero (!hitZero) hitZero
    , decideObligation .quotientOverflow (!hitQuot) hitQuot ]
  | _, _ =>
    let noZero := !intervalContainsB b 0
    let allZero := intervalConst? b == some 0
    let noQuot := !intervalContainsB a (lo w true) || !intervalContainsB b (-1)
    [ decideObligation .divisionByZero noZero allZero
    , decideObligation .quotientOverflow noQuot false ]

/-- Signed left-shift obligations (`c_numeric::binary_interval` for
`BinOp::Shl`, signed). -/
def signedShlObligations (w : Nat) (a b : Interval) : List Obligation :=
  match intervalConst? a, intervalConst? b with
  | some x, some y =>
    let hitCnt := decide (reaches .shl w true .shiftCount x y)
    let hitNeg := decide (reaches .shl w true .negativeLeftShift x y)
    let hitOvf := decide (reaches .shl w true .signedOverflow x y)
    [ decideObligation .shiftCount (!hitCnt) hitCnt
    , decideObligation .negativeLeftShift (!hitNeg) hitNeg
    , decideObligation .signedOverflow (!hitOvf) hitOvf ]
  | _, _ =>
    let countOk := decide (0 ≤ b.lo ∧ b.hi < (w : Int))
    let countBad := decide (b.hi < 0 ∨ b.lo ≥ (w : Int))
    let nonNeg := decide (0 ≤ a.lo)
    let allNeg := decide (a.hi < 0)
    let ovfFits :=
      if countOk && nonNeg then
        decide (a.hi * (2 ^ b.hi.toNat : Nat) ≤ hi w true)
      else
        false
    [ decideObligation .shiftCount countOk countBad
    , decideObligation .negativeLeftShift nonNeg allNeg
    , decideObligation .signedOverflow ovfFits false ]

/-! ## General fail-closed theorems for unguarded operations -/

private theorem two_pow_ge_two {n : Nat} (h : 1 ≤ n) : 2 ≤ 2 ^ n := by
  have h1 : 2 ^ 1 ≤ 2 ^ n := Nat.pow_le_pow_right (by decide) h
  simpa using h1

private theorem fullInterval_signed_not_const (w : Nat) (hw : 2 ≤ w) :
    intervalConst? (fullInterval w true) = none := by
  unfold fullInterval intervalConst? lo hi
  have hpow : (2 : Int) ≤ (2 : Int) ^ (w - 1) := by
    have h := two_pow_ge_two (n := w - 1) (by omega)
    exact_mod_cast h
  simp
  omega

/-- Unguarded signed addition on arbitrary `w`-bit signed integers (`w ≥ 2`)
always emits an `open_` `SignedOverflow` obligation (never `discharged`). -/
theorem unguarded_signed_add_open (w : Nat) (hw : 2 ≤ w) :
    signedAddObligations w (fullInterval w true) (fullInterval w true) =
      [⟨.signedOverflow, .open_⟩] := by
  unfold signedAddObligations
  rw [fullInterval_signed_not_const w hw]
  unfold intervalWithinB fullInterval lo hi decideObligation
  have hpow : (2 : Int) ≤ (2 : Int) ^ (w - 1) := by
    have h := two_pow_ge_two (n := w - 1) (by omega)
    exact_mod_cast h
  simp
  omega

/-- Any function containing an unguarded signed addition on arbitrary `w`-bit
signed integers (`w ≥ 2`) has `functionVerdict = .unknown` (never `.safe`). -/
theorem unguarded_signed_add_not_safe (w : Nat) (hw : 2 ≤ w) (fn : FunctionAnalysis)
    (hs : ⟨signedAddObligations w (fullInterval w true) (fullInterval w true)⟩ ∈ fn.sites) :
    functionVerdict fn = .unknown := by
  apply non_discharged_obligation_yields_unknown fn
    ⟨signedAddObligations w (fullInterval w true) (fullInterval w true)⟩ hs
    ⟨.signedOverflow, .open_⟩
  · rw [unguarded_signed_add_open w hw]
    simp
  · decide

/-- Unguarded signed division/modulo on arbitrary `w`-bit signed integers
(`w ≥ 2`) leaves both `DivisionByZero` and `QuotientOverflow` `open_`. -/
theorem unguarded_signed_div_open (w : Nat) (hw : 2 ≤ w) :
    signedDivObligations w (fullInterval w true) (fullInterval w true) =
      [⟨.divisionByZero, .open_⟩, ⟨.quotientOverflow, .open_⟩] := by
  unfold signedDivObligations
  rw [fullInterval_signed_not_const w hw]
  unfold intervalContainsB fullInterval lo hi decideObligation
  have hpow : (2 : Int) ≤ (2 : Int) ^ (w - 1) := by
    have h := two_pow_ge_two (n := w - 1) (by omega)
    exact_mod_cast h
  simp
  omega

/-- Any function containing an unguarded signed division/modulo on arbitrary
`w`-bit signed integers (`w ≥ 2`) has `functionVerdict = .unknown`. -/
theorem unguarded_signed_div_not_safe (w : Nat) (hw : 2 ≤ w) (fn : FunctionAnalysis)
    (hs : ⟨signedDivObligations w (fullInterval w true) (fullInterval w true)⟩ ∈ fn.sites) :
    functionVerdict fn = .unknown := by
  apply non_discharged_obligation_yields_unknown fn
    ⟨signedDivObligations w (fullInterval w true) (fullInterval w true)⟩ hs
    ⟨.divisionByZero, .open_⟩
  · rw [unguarded_signed_div_open w hw]
    simp
  · decide

/-- Unguarded signed left shift on arbitrary `w`-bit signed integers (`w ≥ 2`)
leaves `ShiftCount`, `NegativeLeftShift`, and `SignedOverflow` `open_`. -/
theorem unguarded_signed_shl_open (w : Nat) (hw : 2 ≤ w) :
    signedShlObligations w (fullInterval w true) (fullInterval w true) =
      [⟨.shiftCount, .open_⟩, ⟨.negativeLeftShift, .open_⟩, ⟨.signedOverflow, .open_⟩] := by
  unfold signedShlObligations
  rw [fullInterval_signed_not_const w hw]
  unfold fullInterval lo hi decideObligation
  have hpow : (2 : Int) ≤ (2 : Int) ^ (w - 1) := by
    have h := two_pow_ge_two (n := w - 1) (by omega)
    exact_mod_cast h
  simp
  refine ⟨?_, ?_, ?_⟩
  · split
    · omega
    · split
      · omega
      · rfl
  · split
    · omega
    · split
      · omega
      · rfl
  · intro h1; omega

/-- Any function containing an unguarded signed left shift on arbitrary
`w`-bit signed integers (`w ≥ 2`) has `functionVerdict = .unknown`. -/
theorem unguarded_signed_shl_not_safe (w : Nat) (hw : 2 ≤ w) (fn : FunctionAnalysis)
    (hs : ⟨signedShlObligations w (fullInterval w true) (fullInterval w true)⟩ ∈ fn.sites) :
    functionVerdict fn = .unknown := by
  apply non_discharged_obligation_yields_unknown fn
    ⟨signedShlObligations w (fullInterval w true) (fullInterval w true)⟩ hs
    ⟨.shiftCount, .open_⟩
  · rw [unguarded_signed_shl_open w hw]
    simp
  · decide

/-! ## Concrete 32-bit `int` negative and positive controls -/

/-- Negative control 1: unguarded `a + b` on 32-bit `int` is `unknown`. -/
theorem int32_unguarded_add_unknown :
    functionVerdict ⟨[⟨signedAddObligations 32 (fullInterval 32 true) (fullInterval 32 true)⟩], []⟩ =
      .unknown := by
  decide

/-- Negative control 2: unguarded `a / b` on 32-bit `int` is `unknown`. -/
theorem int32_unguarded_div_unknown :
    functionVerdict ⟨[⟨signedDivObligations 32 (fullInterval 32 true) (fullInterval 32 true)⟩], []⟩ =
      .unknown := by
  decide

/-- Negative control 3: unguarded `x << s` on 32-bit `int` is `unknown`. -/
theorem int32_unguarded_shl_unknown :
    functionVerdict ⟨[⟨signedShlObligations 32 (fullInterval 32 true) (fullInterval 32 true)⟩], []⟩ =
      .unknown := by
  decide

/-- Negative control 4a: constant signed overflow `2147483647 + 1` on 32-bit
`int` yields `Status.violated` and `NumericVerdict.unknown`. -/
theorem int32_const_overflow_violated_unknown :
    signedAddObligations 32 (pointInterval 2147483647) (pointInterval 1) =
        [⟨.signedOverflow, .violated⟩] ∧
      functionVerdict ⟨[⟨signedAddObligations 32 (pointInterval 2147483647) (pointInterval 1)⟩], []⟩ =
        .unknown := by
  decide

/-- Negative control 4b: constant division by zero `1 / 0` on 32-bit `int`
yields `Status.violated` on `DivisionByZero` and `NumericVerdict.unknown`. -/
theorem int32_const_div_by_zero_violated_unknown :
    signedDivObligations 32 (pointInterval 1) (pointInterval 0) =
        [⟨.divisionByZero, .violated⟩, ⟨.quotientOverflow, .discharged⟩] ∧
      functionVerdict ⟨[⟨signedDivObligations 32 (pointInterval 1) (pointInterval 0)⟩], []⟩ =
        .unknown := by
  decide

/-- Negative control 4c: constant invalid shift `1 << 32` on 32-bit `int`
yields `Status.violated` on `ShiftCount` and `NumericVerdict.unknown`. -/
theorem int32_const_invalid_shift_violated_unknown :
    signedShlObligations 32 (pointInterval 1) (pointInterval 32) =
        [⟨.shiftCount, .violated⟩, ⟨.negativeLeftShift, .discharged⟩, ⟨.signedOverflow, .discharged⟩] ∧
      functionVerdict ⟨[⟨signedShlObligations 32 (pointInterval 1) (pointInterval 32)⟩], []⟩ =
        .unknown := by
  decide

/-- Positive control (`int x = 10 + 20; return x / 5;`):
* `10 + 20` discharges `SignedOverflow`;
* `x / 5` (with `x` in full 32-bit `int` and divisor `5`) discharges both
  `DivisionByZero` and `QuotientOverflow`;
* the whole function certifies `NumericVerdict.safe`. -/
theorem int32_const_in_range_add_and_div_certifies_safe :
    let addSite : Site := ⟨signedAddObligations 32 (pointInterval 10) (pointInterval 20)⟩
    let divSite : Site := ⟨signedDivObligations 32 (fullInterval 32 true) (pointInterval 5)⟩
    functionVerdict ⟨[addSite, divSite], []⟩ = .safe := by
  decide

/-- Concrete fault-freedom of the positive control via `QCore.CNumeric`'s
discharge soundness theorems: for every `x` in 32-bit signed `int`, neither
`10 + 20` nor `x / 5` reaches any C integer fault. -/
theorem int32_positive_control_no_concrete_fault (x : Int)
    (hx : (fullInterval 32 true).mem x) :
    ¬ reaches .add 32 true .signedOverflow 10 20 ∧
      ¬ reaches .div 32 true .divisionByZero x 5 ∧
      ¬ reaches .div 32 true .quotientOverflow x 5 := by
  refine ⟨?_, ?_, ?_⟩
  · exact add_discharge_sound 32 (pointInterval 10) (pointInterval 20)
      (by decide) 10 20 (by unfold pointInterval Interval.mem; dsimp; omega)
      (by unfold pointInterval Interval.mem; dsimp; omega)
  · exact division_discharge_sound .div 32 true (pointInterval 5)
      (by unfold pointInterval Interval.mem; dsimp; omega) x 5
      (by unfold pointInterval Interval.mem; dsimp; omega)
  · exact quotient_discharge_sound .div 32 (fullInterval 32 true) (pointInterval 5)
      (Or.inr (by unfold pointInterval Interval.mem; dsimp; omega)) x 5 hx
      (by unfold pointInterval Interval.mem; dsimp; omega)

/-- Summary conformance boundary theorem for `CG20-NUMERIC-CORPUS-CENSUS`:
unguarded signed addition, unguarded division, unguarded left shift, constant
signed overflow, constant division by zero, and constant invalid shift all stay
`NumericVerdict.unknown` (never `NumericVerdict.safe`), while constant in-range
arithmetic (`int x = 10 + 20; return x / 5;`) certifies `NumericVerdict.safe`. -/
theorem numeric_arithmetic_boundary_soundness :
    functionVerdict ⟨[⟨signedAddObligations 32 (fullInterval 32 true) (fullInterval 32 true)⟩], []⟩ = .unknown ∧
    functionVerdict ⟨[⟨signedDivObligations 32 (fullInterval 32 true) (fullInterval 32 true)⟩], []⟩ = .unknown ∧
    functionVerdict ⟨[⟨signedShlObligations 32 (fullInterval 32 true) (fullInterval 32 true)⟩], []⟩ = .unknown ∧
    functionVerdict ⟨[⟨signedAddObligations 32 (pointInterval 2147483647) (pointInterval 1)⟩], []⟩ = .unknown ∧
    functionVerdict ⟨[⟨signedDivObligations 32 (pointInterval 1) (pointInterval 0)⟩], []⟩ = .unknown ∧
    functionVerdict ⟨[⟨signedShlObligations 32 (pointInterval 1) (pointInterval 32)⟩], []⟩ = .unknown ∧
    functionVerdict ⟨[⟨signedAddObligations 32 (pointInterval 10) (pointInterval 20)⟩,
                      ⟨signedDivObligations 32 (fullInterval 32 true) (pointInterval 5)⟩], []⟩ = .safe := by
  exact ⟨int32_unguarded_add_unknown,
         int32_unguarded_div_unknown,
         int32_unguarded_shl_unknown,
         int32_const_overflow_violated_unknown.2,
         int32_const_div_by_zero_violated_unknown.2,
         int32_const_invalid_shift_violated_unknown.2,
         int32_const_in_range_add_and_div_certifies_safe⟩

end QCore.NumericArithmeticBoundary
