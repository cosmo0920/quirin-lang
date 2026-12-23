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

end QCore.ArrayRefinement
