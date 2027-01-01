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
# Formal-parameter pointer steps (card W43-INDEX-TRAVERSAL-FORMAL-STEP)

This module models the narrowed formal-mutation gate of card
`W43-INDEX-TRAVERSAL-FORMAL-STEP` (Batch 49), extending the W48 bottom-up
batch 2 formal-step frame in `QCore.IndexTraversal` to cover all recognised
self-step forms (`s++`, `++s`, `s--`, `--s`, `s += k`, `s -= k`, `s = s + k`,
`s = s - k`) alongside read-only scalar dereferences (`*s`, `s[i]`) and
pointer comparisons/null tests (`if (s)`, `s != 0`, `s < end`), while
enforcing the gate uniformly across every pointer-step classification route.

Fail-closed invariants proved here:
- Out-parameter (`outSlot`) and custody-taking (`owned`, `released`,
  `otherCustody`) formals are strictly refused (`Unknown`).
- Non-scalar pointer formals (`recordPointer`, `pointerToPointer`,
  `nonPointer`) are strictly refused.
- Any formal whose body writes through it (`*s = ...`, `s[i] = ...`), passes
  it to a call or releases it, copies/escapes/takes its address, or reassigns
  it to another pointer (`s = other`, `s = other + k`, `s = 0`) is strictly
  refused.
- Any self-step whose pointer result is consumed (`discarded = false`) or
  whose offset expression misuses the formal (`offsetReadOnly = false`) is
  strictly refused.
- Every admitted formal self-step preserves custody (`live`, `held`) and all
  caller slots (`callerSlots`), and never produces an `.identity` derivation.
-/

namespace QCore.IndexTraversalFormalStep

open QCore.IndexTraversal

/-- Contract custody mode declared on a formal parameter (plain or relational
    own contract). -/
inductive FormalContractMode where
  | uncontracted
  | borrowed
  | owned
  | outSlot
  | released
  | otherCustody
  deriving DecidableEq, Repr

/-- Whether the formal's contract fixes its entry custody or out-slot
    identity (`fixed_formals` in Rust). -/
def isFixedContract : FormalContractMode → Bool
  | .uncontracted => false
  | .borrowed => false
  | .owned => true
  | .outSlot => true
  | .released => true
  | .otherCustody => true

/-- Declared pointer kind of a formal parameter (`PointerKind` in Rust). -/
inductive FormalPointerKind where
  | scalarPointer
  | recordPointer
  | pointerToPointer
  | nonPointer
  deriving DecidableEq, Repr

/-- Whether the formal is a single-level scalar pointer (`PointerKind::Scalar`). -/
def isScalarPointer : FormalPointerKind → Bool
  | .scalarPointer => true
  | .recordPointer => false
  | .pointerToPointer => false
  | .nonPointer => false

/-- Abstract classification of one AST occurrence of a formal parameter `s`
    in the function body (`read_only_formal` in Rust). -/
inductive FormalUseKind where
  /-- Scalar dereference read `*s` (under `LValueToRValue`). -/
  | scalarDerefRead
  /-- Scalar subscript read `s[i]` (under `LValueToRValue`, read-only index). -/
  | scalarSubscriptRead
  /-- Read-only pointer-to-boolean test (`if (s)`, `!s`, `while (s && *s)`). -/
  | pointerBoolTest
  /-- Read-only pointer comparison (`s == 0`, `s != 0`, `s < end`). -/
  | pointerComparison
  /-- Unary self-step `s++`, `++s`, `s--`, `--s`. -/
  | unarySelfStep (discarded : Bool)
  /-- Compound-assignment self-step `s += k`, `s -= k`. -/
  | compoundSelfStep (discarded : Bool) (offsetReadOnly : Bool)
  /-- Plain-assignment self-step `s = s + k`, `s = s - k`. -/
  | assignSelfStep (discarded : Bool) (offsetReadOnly : Bool)
  /-- Pointee write `*s = v`, `s[i] = v`, `(*s)++`. -/
  | pointeeWrite
  /-- Released or passed as a call actual (`free(s)`, `note(s)`). -/
  | releasedOrCallActual
  /-- Copied, returned, stored, or address-taken (`q = s`, `return s`, `&s`, `&*s`). -/
  | escapedOrCopied
  /-- Reassigned to another pointer or constant (`s = other`, `s = other + k`, `s = 0`). -/
  | reassignedOther
  deriving DecidableEq, Repr

/-- Whether one AST use of the formal stays within the read-only and
    discarded-self-step frame. -/
def useReadOnly : FormalUseKind → Bool
  | .scalarDerefRead => true
  | .scalarSubscriptRead => true
  | .pointerBoolTest => true
  | .pointerComparison => true
  | .unarySelfStep discarded => discarded
  | .compoundSelfStep discarded offsetReadOnly => discarded && offsetReadOnly
  | .assignSelfStep discarded offsetReadOnly => discarded && offsetReadOnly
  | .pointeeWrite => false
  | .releasedOrCallActual => false
  | .escapedOrCopied => false
  | .reassignedOther => false

/-- Body-wide read-only frame check (`read_only_formal` in Rust): every
    occurrence of the formal in the body must satisfy `useReadOnly`. -/
def bodyReadOnly (uses : List FormalUseKind) : Bool :=
  uses.all useReadOnly

/-- Destination classification of a recognised pointer step statement
    (`formal_pointer_step_permitted` in Rust). -/
inductive StepTarget where
  /-- Non-formal local destination (`p++`, `p += k`, `p = s + k`). -/
  | localDest
  /-- Self-step of a formal (`s++`, `++s`, `s += k`, `s = s + k`). -/
  | formalSelfStep (kind : FormalPointerKind) (mode : FormalContractMode)
      (uses : List FormalUseKind)
  /-- Non-self-step reassignment of a formal to another pointer (`s = other + k`). -/
  | formalReassignOther (kind : FormalPointerKind) (mode : FormalContractMode)
      (uses : List FormalUseKind)
  deriving DecidableEq, Repr

/-- The unified formal-mutation gate (`formal_pointer_step_permitted` in Rust). -/
def gateAdmits : StepTarget → Bool
  | .localDest => true
  | .formalSelfStep kind mode uses =>
      formalStepEligible (isScalarPointer kind) (isFixedContract mode) (bodyReadOnly uses)
  | .formalReassignOther _ _ _ => false

/-- Full evaluation of a formal-target step through `checkedFormalStep`. -/
def evalFormalStep
    (kind : FormalPointerKind)
    (mode : FormalContractMode)
    (uses : List FormalUseKind)
    (selfStep : Bool)
    (s : FormalState)
    (names : List Nat)
    (x : Nat)
    (forward : Bool) : Option (FormalState × List Diagnostic) :=
  if selfStep then
    checkedFormalStep (isScalarPointer kind) (isFixedContract mode) (bodyReadOnly uses)
      s names x forward
  else
    none

/-! ## Positive admissions -/

theorem unary_self_step_admitted (mode : FormalContractMode)
    (hmode : isFixedContract mode = false) :
    gateAdmits (.formalSelfStep .scalarPointer mode
      [.scalarDerefRead, .unarySelfStep true]) = true := by
  simp [gateAdmits, formalStepEligible, isScalarPointer, hmode, bodyReadOnly, useReadOnly]

theorem compound_self_step_admitted (mode : FormalContractMode)
    (hmode : isFixedContract mode = false) :
    gateAdmits (.formalSelfStep .scalarPointer mode
      [.scalarDerefRead, .compoundSelfStep true true]) = true := by
  simp [gateAdmits, formalStepEligible, isScalarPointer, hmode, bodyReadOnly, useReadOnly]

theorem assign_self_step_admitted (mode : FormalContractMode)
    (hmode : isFixedContract mode = false) :
    gateAdmits (.formalSelfStep .scalarPointer mode
      [.scalarDerefRead, .assignSelfStep true true]) = true := by
  simp [gateAdmits, formalStepEligible, isScalarPointer, hmode, bodyReadOnly, useReadOnly]

theorem subscript_and_comparison_frame_admitted :
    gateAdmits (.formalSelfStep .scalarPointer .uncontracted
      [.pointerBoolTest, .pointerComparison, .scalarSubscriptRead,
       .compoundSelfStep true true, .assignSelfStep true true]) = true := by
  decide

theorem borrowed_contract_formal_step_admitted :
    gateAdmits (.formalSelfStep .scalarPointer .borrowed
      [.scalarDerefRead, .compoundSelfStep true true]) = true := by
  decide

/-! ## Fail-closed negative controls -/

theorem out_slot_formal_refused (kind : FormalPointerKind) (uses : List FormalUseKind) :
    gateAdmits (.formalSelfStep kind .outSlot uses) = false := by
  simp [gateAdmits, formalStepEligible, isFixedContract]

theorem owned_custody_formal_refused (kind : FormalPointerKind) (uses : List FormalUseKind) :
    gateAdmits (.formalSelfStep kind .owned uses) = false := by
  simp [gateAdmits, formalStepEligible, isFixedContract]

theorem released_custody_formal_refused (kind : FormalPointerKind) (uses : List FormalUseKind) :
    gateAdmits (.formalSelfStep kind .released uses) = false := by
  simp [gateAdmits, formalStepEligible, isFixedContract]

theorem non_scalar_pointer_formal_refused (kind : FormalPointerKind)
    (h : kind ≠ .scalarPointer) (mode : FormalContractMode) (uses : List FormalUseKind) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  cases kind with
  | scalarPointer => exact absurd rfl h
  | recordPointer => simp [gateAdmits, formalStepEligible, isScalarPointer]
  | pointerToPointer => simp [gateAdmits, formalStepEligible, isScalarPointer]
  | nonPointer => simp [gateAdmits, formalStepEligible, isScalarPointer]

private theorem bodyReadOnly_false_of_mem {uses : List FormalUseKind} {u : FormalUseKind}
    (hmem : u ∈ uses) (hbad : useReadOnly u = false) :
    bodyReadOnly uses = false := by
  unfold bodyReadOnly
  rw [List.all_eq_false]
  exact ⟨u, hmem, by simp [hbad]⟩

theorem written_through_formal_refused (kind : FormalPointerKind) (mode : FormalContractMode)
    (uses : List FormalUseKind) (hmem : .pointeeWrite ∈ uses) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  have hro : bodyReadOnly uses = false := bodyReadOnly_false_of_mem hmem rfl
  simp [gateAdmits, formalStepEligible, hro]

theorem released_or_call_actual_formal_refused (kind : FormalPointerKind)
    (mode : FormalContractMode) (uses : List FormalUseKind)
    (hmem : .releasedOrCallActual ∈ uses) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  have hro : bodyReadOnly uses = false := bodyReadOnly_false_of_mem hmem rfl
  simp [gateAdmits, formalStepEligible, hro]

theorem escaped_or_copied_formal_refused (kind : FormalPointerKind)
    (mode : FormalContractMode) (uses : List FormalUseKind)
    (hmem : .escapedOrCopied ∈ uses) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  have hro : bodyReadOnly uses = false := bodyReadOnly_false_of_mem hmem rfl
  simp [gateAdmits, formalStepEligible, hro]

theorem reassigned_other_in_body_refused (kind : FormalPointerKind)
    (mode : FormalContractMode) (uses : List FormalUseKind)
    (hmem : .reassignedOther ∈ uses) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  have hro : bodyReadOnly uses = false := bodyReadOnly_false_of_mem hmem rfl
  simp [gateAdmits, formalStepEligible, hro]

theorem non_self_step_reassignment_refused (kind : FormalPointerKind)
    (mode : FormalContractMode) (uses : List FormalUseKind) :
    gateAdmits (.formalReassignOther kind mode uses) = false := rfl

theorem consumed_step_result_refused (kind : FormalPointerKind) (mode : FormalContractMode)
    (uses : List FormalUseKind) (offsetOk : Bool)
    (hmem : .unarySelfStep false ∈ uses ∨
            .compoundSelfStep false offsetOk ∈ uses ∨
            .assignSelfStep false offsetOk ∈ uses) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  have hro : bodyReadOnly uses = false := by
    rcases hmem with h1 | h2 | h3
    · exact bodyReadOnly_false_of_mem h1 rfl
    · exact bodyReadOnly_false_of_mem h2 rfl
    · exact bodyReadOnly_false_of_mem h3 rfl
  simp [gateAdmits, formalStepEligible, hro]

theorem impure_offset_refused (kind : FormalPointerKind) (mode : FormalContractMode)
    (uses : List FormalUseKind) (discarded : Bool)
    (hmem : .compoundSelfStep discarded false ∈ uses ∨
            .assignSelfStep discarded false ∈ uses) :
    gateAdmits (.formalSelfStep kind mode uses) = false := by
  have hro : bodyReadOnly uses = false := by
    rcases hmem with h1 | h2
    · exact bodyReadOnly_false_of_mem h1 (by simp [useReadOnly])
    · exact bodyReadOnly_false_of_mem h2 (by simp [useReadOnly])
  simp [gateAdmits, formalStepEligible, hro]

/-! ## Custody and caller-slot preservation -/

theorem admitted_formal_step_preserves_custody_and_caller_slots
    (kind : FormalPointerKind) (mode : FormalContractMode) (uses : List FormalUseKind)
    (selfStep : Bool) (s : FormalState) (names : List Nat) (x : Nat) (forward : Bool)
    (result : FormalState × List Diagnostic)
    (h : evalFormalStep kind mode uses selfStep s names x forward = some result) :
    result.1.localState.live = s.localState.live ∧
    result.1.localState.held = s.localState.held ∧
    result.1.callerSlots = s.callerSlots := by
  unfold evalFormalStep at h
  cases selfStep with
  | false => simp at h
  | true =>
      simp only [ite_true] at h
      exact a_checked_formal_step_preserves_custody_and_caller_slots
        (isScalarPointer kind) (isFixedContract mode) (bodyReadOnly uses)
        s names x forward result h

theorem non_self_step_eval_refuses
    (kind : FormalPointerKind) (mode : FormalContractMode) (uses : List FormalUseKind)
    (s : FormalState) (names : List Nat) (x : Nat) (forward : Bool) :
    evalFormalStep kind mode uses false s names x forward = none := rfl

/-- A self-step of a formal nothing protects (no gate applies): the formal's
pointee type is not read, only its contract (user decision 2027-01-02). -/
def unprotectedSelfStep (mode : FormalContractMode) (_ : FormalPointerKind) : Bool :=
  !isFixedContract mode

theorem unprotected_self_step_reads_no_pointee (mode : FormalContractMode)
    (left right : FormalPointerKind) :
    unprotectedSelfStep mode left = unprotectedSelfStep mode right := rfl

theorem unprotected_self_step_keeps_fixed_formals (mode : FormalContractMode)
    (kind : FormalPointerKind) (h : isFixedContract mode = true) :
    unprotectedSelfStep mode kind = false := by
  simp [unprotectedSelfStep, h]

end QCore.IndexTraversalFormalStep
