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
Soundness of QCore-C's decidable array-size refinement kernel
(`crates/qcore-core/src/array_refinement.rs`).
-/

namespace QCore.ArrayRefinement

inductive RefinementVerdict where
  | safe
  | unknown
  | unsafeAccess
  deriving DecidableEq, Repr

inductive ArrayExtent where
  | constLen (n : Nat)
  | unknown
  deriving DecidableEq, Repr

structure IndexRefinement where
  lo : Option Int
  hi : Option Int
  deriving DecidableEq, Repr

def satisfies (r : IndexRefinement) (v : Int) : Prop :=
  (match r.lo with | some l => l ≤ v | none => True) ∧
  (match r.hi with | some h => v ≤ h | none => True)

def inBounds (v : Int) (ext : ArrayExtent) : Prop :=
  match ext with
  | .constLen n => 0 ≤ v ∧ v < (n : Int)
  | .unknown => False

def checkBounds (r : IndexRefinement) (ext : ArrayExtent) : RefinementVerdict :=
  match r.hi with
  | some h =>
      if h < 0 then .unsafeAccess
      else
        match ext with
        | .constLen n =>
            match r.lo with
            | some l =>
                if (n : Int) ≤ l then .unsafeAccess
                else if 0 ≤ l ∧ h < (n : Int) then .safe
                else .unknown
            | none => .unknown
        | .unknown => .unknown
  | none =>
      match ext, r.lo with
      | .constLen n, some l => if (n : Int) ≤ l then .unsafeAccess else .unknown
      | _, _ => .unknown

def clampUpper (r : IndexRefinement) (maxInc : Int) : IndexRefinement :=
  let hi' := match r.hi with | some h => min h maxInc | none => maxInc
  let lo' := match r.lo with
    | some l => if l > maxInc then some maxInc else some l
    | none => none
  { lo := lo', hi := some hi' }

def joinRef (a b : IndexRefinement) : IndexRefinement :=
  let lo' := match a.lo, b.lo with | some x, some y => some (min x y) | _, _ => none
  let hi' := match a.hi, b.hi with | some x, some y => some (max x y) | _, _ => none
  { lo := lo', hi := hi' }

def subsumes (sub sup : IndexRefinement) : Bool :=
  let loOk := match sup.lo with
    | none => true
    | some rl => match sub.lo with | some ml => decide (rl ≤ ml) | none => false
  let hiOk := match sup.hi with
    | none => true
    | some rh => match sub.hi with | some mh => decide (mh ≤ rh) | none => false
  loOk && hiOk

theorem safe_implies_in_bounds (r : IndexRefinement) (ext : ArrayExtent) (v : Int)
    (hsafe : checkBounds r ext = .safe)
    (hsat : satisfies r v) :
    inBounds v ext := by
  unfold checkBounds at hsafe
  cases hhi : r.hi with
  | none =>
      simp [hhi] at hsafe
      cases ext <;> cases hlo : r.lo <;> simp [hlo] at hsafe
      split at hsafe <;> simp at hsafe
  | some h =>
      simp [hhi] at hsafe
      split at hsafe
      · simp at hsafe
      · cases ext with
        | unknown => simp at hsafe
        | constLen n =>
            cases hlo : r.lo with
            | none => simp [hlo] at hsafe
            | some l =>
                simp [hlo] at hsafe
                split at hsafe
                · simp at hsafe
                · split at hsafe
                  · rename_i hcond
                    rcases hsat with ⟨hl, hh⟩
                    rw [hlo] at hl
                    rw [hhi] at hh
                    exact ⟨Int.le_trans hcond.1 hl, Int.lt_of_le_of_lt hh hcond.2⟩
                  · simp at hsafe

theorem unknown_extent_never_safe (r : IndexRefinement) :
    checkBounds r .unknown ≠ .safe := by
  unfold checkBounds
  cases hhi : r.hi with
  | none => simp
  | some h =>
      simp
      split <;> simp

theorem join_sound_left (a b : IndexRefinement) (v : Int)
    (ha : satisfies a v) : satisfies (joinRef a b) v := by
  rcases ha with ⟨hla, hha⟩
  constructor
  · unfold joinRef
    cases h1 : a.lo <;> cases b.lo <;> simp [h1] at hla ⊢
    exact Int.le_trans (Int.min_le_left _ _) hla
  · unfold joinRef
    cases h1 : a.hi <;> cases b.hi <;> simp [h1] at hha ⊢
    exact Int.le_trans hha (Int.le_max_left _ _)

theorem join_sound_right (a b : IndexRefinement) (v : Int)
    (hb : satisfies b v) : satisfies (joinRef a b) v := by
  rcases hb with ⟨hlb, hhb⟩
  constructor
  · unfold joinRef
    cases a.lo <;> cases h2 : b.lo <;> simp [h2] at hlb ⊢
    exact Int.le_trans (Int.min_le_right _ _) hlb
  · unfold joinRef
    cases a.hi <;> cases h2 : b.hi <;> simp [h2] at hhb ⊢
    exact Int.le_trans hhb (Int.le_max_right _ _)

theorem subsumes_sound (sub sup : IndexRefinement) (v : Int)
    (hsub : subsumes sub sup = true)
    (hsat : satisfies sub v) :
    satisfies sup v := by
  rcases hsat with ⟨hl, hh⟩
  unfold subsumes at hsub
  simp only [Bool.and_eq_true] at hsub
  rcases hsub with ⟨hloOk, hhiOk⟩
  constructor
  · cases hrl : sup.lo with
    | none => trivial
    | some rl =>
        cases hml : sub.lo with
        | none => simp [hrl, hml] at hloOk
        | some ml =>
            simp [hrl, hml] at hloOk
            rw [hml] at hl
            exact Int.le_trans hloOk hl
  · cases hrh : sup.hi with
    | none => trivial
    | some rh =>
        cases hmh : sub.hi with
        | none => simp [hrh, hmh] at hhiOk
        | some mh =>
            simp [hrh, hmh] at hhiOk
            rw [hmh] at hh
            exact Int.le_trans hh hhiOk

-- ---------------------------------------------------------------------------
-- Refinement narrowing primitives (short-circuit, C11 §6.3.1.8 unsigned
-- sizeof comparisons, type-keyed unsigned fields, NUL-terminated strlen,
-- and bounded loop-increment widening).
-- ---------------------------------------------------------------------------

def narrowGe (r : IndexRefinement) (lb : Int) : IndexRefinement :=
  { r with lo := some (match r.lo with | some l => max l lb | none => lb) }

def narrowLe (r : IndexRefinement) (ub : Int) : IndexRefinement :=
  { r with hi := some (match r.hi with | some h => min h ub | none => ub) }

def narrowLt (r : IndexRefinement) (ub : Int) : IndexRefinement :=
  narrowLe r (ub - 1)

theorem narrowGe_sound (r : IndexRefinement) (lb v : Int)
    (hsat : satisfies r v) (hlb : lb ≤ v) :
    satisfies (narrowGe r lb) v := by
  rcases hsat with ⟨hl, hh⟩
  constructor
  · unfold narrowGe
    cases h : r.lo with
    | none => simpa [h] using hlb
    | some l =>
        rw [h] at hl
        simpa [h] using Int.max_le.mpr ⟨hl, hlb⟩
  · exact hh

theorem narrowLe_sound (r : IndexRefinement) (ub v : Int)
    (hsat : satisfies r v) (hub : v ≤ ub) :
    satisfies (narrowLe r ub) v := by
  rcases hsat with ⟨hl, hh⟩
  constructor
  · exact hl
  · unfold narrowLe
    cases h : r.hi with
    | none => simpa [h] using hub
    | some hi =>
        rw [h] at hh
        simpa [h] using Int.le_min.mpr ⟨hh, hub⟩

theorem narrowLt_sound (r : IndexRefinement) (ub v : Int)
    (hsat : satisfies r v) (hub : v < ub) :
    satisfies (narrowLt r ub) v :=
  narrowLe_sound r (ub - 1) v hsat (Int.le_sub_one_of_lt hub)

/-- C11 §6.3.1.8 usual arithmetic conversion of a 64-bit integer to `size_t`
(`uint64_t`, modulo 2^64). -/
def toU64 (v : Int) : Int :=
  v % ((2 : Int) ^ 64)

/-- C11 §6.3.1.8: if a signed 64-bit integer `v` converts to a `size_t` value
strictly below a `size_t` bound `b < 2^63`, then `v` is provably non-negative
and strictly below `b`. -/
theorem c11_unsigned_lt_implies_nonneg (v b : Int)
    (hv_lo : -((2 : Int) ^ 63) ≤ v)
    (hv_hi : v < (2 : Int) ^ 63)
    (hb_hi : b < (2 : Int) ^ 63)
    (hcmp : toU64 v < b) :
    0 ≤ v ∧ v < b := by
  unfold toU64 at hcmp
  by_cases hneg : 0 ≤ v
  · have hmod : v % ((2 : Int) ^ 64) = v := Int.emod_eq_of_lt hneg (by omega)
    rw [hmod] at hcmp
    exact ⟨hneg, hcmp⟩
  · have hmod : v % ((2 : Int) ^ 64) = v + (2 : Int) ^ 64 := by
      have h1 : 0 ≤ v + (2 : Int) ^ 64 := by omega
      have h2 : v + (2 : Int) ^ 64 < (2 : Int) ^ 64 := by omega
      have h3 : (v + (2 : Int) ^ 64) % ((2 : Int) ^ 64) = v + (2 : Int) ^ 64 :=
        Int.emod_eq_of_lt h1 h2
      rw [← h3]
      exact (Int.add_emod_right v ((2 : Int) ^ 64)).symm
    rw [hmod] at hcmp
    omega

theorem narrow_unsigned_lt_sound (r : IndexRefinement) (v b : Int)
    (hsat : satisfies r v)
    (hv_lo : -((2 : Int) ^ 63) ≤ v)
    (hv_hi : v < (2 : Int) ^ 63)
    (hb_hi : b < (2 : Int) ^ 63)
    (hcmp : toU64 v < b) :
    satisfies (narrowGe (narrowLt r b) 0) v := by
  have ⟨h0, hlt⟩ := c11_unsigned_lt_implies_nonneg v b hv_lo hv_hi hb_hi hcmp
  exact narrowGe_sound (narrowLt r b) 0 v (narrowLt_sound r b v hsat hlt) h0

/-- Type-keyed unsigned field narrowing: when a struct/union field is unsigned
(`0 ≤ v`) and guarded by `v ≤ ub < n`, narrowing `lo ≥ 0` and `hi ≤ ub`
discharges `inBounds v (.constLen n)`. -/
theorem unsigned_field_guarded_in_bounds (r : IndexRefinement) (v ub : Int) (n : Nat)
    (hsat : satisfies r v)
    (hunsigned : 0 ≤ v)
    (hub : v ≤ ub)
    (hbound : ub < (n : Int)) :
    inBounds v (.constLen n) := by
  have hr : satisfies (narrowGe (narrowLe r ub) 0) v :=
    narrowGe_sound (narrowLe r ub) 0 v (narrowLe_sound r ub v hsat hub) hunsigned
  have hsafe : checkBounds (narrowGe (narrowLe r ub) 0) (.constLen n) = .safe := by
    unfold checkBounds narrowGe narrowLe
    rcases hsat with ⟨hl, hh⟩
    cases hhi : r.hi <;> cases hlo : r.lo <;> simp_all <;>
      repeat (first | rfl | omega | split)
  exact safe_implies_in_bounds _ _ v hsafe hr

/-- C11 §6.5.13 short-circuit `&&`: if `condA v = true` implies `satisfies r' v`
and `checkBounds r' ext = .safe`, then any RHS subscript evaluated under
`condA v = true` is in-bounds. -/
theorem short_circuit_and_sound (condA : Int → Bool) (r' : IndexRefinement)
    (ext : ArrayExtent) (v : Int)
    (hnarrow : condA v = true → satisfies r' v)
    (hsafe : checkBounds r' ext = .safe)
    (hcond : condA v = true) :
    inBounds v ext :=
  safe_implies_in_bounds r' ext v hsafe (hnarrow hcond)

/-- C11 §6.5.14 short-circuit `||`: if `condA v = false` implies `satisfies r' v`
and `checkBounds r' ext = .safe`, then any RHS subscript evaluated under
`condA v = false` is in-bounds. -/
theorem short_circuit_or_sound (condA : Int → Bool) (r' : IndexRefinement)
    (ext : ArrayExtent) (v : Int)
    (hnarrow : condA v = false → satisfies r' v)
    (hsafe : checkBounds r' ext = .safe)
    (hcond : condA v = false) :
    inBounds v ext :=
  safe_implies_in_bounds r' ext v hsafe (hnarrow hcond)

/-- NUL-terminated byte-array `strlen` bound: if a buffer of extent `n ≥ 1` has
a NUL byte at index `nulPos < n`, then `0 ≤ strlen ≤ n - 1`, and every loop
index `0 ≤ i < nulPos` is provably in-bounds. -/
theorem nul_terminated_scan_in_bounds (n nulPos : Nat) (i : Int)
    (hnul : nulPos < n)
    (hi_lo : 0 ≤ i)
    (hi_lt : i < (nulPos : Int)) :
    inBounds i (.constLen n) := by
  have hr : satisfies { lo := some 0, hi := some ((n : Int) - 1) } i := by
    constructor <;> simp <;> omega
  have hsafe : checkBounds { lo := some 0, hi := some ((n : Int) - 1) } (.constLen n) = .safe := by
    unfold checkBounds
    simp only []
    split
    · omega
    · split
      · omega
      · split
        · rfl
        · omega
  exact safe_implies_in_bounds _ _ i hsafe hr

/-- Bounded `for`-loop unit-increment widening: if a non-induction variable
starts in `[preLo, preHi]` and is incremented by at most `maxPerIter ≥ 0` on
each of `k ≤ maxIters` iterations (taking `max` across mutually exclusive
`if/else` branches), then its value stays in `[preLo, preHi + maxIters * maxPerIter]`. -/
theorem bounded_loop_inc_sound (preLo preHi maxIters maxPerIter k delta v : Int)
    (hpre : preLo ≤ v ∧ v ≤ preHi)
    (hk : 0 ≤ k ∧ k ≤ maxIters)
    (hstep : 0 ≤ maxPerIter)
    (hdelta : 0 ≤ delta ∧ delta ≤ k * maxPerIter) :
    satisfies { lo := some preLo, hi := some (preHi + maxIters * maxPerIter) } (v + delta) := by
  have hmul : k * maxPerIter ≤ maxIters * maxPerIter :=
    Int.mul_le_mul_of_nonneg_right hk.2 hstep
  constructor <;> simp <;> omega

/-- Ternary branch narrowing: evaluating `cond ? a : b` by narrowing the `then`
branch with `cond = true` (`rThen`) and the `else` branch with `cond = false`
(`rElse`) and joining the results soundly over-approximates both outcomes. -/
theorem ternary_narrow_sound (cond : Bool) (rThen rElse : IndexRefinement) (a b : Int)
    (hThen : cond = true → satisfies rThen a)
    (hElse : cond = false → satisfies rElse b) :
    satisfies (joinRef rThen rElse) (if cond then a else b) := by
  cases cond with
  | true =>
      simpa using join_sound_left rThen rElse a (hThen rfl)
  | false =>
      simpa using join_sound_right rThen rElse b (hElse rfl)

/-- Pointer-within-string remaining length (`ret_ptr_within #BASE`): if a
non-NULL pointer `p` lies within `[base, base + strLen]`, then the remaining
length `strLen - (p - base)` lies in `[0, strLen]`. -/
theorem ptr_within_remaining_nonneg (strLen offset : Int)
    (hoff_lo : 0 ≤ offset)
    (hoff_hi : offset ≤ strLen) :
    satisfies { lo := some 0, hi := some strLen } (strLen - offset) := by
  constructor <;> simp <;> omega

/-- Pointer-within-string offset (`ret_ptr_within #BASE`, e.g. `strchr`): if a
non-NULL pointer `p` lies within `[base, base + strLen]`, then `p - base >= 0`. -/
theorem ptr_within_offset_nonneg (offset : Int)
    (hoff_lo : 0 ≤ offset) :
    satisfies { lo := some 0, hi := none } offset := by
  constructor
  · simpa using hoff_lo
  · trivial

-- ---------------------------------------------------------------------------
-- Additional refinement operations mirrored in `source_observations.rs`
-- (additive shift, positive scaling, non-negative modulo, clamp-in-place,
-- `do ... while` monotone entry invariant, and monotone loop lower bound).
-- ---------------------------------------------------------------------------

def addConst (r : IndexRefinement) (k : Int) : IndexRefinement :=
  { lo := r.lo.map (· + k), hi := r.hi.map (· + k) }

theorem addConst_sound (r : IndexRefinement) (k v : Int)
    (hsat : satisfies r v) :
    satisfies (addConst r k) (v + k) := by
  rcases hsat with ⟨hl, hh⟩
  constructor
  · unfold addConst
    cases h : r.lo with
    | none => trivial
    | some l =>
        rw [h] at hl
        simpa [h] using Int.add_le_add_right hl k
  · unfold addConst
    cases h : r.hi with
    | none => trivial
    | some hi =>
        rw [h] at hh
        simpa [h] using Int.add_le_add_right hh k

def scalePos (r : IndexRefinement) (k : Int) : IndexRefinement :=
  { lo := r.lo.map (· * k), hi := r.hi.map (· * k) }

theorem scalePos_sound (r : IndexRefinement) (k v : Int)
    (hk : 0 < k)
    (hsat : satisfies r v) :
    satisfies (scalePos r k) (v * k) := by
  rcases hsat with ⟨hl, hh⟩
  have hk0 : 0 ≤ k := Int.le_of_lt hk
  constructor
  · unfold scalePos
    cases h : r.lo with
    | none => trivial
    | some l =>
        rw [h] at hl
        simpa [h] using Int.mul_le_mul_of_nonneg_right hl hk0
  · unfold scalePos
    cases h : r.hi with
    | none => trivial
    | some hi =>
        rw [h] at hh
        simpa [h] using Int.mul_le_mul_of_nonneg_right hh hk0

/-- C11 §6.5.5 truncated remainder (`v % m`): when `0 ≤ v` and `0 < m`,
`Int.tmod v m` equals `v % m` and lies in `[0, m - 1]`. -/
theorem modPos_sound (v m : Int)
    (hv : 0 ≤ v)
    (hm : 0 < m) :
    satisfies { lo := some 0, hi := some (m - 1) } (Int.tmod v m) := by
  have heq : Int.tmod v m = v % m := by
    rw [Int.tmod_eq_emod]
    simp [hv]
  rw [heq]
  have h1 : 0 ≤ v % m := Int.emod_nonneg v (Int.ne_of_gt hm)
  have h2 : v % m < m := Int.emod_lt_of_pos v hm
  constructor <;> simp <;> omega

theorem clamp_in_place_sound (v ub : Int) (n : Nat)
    (hv : 0 ≤ v)
    (hub_lo : 1 ≤ ub)
    (hub_hi : ub ≤ (n : Int)) :
    inBounds (if ub ≤ v then ub - 1 else v) (.constLen n) := by
  have hsat : satisfies { lo := some 0, hi := some (ub - 1) } (if ub ≤ v then ub - 1 else v) := by
    split <;> constructor <;> simp <;> omega
  have hsafe : checkBounds { lo := some 0, hi := some (ub - 1) } (.constLen n) = .safe := by
    unfold checkBounds
    simp only []
    repeat (first | rfl | omega | split)
  exact safe_implies_in_bounds _ _ _ hsafe hsat

theorem do_while_monotone_entry_sound (preLo preHi condHi v : Int) (n : Nat)
    (hlo : 0 ≤ preLo)
    (hhi : max preHi condHi < (n : Int))
    (hv_lo : preLo ≤ v)
    (hv_hi : v ≤ preHi ∨ v ≤ condHi) :
    inBounds v (.constLen n) := by
  have hsat : satisfies { lo := some preLo, hi := some (max preHi condHi) } v := by
    constructor
    · simpa using hv_lo
    · rcases hv_hi with h | h
      · simpa using Int.le_trans h (Int.le_max_left preHi condHi)
      · simpa using Int.le_trans h (Int.le_max_right preHi condHi)
  have hsafe : checkBounds { lo := some preLo, hi := some (max preHi condHi) } (.constLen n) = .safe := by
    unfold checkBounds
    simp only []
    repeat (first | rfl | omega | split)
  exact safe_implies_in_bounds _ _ v hsafe hsat

theorem monotone_loop_preserves_lo_sound (preLo v delta : Int)
    (hpre : preLo ≤ v)
    (hdelta : 0 ≤ delta) :
    satisfies { lo := some preLo, hi := none } (v + delta) := by
  constructor
  · simp
    omega
  · trivial

/-- ISO C §6.5.6p8 one-past-the-end address formation (`&arr[idx]` without
dereference): checking `idx` against `n + 1` proves `0 ≤ idx ≤ n`. -/
theorem addr_of_one_past_end_sound (r : IndexRefinement) (n : Nat) (v : Int)
    (hsafe : checkBounds r (.constLen (n + 1)) = .safe)
    (hsat : satisfies r v) :
    0 ≤ v ∧ v ≤ (n : Int) := by
  have h := safe_implies_in_bounds r (.constLen (n + 1)) v hsafe hsat
  rcases h with ⟨h0, hlt⟩
  exact ⟨h0, by omega⟩

-- ---------------------------------------------------------------------------
-- Modular / block-scaled extent refinements (`check_block_scaled_write`,
-- `base64_decoded_len_exact` in `crates/qcore-core/src/array_refinement.rs`)
-- and Fluent Bit `flb_base64_decode` patch validation.
-- ---------------------------------------------------------------------------

def flbBase64Formula (n : Nat) : Nat :=
  6 * (n / 8) + (6 * (n % 8) + 7) / 8

def decodedBytesEmitted (n j : Nat) : Nat :=
  let blocks := n / 4
  if blocks = 0 then 0 else 3 * (blocks - 1) + (3 - j)

def blockScaledSafe (divisible : Bool) (inBlock outBlock padSub lo : Nat)
    (dstMinForDecoded : Bool) : Bool :=
  divisible && decide (inBlock > 0) && decide (outBlock > 0) &&
    decide (padSub < outBlock) && decide (lo ≥ inBlock) && dstMinForDecoded

theorem patched_formula_exact (k : Nat) :
    flbBase64Formula (4 * k) = 3 * k := by
  unfold flbBase64Formula
  omega

theorem patched_no_underflow (k j : Nat) (hk : k ≥ 1) (hj : j ≤ 2) :
    flbBase64Formula (4 * k) - j ≥ 1 ∧ j ≤ flbBase64Formula (4 * k) := by
  rw [patched_formula_exact]
  omega

theorem patched_probe_equals_emitted (k j : Nat) (hk : k ≥ 1) (hj : j ≤ 2) :
    decodedBytesEmitted (4 * k) j = flbBase64Formula (4 * k) - j := by
  rw [patched_formula_exact]
  unfold decodedBytesEmitted
  have hb : 4 * k / 4 = k := by omega
  rw [hb]
  have hne : k ≠ 0 := by omega
  simp [hne]
  omega

theorem patched_writes_within_dlen (k j dlen : Nat) (hk : k ≥ 1) (hj : j ≤ 2)
    (hdlen : dlen ≥ flbBase64Formula (4 * k) - j) :
    decodedBytesEmitted (4 * k) j ≤ dlen := by
  rw [patched_probe_equals_emitted k j hk hj]
  exact hdlen

theorem unpatched_counterexample_n5 :
    flbBase64Formula 5 - 0 = 4 ∧ decodedBytesEmitted 5 0 = 3 := by
  decide

theorem unpatched_counterexample_n2_j1 :
    flbBase64Formula 2 - 1 = 1 ∧ decodedBytesEmitted 2 1 = 0 := by
  decide

theorem blockScaledSafe_requires_divisibility (inBlock outBlock padSub lo : Nat)
    (dstMinForDecoded : Bool) :
    blockScaledSafe false inBlock outBlock padSub lo dstMinForDecoded = false := rfl

theorem blockScaledSafe_requires_pad_lt_out (divisible : Bool) (inBlock outBlock padSub lo : Nat)
    (dstMinForDecoded : Bool) (hpad : padSub ≥ outBlock) :
    blockScaledSafe divisible inBlock outBlock padSub lo dstMinForDecoded = false := by
  unfold blockScaledSafe
  have h : ¬(padSub < outBlock) := by omega
  simp [h]

-- ---------------------------------------------------------------------------
-- C boolean index `[0, 1]` and two-pass validated-prefix element bound
-- (mirrors `is_top_level_c_bool_expr` and `detect_validated_ptr_prefixes`
-- in `crates/qcore-c-gateway/src/array_bounds.rs`).
-- ---------------------------------------------------------------------------

/-- Any C boolean expression (`0` or `1`) is provably in-bounds for any
array of extent `n ≥ 2` (e.g. `mon_lengths[isleap(year)]`). -/
theorem c_bool_index_in_bounds (b : Bool) (n : Nat) (hn : n ≥ 2) :
    let v : Int := if b then 1 else 0
    satisfies { lo := some 0, hi := some 1 } v ∧
    checkBounds { lo := some 0, hi := some 1 } (.constLen n) = .safe := by
  constructor
  · cases b <;> constructor <;> simp
  · unfold checkBounds
    simp only []
    split
    · omega
    · split
      · omega
      · split
        · rfl
        · omega

/-- Two-pass validated-prefix soundness: if pass 1 establishes `0 ≤ buf[k] ≤ bound`
for every `k < prefixLen`, and pass 2 reads `buf[m]` for `m < prefixLen`, then
`buf[m]` satisfies `[0, bound]` and is provably in-bounds for any table of
extent `tableLen > bound` (e.g. `base64_dec_map[128]` with `bound = 127`). -/
theorem two_pass_validated_prefix_in_bounds
    (buf : Nat → Int) (prefixLen m tableLen : Nat) (bound : Int)
    (hpass1 : ∀ k, k < prefixLen → 0 ≤ buf k ∧ buf k ≤ bound)
    (hm : m < prefixLen)
    (htable : bound < (tableLen : Int)) :
    satisfies { lo := some 0, hi := some bound } (buf m) ∧
    0 ≤ buf m ∧ buf m < (tableLen : Int) := by
  have ⟨h0, hle⟩ := hpass1 m hm
  exact ⟨⟨h0, hle⟩, h0, by omega⟩

end QCore.ArrayRefinement
