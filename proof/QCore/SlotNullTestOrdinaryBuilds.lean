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
# Slot null-test refinement in ordinary builds (card SLOT-NULL-TEST-ORDINARY-BUILDS)

`OUT-SLOT-CONDITIONAL-DELIVERY` (gateway rule 85) originally lowered `!*NAME`,
`*NAME == NULL`, `if (*NAME)` to `BranchOnNull` on the slot's binding only
while rule 85's own validation built the body. Every other build lowered the
test as an `IndirectScalarAccess` whose unbound root reported `UnknownAlias`
of the formal, so an every-exit `Out` body that tests its slot after writing it
refused as `Unknown`.

This module formalises the ordinary-build admission and fail-closed refinement:

1. **Eligibility** (`slotEligible`, bound to Rust `ELIGIBILITY_VECTORS`):
   a null test `*NAME` is admitted as `BranchOnNull` on `*NAME` only when
   `NAME` is an `Out` formal (or under rule 85 validation), is neither
   reassigned nor address-taken, and is neither aliased nor shadowed in the
   body. Non-`Out` formals, reassigned/addressed slot pointers, and
   aliased/shadowed slot pointers are never eligible.
2. **Binding refinement** (`refineSlot`, bound to Rust `REFINEMENT_VECTORS`):
   an unwritten (uninitialized) slot or an ambiguous/unknown slot binding
   always fails closed as `.unknown`. A known-null slot refines its null edge
   and prunes its non-null edge; a live non-null slot refines its non-null edge
   and prunes its null edge; a live nullable slot partitions its edges into
   null and live non-null.
3. **Deref premise** (`slotTestDecision`): every admitted slot null test
   records the slot-pointer dereference premise (`null-deref:<fn>:<line>:<NAME>`),
   stating that `NAME` is non-null at the test; ineligible tests record no
   premise and fail closed as `.unknown`.
-/

namespace QCore.SlotNullTestOrdinaryBuilds

/-! ## 1. Eligibility -/

/-- Whether a null test `*NAME` is eligible to lower to `BranchOnNull` on
`*NAME`: `NAME` must be an `Out` formal, not reassigned/addressed, and not
aliased/shadowed. -/
def slotEligible (isOutFormal reassignedOrAddressed aliasedOrShadowed : Bool) : Bool :=
  isOutFormal && !reassignedOrAddressed && !aliasedOrShadowed

/-- The Rust `ELIGIBILITY_VECTORS`: `(isOutFormal, reassignedOrAddressed,
aliasedOrShadowed, eligible)`. -/
def eligibilityVectors : List (Bool × Bool × Bool × Bool) := [
  (true, false, false, true),
  (false, false, false, false),
  (true, true, false, false),
  (true, false, true, false),
  (true, true, true, false),
  (false, true, false, false),
  (false, false, true, false),
  (false, true, true, false)
]

theorem eligibility_vectors_hold :
    eligibilityVectors.all
      (fun (o, r, a, expected) => slotEligible o r a == expected) = true := by
  decide

theorem non_out_formal_is_never_eligible (reassigned aliased : Bool) :
    slotEligible false reassigned aliased = false := by
  rfl

theorem reassigned_slot_pointer_is_never_eligible (isOut aliased : Bool) :
    slotEligible isOut true aliased = false := by
  cases isOut <;> rfl

theorem aliased_slot_pointer_is_never_eligible (isOut reassigned : Bool) :
    slotEligible isOut reassigned true = false := by
  cases isOut <;> cases reassigned <;> rfl

theorem eligible_slot_requires_out_stable_unaliased (isOut reassigned aliased : Bool) :
    slotEligible isOut reassigned aliased = true ↔
      isOut = true ∧ reassigned = false ∧ aliased = false := by
  cases isOut <;> cases reassigned <;> cases aliased <;> decide

/-! ## 2. Slot binding refinement -/

/-- Abstract binding of an out-slot place `*NAME` entering `BranchOnNull`. -/
inductive SlotBinding where
  /-- Never written on this path (uninitialized caller memory). -/
  | unwritten
  /-- Known NULL constant (`*out = NULL`). -/
  | nullConst
  /-- Single live, non-null site (`*out = alloc()`). -/
  | liveNonNull
  /-- Single live, possibly-null site (`*out = maybe_alloc()`). -/
  | liveNullable
  /-- Unknown, joined with unwritten, multi-target, or mixed derivation. -/
  | ambiguousOrUnknown
  deriving DecidableEq, Repr

/-- Edge refinement outcome for `BranchOnNull` on `*NAME`. -/
inductive SlotRefinement where
  | refinedNull
  | refinedNonNull
  | infeasible
  | unknown
  deriving DecidableEq, Repr

/-- Refine `binding` along the edge where `assumeNull` states whether `*NAME`
is assumed NULL (`true`) or non-NULL (`false`). -/
def refineSlot (binding : SlotBinding) (assumeNull : Bool) : SlotRefinement :=
  match binding, assumeNull with
  | .unwritten, _ => .unknown
  | .ambiguousOrUnknown, _ => .unknown
  | .nullConst, true => .refinedNull
  | .nullConst, false => .infeasible
  | .liveNonNull, true => .infeasible
  | .liveNonNull, false => .refinedNonNull
  | .liveNullable, true => .refinedNull
  | .liveNullable, false => .refinedNonNull

/-- The Rust `REFINEMENT_VECTORS`: `(binding, assumeNull, outcome)`. -/
def refinementVectors : List (SlotBinding × Bool × SlotRefinement) := [
  (.unwritten, true, .unknown),
  (.unwritten, false, .unknown),
  (.ambiguousOrUnknown, true, .unknown),
  (.ambiguousOrUnknown, false, .unknown),
  (.nullConst, true, .refinedNull),
  (.nullConst, false, .infeasible),
  (.liveNonNull, true, .infeasible),
  (.liveNonNull, false, .refinedNonNull),
  (.liveNullable, true, .refinedNull),
  (.liveNullable, false, .refinedNonNull)
]

theorem refinement_vectors_hold :
    refinementVectors.all
      (fun (b, n, expected) => refineSlot b n == expected) = true := by
  decide

theorem unwritten_slot_fails_closed (assumeNull : Bool) :
    refineSlot .unwritten assumeNull = .unknown := by
  cases assumeNull <;> rfl

theorem ambiguous_slot_fails_closed (assumeNull : Bool) :
    refineSlot .ambiguousOrUnknown assumeNull = .unknown := by
  cases assumeNull <;> rfl

theorem null_const_nonnull_edge_infeasible :
    refineSlot .nullConst false = .infeasible := rfl

theorem null_const_null_edge_refined :
    refineSlot .nullConst true = .refinedNull := rfl

theorem live_nonnull_null_edge_infeasible :
    refineSlot .liveNonNull true = .infeasible := rfl

theorem live_nonnull_nonnull_edge_refined :
    refineSlot .liveNonNull false = .refinedNonNull := rfl

theorem live_nullable_partitions_edges :
    refineSlot .liveNullable true = .refinedNull ∧
      refineSlot .liveNullable false = .refinedNonNull := by
  exact ⟨rfl, rfl⟩

/-! ## 3. Combined decision and deref premise -/

/-- Combined ordinary-build decision: `(refinement, recordsDerefPremise)`.
When the slot pointer is ineligible, the test stays refused (`.unknown`) and
records no premise. When eligible, it refines `binding` and records the
slot-pointer dereference premise (`NAME != NULL`). -/
def slotTestDecision
    (isOutFormal reassignedOrAddressed aliasedOrShadowed : Bool)
    (binding : SlotBinding)
    (assumeNull : Bool) : SlotRefinement × Bool :=
  if slotEligible isOutFormal reassignedOrAddressed aliasedOrShadowed then
    (refineSlot binding assumeNull, true)
  else
    (.unknown, false)

theorem ineligible_slot_fails_closed_and_records_no_premise
    (isOut reassigned aliased : Bool) (binding : SlotBinding) (assumeNull : Bool)
    (h : slotEligible isOut reassigned aliased = false) :
    slotTestDecision isOut reassigned aliased binding assumeNull = (.unknown, false) := by
  simp [slotTestDecision, h]

theorem admitted_refinement_records_deref_premise
    (isOut reassigned aliased : Bool) (binding : SlotBinding) (assumeNull : Bool)
    (h : (slotTestDecision isOut reassigned aliased binding assumeNull).1 ≠ .unknown) :
    (slotTestDecision isOut reassigned aliased binding assumeNull).2 = true := by
  unfold slotTestDecision at *
  cases hElig : slotEligible isOut reassigned aliased with
  | false =>
    simp [hElig] at h
  | true =>
    simp

theorem soundness_refined_implies_written_and_eligible
    (isOut reassigned aliased : Bool) (binding : SlotBinding) (assumeNull : Bool)
    (h : (slotTestDecision isOut reassigned aliased binding assumeNull).1 = .refinedNull ∨
         (slotTestDecision isOut reassigned aliased binding assumeNull).1 = .refinedNonNull) :
    isOut = true ∧
      reassigned = false ∧
      aliased = false ∧
      binding ≠ .unwritten ∧
      binding ≠ .ambiguousOrUnknown ∧
      (slotTestDecision isOut reassigned aliased binding assumeNull).2 = true := by
  cases isOut <;> cases reassigned <;> cases aliased <;> cases binding <;> cases assumeNull <;>
    simp [slotTestDecision, slotEligible, refineSlot] at h ⊢

end QCore.SlotNullTestOrdinaryBuilds
