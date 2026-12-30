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

-- ---------------------------------------------------------------------------
-- What ends a known range (card ARRAY-BOUNDS-INDEX-INVALIDATION,
-- `crates/qcore-c-gateway/src/index_invalidation.rs`).
-- ---------------------------------------------------------------------------

/-- What a function shows of an object: its storage and qualifiers, whether the
function takes its address, and whether the path reading it goes through a
pointer. -/
structure IndexObject where
  automatic : Bool
  isVolatile : Bool
  addressTaken : Bool
  throughPointer : Bool
  deriving DecidableEq, Repr

/-- Something that may change an object without a plain assignment to it. -/
inductive IndexEvent where
  | pointerStore
  | call
  | asm
  | entry
  deriving DecidableEq, Repr

/-- What C lets the event change: a store through a pointer and a callee reach
an object with static storage, one whose address was taken, one found through a
pointer, and one the program marks as changing on its own. Assembly may write
its outputs, and a label or a second return may be entered with any values. -/
def mayChange (o : IndexObject) : IndexEvent → Prop
  | .pointerStore | .call =>
      o.automatic = false ∨ o.isVolatile = true ∨ o.addressTaken = true ∨ o.throughPointer = true
  | .asm | .entry => True

/-- Mirrors `index_invalidation::range_survives`. -/
def rangeSurvives (automatic isVolatile addressTaken throughPointer : Bool) :
    IndexEvent → Bool
  | .pointerStore | .call => automatic && !isVolatile && !addressTaken && !throughPointer
  | .asm | .entry => false

/-- A range kept across an event still holds of the object's value after it. -/
theorem range_survives_sound (o : IndexObject) (e : IndexEvent) (r : IndexRefinement)
    (v v' : Int)
    (hframe : v' ≠ v → mayChange o e)
    (hkept : rangeSurvives o.automatic o.isVolatile o.addressTaken o.throughPointer e = true)
    (hsat : satisfies r v) :
    satisfies r v' := by
  by_cases h : v' = v
  · rw [h]; exact hsat
  · have hm := hframe h
    cases e <;> simp [rangeSurvives, mayChange] at hkept hm <;> simp_all

/-- Every object an event may change loses its range: `rangeSurvives` is not
only sound, it drops exactly what `mayChange` allows. -/
theorem range_survives_iff_unchangeable (o : IndexObject) (e : IndexEvent) :
    rangeSurvives o.automatic o.isVolatile o.addressTaken o.throughPointer e = true ↔
      ¬ mayChange o e := by
  rcases o with ⟨a, v, t, p⟩
  cases a <;> cases v <;> cases t <;> cases p <;> cases e <;>
    simp [rangeSurvives, mayChange]

/-- The reading before the card kept every range across every event. For each
event there are an object, a range proved safe and a change C allows after which
the access is out of bounds. -/
theorem kept_range_admits_out_of_bounds (e : IndexEvent) :
    ∃ (o : IndexObject) (r : IndexRefinement) (v v' : Int),
      checkBounds r (.constLen 10) = .safe ∧ satisfies r v ∧ mayChange o e ∧
        ¬ inBounds v' (.constLen 10) := by
  refine ⟨⟨true, false, true, false⟩, ⟨some 0, some 9⟩, 3, 50, by decide, ?_, ?_, ?_⟩
  · constructor <;> simp
  · cases e <;> simp [mayChange]
  · simp [inBounds]

/-- The value a two's-complement type of `size` values from `min` up holds after
`v` is converted to it (C11 §6.3.1.3; the signed case as every supported target
defines it) or computed in it (§6.2.5p9). -/
def wrapTo (min size v : Int) : Int :=
  (v - min) % size + min

theorem wrapTo_of_in_range (min size v : Int) (hlo : min ≤ v) (hhi : v < min + size) :
    wrapTo min size v = v := by
  unfold wrapTo
  rw [Int.emod_eq_of_lt (by omega) (by omega)]
  omega

theorem wrapTo_in_range (min size v : Int) (hsize : 0 < size) :
    min ≤ wrapTo min size v ∧ wrapTo min size v < min + size := by
  unfold wrapTo
  have h1 := Int.emod_nonneg (v - min) (Int.ne_of_gt hsize)
  have h2 := Int.emod_lt_of_pos (v - min) hsize
  constructor <;> omega

/-- Mirrors `index_invalidation::converted` for a range with both bounds: kept
when the type `[min, max]` holds every value in it, and the type's otherwise. -/
def converted (min max lo hi : Int) : Int × Int :=
  if min ≤ lo ∧ hi ≤ max then (lo, hi) else (min, max)

theorem converted_sound (min max lo hi v : Int)
    (htype : min ≤ max) (hlo : lo ≤ v) (hhi : v ≤ hi) :
    satisfies { lo := some (converted min max lo hi).1, hi := some (converted min max lo hi).2 }
      (wrapTo min (max - min + 1) v) := by
  unfold converted
  split
  · rename_i h
    rw [wrapTo_of_in_range min (max - min + 1) v (by omega) (by omega)]
    constructor <;> simp <;> omega
  · have h := wrapTo_in_range min (max - min + 1) v (by omega)
    constructor <;> simp <;> omega

/-- The reading before the card kept the range of `200` stored in a
`signed char`, and proved `a[c]` of 256 elements in bounds; the index is -56. -/
theorem kept_range_across_narrowing_is_out_of_bounds :
    checkBounds ⟨some 200, some 200⟩ (.constLen 256) = .safe ∧
      wrapTo (-128) 256 200 = -56 ∧ ¬ inBounds (wrapTo (-128) 256 200) (.constLen 256) := by
  refine ⟨by decide, by decide, ?_⟩
  simp [wrapTo, inBounds]

/-- `i - 1` of an unsigned `i = 0` is the greatest value, not `-1`. -/
theorem unsigned_decrement_wraps : wrapTo 0 (2 ^ 32) (0 - 1) = 2 ^ 32 - 1 := by
  decide

/-- An increment of an unsigned counter may wrap to zero, so a lower bound above
zero is lost where a signed counter keeps it (`monotone_loop_preserves_lo_sound`). -/
theorem unsigned_increment_loses_lower_bound :
    wrapTo 0 (2 ^ 32) ((2 ^ 32 - 1) + 1) = 0 := by
  decide

/-- The state a loop is read from: a range that holds at the entry, and again
after any pass from a value in it, holds at the head on every pass, and so does
the entry's range joined with a pass's. -/
theorem loop_invariant_sound (entry head after : IndexRefinement) (run : Nat → Int)
    (hentry : satisfies entry (run 0))
    (hpass : ∀ n, satisfies head (run n) → satisfies after (run (n + 1)))
    (hin : subsumes entry head = true)
    (hback : subsumes after head = true) :
    ∀ n, satisfies head (run n) ∧ satisfies (joinRef entry after) (run n) := by
  intro n
  induction n with
  | zero => exact ⟨subsumes_sound entry head _ hin hentry, join_sound_left entry after _ hentry⟩
  | succ n ih =>
      have h := hpass n ih.1
      exact ⟨subsumes_sound after head _ hback h, join_sound_right entry after _ h⟩

/-- The reading before the card walked a `while` body once, from the entry's
range: that range need not hold on the second pass. -/
theorem first_pass_range_is_not_invariant :
    ∃ (entry : IndexRefinement) (run : Nat → Int),
      satisfies entry (run 0) ∧ checkBounds entry (.constLen 1) = .safe ∧
        ¬ inBounds (run 1) (.constLen 1) := by
  refine ⟨⟨some 0, some 0⟩, fun n => (n : Int), ?_, by decide, ?_⟩
  · constructor <;> simp
  · simp [inBounds]

/-- The bound after `for (i = init; i <= c && ...; i++)` whose body leaves `i`
alone: at every test `i` is `init`'s value or one past a value the condition
admitted. The passes of the loop are the steps up to `passes`. -/
theorem post_loop_bound_sound (lo hi c : Int) (passes : Nat) (run : Nat → Int)
    (hentry : lo ≤ run 0 ∧ run 0 ≤ hi)
    (hpass : ∀ n, n < passes → run n ≤ c ∧ run (n + 1) = run n + 1) :
    ∀ n, n ≤ passes → satisfies ⟨some lo, some (max hi (c + 1))⟩ (run n) := by
  intro n hn
  have h : lo ≤ run n ∧ run n ≤ max hi (c + 1) := by
    induction n with
    | zero => omega
    | succ n ih =>
        have hstep := hpass n (by omega)
        have hlow := (ih (by omega)).1
        omega
  exact ⟨h.1, h.2⟩

/-- A body that reaches the counter through a pointer keeps no such bound: the
condition admits `0`, the body stores `50`, the increment leaves `51`. -/
theorem post_loop_bound_needs_an_unwritten_counter :
    ∃ (run : Nat → Int) (stored : Int),
      run 0 = 0 ∧ run 0 ≤ 9 ∧ run 1 = stored + 1 ∧ ¬ inBounds (run 1) (.constLen 11) := by
  refine ⟨fun n => if n = 0 then 0 else 51, 50, ?_, ?_, ?_, ?_⟩ <;> simp [inBounds]

/-- A signed sum compared below `b` bounds its operand below `b - k`. -/
theorem compared_sum_sound (r : IndexRefinement) (k b v : Int)
    (h : satisfies r v) (hcmp : v + k < b) : satisfies (narrowLt r (b - k)) v :=
  narrowLt_sound r (b - k) v h (by omega)

/-- An unsigned sum wraps, so the same comparison says nothing of its operand. -/
theorem compared_wrapped_sum_is_no_bound :
    ∃ v : Int, 0 ≤ v ∧ wrapTo 0 (2 ^ 32) (v + 1) < 10 ∧ ¬ inBounds v (.constLen 10) := by
  refine ⟨2 ^ 32 - 1, by decide, by decide, ?_⟩
  simp [inBounds]

/-- A buffer holds a terminator among its first `max + 1` bytes. -/
def terminatedWithin (buf : Nat → Nat) (max : Nat) : Prop :=
  ∃ i, i ≤ max ∧ buf i = 0

/-- The length of a string is the index of its first terminator, so it is at
most `max` while the buffer holds one there. -/
theorem terminated_length_bounded (buf : Nat → Nat) (max len : Nat)
    (h : terminatedWithin buf max) (hlen : ∀ i, i < len → buf i ≠ 0) : len ≤ max := by
  obtain ⟨i, hi, hz⟩ := h
  by_cases hlt : i < len
  · exact absurd hz (hlen i hlt)
  · omega

/-- One store may take the terminator, and the bound with it. -/
theorem store_ends_the_length :
    ∃ (buf : Nat → Nat) (at_ byte : Nat),
      terminatedWithin buf 7 ∧
        ¬ terminatedWithin (fun i => if i = at_ then byte else buf i) 7 := by
  refine ⟨fun i => if i = 7 then 0 else 1, 7, 1, ⟨7, by omega, by simp⟩, ?_⟩
  rintro ⟨i, _, hz⟩
  by_cases h : i = 7 <;> simp [h] at hz

/-- The bits a mask keeps of a nonnegative value are no more than either. -/
theorem masked_le_both (v m : Nat) : v &&& m ≤ min v m :=
  Nat.le_min.mpr ⟨Nat.and_le_left, Nat.and_le_right⟩

/-- A bound on `*p` or `a[i]` is a bound on whatever object that is: a store
through any pointer may be to it, and leave the element out of the table. -/
theorem store_ends_an_element_bound :
    ∃ (mem : Nat → Int) (at_ : Nat) (stored : Int),
      satisfies ⟨some 0, some 127⟩ (mem at_) ∧
        ¬ inBounds ((fun i => if i = at_ then stored else mem i) at_) (.constLen 128) := by
  refine ⟨fun _ => 0, 0, 200, ?_, ?_⟩ <;> simp [satisfies, inBounds]

/-- A prefix one loop validated speaks of memory: a store between the loops may
be to an element of it, and the next loop's index leaves the table. -/
theorem store_ends_a_validated_prefix :
    ∃ (buf : Nat → Int) (len at_ : Nat) (stored : Int),
      (∀ k, k < len → 0 ≤ buf k ∧ buf k ≤ 127) ∧ at_ < len ∧
        ¬ inBounds ((fun k => if k = at_ then stored else buf k) at_) (.constLen 128) := by
  refine ⟨fun _ => 0, 1, 0, 200, ?_, by decide, ?_⟩ <;> simp [inBounds]

/-- A pass that steps over two elements tests one: the prefix up to the counter
holds an element no test saw. -/
theorem stepped_over_element_is_not_validated :
    ∃ (buf : Nat → Int) (len : Nat),
      buf 0 ≤ 127 ∧ ¬ (∀ k, k < len → buf k ≤ 127) := by
  refine ⟨fun k => if k = 0 then 0 else 200, 2, by simp, ?_⟩
  intro h
  exact absurd (h 1 (by decide)) (by decide)

/-- `!x + 5` is a sum, not a truth value: it leaves an array of two. -/
theorem negated_operand_sum_is_out_of_bounds (b : Bool) :
    ¬ inBounds ((if b then 1 else 0 : Int) + 5) (.constLen 2) := by
  cases b <;> simp [inBounds]

/-- A counter that starts at zero and is only incremented may still turn
negative in a type narrower than `int`, where the sum is converted back. -/
theorem narrow_counter_turns_negative : wrapTo (-128) 256 (127 + 1) = -128 := by
  decide

/-- A pointer difference known to be nonnegative may be negative once stored in
an `int`: the open point of the card. -/
theorem nonneg_difference_narrows_to_negative :
    ∃ d : Int, 0 ≤ d ∧ d < 2 ^ 63 ∧ wrapTo (-(2 ^ 31)) (2 ^ 32) d < 0 :=
  ⟨2 ^ 31, by decide, by decide, by decide⟩

-- ---------------------------------------------------------------------------
-- Destination-only callee write sets (card ARRAY-INDEX-CALLEE-WRITE-SET,
-- `crates/qcore-c-gateway/src/index_invalidation.rs`).
-- ---------------------------------------------------------------------------

/-- What C lets a destination-only memory callee (`memcpy`/`memmove`/`memset`/
`strncpy`) change:
- if the destination is the same object (`sameObject = true`), the callee writes it;
- if the destination is a distinct automatic local array (`dstIsLocalArray = true`,
  `sameObject = false`), it cannot alias a distinct non-volatile, directly-named
  automatic object even if that object's address was taken (C11 §6.2.4p2);
  it may still change a non-automatic object, a volatile object, or an object
  reached through a pointer;
- otherwise (`dstIsLocalArray = false`, e.g. a parameter pointer, `void *`, or
  unknown pointer), the destination may alias any object reachable by a general call. -/
def mayChangeDestOnlyCall (o : IndexObject) (dstIsLocalArray sameObject : Bool) : Prop :=
  sameObject = true ∨
  o.automatic = false ∨
  o.isVolatile = true ∨
  o.throughPointer = true ∨
  (dstIsLocalArray = false ∧ o.addressTaken = true)

/-- Mirrors `index_invalidation::range_survives_dest_only_call` (card
`ARRAY-INDEX-CALLEE-WRITE-SET`). -/
def rangeSurvivesDestOnlyCall (automatic isVolatile addressTaken throughPointer
    dstIsLocalArray sameObject : Bool) : Bool :=
  if sameObject then false
  else if dstIsLocalArray then automatic && !isVolatile && !throughPointer
  else rangeSurvives automatic isVolatile addressTaken throughPointer .call

/-- A range kept across a destination-only memory callee still holds after the call. -/
theorem range_survives_dest_only_call_sound (o : IndexObject)
    (dstIsLocalArray sameObject : Bool) (r : IndexRefinement) (v v' : Int)
    (hframe : v' ≠ v → mayChangeDestOnlyCall o dstIsLocalArray sameObject)
    (hkept : rangeSurvivesDestOnlyCall o.automatic o.isVolatile o.addressTaken
        o.throughPointer dstIsLocalArray sameObject = true)
    (hsat : satisfies r v) :
    satisfies r v' := by
  by_cases h : v' = v
  · rw [h]; exact hsat
  · have hm := hframe h
    rcases o with ⟨a, vol, addr, ptr⟩
    cases a <;> cases vol <;> cases addr <;> cases ptr <;>
      cases dstIsLocalArray <;> cases sameObject <;>
      simp [rangeSurvivesDestOnlyCall, rangeSurvives, mayChangeDestOnlyCall] at hkept hm

/-- `rangeSurvivesDestOnlyCall` keeps a range iff `mayChangeDestOnlyCall` is false. -/
theorem range_survives_dest_only_call_iff_unchangeable (o : IndexObject)
    (dstIsLocalArray sameObject : Bool) :
    rangeSurvivesDestOnlyCall o.automatic o.isVolatile o.addressTaken
        o.throughPointer dstIsLocalArray sameObject = true ↔
      ¬ mayChangeDestOnlyCall o dstIsLocalArray sameObject := by
  rcases o with ⟨a, vol, addr, ptr⟩
  cases a <;> cases vol <;> cases addr <;> cases ptr <;>
    cases dstIsLocalArray <;> cases sameObject <;>
    simp [rangeSurvivesDestOnlyCall, rangeSurvives, mayChangeDestOnlyCall]

/-- Positive control: an address-taken automatic scalar retains its proven range
across a destination-only callee writing a disjoint automatic local array, where
a general call drops it. -/
theorem dest_only_call_disjoint_local_array_preserves_address_taken :
    rangeSurvivesDestOnlyCall true false true false true false = true ∧
    rangeSurvives true false true false .call = false := by
  decide

/-- Negative fail-closed control: when the destination overlaps the index object
(`sameObject = true`), is not a known automatic local array (`dstIsLocalArray = false`,
e.g. parameter pointer / `void *` / `&i`), or the index is reached through a pointer,
the index loses its range and the callee may leave it out of bounds. -/
theorem dest_only_call_overlap_or_unknown_dst_invalidates :
    rangeSurvivesDestOnlyCall true false true false true true = false ∧
    rangeSurvivesDestOnlyCall true false true false false false = false ∧
    rangeSurvivesDestOnlyCall true false true true true false = false ∧
    (∃ (r : IndexRefinement) (v v' : Int),
      checkBounds r (.constLen 10) = .safe ∧ satisfies r v ∧
      mayChangeDestOnlyCall ⟨true, false, true, false⟩ false false ∧
      ¬ inBounds v' (.constLen 10)) := by
  refine ⟨by decide, by decide, by decide,
    ⟨some 0, some 9⟩, 3, 50, by decide, ?_, ?_, ?_⟩
  · constructor <;> simp
  · simp [mayChangeDestOnlyCall]
  · simp [inBounds]

-- ---------------------------------------------------------------------------
-- Index-range precision transfer rules (card ARRAY-INDEX-RANGE-PRECISION).
-- ---------------------------------------------------------------------------

/-- `k + v` satisfies `addConst r k` whenever `v` satisfies `r`
(commutativity of integer addition, for `ok_for_sum` `8 + i`). -/
theorem const_plus_index_sound (r : IndexRefinement) (k v : Int)
    (hsat : satisfies r v) :
    satisfies (addConst r k) (k + v) := by
  have h := addConst_sound r k v hsat
  rwa [Int.add_comm] at h

/-- An incrementing `for` counter (`i += step`, `step ≥ 1`) starting at
`initLo ≤ i₀` keeps `initLo ≤ i_t` on every iteration `t` when the loop
condition bounds `i_t ≤ condHi` and `condHi + step` stays within the type's
range `[lo, lo + width)` (no wrap). Mirrors `ok_unsigned_for`. -/
theorem unsigned_for_lower_bound_invariant (lo width initLo condHi step : Int)
    (hstep : 1 ≤ step) (hlo : lo ≤ initLo) (hhi : condHi + step < lo + width)
    (iter : Nat → Int)
    (hinit : initLo ≤ iter 0)
    (hcond : ∀ t, iter t ≤ condHi)
    (hnext : ∀ t, iter (t + 1) = wrapTo lo width (iter t + step)) :
    ∀ t, initLo ≤ iter t := by
  intro t
  induction t with
  | zero => exact hinit
  | succ t ih =>
    rw [hnext t]
    have hge : lo ≤ iter t + step := by omega
    have hlt : iter t + step < lo + width := by have := hcond t; omega
    rw [wrapTo_of_in_range lo width (iter t + step) hge hlt]
    omega

/-- Negative control: when `condHi` reaches the unsigned maximum (`255` for
`uint8_t`), `i++` wraps to `0 < 1`, breaking the lower-bound invariant. -/
theorem unsigned_for_at_max_wraps_to_zero :
    wrapTo 0 256 (255 + 1) = 0 ∧ wrapTo 0 256 (255 + 1) < 1 := by
  decide

/-- A count-down `for` counter (`i -= step`, `step ≥ 1`) starting at
`i₀ ≤ initHi` keeps `i_t ≤ initHi` on every iteration `t` when the loop
condition bounds `condLo ≤ i_t` and `condLo - step` stays within the type's
range `[lo, lo + width)` (no underflow/wrap). Mirrors `ok_loop_down`. -/
theorem countdown_for_upper_bound_invariant (lo width initHi condLo step : Int)
    (hstep : 1 ≤ step) (hlo : lo ≤ condLo - step) (hhi : initHi < lo + width)
    (iter : Nat → Int)
    (hinit : iter 0 ≤ initHi)
    (hcond : ∀ t, condLo ≤ iter t)
    (hnext : ∀ t, iter (t + 1) = wrapTo lo width (iter t - step)) :
    ∀ t, iter t ≤ initHi := by
  intro t
  induction t with
  | zero => exact hinit
  | succ t ih =>
    rw [hnext t]
    have hge : lo ≤ iter t - step := by have := hcond t; omega
    have hlt : iter t - step < lo + width := by omega
    rw [wrapTo_of_in_range lo width (iter t - step) hge hlt]
    omega

/-- Negative control: an unsigned count-down loop whose condition admits `0`
wraps `0 - 1` to `255 > 9`, breaking the upper-bound invariant. -/
theorem unsigned_countdown_at_zero_wraps :
    wrapTo 0 256 (0 - 1) = 255 ∧ 9 < wrapTo 0 256 (0 - 1) := by
  decide

/-- A `while` loop whose counter starts in `[preLo, preHi]`, stays `≤ condHi`
on every iteration entry, and increases by `0 ≤ Δ ≤ maxStep` per iteration
without wrapping exits in `[preLo, max preHi (condHi + maxStep)]`; on normal
exit (condition false, implying `condExitLo ≤ i`), `i` also satisfies
`condExitLo ≤ i`. Mirrors `ok_while_step`. -/
theorem while_step_post_bound_sound (preLo preHi condHi maxStep condExitLo : Int)
    (iter : Nat → Int)
    (hinit_lo : preLo ≤ iter 0) (hinit_hi : iter 0 ≤ preHi)
    (hstep : ∀ t, iter t ≤ condHi → iter t ≤ iter (t + 1) ∧ iter (t + 1) ≤ iter t + maxStep) :
    ∀ t, (∀ s, s < t → iter s ≤ condHi) →
      preLo ≤ iter t ∧ iter t ≤ max preHi (condHi + maxStep) ∧
      (condExitLo ≤ iter t → condExitLo ≤ iter t ∧ iter t ≤ max preHi (condHi + maxStep)) := by
  intro t hrun
  induction t with
  | zero =>
    refine ⟨hinit_lo, by omega, fun he => ⟨he, by omega⟩⟩
  | succ t ih =>
    have hprev := ih (fun s hs => hrun s (Nat.lt_succ_of_lt hs))
    have ht : iter t ≤ condHi := hrun t (Nat.lt_succ_self t)
    have ⟨hge, hle⟩ := hstep t ht
    have hlo' : preLo ≤ iter (t + 1) := by omega
    have hhi' : iter (t + 1) ≤ max preHi (condHi + maxStep) := by omega
    exact ⟨hlo', hhi', fun he => ⟨he, hhi'⟩⟩

/-- Negative control: an early `break` from `while (i < 10) { if (c) break; i++; }`
leaves `i = 0`, where `i - 1 = -1` is out of bounds. -/
theorem while_break_misses_exit_lower_bound :
    ¬ inBounds ((0 : Int) - 1) (.constLen 10) := by
  simp [inBounds]

/-- A separate counter `k` starting in `[kInitLo, kInitHi]` incremented by at
most `m ≥ 0` per iteration of a counted `for` loop (`t` iterations with
`0 ≤ t ≤ maxPrior`) stays in `[kInitLo, kInitHi + m * t]`.
Mirrors `ok_counter` and the first loop of `ok_goto_cleanup`. -/
theorem separate_counter_for_bound_sound (kInitLo kInitHi m : Int)
    (k : Nat → Int)
    (hinit_lo : kInitLo ≤ k 0) (hinit_hi : k 0 ≤ kInitHi)
    (hstep : ∀ t, k t ≤ k (t + 1) ∧ k (t + 1) ≤ k t + m) :
    ∀ t : Nat, kInitLo ≤ k t ∧ k t ≤ kInitHi + m * (t : Int) := by
  intro t
  induction t with
  | zero =>
    simpa using And.intro hinit_lo hinit_hi
  | succ t ih =>
    have ⟨hge, hle⟩ := hstep t
    refine ⟨by omega, ?_⟩
    have hcast : ((t + 1 : Nat) : Int) = (t : Int) + 1 := by omega
    rw [hcast, Int.mul_add, Int.mul_one]
    omega

/-- Negative control: incrementing the separate counter twice per iteration
(`m = 2`) over 10 iterations reaches `18 ≥ 10`, leaving `char a[10]`. -/
theorem separate_counter_double_increment_exceeds_bound :
    ¬ inBounds ((0 : Int) + 2 * 9) (.constLen 10) := by
  simp [inBounds]

/-- A forward-only label reached solely by fall-through (`rFall`) and forward
`goto`s (`rGoto`) is soundly summarized by `joinRef rFall rGoto`.
Mirrors `ok_goto_cleanup`. -/
theorem forward_label_join_sound (rFall rGoto : IndexRefinement) (v : Int)
    (hreach : satisfies rFall v ∨ satisfies rGoto v) :
    satisfies (joinRef rFall rGoto) v := by
  rcases hreach with hf | hg
  · exact join_sound_left rFall rGoto v hf
  · exact join_sound_right rFall rGoto v hg

/-- Negative control: a backward `goto` can reach a label with a value (`50`)
outside the forward-only join `[3, 3]`, leaving `char a[10]`. -/
theorem backward_goto_breaks_forward_join :
    ∃ (rForward : IndexRefinement) (vBack : Int),
      checkBounds rForward (.constLen 10) = .safe ∧
      ¬ satisfies rForward vBack ∧
      ¬ inBounds vBack (.constLen 10) := by
  refine ⟨⟨some 3, some 3⟩, 50, by decide, ?_, ?_⟩
  · simp [satisfies]
  · simp [inBounds]

-- ---------------------------------------------------------------------------
-- Fixed-array write bound shapes (card FIXED-ARRAY-WRITE-BOUND-SHAPES):
-- 1. Cast-and-`||` sizeof guard (`if ((unsigned long) len > sizeof(tmp) - 1 || len == 0) return;`)
-- 2. Guard on a sum with non-negative operands (`if (limit + offset >= user_len) return;`)
-- 3. Call return bounded by size argument (`r = fread(buf, 1, sizeof(buf) - 1, fp);`)
-- ---------------------------------------------------------------------------

/-- Shape 1 (cast-and-`||` sizeof guard): when a signed `w`-bit integer `v`
is cast to an unsigned `u`-bit type with `w ≤ u` (`2^(w-1) ≤ 2^(u-1)`) and
falls through `if ((unsigned_u) v > b || v == 0) return;` with `b < 2^(u-1)`
and `b < n`, `v` is provably in `[1, b]` and in bounds for `.constLen n`. -/
theorem cast_unsigned_or_guard_in_bounds (w u : Nat) (v b : Int) (n : Nat)
    (hw : 1 ≤ w)
    (hwu : w ≤ u)
    (hv_lo : -((2 : Int) ^ (w - 1)) ≤ v)
    (hv_hi : v < (2 : Int) ^ (w - 1))
    (hb_half : b < (2 : Int) ^ (u - 1))
    (hb_n : b < (n : Int))
    (hfall : ¬ (wrapTo 0 ((2 : Int) ^ u) v > b ∨ v = 0)) :
    1 ≤ v ∧ v ≤ b ∧ inBounds v (.constLen n) := by
  have hpow_le : (2 : Int) ^ (w - 1) ≤ (2 : Int) ^ (u - 1) := by
    have hnat : (2 : Nat) ^ (w - 1) ≤ (2 : Nat) ^ (u - 1) :=
      Nat.pow_le_pow_right (by omega) (by omega)
    exact_mod_cast hnat
  have hpow_u : (2 : Int) ^ u = 2 * (2 : Int) ^ (u - 1) := by
    cases u with
    | zero => omega
    | succ u' =>
      have hnat : (2 : Nat) ^ (u' + 1) = 2 * (2 : Nat) ^ u' := by
        rw [Nat.pow_succ]
        omega
      simpa using congrArg Int.ofNat hnat
  have hle : wrapTo 0 ((2 : Int) ^ u) v ≤ b := by omega
  have hne : v ≠ 0 := by omega
  by_cases hneg : 0 ≤ v
  · have hwrap : wrapTo 0 ((2 : Int) ^ u) v = v :=
      wrapTo_of_in_range 0 ((2 : Int) ^ u) v hneg (by omega)
    rw [hwrap] at hle
    exact ⟨by omega, hle, ⟨hneg, by omega⟩⟩
  · have hshift_lo : 0 ≤ v + (2 : Int) ^ u := by omega
    have hshift_hi : v + (2 : Int) ^ u < (2 : Int) ^ u := by omega
    have hwrap : wrapTo 0 ((2 : Int) ^ u) v = v + (2 : Int) ^ u := by
      unfold wrapTo
      simp only [Int.sub_zero, Int.add_zero]
      have h1 : (v + (2 : Int) ^ u) % ((2 : Int) ^ u) = v + (2 : Int) ^ u :=
        Int.emod_eq_of_lt hshift_lo hshift_hi
      rw [← h1]
      exact (Int.add_emod_right v ((2 : Int) ^ u)).symm
    rw [hwrap] at hle
    omega

/-- Negative control for Shape 1: a narrowing cast (`int64_t` to `uint32_t`)
truncates `2^32 + 1` to `1 ≤ 63`, passing the guard while leaving `char tmp[64]`. -/
theorem narrowing_unsigned_cast_admits_oob :
    let v : Int := (2 : Int) ^ 32 + 1
    wrapTo 0 ((2 : Int) ^ 32) v ≤ 63 ∧ v ≠ 0 ∧ ¬ inBounds v (.constLen 64) := by
  refine ⟨by decide, by decide, ?_⟩
  simp [inBounds]

/-- Negative control for Shape 1: an unsigned lower-bound check
`(uint64_t) v >= 1` admits `v = -1`, which leaves `char tmp[64]`. -/
theorem unsigned_cast_lower_bound_admits_negative :
    1 ≤ wrapTo 0 ((2 : Int) ^ 64) (-1) ∧ ¬ inBounds (-1) (.constLen 64) := by
  refine ⟨by decide, ?_⟩
  simp [inBounds]

/-- Shape 2 (guard on a sum with non-negative operands): if `b ≥ bLo ≥ 0`
and `a + b < bound` (without overflow), then `a < bound - bLo`; when also
`0 ≤ a` and `bound ≤ n`, `a` is in bounds for `.constLen n`. -/
theorem nonneg_sum_upper_bound_sound (r : IndexRefinement) (a b bLo bound : Int) (n : Nat)
    (hsat : satisfies r a)
    (hb_lo : 0 ≤ bLo)
    (hb : bLo ≤ b)
    (hsum : a + b < bound) :
    satisfies (narrowLt r (bound - bLo)) a ∧
    (0 ≤ a → bound ≤ (n : Int) → inBounds a (.constLen n)) := by
  refine ⟨narrowLt_sound r (bound - bLo) a hsat (by omega), fun ha hbn => ⟨ha, by omega⟩⟩

/-- Shape 2 (bounded unsigned sum): when `0 ≤ a ≤ aHi`, `0 ≤ b ≤ bHi`,
`aHi + bHi < 2^u` (no unsigned wrap), `0 ≤ bLo ≤ b`, and
`wrapTo 0 (2^u) (a + b) < bound`, `a` satisfies `a < bound - bLo`. -/
theorem bounded_unsigned_sum_upper_bound_sound
    (u : Nat) (a b aHi bLo bHi bound : Int)
    (ha_lo : 0 ≤ a) (ha_hi : a ≤ aHi)
    (hb_lo0 : 0 ≤ bLo) (hb_lo : bLo ≤ b) (hb_hi : b ≤ bHi)
    (hnowrap : aHi + bHi < (2 : Int) ^ u)
    (hcmp : wrapTo 0 ((2 : Int) ^ u) (a + b) < bound) :
    a < bound - bLo := by
  have hwrap : wrapTo 0 ((2 : Int) ^ u) (a + b) = a + b :=
    wrapTo_of_in_range 0 ((2 : Int) ^ u) (a + b) (by omega) (by omega)
  rw [hwrap] at hcmp
  omega

/-- Negative control for Shape 2: when the other summand `b` may be negative
(`b = -100`), `a + b < 64` admits `a = 150`, leaving `char user[64]`. -/
theorem sum_with_negative_operand_admits_oob :
    (150 : Int) + (-100) < 64 ∧ ¬ inBounds (150 : Int) (.constLen 64) := by
  refine ⟨by omega, ?_⟩
  simp [inBounds]

/-- Negative control for Shape 2: an unsigned comparison `0 ≤ a + b < 64`
does NOT imply `0 ≤ a` when `b > 0` (`a = -5, b = 10` leaves `char user[64]`). -/
theorem sum_upper_bound_does_not_imply_nonneg :
    0 ≤ (-5 : Int) + 10 ∧ (-5 : Int) + 10 < 64 ∧ ¬ inBounds (-5 : Int) (.constLen 64) := by
  refine ⟨by omega, by omega, ?_⟩
  simp [inBounds]

/-- Shape 3 (call return bounded by size argument): if `0 ≤ arg ≤ boundHi`
and `0 ≤ ret ≤ arg` with `boundHi < n` (e.g. `fread(buf, 1, sizeof(buf) - 1, fp)`),
then `ret` is in bounds for `.constLen n`. -/
theorem call_ret_le_arg_in_bounds (arg boundHi ret : Int) (n : Nat)
    (harg_hi : arg ≤ boundHi)
    (hret_lo : 0 ≤ ret)
    (hret_hi : ret ≤ arg)
    (hbound : boundHi < (n : Int)) :
    inBounds ret (.constLen n) :=
  ⟨hret_lo, by omega⟩

/-- Shape 3 (`ret_lt`, e.g. `strftime`): if `1 ≤ arg ≤ boundHi`, `0 ≤ ret < arg`,
and `boundHi ≤ n`, then `ret` is in bounds for `.constLen n`. -/
theorem call_ret_lt_arg_in_bounds (arg boundHi ret : Int) (n : Nat)
    (harg_hi : arg ≤ boundHi)
    (hret_lo : 0 ≤ ret)
    (hret_hi : ret < arg)
    (hbound : boundHi ≤ (n : Int)) :
    inBounds ret (.constLen n) :=
  ⟨hret_lo, by omega⟩

/-- Negative control for Shape 3: passing `sizeof(buf)` instead of
`sizeof(buf) - 1` to `fread` admits `ret = n`, leaving `char buf[n]`. -/
theorem call_ret_wrong_bound_admits_oob (n : Nat) :
    0 ≤ (n : Int) ∧ (n : Int) ≤ (n : Int) ∧ ¬ inBounds (n : Int) (.constLen n) := by
  refine ⟨by omega, by omega, ?_⟩
  simp [inBounds]

/-- Negative control for Shape 3: a signed size-bounded return (`read`,
`mayBeNegOne = true`) without a `ret >= 0` guard admits `ret = -1`, leaving
`char buf[64]`. -/
theorem call_ret_signed_neg_one_admits_oob :
    (-1 : Int) ≤ (-1 : Int) ∧ (-1 : Int) ≤ 63 ∧ ¬ inBounds (-1 : Int) (.constLen 64) := by
  refine ⟨by omega, by omega, ?_⟩
  simp [inBounds]

-- ---------------------------------------------------------------------------
-- C99 §7.21.6.5 `snprintf`/`vsnprintf` return-range model and
-- reachability-gated overrun classification (card LOG-VSNPRINTF-RET-OVERRUN-ROUTE,
-- `crates/qcore-core/src/array_refinement.rs` and
-- `crates/qcore-c-gateway/src/array_bounds.rs`).
-- ---------------------------------------------------------------------------

/-- C99 `INT_MIN` for 32-bit `int` (`-2^31`). -/
def c99IntMin : Int := -2147483648

/-- C99 `INT_MAX` for 32-bit `int` (`2^31 - 1`). -/
def c99IntMax : Int := 2147483647

/-- C99 §7.21.6.5 `snprintf`/`vsnprintf` return refinement: `< 0` on encoding
error or the would-be output length up to `INT_MAX`, **unbounded** by the
buffer `size` argument. -/
def snprintfReturnRange : IndexRefinement :=
  { lo := some c99IntMin, hi := some c99IntMax }

/-- `snprintf`/`vsnprintf` return after an `if (ret >= 0)` guard: `[0, INT_MAX]`,
still unbounded by the buffer `size` argument. -/
def snprintfNonNegReturnRange : IndexRefinement :=
  narrowGe snprintfReturnRange 0

/-- Reachability precondition for promoting an unguarded `snprintf`/`vsnprintf`
return write `buf[ret]` from `Unknown` to `Unsafe`.
- `reachableWithoutUnprovedGuard`: `true` iff no unproved/nullable callback or
  external reachability guard (e.g. `if (!ctx->log_cb) return;`) gates the site.
- `minWouldBeLen`: proved lower bound `L` on the C99 would-be output length at
  a reachable call site (`none` when the format/input length is unproved). -/
structure SnprintfOverrunPrecondition where
  reachableWithoutUnprovedGuard : Bool
  minWouldBeLen : Option Int
  deriving DecidableEq, Repr

/-- Decidable predicate mirroring `IndexRefinement::admits`: whether `v` lies
within `r`'s `[lo, hi]` interval. -/
def admits (r : IndexRefinement) (v : Int) : Bool :=
  (match r.lo with | some l => decide (l ≤ v) | none => true) &&
  (match r.hi with | some h => decide (v ≤ h) | none => true)

theorem admits_iff_satisfies (r : IndexRefinement) (v : Int) :
    admits r v = true ↔ satisfies r v := by
  unfold admits satisfies
  cases r.lo <;> cases r.hi <;> simp

/-- Reachability-gated classification for a `snprintf`/`vsnprintf` return index
into a fixed-size array of extent `ext`. Mirrors
`IndexRefinement::classify_snprintf_write`:
- If `checkBounds r (.constLen ext)` already discharges `.safe` (e.g. `ret < N`
  guard or clamp `if (ret >= N) ret = N - 1;`), returns `.safe`.
- If `checkBounds r (.constLen ext)` already proves `.unsafeAccess`, returns
  `.unsafeAccess`.
- Otherwise (`checkBounds` is `.unknown`), promotes to `.unsafeAccess` **only**
  when `pre.reachableWithoutUnprovedGuard = true`, `pre.minWouldBeLen = some L`
  with `ext ≤ L`, and `r` still admits `L` (no `< N` guard excluded `L`).
- In every other case (unproved callback guard, unproved input length, or
  would-be length `< ext`), stays fail-closed `.unknown`. -/
def classifySnprintfWrite (r : IndexRefinement) (ext : Nat)
    (pre : SnprintfOverrunPrecondition) : RefinementVerdict :=
  match checkBounds r (.constLen ext) with
  | .safe => .safe
  | .unsafeAccess => .unsafeAccess
  | .unknown =>
      match pre.reachableWithoutUnprovedGuard, pre.minWouldBeLen with
      | true, some minLen =>
          if (ext : Int) ≤ minLen && admits r minLen then .unsafeAccess
          else .unknown
      | _, _ => .unknown

/-- C99 `snprintf`/`vsnprintf` return is never bounded by the buffer size
argument: even after `if (ret >= 0)`, `[0, INT_MAX]` is never `Safe` for any
array extent `n ≤ INT_MAX`, and admits an out-of-bounds index `n`. -/
theorem snprintf_return_unbounded_by_size (n : Nat) (hn : (n : Int) ≤ c99IntMax) :
    checkBounds snprintfNonNegReturnRange (.constLen n) ≠ .safe ∧
    (∃ v : Int, satisfies snprintfNonNegReturnRange v ∧ ¬ inBounds v (.constLen n)) := by
  unfold c99IntMax at hn
  constructor
  · unfold checkBounds snprintfNonNegReturnRange snprintfReturnRange narrowGe c99IntMin c99IntMax
    simp only []
    repeat (first | omega | split | simp)
  · refine ⟨(n : Int), ?_, ?_⟩
    · unfold satisfies snprintfNonNegReturnRange snprintfReturnRange narrowGe c99IntMin c99IntMax
      simp only []
      constructor <;> omega
    · simp [inBounds]

/-- Soundness of `Safe`: `classifySnprintfWrite` never certifies an out-of-bounds
access as `Safe`. -/
theorem classifySnprintfWrite_safe_implies_in_bounds (r : IndexRefinement) (ext : Nat)
    (pre : SnprintfOverrunPrecondition) (v : Int)
    (hsafe : classifySnprintfWrite r ext pre = .safe)
    (hsat : satisfies r v) :
    inBounds v (.constLen ext) := by
  unfold classifySnprintfWrite at hsafe
  cases hcb : checkBounds r (.constLen ext) with
  | safe => exact safe_implies_in_bounds r (.constLen ext) v hcb hsat
  | unsafeAccess => simp [hcb] at hsafe
  | unknown =>
      simp [hcb] at hsafe
      cases hreach : pre.reachableWithoutUnprovedGuard <;>
        cases hlen : pre.minWouldBeLen <;>
        simp [hreach, hlen] at hsafe
      split at hsafe <;> simp at hsafe

/-- Soundness of `Unsafe`: every `.unsafeAccess` produced by
`classifySnprintfWrite` either comes from a universally out-of-bounds interval
(`checkBounds = .unsafeAccess`) or carries a proved-reachable witness `v`
(`pre.reachableWithoutUnprovedGuard = true`, `pre.minWouldBeLen = some v`,
`satisfies r v`, `¬ inBounds v (.constLen ext)`). -/
theorem classifySnprintfWrite_unsafe_has_witness (r : IndexRefinement) (ext : Nat)
    (pre : SnprintfOverrunPrecondition)
    (hunsafe : classifySnprintfWrite r ext pre = .unsafeAccess) :
    checkBounds r (.constLen ext) = .unsafeAccess ∨
    (pre.reachableWithoutUnprovedGuard = true ∧
      ∃ v : Int, pre.minWouldBeLen = some v ∧ satisfies r v ∧ ¬ inBounds v (.constLen ext)) := by
  unfold classifySnprintfWrite at hunsafe
  cases hcb : checkBounds r (.constLen ext) with
  | safe => simp [hcb] at hunsafe
  | unsafeAccess => exact Or.inl rfl
  | unknown =>
      simp [hcb] at hunsafe
      cases hreach : pre.reachableWithoutUnprovedGuard with
      | false => simp [hreach] at hunsafe
      | true =>
          cases hlen : pre.minWouldBeLen with
          | none => simp [hreach, hlen] at hunsafe
          | some minLen =>
              simp [hreach, hlen] at hunsafe
              rcases hunsafe with ⟨hle, hadm⟩
              refine Or.inr ⟨rfl, minLen, rfl, (admits_iff_satisfies r minLen).mp hadm, ?_⟩
              simp [inBounds]
              omega

/-- Guarded or clamped `ret` (`0 ≤ lo` and `hi < ext`) always classifies as
`Safe`, even when the format/input would-be length exceeds `ext`. -/
theorem classifySnprintfWrite_guarded_safe (r : IndexRefinement) (ext : Nat)
    (pre : SnprintfOverrunPrecondition)
    (hsafe : checkBounds r (.constLen ext) = .safe) :
    classifySnprintfWrite r ext pre = .safe := by
  unfold classifySnprintfWrite
  rw [hsafe]

/-- Fail-closed under unproved/nullable callback guard (e.g. `if (!ctx->log_cb) return;`
in cmetrics/ctraces): when `reachableWithoutUnprovedGuard = false` and
`checkBounds` is `.unknown`, `classifySnprintfWrite` stays `.unknown` even when
`minWouldBeLen` exceeds `ext`. -/
theorem classifySnprintfWrite_unproved_guard_unknown (r : IndexRefinement) (ext : Nat)
    (minLen : Option Int)
    (hunk : checkBounds r (.constLen ext) = .unknown) :
    classifySnprintfWrite r ext ⟨false, minLen⟩ = .unknown := by
  unfold classifySnprintfWrite
  rw [hunk]

/-- Fail-closed under unproved input/format length: when `minWouldBeLen = none`
and `checkBounds` is `.unknown`, `classifySnprintfWrite` stays `.unknown`. -/
theorem classifySnprintfWrite_unproved_len_unknown (r : IndexRefinement) (ext : Nat)
    (reachable : Bool)
    (hunk : checkBounds r (.constLen ext) = .unknown) :
    classifySnprintfWrite r ext ⟨reachable, none⟩ = .unknown := by
  unfold classifySnprintfWrite
  rw [hunk]
  cases reachable <;> rfl

/-- Fail-closed when the proved would-be length is strictly below `ext` (e.g.
`"hi"` into `char buf[32]` without a `ret >= 0` guard): stays `.unknown`. -/
theorem classifySnprintfWrite_short_len_unknown (r : IndexRefinement) (ext : Nat)
    (reachable : Bool) (minLen : Int)
    (hunk : checkBounds r (.constLen ext) = .unknown)
    (hshort : minLen < (ext : Int)) :
    classifySnprintfWrite r ext ⟨reachable, some minLen⟩ = .unknown := by
  unfold classifySnprintfWrite
  rw [hunk]
  cases reachable with
  | false => rfl
  | true =>
      have hne : ¬ ((ext : Int) ≤ minLen) := by omega
      simp [hne]

/-- Concrete witness for the `cmt_log_print` / `ctr_log_print` 256-byte buffer
shape with a 300-byte payload:
1. Reachable without unproved guard and unchecked `< 256` -> `.unsafeAccess`.
2. Behind unproved/null `log_cb` guard -> `.unknown` (fail-closed).
3. Properly guarded (`[0, 255]`) or clamped -> `.safe`. -/
theorem cmt_log_vsnprintf_overrun_trichotomy :
    classifySnprintfWrite snprintfNonNegReturnRange 256 ⟨true, some 300⟩ = .unsafeAccess ∧
    classifySnprintfWrite snprintfNonNegReturnRange 256 ⟨false, some 300⟩ = .unknown ∧
    classifySnprintfWrite (narrowLt snprintfNonNegReturnRange 256) 256 ⟨true, some 300⟩ = .safe ∧
    classifySnprintfWrite (clampUpper snprintfNonNegReturnRange 255) 256 ⟨true, some 300⟩ = .safe := by
  decide

end QCore.ArrayRefinement
