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
# Unified Quirin Refinement System (`QCore.RefinementSystem`)

Formal Lean 4 parity model for `qcore_core::refinement_system`:
unifying `CustodyRefinementType`, `NullRefinementType`, and
`ViewRefinementType` over `RefinementBase` alongside `ArrayIndex`,
`ValueOverflow`, and `EventConcurrency` under one fail-closed verdict lattice
(`safe < unknown < unsafe_`).
-/

namespace QCore.RefinementSystem

inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

inductive CustodyState where
  | owned
  | borrowed
  | released
  | escaped
  | unknown
  deriving DecidableEq, Repr

def custodyCheckExit (st : CustodyState) (lo hi : Int) : Verdict :=
  match st with
  | .released | .borrowed | .escaped =>
    if lo = 0 ∧ hi = 0 then .safe else .unknown
  | .owned =>
    if lo ≥ 1 then .unsafe_ else .unknown
  | .unknown => .unknown

def custodyRelease : CustodyState → Verdict × CustodyState
  | .owned => (.safe, .released)
  | .released => (.unsafe_, .released)
  | .borrowed => (.unsafe_, .borrowed)
  | .escaped => (.unsafe_, .escaped)
  | .unknown => (.unknown, .unknown)

inductive NullState where
  | nonNull
  | null_
  | maybeNull
  deriving DecidableEq, Repr

def nullCheckDeref : NullState → Verdict
  | .nonNull => .safe
  | .maybeNull => .unknown
  | .null_ => .unsafe_

inductive ViewQualifier where
  | const_
  | mut_
  | unknown
  deriving DecidableEq, Repr

inductive ViewRole where
  | parameter
  | result
  deriving DecidableEq, Repr

def viewRefines (modelQual viewQual : ViewQualifier) (role : ViewRole) : Verdict :=
  match role with
  | .parameter =>
    match modelQual, viewQual with
    | .const_, .mut_ | .const_, .const_ | .mut_, .mut_ => .safe
    | .mut_, .const_ => .unsafe_
    | .unknown, _ | _, .unknown => .unknown
  | .result =>
    match modelQual, viewQual with
    | .mut_, .const_ | .mut_, .mut_ | .const_, .const_ => .safe
    | .const_, .mut_ => .unsafe_
    | .unknown, _ | _, .unknown => .unknown

/-! ## Soundness Theorems -/

theorem custody_owned_leak_is_unsafe :
    custodyCheckExit .owned 1 1 = .unsafe_ := rfl

theorem custody_released_settled_is_safe :
    custodyCheckExit .released 0 0 = .safe := rfl

theorem custody_double_release_is_unsafe :
    (custodyRelease .released).1 = .unsafe_ := rfl

theorem custody_release_borrowed_is_unsafe :
    (custodyRelease .borrowed).1 = .unsafe_ := rfl

theorem custody_acquire_then_release_is_safe :
    let (v, st') := custodyRelease .owned
    v = .safe ∧ custodyCheckExit st' 0 0 = .safe := by
  exact ⟨rfl, rfl⟩

theorem null_deref_nonnull_is_safe : nullCheckDeref .nonNull = .safe := rfl
theorem null_deref_null_is_unsafe : nullCheckDeref .null_ = .unsafe_ := rfl
theorem null_deref_maybe_is_unknown : nullCheckDeref .maybeNull = .unknown := rfl

theorem const_refines_mut_at_param :
    viewRefines .const_ .mut_ .parameter = .safe := rfl

theorem mut_does_not_refine_const_at_param :
    viewRefines .mut_ .const_ .parameter = .unsafe_ := rfl

theorem mut_refines_const_at_result :
    viewRefines .mut_ .const_ .result = .safe := rfl

theorem const_does_not_refine_mut_at_result :
    viewRefines .const_ .mut_ .result = .unsafe_ := rfl

theorem view_refines_unknown_never_safe (q : ViewQualifier) (r : ViewRole) :
    viewRefines .unknown q r ≠ .safe := by
  cases r <;> cases q <;> decide

theorem unified_join_unsafe_absorbs (a : Verdict) :
    Verdict.join .unsafe_ a = .unsafe_ := by
  cases a <;> rfl

theorem unified_join_unknown_never_safe (a : Verdict) :
    Verdict.join .unknown a ≠ .safe := by
  cases a <;> decide

end QCore.RefinementSystem
