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

import QCore.IndexTraversal

/-!
# Computed-offset pointer steps and address-of-subscript formation (card W43-INDEX-TRAVERSAL-STEP-COMPUTED)

This module models the soundness of extending `W43-INDEX-TRAVERSAL` to admit
pointer steps (`p += E`, `p -= E`, `p = q ± E`) and address-of-subscript
formations (`end = &buf[E]`, C11 6.5.3.2p3) when the offset `E` is:

1. a plain scalar value (for `&buf[E]`, with `forward = true` iff `E` is a
   positive decimal literal),
2. a typed scalar access (`hdr->len`, `arr[i]`), whose dereference/liveness
   obligations are checked BEFORE the pointer step's derived-binding update, or
3. a direct call to a contracted, strictly custody-free
   `ResourceReturnMode::None` callee whose parameters are all `Borrowed`
   (`strlen(s)`, `measure(ctx)`), whose `ContractCall` obligations are checked
   BEFORE the pointer step's derived-binding update.

Fail-closed invariants proved here:
- Every admitted step preserves the interior-derivation invariant
  (`Derivation.step`), never producing `.identity`.
- Address-of-subscript `&buf[E]` is semantically equivalent to `buf + E`.
- Uncontracted, held/withdrawn, or custody-transferring calls in `E` refuse
  (`Unknown`, never `Safe`).
- Released or unchecked-nullable bases in `E` (access base or borrowed call
  actual) fail (`Unsafe` or `Unknown`, never `Safe`), and are enforced before
  the step update.
- Stepping a released base pointer fails (`Unsafe`, never `Safe`).
- Freeing a stepped pointer fails (`Unsafe` for forward steps, `Unknown` for
  general steps; never `Safe`).
- Stepping in place the only identity of a live allocation refuses (`Unknown`).
-/

namespace QCore.PointerStepComputedOffset

open QCore.IndexTraversal

/-- Abstract three-way verdict ordered `safe < unknown < violated` (where
    `violated` denotes `Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | violated
  deriving DecidableEq, Repr

/-- Verdict join (`Safe < Unknown < Unsafe`). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .violated, _ => .violated
  | _, .violated => .violated
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Abstract liveness/nullness state of a pointer object at the point of use. -/
inductive PointerState where
  | unbound
  | liveNonNull
  | liveNullable
  | released
  deriving DecidableEq, Repr

/-- Classification of a callee appearing in a pointer-step offset `E`. -/
inductive OffsetCallContract where
  /-- Active, non-held, non-withdrawn `ResourceReturnMode::None` with all
      `Borrowed` parameters and no custody-transferring side clauses. -/
  | staticNoneBorrowed
  /-- Uncontracted callee. -/
  | uncontracted
  /-- Contract held for review, pin mismatch, conflict, or body-refuted/withdrawn. -/
  | heldOrWithdrawn
  /-- Callee releases, consumes, owns, escapes, or otherwise transfers custody. -/
  | custodyTransferring
  deriving DecidableEq, Repr

/-- Syntactic form of the computed offset `E`. -/
inductive OffsetForm where
  /-- Plain scalar expression (for `&buf[E]`): `forward` iff positive literal. -/
  | plainScalar (forward : Bool)
  /-- Typed scalar access (`hdr->len`, `arr[i]`): carries its base's state. -/
  | typedScalarAccess (base : PointerState)
  /-- Direct call (`strlen(s)`, `measure(ctx)`): carries its contract class and
      borrowed actual's state. -/
  | directCall (contract : OffsetCallContract) (actual : PointerState)
  deriving DecidableEq, Repr

/-- Step formation kind: pointer arithmetic `Q ± E` or address-of-subscript
    `&Q[E]` (C11 6.5.3.2p3). -/
inductive StepFormation where
  | add
  | sub
  | addrOfSubscript
  deriving DecidableEq, Repr

/-- Obligation check for reading a pointer base (dereference or borrowed actual). -/
def checkReadObligation : PointerState → Verdict
  | .unbound => .safe
  | .liveNonNull => .safe
  | .liveNullable => .unknown
  | .released => .violated

/-- Phase 1 (BEFORE the pointer step): evaluate the offset `E`'s own read/call
    obligations and whether the offset is a known-positive literal. -/
def evalOffset : OffsetForm → Verdict × Bool
  | .plainScalar forward => (.safe, forward)
  | .typedScalarAccess base => (checkReadObligation base, false)
  | .directCall .staticNoneBorrowed actual => (checkReadObligation actual, false)
  | .directCall .uncontracted _ => (.unknown, false)
  | .directCall .heldOrWithdrawn _ => (.unknown, false)
  | .directCall .custodyTransferring _ => (.unknown, false)

/-- Obligation check on the stepped base pointer `Q` itself: stepping a
    released pointer is UB (C11 6.5.6p8) and a use-after-release. -/
def checkSourceLiveness : PointerState → Verdict
  | .released => .violated
  | _ => .safe

/-- Whether the resulting step is guaranteed strictly forward (`StepOffset::Forward`). -/
def isForwardStep (form : StepFormation) (positiveLiteral : Bool) : Bool :=
  match form with
  | .add | .addrOfSubscript => positiveLiteral
  | .sub => false

/-- Result of lowering and transferring a computed pointer step:
    1. Offset obligations run first (`evalOffset`).
    2. Base pointer liveness is checked (`checkSourceLiveness`).
    3. In-place loss of the only identity of a live object refuses (`unknown`).
    4. The destination receives `IndexTraversal.step sourceDeriv forward`. -/
def evalComputedStep
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm) : Verdict × Derivation :=
  let (offsetVerdict, posLit) := evalOffset offset
  let sourceVerdict := checkSourceLiveness sourceState
  let identityVerdict := if losesOnlyIdentity then Verdict.unknown else Verdict.safe
  let forward := isForwardStep form posLit
  let nextDeriv := IndexTraversal.step sourceDeriv forward
  (offsetVerdict.join (sourceVerdict.join identityVerdict), nextDeriv)

/-- Releasing a pointer with derivation `d`: only `.identity` can discharge
    custody; a forward-stepped interior pointer is accusable (`unsafe`), and
    any other non-identity derivation refuses (`unknown`). -/
def releaseDerivationVerdict : Derivation → Verdict
  | .identity => .safe
  | .derived .interior _ .forward => .violated
  | .derived _ _ _ => .unknown
  | .mixed => .unknown

/-! ## Core Soundness Theorems -/

/-- Every computed pointer step produces a non-identity derivation (interior or
    mixed), never `.identity`. -/
theorem computed_step_never_identity
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity offset).2 ≠ .identity := by
  unfold evalComputedStep IndexTraversal.step
  cases sourceDeriv <;> simp

/-- Stepping an `.identity` or `.derived` pointer always yields an `.interior`
    derived binding. -/
theorem computed_step_preserves_interior_derivation
    (form : StepFormation)
    (sourceState : PointerState)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm)
    (e : Extent) (c : Bool) (s : Stepped) :
    ∃ c' s',
      (evalComputedStep form sourceState (.derived e c s) losesOnlyIdentity offset).2 =
        .derived .interior c' s' := by
  unfold evalComputedStep IndexTraversal.step
  exact ⟨c, _, rfl⟩

/-- Address-of-subscript `&buf[E]` is semantically identical to `buf + E`
    (C11 6.5.3.2p3). -/
theorem address_of_subscript_matches_pointer_add
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm) :
    evalComputedStep .addrOfSubscript sourceState sourceDeriv losesOnlyIdentity offset =
      evalComputedStep .add sourceState sourceDeriv losesOnlyIdentity offset := by
  rfl

/-- Address-of-subscript with a positive literal (`&buf[4]`) on an identity
    pointer yields a `.forward` interior derivation. -/
theorem address_of_subscript_positive_literal_is_forward
    (sourceState : PointerState) :
    (evalComputedStep .addrOfSubscript sourceState .identity false (.plainScalar true)).2 =
      .derived .interior false .forward := by
  rfl

/-- Offset obligations dominate: if the offset's own obligation fails
    (non-`safe`), the whole computed step is never `safe`. -/
theorem offset_checked_before_step_update
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm)
    (hfail : (evalOffset offset).1 ≠ .safe) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity offset).1 ≠ .safe := by
  unfold evalComputedStep
  cases h : evalOffset offset with
  | mk v pos =>
    simp only [h] at hfail ⊢
    cases v with
    | safe => exact False.elim (hfail rfl)
    | unknown =>
      cases checkSourceLiveness sourceState <;> cases losesOnlyIdentity <;> decide
    | violated =>
      cases checkSourceLiveness sourceState <;> cases losesOnlyIdentity <;> decide

/-- A typed scalar access offset (`hdr->len`, `arr[i]`) with a released base is
    `unsafe` (never `safe`). -/
theorem typed_scalar_access_released_base_unsafe
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.typedScalarAccess .released)).1 = .violated := by
  unfold evalComputedStep evalOffset checkReadObligation Verdict.join
  rfl

/-- A typed scalar access offset with an unchecked-NULL base is never `safe`. -/
theorem typed_scalar_access_nullable_base_never_safe
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.typedScalarAccess .liveNullable)).1 ≠ .safe := by
  exact offset_checked_before_step_update form sourceState sourceDeriv losesOnlyIdentity
    (.typedScalarAccess .liveNullable) (by decide)

/-- A contracted neutral call offset (`strlen(s)`) with a released actual is
    `unsafe` (never `safe`). -/
theorem neutral_call_released_actual_unsafe
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.directCall .staticNoneBorrowed .released)).1 = .violated := by
  unfold evalComputedStep evalOffset checkReadObligation Verdict.join
  rfl

/-- A contracted neutral call offset with an unchecked-NULL actual is never `safe`. -/
theorem neutral_call_nullable_actual_never_safe
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.directCall .staticNoneBorrowed .liveNullable)).1 ≠ .safe := by
  exact offset_checked_before_step_update form sourceState sourceDeriv losesOnlyIdentity
    (.directCall .staticNoneBorrowed .liveNullable) (by decide)

/-- An uncontracted call in the offset is always refused (never `safe`). -/
theorem uncontracted_call_offset_refused
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (actual : PointerState) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.directCall .uncontracted actual)).1 ≠ .safe := by
  exact offset_checked_before_step_update form sourceState sourceDeriv losesOnlyIdentity
    (.directCall .uncontracted actual) (by simp [evalOffset])

/-- A held or withdrawn call in the offset is always refused (never `safe`). -/
theorem held_or_withdrawn_call_offset_refused
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (actual : PointerState) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.directCall .heldOrWithdrawn actual)).1 ≠ .safe := by
  exact offset_checked_before_step_update form sourceState sourceDeriv losesOnlyIdentity
    (.directCall .heldOrWithdrawn actual) (by simp [evalOffset])

/-- A releasing, consuming, or owned-returning call in the offset is always
    refused (never `safe`). -/
theorem custody_transferring_call_offset_refused
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (actual : PointerState) :
    (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity
        (.directCall .custodyTransferring actual)).1 ≠ .safe := by
  exact offset_checked_before_step_update form sourceState sourceDeriv losesOnlyIdentity
    (.directCall .custodyTransferring actual) (by simp [evalOffset])

/-- Stepping a released base pointer is always `unsafe` (never `safe`). -/
theorem stepping_released_source_unsafe
    (form : StepFormation)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm) :
    (evalComputedStep form .released sourceDeriv losesOnlyIdentity offset).1 = .violated := by
  unfold evalComputedStep checkSourceLiveness
  cases h : evalOffset offset with
  | mk v pos =>
    cases v <;> cases losesOnlyIdentity <;> rfl

/-- Stepping in place the only identity of a live allocation is never `safe`. -/
theorem in_place_step_losing_only_identity_refused
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (offset : OffsetForm) :
    (evalComputedStep form sourceState sourceDeriv true offset).1 ≠ .safe := by
  unfold evalComputedStep
  cases h : evalOffset offset with
  | mk v pos =>
    cases v <;> cases checkSourceLiveness sourceState <;> simp [Verdict.join]

/-- Freeing the result of ANY computed pointer step is never `safe` (`unsafe`
    for a forward step, `unknown` for a general step). -/
theorem freeing_stepped_pointer_never_safe
    (form : StepFormation)
    (sourceState : PointerState)
    (sourceDeriv : Derivation)
    (losesOnlyIdentity : Bool)
    (offset : OffsetForm) :
    releaseDerivationVerdict
        (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity offset).2 ≠ .safe := by
  have hne := computed_step_never_identity form sourceState sourceDeriv losesOnlyIdentity offset
  cases hd : (evalComputedStep form sourceState sourceDeriv losesOnlyIdentity offset).2 with
  | identity => exact False.elim (hne hd)
  | derived e c s =>
    cases e <;> cases s <;> simp [releaseDerivationVerdict]
  | mixed => decide

/-- Freeing the result of `&buf[4]` (forward literal step from an identity
    pointer) is definitely `unsafe` (`invalid_release`). -/
theorem freeing_forward_addr_of_subscript_is_unsafe
    (sourceState : PointerState) :
    releaseDerivationVerdict
        (evalComputedStep .addrOfSubscript sourceState .identity false (.plainScalar true)).2 =
      .violated := by
  rfl

/-- Positive soundness: when source is live, offset is a checked live scalar
    access or contracted neutral call with live actual, and no identity is lost,
    the step discharges cleanly (`safe`) with an interior derivation. -/
theorem checked_computed_step_discharges_safe_with_interior
    (form : StepFormation) :
    evalComputedStep form .liveNonNull .identity false (.typedScalarAccess .liveNonNull) =
        (.safe, .derived .interior false .any) ∧
    evalComputedStep form .liveNonNull .identity false
        (.directCall .staticNoneBorrowed .liveNonNull) =
        (.safe, .derived .interior false .any) := by
  cases form <;> exact ⟨rfl, rfl⟩

end QCore.PointerStepComputedOffset
