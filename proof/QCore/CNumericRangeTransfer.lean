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

/-! Result-range transfer soundness for `QCore.CNumeric` (card CG20-LEAN,
discharging `CG20-RESULT-RANGE-TRANSFER-LEAN`).

Mirrors `binary_interval`, `unary_interval`, and `convert_interval` in
`crates/qcore-c-gateway/src/c_numeric.rs` for all widths `w ≥ 1` that the
kernel admits (not only width 8), and proves:
* for every binary operator (`+ - * / % << >> & | ^`), unary operator
  (`+ ~ -`), and integer conversion (`_Bool`, signed, unsigned), if the
  operands lie in their input intervals and the C operation is defined, then
  the C result lies in the interval returned by the transfer;
* every fallback to the full type range is sound because every defined C
  result lies in `full w s`;
* composition: a later site's discharge (`QCore.CNumeric`'s discharge rules)
  stays sound when its operand intervals come from earlier transfers.

Bound to the Rust kernel by single-source vectors in
`crates/qcore-c-gateway/tests/vectors/c_numeric_range_transfer.vectors.json`
(`QCore.Vectors.CNumericRangeTransferVectors`). -/
namespace QCore.CNumericRangeTransfer

open QCore.CNumeric

/-! ## Interval helpers -/

instance : DecidableEq Interval := fun a b =>
  if h1 : a.lo = b.lo then
    if h2 : a.hi = b.hi then
      isTrue (by cases a; cases b; simp_all)
    else
      isFalse (by intro h; cases h; exact h2 rfl)
  else
    isFalse (by intro h; cases h; exact h1 rfl)

/-- Full closed range of a `w`-bit integer type with signedness `s`. -/
def full (w : Nat) (s : Bool) : Interval := ⟨lo w s, hi w s⟩

/-- Point interval `[v, v]`. -/
def point (v : Int) : Interval := ⟨v, v⟩

/-- `some v` when the interval is a single point `[v, v]`. -/
def constant (i : Interval) : Option Int :=
  if i.lo == i.hi then some i.lo else none

/-- Decidable containment check `i.lo ≤ v ∧ v ≤ i.hi`. -/
def contains (i : Interval) (v : Int) : Bool :=
  decide (i.lo ≤ v ∧ v ≤ i.hi)

/-- Whether every value of `i` lies in the `w`-bit type (`s`). -/
def within (i : Interval) (w : Nat) (s : Bool) : Bool :=
  decide (lo w s ≤ i.lo ∧ i.hi ≤ hi w s)

/-- Largest absolute value in `i` (`Interval::magnitude`). -/
def magnitude (i : Interval) : Nat :=
  max i.lo.natAbs i.hi.natAbs

/-- Structurally recursive binary length (`0` for `0`; exact `128 - x.leading_zeros()`
for every `x < 2 ^ 128`, and `n < 2 ^ bitWidth n` for all `n : Nat`). -/
def bitWidthAux : Nat → Nat → Nat
  | 0, n => n
  | fuel + 1, n => if n = 0 then 0 else bitWidthAux fuel (n / 2) + 1

def bitWidth (n : Nat) : Nat := bitWidthAux 128 n

/-! ## Two's-complement bitwise operations on `Int` -/

/-- Bitwise difference `a & ~b` on `Nat`. -/
def natDiff (a b : Nat) : Nat := a &&& (a ^^^ b)

/-- Two's-complement bitwise AND on `Int` (`Int.negSucc n = -(n + 1) = ~n`). -/
def intAnd : Int → Int → Int
  | .ofNat m, .ofNat n => .ofNat (m &&& n)
  | .ofNat m, .negSucc n => .ofNat (natDiff m n)
  | .negSucc m, .ofNat n => .ofNat (natDiff n m)
  | .negSucc m, .negSucc n => .negSucc (m ||| n)

/-- Two's-complement bitwise OR on `Int`. -/
def intOr : Int → Int → Int
  | .ofNat m, .ofNat n => .ofNat (m ||| n)
  | .ofNat m, .negSucc n => .negSucc (natDiff n m)
  | .negSucc m, .ofNat n => .negSucc (natDiff m n)
  | .negSucc m, .negSucc n => .negSucc (m &&& n)

/-- Two's-complement bitwise XOR on `Int`. -/
def intXor : Int → Int → Int
  | .ofNat m, .ofNat n => .ofNat (m ^^^ n)
  | .ofNat m, .negSucc n => .negSucc (m ^^^ n)
  | .negSucc m, .ofNat n => .negSucc (m ^^^ n)
  | .negSucc m, .negSucc n => .ofNat (m ^^^ n)

/-! ## Concrete C semantics for all transfer operators -/

/-- All 10 binary operators of `c_numeric::BinOp`. -/
inductive TransferOp where
  | add | sub | mul | div | rem | shl | shr | bitAnd | bitOr | bitXor
  deriving DecidableEq, Repr

/-- All 3 unary operators of `c_numeric::UnOp`. -/
inductive UnOp where
  | neg | bitNot | plus
  deriving DecidableEq, Repr

/-- Concrete binary evaluation (`c_numeric::binary`) extended with two's-complement
bitwise `&`, `|`, `^`. -/
def binaryEval (op : TransferOp) (w : Nat) (s : Bool) (a b : Int) : Outcome :=
  match op with
  | .add => kernel .add w s a b
  | .sub => kernel .sub w s a b
  | .mul => kernel .mul w s a b
  | .div => kernel .div w s a b
  | .rem => kernel .rem w s a b
  | .shl => kernel .shl w s a b
  | .shr => kernel .shr w s a b
  | .bitAnd => .ok (intAnd a b)
  | .bitOr => .ok (intOr a b)
  | .bitXor => .ok (intXor a b)

/-- Concrete unary evaluation (`c_numeric::unary`). -/
def unaryEval (op : UnOp) (w : Nat) (s : Bool) (a : Int) : Outcome :=
  match op with
  | .plus => .ok a
  | .bitNot => .ok (if s then -a - 1 else hi w false - a)
  | .neg => kernel .sub w s 0 a

/-- Concrete integer conversion (`c_numeric::convert`), including `_Bool`. -/
def convertEval (w : Nat) (s : Bool) (toBool : Bool) (v : Int) : Outcome :=
  if toBool then .ok (if v = 0 then 0 else 1)
  else convert w s v

/-! ## Interval transfers mirroring `c_numeric.rs` -/

/-- Non-constant branch of `c_numeric::binary_interval`, before the final `within` clamp. -/
def binaryIntervalRaw (op : TransferOp) (w : Nat) (s : Bool) (a b : Interval) : Interval :=
  match op with
  | .add =>
    let exact : Interval := ⟨a.lo + b.lo, a.hi + b.hi⟩
    if within exact w s then exact else full w s
  | .sub =>
    let exact : Interval := ⟨a.lo - b.hi, a.hi - b.lo⟩
    if within exact w s then exact else full w s
  | .mul =>
    let m : Int := ((magnitude a * magnitude b : Nat) : Int)
    let exact : Interval := if 0 ≤ a.lo ∧ 0 ≤ b.lo then ⟨0, m⟩ else ⟨-m, m⟩
    if within exact w s then exact else full w s
  | .div =>
    if contains b 0 then full w s
    else
      let least : Nat := (if 0 < b.lo then b.lo else -b.hi).natAbs
      let m : Int := ((magnitude a / least : Nat) : Int)
      if 0 ≤ a.lo ∧ 0 < b.lo then ⟨0, m⟩ else ⟨-m, m⟩
  | .rem =>
    if contains b 0 then full w s
    else
      let m : Int := ((min (magnitude b - 1) (magnitude a) : Nat) : Int)
      if 0 ≤ a.lo then ⟨0, m⟩
      else if a.hi ≤ 0 then ⟨-m, 0⟩
      else ⟨-m, m⟩
  | .shr =>
    let countOkB := decide (0 ≤ b.lo ∧ b.hi < (w : Int))
    if 0 ≤ a.lo ∧ countOkB = true then
      ⟨a.lo / ((2 ^ b.hi.toNat : Nat) : Int), a.hi / ((2 ^ b.lo.toNat : Nat) : Int)⟩
    else full w s
  | .shl =>
    let countOkB := decide (0 ≤ b.lo ∧ b.hi < (w : Int))
    if s then
      if countOkB = true ∧ 0 ≤ a.lo then
        let bound : Int := a.hi * ((2 ^ b.hi.toNat : Nat) : Int)
        if bound ≤ hi w true then
          ⟨a.lo * ((2 ^ b.lo.toNat : Nat) : Int), bound⟩
        else full w s
      else full w s
    else full w s
  | .bitAnd =>
    if 0 ≤ a.lo ∧ 0 ≤ b.lo then ⟨0, min a.hi b.hi⟩ else full w s
  | .bitOr | .bitXor =>
    if 0 ≤ a.lo ∧ 0 ≤ b.lo then
      let bits := bitWidth (max a.hi b.hi).toNat
      ⟨0, ((2 ^ bits : Nat) : Int) - 1⟩
    else full w s

/-- Interval result of `c_numeric::binary_interval`. -/
def binaryInterval (op : TransferOp) (w : Nat) (s : Bool) (a b : Interval) : Interval :=
  match constant a, constant b with
  | some x, some y =>
    match binaryEval op w s x y with
    | .ok v => point v
    | .error _ => full w s
  | _, _ =>
    let raw := binaryIntervalRaw op w s a b
    if within raw w s then raw else full w s

/-- Interval result of `c_numeric::unary_interval`. -/
def unaryInterval (op : UnOp) (w : Nat) (s : Bool) (a : Interval) : Interval :=
  match op with
  | .plus => a
  | .bitNot =>
    if s then ⟨-a.hi - 1, -a.lo - 1⟩
    else ⟨hi w false - a.hi, hi w false - a.lo⟩
  | .neg => binaryInterval .sub w s (point 0) a

/-- Interval result of `c_numeric::convert_interval`. -/
def convertInterval (w : Nat) (s : Bool) (a : Interval) (toBool : Bool) : Interval :=
  if toBool then
    if 0 < a.lo ∨ a.hi < 0 then point 1
    else if constant a = some 0 then point 0
    else ⟨0, 1⟩
  else if within a w s then a
  else if s then full w true
  else
    match constant a with
    | some v => point (wrapU w v)
    | none => full w false

/-- Tuple-returning wrappers for `decision-vectors/1` (`output_kind: "pair_int"`). -/
def binaryIntervalBounds (op : TransferOp) (w : Nat) (s : Bool)
    (alo ahi blo bhi : Int) : Int × Int :=
  let r := binaryInterval op w s ⟨alo, ahi⟩ ⟨blo, bhi⟩
  (r.lo, r.hi)

def unaryIntervalBounds (op : UnOp) (w : Nat) (s : Bool) (alo ahi : Int) : Int × Int :=
  let r := unaryInterval op w s ⟨alo, ahi⟩
  (r.lo, r.hi)

def convertIntervalBounds (w : Nat) (s : Bool) (alo ahi : Int) (toBool : Bool) : Int × Int :=
  let r := convertInterval w s ⟨alo, ahi⟩ toBool
  (r.lo, r.hi)

/-! ## Arithmetic & bitwise lemmas -/

private theorem zero_in_range (w : Nat) (s : Bool) : inRange w s 0 := by
  unfold inRange lo hi
  cases s
  · have h1 : (1 : Int) ≤ ((2 ^ w : Nat) : Int) := by exact_mod_cast Nat.one_le_two_pow
    simp only [Bool.false_eq_true, ite_false]; omega
  · have h1 : (1 : Int) ≤ ((2 ^ (w - 1) : Nat) : Int) := by exact_mod_cast Nat.one_le_two_pow
    simp only [ite_true]; omega

private theorem natAbs_le_magnitude {i : Interval} {x : Int} (hx : i.mem x) :
    x.natAbs ≤ magnitude i := by
  unfold Interval.mem at hx
  unfold magnitude
  omega

private theorem wrapU_eq_self {w : Nat} {v : Int} (h : inRange w false v) :
    wrapU w v = v := by
  unfold inRange lo hi at h
  simp only [Bool.false_eq_true, ite_false] at h
  unfold wrapU
  exact Int.emod_eq_of_lt h.1 (by omega)

private theorem lt_two_pow_bitWidthAux (fuel n : Nat) : n < 2 ^ bitWidthAux fuel n := by
  induction fuel generalizing n with
  | zero => exact Nat.lt_two_pow_self
  | succ f ih =>
    unfold bitWidthAux
    split
    · subst_vars; decide
    · have hrec := ih (n / 2)
      rw [Nat.pow_succ]
      omega

private theorem lt_two_pow_bitWidth (n : Nat) : n < 2 ^ bitWidth n :=
  lt_two_pow_bitWidthAux 128 n

private theorem ofNat_inRange_signed {w : Nat} {n : Nat} (h : inRange w true (Int.ofNat n)) :
    n < 2 ^ (w - 1) := by
  unfold inRange lo hi at h
  simp only [ite_true, Int.ofNat_eq_natCast] at h
  omega

private theorem negSucc_inRange_signed {w : Nat} {n : Nat}
    (h : inRange w true (Int.negSucc n)) : n < 2 ^ (w - 1) := by
  unfold inRange lo hi at h
  simp only [ite_true] at h
  omega

private theorem ofNat_inRange_unsigned {w : Nat} {n : Nat} (h : inRange w false (Int.ofNat n)) :
    n < 2 ^ w := by
  unfold inRange lo hi at h
  simp only [Bool.false_eq_true, ite_false, Int.ofNat_eq_natCast] at h
  omega

private theorem inRange_of_ofNat_lt {w : Nat} {n : Nat} (h : n < 2 ^ (w - 1)) :
    inRange w true (Int.ofNat n) := by
  unfold inRange lo hi
  simp only [ite_true, Int.ofNat_eq_natCast]
  omega

private theorem inRange_of_negSucc_lt {w : Nat} {n : Nat} (h : n < 2 ^ (w - 1)) :
    inRange w true (Int.negSucc n) := by
  unfold inRange lo hi
  simp only [ite_true]
  omega

private theorem natDiff_le_left (a b : Nat) : natDiff a b ≤ a :=
  Nat.and_le_left

private theorem bitwise_and_inRange (w : Nat) (s : Bool) (a b : Int)
    (ha : inRange w s a) (hb : inRange w s b) : inRange w s (intAnd a b) := by
  cases s
  · cases a with
    | ofNat m =>
      cases b with
      | ofNat n =>
        have hm := ofNat_inRange_unsigned ha
        have hle : m &&& n ≤ m := Nat.and_le_left
        unfold intAnd inRange lo hi
        simp only [Bool.false_eq_true, ite_false, Int.ofNat_eq_natCast]; omega
      | negSucc n =>
        unfold inRange lo at hb; simp at hb
    | negSucc m =>
      unfold inRange lo at ha; simp at ha
  · cases a with
    | ofNat m =>
      have hm := ofNat_inRange_signed ha
      cases b with
      | ofNat n =>
        exact inRange_of_ofNat_lt (Nat.lt_of_le_of_lt Nat.and_le_left hm)
      | negSucc n =>
        exact inRange_of_ofNat_lt (Nat.lt_of_le_of_lt (natDiff_le_left m n) hm)
    | negSucc m =>
      have hm := negSucc_inRange_signed ha
      cases b with
      | ofNat n =>
        have hn := ofNat_inRange_signed hb
        exact inRange_of_ofNat_lt (Nat.lt_of_le_of_lt (natDiff_le_left n m) hn)
      | negSucc n =>
        have hn := negSucc_inRange_signed hb
        exact inRange_of_negSucc_lt (Nat.or_lt_two_pow hm hn)

private theorem bitwise_or_inRange (w : Nat) (s : Bool) (a b : Int)
    (ha : inRange w s a) (hb : inRange w s b) : inRange w s (intOr a b) := by
  cases s
  · cases a with
    | ofNat m =>
      cases b with
      | ofNat n =>
        have hm := ofNat_inRange_unsigned ha
        have hn := ofNat_inRange_unsigned hb
        have hlt := Nat.or_lt_two_pow hm hn
        unfold intOr inRange lo hi
        simp only [Bool.false_eq_true, ite_false, Int.ofNat_eq_natCast]; omega
      | negSucc n =>
        unfold inRange lo at hb; simp at hb
    | negSucc m =>
      unfold inRange lo at ha; simp at ha
  · cases a with
    | ofNat m =>
      have hm := ofNat_inRange_signed ha
      cases b with
      | ofNat n =>
        have hn := ofNat_inRange_signed hb
        exact inRange_of_ofNat_lt (Nat.or_lt_two_pow hm hn)
      | negSucc n =>
        have hn := negSucc_inRange_signed hb
        exact inRange_of_negSucc_lt (Nat.lt_of_le_of_lt (natDiff_le_left n m) hn)
    | negSucc m =>
      have hm := negSucc_inRange_signed ha
      cases b with
      | ofNat n =>
        exact inRange_of_negSucc_lt (Nat.lt_of_le_of_lt (natDiff_le_left m n) hm)
      | negSucc n =>
        exact inRange_of_negSucc_lt (Nat.lt_of_le_of_lt Nat.and_le_left hm)

private theorem bitwise_xor_inRange (w : Nat) (s : Bool) (a b : Int)
    (ha : inRange w s a) (hb : inRange w s b) : inRange w s (intXor a b) := by
  cases s
  · cases a with
    | ofNat m =>
      cases b with
      | ofNat n =>
        have hm := ofNat_inRange_unsigned ha
        have hn := ofNat_inRange_unsigned hb
        have hlt := Nat.xor_lt_two_pow hm hn
        unfold intXor inRange lo hi
        simp only [Bool.false_eq_true, ite_false, Int.ofNat_eq_natCast]; omega
      | negSucc n =>
        unfold inRange lo at hb; simp at hb
    | negSucc m =>
      unfold inRange lo at ha; simp at ha
  · cases a with
    | ofNat m =>
      have hm := ofNat_inRange_signed ha
      cases b with
      | ofNat n =>
        have hn := ofNat_inRange_signed hb
        exact inRange_of_ofNat_lt (Nat.xor_lt_two_pow hm hn)
      | negSucc n =>
        have hn := negSucc_inRange_signed hb
        exact inRange_of_negSucc_lt (Nat.xor_lt_two_pow hm hn)
    | negSucc m =>
      have hm := negSucc_inRange_signed ha
      cases b with
      | ofNat n =>
        have hn := ofNat_inRange_signed hb
        exact inRange_of_negSucc_lt (Nat.xor_lt_two_pow hm hn)
      | negSucc n =>
        have hn := negSucc_inRange_signed hb
        exact inRange_of_ofNat_lt (Nat.xor_lt_two_pow hm hn)

private theorem tdiv_inRange_signed (w : Nat) (a b : Int)
    (ha : inRange w true a) (hb0 : b ≠ 0) (hqo : ¬ (a = lo w true ∧ b = -1)) :
    inRange w true (a.tdiv b) := by
  have habs : (a.tdiv b).natAbs = a.natAbs / b.natAbs := Int.natAbs_tdiv a b
  unfold inRange lo hi at ha ⊢
  unfold lo at hqo
  simp only [ite_true] at ha hqo ⊢
  have hpos : 1 ≤ 2 ^ (w - 1) := Nat.one_le_two_pow
  by_cases h1 : b.natAbs = 1
  · have hb1 : b = 1 ∨ b = -1 := by omega
    rcases hb1 with rfl | rfl
    · rw [Int.tdiv_one]; exact ha
    · rw [Int.tdiv_neg, Int.tdiv_one]
      have hne : a ≠ -((2 ^ (w - 1) : Nat) : Int) := fun h => hqo ⟨h, rfl⟩
      omega
  · have hb2 : 2 ≤ b.natAbs := by omega
    have ha_abs : a.natAbs ≤ 2 ^ (w - 1) := by omega
    have hdiv : a.natAbs / b.natAbs ≤ 2 ^ (w - 1) / 2 :=
      Nat.le_trans (Nat.div_le_div_right ha_abs) (Nat.div_le_div_left hb2 (by decide))
    have hhalf : 2 ^ (w - 1) / 2 ≤ 2 ^ (w - 1) - 1 := by omega
    have hbound : (a.tdiv b).natAbs ≤ 2 ^ (w - 1) - 1 := by omega
    omega

private theorem tdiv_inRange_unsigned (w : Nat) (a b : Int)
    (ha : inRange w false a) (hb : inRange w false b) :
    inRange w false (a.tdiv b) := by
  unfold inRange lo hi at ha hb ⊢
  simp only [Bool.false_eq_true, ite_false] at ha hb ⊢
  have hnn : 0 ≤ a.tdiv b := Int.tdiv_nonneg ha.1 hb.1
  have habs : (a.tdiv b).natAbs = a.natAbs / b.natAbs := Int.natAbs_tdiv a b
  have hle : a.natAbs / b.natAbs ≤ a.natAbs := Nat.div_le_self _ _
  omega

private theorem tmod_nonpos_of_nonpos (a b : Int) (ha : a ≤ 0) : a.tmod b ≤ 0 := by
  have hnn : 0 ≤ (-a).tmod b := Int.tmod_nonneg b (by omega)
  rw [Int.neg_tmod] at hnn
  omega

private theorem tmod_inRange (w : Nat) (s : Bool) (a b : Int)
    (ha : inRange w s a) : inRange w s (a.tmod b) := by
  have habs : (a.tmod b).natAbs = a.natAbs % b.natAbs := Int.natAbs_tmod a b
  have hle : a.natAbs % b.natAbs ≤ a.natAbs := Nat.mod_le _ _
  cases s
  · unfold inRange lo hi at ha ⊢
    simp only [Bool.false_eq_true, ite_false] at ha ⊢
    have hnn : 0 ≤ a.tmod b := Int.tmod_nonneg b ha.1
    omega
  · unfold inRange lo hi at ha ⊢
    simp only [ite_true] at ha ⊢
    by_cases h0 : 0 ≤ a
    · have hnn : 0 ≤ a.tmod b := Int.tmod_nonneg b h0
      omega
    · have hnp : a.tmod b ≤ 0 := tmod_nonpos_of_nonpos a b (by omega)
      omega

private theorem kernel_ok_value {op : Op} {w : Nat} {s : Bool} {a b v : Int}
    (h : kernel op w s a b = .ok v) :
    v = value op w s a b ∧ ∀ f ∈ faults op s, ¬ reaches op w s f a b := by
  have hun := (kernel_ok_iff_unreached op w s a b).mp ⟨v, h⟩
  unfold kernel at h
  cases hf : (faults op s).find? (fun f => decide (reaches op w s f a b)) with
  | some g => rw [hf] at h; cases h
  | none =>
    rw [hf] at h
    cases h
    exact ⟨rfl, hun⟩

private theorem ediv_le_ediv_of_pos_le {a d1 d2 : Int}
    (ha : 0 ≤ a) (hd1 : 0 < d1) (hle : d1 ≤ d2) :
    a / d2 ≤ a / d1 := by
  cases a with
  | negSucc _ => omega
  | ofNat m =>
    cases d1 with
    | negSucc _ => omega
    | ofNat k1 =>
      cases d2 with
      | negSucc _ => omega
      | ofNat k2 =>
        simp only [Int.ofNat_eq_natCast] at hd1 hle
        have hk1 : 0 < k1 := by omega
        have hk12 : k1 ≤ k2 := by omega
        have hnat : m / k2 ≤ m / k1 := Nat.div_le_div_left hk12 hk1
        change ((m / k2 : Nat) : Int) ≤ ((m / k1 : Nat) : Int)
        exact_mod_cast hnat

/-! ## Every defined C result lies in the type's full range (fallback soundness) -/

/-- Every defined binary operation produces a value in `full w s` (for all widths `w`). -/
theorem binary_eval_in_range (op : TransferOp) (w : Nat) (s : Bool) (a b v : Int)
    (ha : inRange w s a)
    (hb : (op ≠ .shl ∧ op ≠ .shr) → inRange w s b)
    (hok : binaryEval op w s a b = .ok v) :
    inRange w s v := by
  cases op with
  | add =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    cases s
    · exact wrap_in_range w (a + b)
    · have h := hun .signedOverflow (by decide)
      simp only [reaches, true_and, Classical.not_not] at h
      exact h
  | sub =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    cases s
    · exact wrap_in_range w (a - b)
    · have h := hun .signedOverflow (by decide)
      simp only [reaches, true_and, Classical.not_not] at h
      exact h
  | mul =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    cases s
    · exact wrap_in_range w (a * b)
    · have h := hun .signedOverflow (by decide)
      simp only [reaches, true_and, Classical.not_not] at h
      exact h
  | div =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    have hb_in := hb ⟨by decide, by decide⟩
    cases s
    · exact tdiv_inRange_unsigned w a b ha hb_in
    · have h0 := hun .divisionByZero (by decide)
      have hq := hun .quotientOverflow (by decide)
      simp only [reaches, true_and] at h0 hq
      exact tdiv_inRange_signed w a b ha h0 hq
  | rem =>
    obtain ⟨rfl, _⟩ := kernel_ok_value hok
    exact tmod_inRange w s a b ha
  | shl =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    cases s
    · exact wrap_in_range w (a * 2 ^ b.toNat)
    · have hsc := hun .shiftCount (by decide)
      have hneg := hun .negativeLeftShift (by decide)
      have hov := hun .signedOverflow (by decide)
      simp only [reaches, countOk, true_and, Classical.not_not] at hsc hneg hov
      have ha0 : 0 ≤ a := by omega
      have hle : a * 2 ^ b.toNat ≤ hi w true := by
        exact Classical.byContradiction fun hgt => hov ⟨hsc, ha0, by omega⟩
      have hlo : lo w true ≤ 0 := (zero_in_range w true).1
      have hpow : (0 : Int) ≤ 2 ^ b.toNat := by
        exact_mod_cast Nat.zero_le (2 ^ b.toNat)
      have hmul0 : 0 ≤ a * 2 ^ b.toNat := Int.mul_nonneg ha0 hpow
      simp only [value, ite_true, inRange]
      exact ⟨by omega, hle⟩
  | shr =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    have ha0 : 0 ≤ a := by
      cases s
      · exact ha.1
      · have hneg := hun .negativeRightShift (by decide)
        simp only [reaches, true_and] at hneg
        omega
    have hpow : (0 : Int) < ((2 ^ b.toNat : Nat) : Int) := by
      have : 1 ≤ 2 ^ b.toNat := Nat.one_le_two_pow; omega
    have hnn : 0 ≤ a / ((2 ^ b.toNat : Nat) : Int) := Int.ediv_nonneg ha0 (by omega)
    have hle : a / ((2 ^ b.toNat : Nat) : Int) ≤ a := by
      have h1 : a / ((2 ^ b.toNat : Nat) : Int) ≤ a / 1 :=
        ediv_le_ediv_of_pos_le ha0 (by decide) (by omega)
      simpa using h1
    have hlo : lo w s ≤ 0 := (zero_in_range w s).1
    have hcast : (2 : Int) ^ b.toNat = ((2 ^ b.toNat : Nat) : Int) := by simp [Int.natCast_pow]
    simp only [value, hcast, inRange]
    exact ⟨by omega, Int.le_trans hle ha.2⟩
  | bitAnd =>
    cases hok
    exact bitwise_and_inRange w s a b ha (hb ⟨by decide, by decide⟩)
  | bitOr =>
    cases hok
    exact bitwise_or_inRange w s a b ha (hb ⟨by decide, by decide⟩)
  | bitXor =>
    cases hok
    exact bitwise_xor_inRange w s a b ha (hb ⟨by decide, by decide⟩)

/-! ## Soundness of `binaryInterval` (all 10 operators, all widths) -/

private theorem clamp_sound (w : Nat) (s : Bool) (raw : Interval) (v : Int)
    (hraw : raw.mem v) (hv : inRange w s v) :
    (if within raw w s then raw else full w s).mem v := by
  split
  · exact hraw
  · exact hv

private theorem constant_sound (i : Interval) (x v : Int)
    (hc : constant i = some v) (hx : i.mem x) : x = v := by
  unfold constant at hc
  split at hc
  · cases hc
    rename_i heq
    have : i.lo = i.hi := by simpa using heq
    unfold Interval.mem at hx
    omega
  · cases hc

private theorem binary_interval_raw_sound (op : TransferOp) (w : Nat) (s : Bool)
    (A B : Interval) (a b v : Int)
    (ha : A.mem a) (hb : B.mem b)
    (hv_ty : inRange w s v)
    (hok : binaryEval op w s a b = .ok v) :
    (binaryIntervalRaw op w s A B).mem v := by
  unfold binaryIntervalRaw
  cases op with
  | add =>
    obtain ⟨rfl, _⟩ := kernel_ok_value hok
    dsimp only
    split
    · rename_i hfit
      have hlo : A.lo + B.lo ≤ a + b := by unfold Interval.mem at ha hb; omega
      have hhi : a + b ≤ A.hi + B.hi := by unfold Interval.mem at ha hb; omega
      cases s
      · have hrin : inRange w false (a + b) := by
          unfold within at hfit
          simp only [decide_eq_true_eq] at hfit
          unfold inRange; omega
        simp only [value, Bool.false_eq_true, ite_false]
        rw [wrapU_eq_self hrin]
        exact ⟨hlo, hhi⟩
      · simp only [value, ite_true]
        exact ⟨hlo, hhi⟩
    · exact hv_ty
  | sub =>
    obtain ⟨rfl, _⟩ := kernel_ok_value hok
    dsimp only
    split
    · rename_i hfit
      have hlo : A.lo - B.hi ≤ a - b := by unfold Interval.mem at ha hb; omega
      have hhi : a - b ≤ A.hi - B.lo := by unfold Interval.mem at ha hb; omega
      cases s
      · have hrin : inRange w false (a - b) := by
          unfold within at hfit
          simp only [decide_eq_true_eq] at hfit
          unfold inRange; omega
        simp only [value, Bool.false_eq_true, ite_false]
        rw [wrapU_eq_self hrin]
        exact ⟨hlo, hhi⟩
      · simp only [value, ite_true]
        exact ⟨hlo, hhi⟩
    · exact hv_ty
  | mul =>
    obtain ⟨rfl, _⟩ := kernel_ok_value hok
    dsimp only
    let m : Int := ((magnitude A * magnitude B : Nat) : Int)
    let exact : Interval := if 0 ≤ A.lo ∧ 0 ≤ B.lo then ⟨0, m⟩ else ⟨-m, m⟩
    change (if within exact w s = true then exact else full w s).mem (value .mul w s a b)
    by_cases hfit : within exact w s = true
    · simp only [hfit, ite_true]
      have hprod : (a * b).natAbs ≤ magnitude A * magnitude B := by
        rw [Int.natAbs_mul]
        exact Nat.mul_le_mul (natAbs_le_magnitude ha) (natAbs_le_magnitude hb)
      have hmem : exact.mem (a * b) := by
        dsimp only [exact, m]
        split
        · rename_i hnn
          unfold Interval.mem at ha hb ⊢
          have hmul0 : 0 ≤ a * b := Int.mul_nonneg (by omega) (by omega)
          dsimp only
          omega
        · unfold Interval.mem; dsimp only; omega
      cases s
      · have hrin : inRange w false (a * b) := by
          unfold within at hfit
          simp only [decide_eq_true_eq] at hfit
          unfold Interval.mem at hmem
          unfold inRange; omega
        simp only [value, Bool.false_eq_true, ite_false]
        rw [wrapU_eq_self hrin]
        exact hmem
      · simp only [value, ite_true]
        exact hmem
    · simp only [hfit]
      exact hv_ty
  | div =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    dsimp only
    split
    · exact hv_ty
    · rename_i hno0
      have hb0 : b ≠ 0 := by
        have h := hun .divisionByZero (by cases s <;> decide)
        simp only [reaches] at h; exact h
      unfold contains at hno0
      simp only [decide_eq_true_eq, not_and] at hno0
      unfold Interval.mem at ha hb
      have hleast_pos : 0 < (if 0 < B.lo then B.lo else -B.hi).natAbs := by
        split <;> omega
      have hleast_le : (if 0 < B.lo then B.lo else -B.hi).natAbs ≤ b.natAbs := by
        split <;> omega
      have hdiv_le : (a.tdiv b).natAbs ≤
          magnitude A / (if 0 < B.lo then B.lo else -B.hi).natAbs := by
        rw [Int.natAbs_tdiv]
        exact Nat.le_trans
          (Nat.div_le_div_right (natAbs_le_magnitude ha))
          (Nat.div_le_div_left hleast_le hleast_pos)
      simp only [value]
      split
      · rename_i hpos
        have hnn : 0 ≤ a.tdiv b := Int.tdiv_nonneg (by omega) (by omega)
        unfold Interval.mem; dsimp only; omega
      · unfold Interval.mem; dsimp only; omega
  | rem =>
    obtain ⟨rfl, hun⟩ := kernel_ok_value hok
    dsimp only
    split
    · exact hv_ty
    · have hb0 : b ≠ 0 := by
        have h := hun .divisionByZero (by cases s <;> decide)
        simp only [reaches] at h; exact h
      have hb_pos : 0 < b.natAbs := Int.natAbs_pos.mpr hb0
      have hmod_lt : a.natAbs % b.natAbs < b.natAbs := Nat.mod_lt _ hb_pos
      have hmod_le_b : a.natAbs % b.natAbs ≤ magnitude B - 1 := by
        have hbm := natAbs_le_magnitude hb
        omega
      have hmod_le_a : a.natAbs % b.natAbs ≤ magnitude A :=
        Nat.le_trans (Nat.mod_le _ _) (natAbs_le_magnitude ha)
      have hmod_le : (a.tmod b).natAbs ≤ min (magnitude B - 1) (magnitude A) := by
        rw [Int.natAbs_tmod]; omega
      unfold Interval.mem at ha
      simp only [value]
      split
      · rename_i hnn
        have h0 : 0 ≤ a.tmod b := Int.tmod_nonneg b (by omega)
        unfold Interval.mem; dsimp only; omega
      · split
        · rename_i hnp
          have h0 : a.tmod b ≤ 0 := tmod_nonpos_of_nonpos a b (by omega)
          unfold Interval.mem; dsimp only; omega
        · unfold Interval.mem; dsimp only; omega
  | shr =>
    obtain ⟨rfl, _⟩ := kernel_ok_value hok
    dsimp only
    split
    · rename_i hcond
      obtain ⟨ha0, hcnt⟩ := hcond
      simp only [decide_eq_true_eq] at hcnt
      unfold Interval.mem at ha hb ⊢
      have hpow_lo : ((2 ^ B.lo.toNat : Nat) : Int) ≤ ((2 ^ b.toNat : Nat) : Int) := by
        exact_mod_cast Nat.pow_le_pow_right (by decide) (by omega : B.lo.toNat ≤ b.toNat)
      have hpow_hi : ((2 ^ b.toNat : Nat) : Int) ≤ ((2 ^ B.hi.toNat : Nat) : Int) := by
        exact_mod_cast Nat.pow_le_pow_right (by decide) (by omega : b.toNat ≤ B.hi.toNat)
      have hpos_lo : (0 : Int) < ((2 ^ B.lo.toNat : Nat) : Int) := by
        have := Nat.two_pow_pos B.lo.toNat; omega
      have hpos_b : (0 : Int) < ((2 ^ b.toNat : Nat) : Int) := by
        have := Nat.two_pow_pos b.toNat; omega
      have hpos_hi : (0 : Int) < ((2 ^ B.hi.toNat : Nat) : Int) := by
        have := Nat.two_pow_pos B.hi.toNat; omega
      have hcast_eq : (2 : Int) ^ b.toNat = ((2 ^ b.toNat : Nat) : Int) := by
        simp [Int.natCast_pow]
      rw [value, hcast_eq]
      constructor
      · exact Int.le_trans
          (Int.ediv_le_ediv hpos_hi ha.1)
          (ediv_le_ediv_of_pos_le (by omega) hpos_b hpow_hi)
      · exact Int.le_trans
          (Int.ediv_le_ediv hpos_b ha.2)
          (ediv_le_ediv_of_pos_le (by omega) hpos_lo hpow_lo)
    · exact hv_ty
  | shl =>
    obtain ⟨rfl, _⟩ := kernel_ok_value hok
    dsimp only
    cases s
    · exact hv_ty
    · simp only [ite_true]
      split
      · rename_i hcond
        obtain ⟨hcnt, ha0⟩ := hcond
        simp only [decide_eq_true_eq] at hcnt
        split
        · rename_i hfit
          unfold Interval.mem at ha hb ⊢
          have hpow_lo : ((2 ^ B.lo.toNat : Nat) : Int) ≤ ((2 ^ b.toNat : Nat) : Int) := by
            exact_mod_cast Nat.pow_le_pow_right (by decide) (by omega : B.lo.toNat ≤ b.toNat)
          have hpow_hi : ((2 ^ b.toNat : Nat) : Int) ≤ ((2 ^ B.hi.toNat : Nat) : Int) := by
            exact_mod_cast Nat.pow_le_pow_right (by decide) (by omega : b.toNat ≤ B.hi.toNat)
          have hpos_b : (0 : Int) ≤ ((2 ^ b.toNat : Nat) : Int) := by
            exact_mod_cast Nat.zero_le (2 ^ b.toNat)
          have hcast_eq : (2 : Int) ^ b.toNat = ((2 ^ b.toNat : Nat) : Int) := by
            simp [Int.natCast_pow]
          simp only [value, ite_true, hcast_eq]
          constructor
          · exact Int.le_trans
              (Int.mul_le_mul_of_nonneg_left hpow_lo ha0)
              (Int.mul_le_mul_of_nonneg_right ha.1 hpos_b)
          · exact Int.le_trans
              (Int.mul_le_mul_of_nonneg_right ha.2 hpos_b)
              (Int.mul_le_mul_of_nonneg_left hpow_hi (by omega))
        · exact hv_ty
      · exact hv_ty
  | bitAnd =>
    cases hok
    dsimp only
    split
    · rename_i hnn
      unfold Interval.mem at ha hb ⊢
      cases a with
      | ofNat m =>
        cases b with
        | ofNat n =>
          unfold intAnd
          simp only [Int.ofNat_eq_natCast] at ha hb ⊢
          have hl : m &&& n ≤ m := Nat.and_le_left
          have hr : m &&& n ≤ n := Nat.and_le_right
          omega
        | negSucc _ => omega
      | negSucc _ => omega
    · exact hv_ty
  | bitOr =>
    cases hok
    dsimp only
    split
    · rename_i hnn
      unfold Interval.mem at ha hb ⊢
      cases a with
      | ofNat m =>
        cases b with
        | ofNat n =>
          unfold intOr
          simp only [Int.ofNat_eq_natCast] at ha hb ⊢
          have hbw := lt_two_pow_bitWidth (max A.hi B.hi).toNat
          have hm : m < 2 ^ bitWidth (max A.hi B.hi).toNat := by omega
          have hn : n < 2 ^ bitWidth (max A.hi B.hi).toNat := by omega
          have hor := Nat.or_lt_two_pow hm hn
          omega
        | negSucc _ => omega
      | negSucc _ => omega
    · exact hv_ty
  | bitXor =>
    cases hok
    dsimp only
    split
    · rename_i hnn
      unfold Interval.mem at ha hb ⊢
      cases a with
      | ofNat m =>
        cases b with
        | ofNat n =>
          unfold intXor
          simp only [Int.ofNat_eq_natCast] at ha hb ⊢
          have hbw := lt_two_pow_bitWidth (max A.hi B.hi).toNat
          have hm : m < 2 ^ bitWidth (max A.hi B.hi).toNat := by omega
          have hn : n < 2 ^ bitWidth (max A.hi B.hi).toNat := by omega
          have hxor := Nat.xor_lt_two_pow hm hn
          omega
        | negSucc _ => omega
      | negSucc _ => omega
    · exact hv_ty

/-- Master soundness theorem for `binaryInterval`: for any width `w`, any
signedness `s`, any binary operator `op`, and any operands `a ∈ A`, `b ∈ B`
that lie in `ty` (for non-shifts) and for which the C operation is defined
(`binaryEval op w s a b = .ok v`), the result `v` lies in `binaryInterval op w s A B`. -/
theorem binary_interval_sound (op : TransferOp) (w : Nat) (s : Bool)
    (A B : Interval) (a b v : Int)
    (ha : A.mem a) (hb : B.mem b)
    (ha_ty : inRange w s a)
    (hb_ty : (op ≠ .shl ∧ op ≠ .shr) → inRange w s b)
    (hok : binaryEval op w s a b = .ok v) :
    (binaryInterval op w s A B).mem v := by
  have hv_ty : inRange w s v := binary_eval_in_range op w s a b v ha_ty hb_ty hok
  unfold binaryInterval
  cases hca : constant A with
  | some x =>
    cases hcb : constant B with
    | some y =>
      have hax : a = x := constant_sound A a x hca ha
      have hby : b = y := constant_sound B b y hcb hb
      subst hax; subst hby
      dsimp only
      rw [hok]
      exact ⟨Int.le_refl v, Int.le_refl v⟩
    | none =>
      exact clamp_sound w s _ v
        (binary_interval_raw_sound op w s A B a b v ha hb hv_ty hok) hv_ty
  | none =>
    exact clamp_sound w s _ v
      (binary_interval_raw_sound op w s A B a b v ha hb hv_ty hok) hv_ty

/-! ## Soundness of `unaryInterval` (all 3 operators, all widths) -/

/-- Master soundness theorem for `unaryInterval`. -/
theorem unary_interval_sound (op : UnOp) (w : Nat) (s : Bool)
    (A : Interval) (a v : Int)
    (ha : A.mem a) (ha_ty : inRange w s a)
    (hok : unaryEval op w s a = .ok v) :
    (unaryInterval op w s A).mem v := by
  cases op with
  | plus =>
    cases hok
    exact ha
  | bitNot =>
    cases hok
    unfold unaryInterval
    unfold Interval.mem at ha ⊢
    cases s <;> simp only [ite_true, Bool.false_eq_true, ite_false] <;> omega
  | neg =>
    exact binary_interval_sound .sub w s (point 0) A 0 a v
      ⟨Int.le_refl 0, Int.le_refl 0⟩ ha
      (zero_in_range w s) (fun _ => ha_ty) hok

/-! ## Soundness of `convertInterval` (`_Bool`, signed, unsigned, all widths) -/

/-- Master soundness theorem for `convertInterval`. -/
theorem convert_interval_sound (w : Nat) (s : Bool) (toBool : Bool)
    (A : Interval) (a v : Int)
    (ha : A.mem a)
    (hok : convertEval w s toBool a = .ok v) :
    (convertInterval w s A toBool).mem v := by
  unfold convertInterval
  unfold convertEval at hok
  cases toBool with
  | true =>
    simp only [ite_true] at hok ⊢
    cases hok
    unfold Interval.mem at ha
    split
    · rename_i hnz
      have ha0 : a ≠ 0 := by omega
      simp [ha0, point, Interval.mem]
    · split
      · rename_i hc0
        have ha0 : a = 0 := constant_sound A a 0 hc0 ha
        simp [ha0, point, Interval.mem]
      · split <;> simp [Interval.mem]
  | false =>
    simp only [Bool.false_eq_true, ite_false] at hok ⊢
    split
    · rename_i hfit
      unfold within at hfit
      simp only [decide_eq_true_eq] at hfit
      unfold Interval.mem at ha
      have hin : inRange w s a := ⟨by omega, by omega⟩
      rw [convert_fits_exact w s a hin] at hok
      cases hok
      exact ha
    · cases s with
      | true =>
        simp only [ite_true]
        unfold convert at hok
        split at hok
        · cases hok; assumption
        · simp at hok
      | false =>
        simp only [Bool.false_eq_true, ite_false]
        cases hc : constant A with
        | some x =>
          have hax : a = x := constant_sound A a x hc ha
          subst hax
          dsimp only
          unfold convert at hok
          split at hok
          · cases hok
            rename_i hin
            rw [wrapU_eq_self hin]
            exact ⟨Int.le_refl a, Int.le_refl a⟩
          · cases hok
            exact ⟨Int.le_refl _, Int.le_refl _⟩
        | none =>
          obtain ⟨r, hr, hrin⟩ := convert_unsigned_defined w a
          rw [hr] at hok
          cases hok
          exact hrin

/-! ## Transfer result stays within the type -/

private theorem clamp_within (w : Nat) (s : Bool) (raw : Interval) (x : Int)
    (hx : (if within raw w s then raw else full w s).mem x) : inRange w s x := by
  split at hx
  · rename_i hfit
    unfold within at hfit; simp only [decide_eq_true_eq] at hfit
    unfold Interval.mem at hx; exact ⟨by omega, by omega⟩
  · exact hx

/-- Whenever `binaryInterval` is called on a defined operation, its returned
interval contains only values of `ty` (or is `full w s`). -/
theorem binary_interval_within (op : TransferOp) (w : Nat) (s : Bool)
    (A B : Interval) (x : Int)
    (ha_ok : ∀ a, constant A = some a → inRange w s a)
    (hb_ok : ∀ b, constant B = some b → (op ≠ .shl ∧ op ≠ .shr) → inRange w s b)
    (hx : (binaryInterval op w s A B).mem x) :
    inRange w s x := by
  unfold binaryInterval at hx
  cases hca : constant A with
  | some a =>
    cases hcb : constant B with
    | some b =>
      rw [hca, hcb] at hx
      dsimp only at hx
      cases hev : binaryEval op w s a b with
      | ok v =>
        rw [hev] at hx
        unfold point Interval.mem at hx
        dsimp only at hx
        have hxv : x = v := by omega
        subst hxv
        exact binary_eval_in_range op w s a b x (ha_ok a hca) (hb_ok b hcb) hev
      | error _ =>
        rw [hev] at hx
        dsimp only at hx
        exact hx
    | none =>
      rw [hca, hcb] at hx
      exact clamp_within w s _ x hx
  | none =>
    rw [hca] at hx
    exact clamp_within w s _ x hx

/-! ## Composed discharge-chain theorems

These close the gap between `QCore.CNumeric`'s discharge theorems and the
interval transfers: a later site's discharge stays sound when its operand
intervals came from earlier `binaryInterval`, `unaryInterval`, or
`convertInterval` transfers. -/

/-- General composition: if a later site's discharge rule is sound on intervals,
and an earlier binary transfer's output interval satisfies it, then the later
site cannot reach its fault on the concrete result of the earlier operation. -/
theorem binary_transfer_chain_discharge (op1 : TransferOp) (w : Nat) (s : Bool)
    (A B : Interval) (a b v : Int)
    (ha : A.mem a) (hb : B.mem b)
    (ha_ty : inRange w s a)
    (hb_ty : (op1 ≠ .shl ∧ op1 ≠ .shr) → inRange w s b)
    (hok : binaryEval op1 w s a b = .ok v)
    (faultReached : Int → Prop)
    (hdischarge : ∀ x, (binaryInterval op1 w s A B).mem x → ¬ faultReached x) :
    ¬ faultReached v :=
  hdischarge v (binary_interval_sound op1 w s A B a b v ha hb ha_ty hb_ty hok)

/-- Two earlier binary transfers feeding a signed addition whose `add_discharge_sound`
premise holds (e.g. `a / K + a % K`): the addition cannot reach `.signedOverflow`. -/
theorem binary_binary_then_add_discharge_sound
    (op1 op2 : TransferOp) (w : Nat)
    (A1 B1 A2 B2 : Interval) (a1 b1 v1 a2 b2 v2 : Int)
    (ha1 : A1.mem a1) (hb1 : B1.mem b1)
    (ha1_ty : inRange w true a1) (hb1_ty : (op1 ≠ .shl ∧ op1 ≠ .shr) → inRange w true b1)
    (hok1 : binaryEval op1 w true a1 b1 = .ok v1)
    (ha2 : A2.mem a2) (hb2 : B2.mem b2)
    (ha2_ty : inRange w true a2) (hb2_ty : (op2 ≠ .shl ∧ op2 ≠ .shr) → inRange w true b2)
    (hok2 : binaryEval op2 w true a2 b2 = .ok v2)
    (hfit : lo w true ≤ (binaryInterval op1 w true A1 B1).lo + (binaryInterval op2 w true A2 B2).lo ∧
            (binaryInterval op1 w true A1 B1).hi + (binaryInterval op2 w true A2 B2).hi ≤ hi w true) :
    ¬ reaches .add w true .signedOverflow v1 v2 :=
  add_discharge_sound w
    (binaryInterval op1 w true A1 B1)
    (binaryInterval op2 w true A2 B2)
    hfit v1 v2
    (binary_interval_sound op1 w true A1 B1 a1 b1 v1 ha1 hb1 ha1_ty hb1_ty hok1)
    (binary_interval_sound op2 w true A2 B2 a2 b2 v2 ha2 hb2 ha2_ty hb2_ty hok2)

/-- An earlier binary transfer feeding a division/remainder divisor whose interval
excludes `0`: the later division/remainder cannot reach `.divisionByZero`. -/
theorem binary_then_div_discharge_sound
    (op1 : TransferOp) (op2 : Op) (w : Nat) (s : Bool)
    (A B : Interval) (a b v dividend : Int)
    (ha : A.mem a) (hb : B.mem b)
    (ha_ty : inRange w s a) (hb_ty : (op1 ≠ .shl ∧ op1 ≠ .shr) → inRange w s b)
    (hok : binaryEval op1 w s a b = .ok v)
    (hzero : ¬ (binaryInterval op1 w s A B).mem 0) :
    ¬ reaches op2 w s .divisionByZero dividend v :=
  division_discharge_sound op2 w s (binaryInterval op1 w s A B) hzero dividend v
    (binary_interval_sound op1 w s A B a b v ha hb ha_ty hb_ty hok)

/-- An earlier binary transfer feeding a signed narrowing/widening conversion
whose target fits the transferred interval: the conversion is exact. -/
theorem binary_then_convert_discharge_sound
    (op1 : TransferOp) (w w' : Nat) (s : Bool)
    (A B : Interval) (a b v : Int)
    (ha : A.mem a) (hb : B.mem b)
    (ha_ty : inRange w s a) (hb_ty : (op1 ≠ .shl ∧ op1 ≠ .shr) → inRange w s b)
    (hok : binaryEval op1 w s a b = .ok v)
    (hfit : lo w' true ≤ (binaryInterval op1 w s A B).lo ∧
            (binaryInterval op1 w s A B).hi ≤ hi w' true) :
    convert w' true v = .ok v :=
  conversion_discharge_sound w' (binaryInterval op1 w s A B) hfit v
    (binary_interval_sound op1 w s A B a b v ha hb ha_ty hb_ty hok)

/-- An earlier unary transfer feeding a signed conversion whose target fits
the transferred interval: the conversion is exact. -/
theorem unary_then_convert_discharge_sound
    (op1 : UnOp) (w w' : Nat) (s : Bool)
    (A : Interval) (a v : Int)
    (ha : A.mem a) (ha_ty : inRange w s a)
    (hok : unaryEval op1 w s a = .ok v)
    (hfit : lo w' true ≤ (unaryInterval op1 w s A).lo ∧
            (unaryInterval op1 w s A).hi ≤ hi w' true) :
    convert w' true v = .ok v :=
  conversion_discharge_sound w' (unaryInterval op1 w s A) hfit v
    (unary_interval_sound op1 w s A a v ha ha_ty hok)

/-- An earlier conversion feeding a signed addition (e.g. `unsigned char` promoted
to `int`, plus `1`): the addition cannot reach `.signedOverflow`. -/
theorem convert_then_add_discharge_sound
    (w : Nat) (toBool : Bool)
    (A B : Interval) (a v b : Int)
    (ha : A.mem a) (hb : B.mem b)
    (hok : convertEval w true toBool a = .ok v)
    (hfit : lo w true ≤ (convertInterval w true A toBool).lo + B.lo ∧
            (convertInterval w true A toBool).hi + B.hi ≤ hi w true) :
    ¬ reaches .add w true .signedOverflow v b :=
  add_discharge_sound w (convertInterval w true A toBool) B hfit v b
    (convert_interval_sound w true toBool A a v ha hok) hb

/-- Concrete discharge chain (`a / 7 + a % 7` on 32-bit signed `int`): the
division and remainder transfers bound both operands tightly enough that
`add_discharge_sound` discharges signed overflow for every `int` value `a`. -/
theorem div_rem_seven_add_discharge_sound (a v1 v2 : Int)
    (ha : inRange 32 true a)
    (hok1 : binaryEval .div 32 true a 7 = .ok v1)
    (hok2 : binaryEval .rem 32 true a 7 = .ok v2) :
    ¬ reaches .add 32 true .signedOverflow v1 v2 :=
  binary_binary_then_add_discharge_sound .div .rem 32
    (full 32 true) (point 7) (full 32 true) (point 7)
    a 7 v1 a 7 v2
    ha ⟨Int.le_refl 7, Int.le_refl 7⟩ ha (fun _ => by decide) hok1
    ha ⟨Int.le_refl 7, Int.le_refl 7⟩ ha (fun _ => by decide) hok2
    (by decide)

end QCore.CNumericRangeTransfer
