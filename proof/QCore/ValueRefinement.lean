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
# Integer-Overflow Value Refinement Kernel (`QCore.ValueRefinement`)

Formal parity model for `qcore_core::value_refinement::ValueRefinementType`:
- Target integer domain bounds (`IntDomain`)
- Mathematical integer intervals (`ValueInterval`) with sound CFG `join`,
  branch-guard `meet`, and exact mathematical `add`/`sub` transfer functions
- Fail-closed overflow verdict (`safe < unknown < unsafe`)
- Soundness proofs showing `safe` guarantees every concrete integer in the
  interval stays within `[domain.min, domain.max]`, `unsafe` guarantees every
  concrete integer overflows, and `top` is always `unknown`.
-/

namespace QCore.ValueRefinement

/-- Target machine integer domain specified by its closed bounds `[min, max]`. -/
structure IntDomain where
  min : Int
  max : Int
  valid : min ≤ max

/-- Mathematical integer interval with optional open endpoints. -/
structure ValueInterval where
  lo : Option Int
  hi : Option Int
  deriving DecidableEq, Repr

def ValueInterval.top : ValueInterval := ⟨none, none⟩

def ValueInterval.contains (iv : ValueInterval) (x : Int) : Prop :=
  (match iv.lo with | some l => l ≤ x | none => True) ∧
  (match iv.hi with | some h => x ≤ h | none => True)

def ValueInterval.isEmpty (iv : ValueInterval) : Bool :=
  match iv.lo, iv.hi with
  | some l, some h => decide (h < l)
  | _, _ => false

/-- Sound CFG join (convex hull). -/
def ValueInterval.join (a b : ValueInterval) : ValueInterval :=
  let lo := match a.lo, b.lo with
    | some x, some y => some (if x < y then x else y)
    | _, _ => none
  let hi := match a.hi, b.hi with
    | some x, some y => some (if x > y then x else y)
    | _, _ => none
  ⟨lo, hi⟩

/-- Exact mathematical interval addition. -/
def ValueInterval.add (a b : ValueInterval) : ValueInterval :=
  let lo := match a.lo, b.lo with
    | some x, some y => some (x + y)
    | _, _ => none
  let hi := match a.hi, b.hi with
    | some x, some y => some (x + y)
    | _, _ => none
  ⟨lo, hi⟩

/-- Exact mathematical interval subtraction. -/
def ValueInterval.sub (a b : ValueInterval) : ValueInterval :=
  let lo := match a.lo, b.hi with
    | some x, some y => some (x - y)
    | _, _ => none
  let hi := match a.hi, b.lo with
    | some x, some y => some (x - y)
    | _, _ => none
  ⟨lo, hi⟩

/-- Kernel overflow verdict (`safe < unknown < unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- Check whether `iv` is contained in `[d.min, d.max]`. -/
def checkRange (d : IntDomain) (iv : ValueInterval) : Verdict :=
  if iv.isEmpty then .unknown
  else
    match iv.lo, iv.hi with
    | some l, some h =>
      if d.min ≤ l ∧ h ≤ d.max then .safe
      else if h < d.min ∨ d.max < l then .«unsafe»
      else .unknown
    | none, some h =>
      if h < d.min then .«unsafe» else .unknown
    | some l, none =>
      if d.max < l then .«unsafe» else .unknown
    | none, none => .unknown

def checkAdd (d : IntDomain) (a b : ValueInterval) : Verdict :=
  checkRange d (a.add b)

def checkSub (d : IntDomain) (a b : ValueInterval) : Verdict :=
  checkRange d (a.sub b)

def checkCast (d : IntDomain) (iv : ValueInterval) : Verdict :=
  checkRange d iv

theorem checkRange_top_is_unknown (d : IntDomain) :
    checkRange d ValueInterval.top = .unknown := rfl

theorem checkRange_safe_implies_in_domain (d : IntDomain) (iv : ValueInterval)
    (hsafe : checkRange d iv = .safe) (x : Int) (hx : iv.contains x) :
    d.min ≤ x ∧ x ≤ d.max := by
  unfold checkRange at hsafe
  cases hemp : iv.isEmpty
  · simp only [hemp, Bool.false_eq_true, ↓reduceIte] at hsafe
    cases hlo : iv.lo with
    | none =>
      cases hhi : iv.hi with
      | none => simp [hlo, hhi] at hsafe
      | some h =>
        simp only [hlo, hhi] at hsafe
        split at hsafe <;> cases hsafe
    | some l =>
      cases hhi : iv.hi with
      | none =>
        simp only [hlo, hhi] at hsafe
        split at hsafe <;> cases hsafe
      | some h =>
        simp only [hlo, hhi] at hsafe
        split at hsafe
        · rename_i hbounds
          rcases hx with ⟨hxl, hxh⟩
          simp [hlo, hhi] at hxl hxh
          exact ⟨Int.le_trans hbounds.1 hxl, Int.le_trans hxh hbounds.2⟩
        · split at hsafe <;> cases hsafe
  · simp [hemp] at hsafe

theorem checkRange_unsafe_implies_out_of_domain (d : IntDomain) (iv : ValueInterval)
    (hunsafe : checkRange d iv = .«unsafe») (x : Int) (hx : iv.contains x) :
    ¬ (d.min ≤ x ∧ x ≤ d.max) := by
  unfold checkRange at hunsafe
  cases hemp : iv.isEmpty
  · simp only [hemp, Bool.false_eq_true, ↓reduceIte] at hunsafe
    rcases hx with ⟨hxl, hxh⟩
    cases hlo : iv.lo with
    | none =>
      cases hhi : iv.hi with
      | none => simp [hlo, hhi] at hunsafe
      | some h =>
        simp only [hlo, hhi] at hunsafe hxh
        split at hunsafe
        · rename_i hlt
          omega
        · cases hunsafe
    | some l =>
      cases hhi : iv.hi with
      | none =>
        simp only [hlo, hhi] at hunsafe hxl
        split at hunsafe
        · rename_i hgt
          omega
        · cases hunsafe
      | some h =>
        simp only [hlo, hhi] at hunsafe hxl hxh
        split at hunsafe
        · cases hunsafe
        · split at hunsafe
          · rename_i hout
            omega
          · cases hunsafe
  · simp [hemp] at hunsafe

theorem join_contains_left (a b : ValueInterval) (x : Int) (hx : a.contains x) :
    (a.join b).contains x := by
  rcases hx with ⟨hxl, hxh⟩
  constructor
  · cases ha : a.lo with
    | none => simp [ValueInterval.join, ha]
    | some al =>
      cases hb : b.lo with
      | none => simp [ValueInterval.join, ha, hb]
      | some bl =>
        simp [ha] at hxl
        simp only [ValueInterval.join, ha, hb]
        split <;> omega
  · cases ha : a.hi with
    | none => simp [ValueInterval.join, ha]
    | some ah =>
      cases hb : b.hi with
      | none => simp [ValueInterval.join, ha, hb]
      | some bh =>
        simp [ha] at hxh
        simp only [ValueInterval.join, ha, hb]
        split <;> omega

theorem join_contains_right (a b : ValueInterval) (x : Int) (hx : b.contains x) :
    (a.join b).contains x := by
  rcases hx with ⟨hxl, hxh⟩
  constructor
  · cases ha : a.lo with
    | none => simp [ValueInterval.join, ha]
    | some al =>
      cases hb : b.lo with
      | none => simp [ValueInterval.join, ha, hb]
      | some bl =>
        simp [hb] at hxl
        simp only [ValueInterval.join, ha, hb]
        split <;> omega
  · cases ha : a.hi with
    | none => simp [ValueInterval.join, ha]
    | some ah =>
      cases hb : b.hi with
      | none => simp [ValueInterval.join, ha, hb]
      | some bh =>
        simp [hb] at hxh
        simp only [ValueInterval.join, ha, hb]
        split <;> omega

theorem add_interval_sound (a b : ValueInterval) (x y : Int)
    (hx : a.contains x) (hy : b.contains y) :
    (a.add b).contains (x + y) := by
  rcases hx with ⟨hxl, hxh⟩
  rcases hy with ⟨hyl, hyh⟩
  constructor
  · simp only [ValueInterval.add]
    cases ha : a.lo <;> cases hb : b.lo <;> simp [ha, hb] at hxl hyl ⊢
    omega
  · simp only [ValueInterval.add]
    cases ha : a.hi <;> cases hb : b.hi <;> simp [ha, hb] at hxh hyh ⊢
    omega

theorem sub_interval_sound (a b : ValueInterval) (x y : Int)
    (hx : a.contains x) (hy : b.contains y) :
    (a.sub b).contains (x - y) := by
  rcases hx with ⟨hxl, hxh⟩
  rcases hy with ⟨hyl, hyh⟩
  constructor
  · simp only [ValueInterval.sub]
    cases ha : a.lo <;> cases hb : b.hi <;> simp [ha, hb] at hxl hyh ⊢
    omega
  · simp only [ValueInterval.sub]
    cases ha : a.hi <;> cases hb : b.lo <;> simp [ha, hb] at hxh hyl ⊢
    omega

theorem checkAdd_safe_no_overflow (d : IntDomain) (a b : ValueInterval)
    (hsafe : checkAdd d a b = .safe) (x y : Int)
    (hx : a.contains x) (hy : b.contains y) :
    d.min ≤ x + y ∧ x + y ≤ d.max :=
  checkRange_safe_implies_in_domain d (a.add b) hsafe (x + y) (add_interval_sound a b x y hx hy)

theorem checkSub_safe_no_overflow (d : IntDomain) (a b : ValueInterval)
    (hsafe : checkSub d a b = .safe) (x y : Int)
    (hx : a.contains x) (hy : b.contains y) :
    d.min ≤ x - y ∧ x - y ≤ d.max :=
  checkRange_safe_implies_in_domain d (a.sub b) hsafe (x - y) (sub_interval_sound a b x y hx hy)

theorem checkCast_safe_preserves_value (d : IntDomain) (iv : ValueInterval)
    (hsafe : checkCast d iv = .safe) (x : Int) (hx : iv.contains x) :
    d.min ≤ x ∧ x ≤ d.max :=
  checkRange_safe_implies_in_domain d iv hsafe x hx

/-- Fundamental base refinement type from which derived refinement types
    (overflow-checked `ValueRefinementType`, index refinements, etc.) inherit
    their domain, interval bounds, narrowing, and join semantics. -/
structure BaseRefinementType where
  domain : IntDomain
  interval : ValueInterval

def BaseRefinementType.satisfies (b : BaseRefinementType) (x : Int) : Prop :=
  b.domain.min ≤ x ∧ x ≤ b.domain.max ∧ b.interval.contains x

def BaseRefinementType.joinSameDomain (a b : BaseRefinementType)
    (_h : a.domain = b.domain) : BaseRefinementType :=
  ⟨a.domain, a.interval.join b.interval⟩

/-- Derived overflow-refinement type wrapping `BaseRefinementType`. -/
structure ValueRefinementType where
  base : BaseRefinementType

theorem base_join_preserves_left (a b : BaseRefinementType) (h : a.domain = b.domain)
    (x : Int) (hx : a.satisfies x) :
    (a.joinSameDomain b h).satisfies x :=
  ⟨hx.1, hx.2.1, join_contains_left a.interval b.interval x hx.2.2⟩

theorem base_join_preserves_right (a b : BaseRefinementType) (h : a.domain = b.domain)
    (x : Int) (hx : b.satisfies x) :
    (a.joinSameDomain b h).satisfies x := by
  refine ⟨?_, ?_, join_contains_right a.interval b.interval x hx.2.2⟩
  · simpa [BaseRefinementType.joinSameDomain, h] using hx.1
  · simpa [BaseRefinementType.joinSameDomain, h] using hx.2.1

theorem derived_value_refinement_inherits_base_bounds (v : ValueRefinementType)
    (target : IntDomain) (hsafe : checkCast target v.base.interval = .safe)
    (x : Int) (hx : v.base.satisfies x) :
    target.min ≤ x ∧ x ≤ target.max :=
  checkCast_safe_preserves_value target v.base.interval hsafe x hx.2.2

end QCore.ValueRefinement
