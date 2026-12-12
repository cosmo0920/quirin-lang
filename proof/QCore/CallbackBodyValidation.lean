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
# Callback body validation (card GLP-3, gateway rule 13y)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_callback_route.rs`
(`invocation_validates`, `registration_validates`, and `clause_stands` in `settle`),
complementing `QCore.CallbackContracts` (rules 13u–13x) and `QCore.CallbackForward`
(rule 15w, the forwarding amendment).

In a unit that defines a callback declaration's body:
* **Synchronous invocation (`resource_callback_invoked(F, A…)`):** stands under
  rule 13y's direct check only when `F` has a readable parameter name, `F` is
  never rebound or address-taken, the clause has no null default (rule 57), and
  every non-member mention of `F` is a direct call `F(…)` or `(*F)(…)` whose
  actuals match `A…` position by position (a parameter word matches that formal,
  readable and never rebound; `_` / supplied actuals do not name `F`; `element`
  is never validated here).
* **Parameter-holder registration (`resource_callback_registered(F, H)`):**
  stands only when both `F` and `H` have readable parameter names, neither is
  rebound or address-taken, `F` is mentioned at least once, and every non-member
  mention of `F` is a store `H->M = F;`.

Any body that fails validation withdraws the declaration in that unit
(`callbacks_withdrawn`, refusing every call with `callback-withdrawn`).

Bound to `legacy_callback_route::{invocation_validates, registration_validates}`
by single-source vectors in
`crates/qcore-c-gateway/tests/vectors/callback_body_validation.vectors.json`
(`QCore.Vectors.CallbackBodyValidationVectors`).

## What this is not

A model of C tokenisation or of rule 15w's forwarded-formal least fixed point
(which is proved in `QCore.CallbackForward`). Faithful token extraction and
Rust correspondence are review premises (trust boundary 28).
-/

namespace QCore.CallbackBodyValidation

/-- How one call actual fits its declared `CallbackActual` position. -/
inductive ActualFit where
  | paramMatch
  | paramRebound
  | paramMismatch
  | suppliedClean
  | suppliedNamesCb
  | element
  deriving DecidableEq, Repr

/-- Whether one actual position is admitted by `invocation_validates`. -/
def actualAdmitted : ActualFit → Bool
  | .paramMatch => true
  | .suppliedClean => true
  | .paramRebound => false
  | .paramMismatch => false
  | .suppliedNamesCb => false
  | .element => false

/-- One non-member mention of callback formal `F` in an invocation body. -/
inductive InvocationMention where
  | directCallMatch
  | derefCallMatch
  | wrongArity
  | badActual
  | handOn
  | stored
  | other
  deriving DecidableEq, Repr

/-- Whether one mention of `F` is admitted by `invocation_validates`. -/
def invocationMentionAdmitted : InvocationMention → Bool
  | .directCallMatch => true
  | .derefCallMatch => true
  | _ => false

/-- Rule 13y's direct invocation body check (`invocation_validates` and
rule 57's `!null_default` gate in `clause_stands`). -/
def invocationValidated
    (hasName cbRebound nullDefault : Bool)
    (mentions : List InvocationMention) : Bool :=
  hasName && !cbRebound && !nullDefault && mentions.all invocationMentionAdmitted

/-- One non-member mention of callback formal `F` in a registration body. -/
inductive RegistrationMention where
  | holderMemberStore
  | otherStore
  | directCall
  | handOn
  | other
  deriving DecidableEq, Repr

/-- Rule 13y's parameter-holder registration body check
(`registration_validates`). -/
def registrationValidated
    (hasCbName hasHolderName cbRebound holderRebound : Bool)
    (mentions : List RegistrationMention) : Bool :=
  hasCbName && hasHolderName && !cbRebound && !holderRebound &&
    !mentions.isEmpty && mentions.all (· == .holderMemberStore)

/-! ## Invocation theorems -/

theorem invocation_missing_name_refused
    (cbRebound nullDefault : Bool) (mentions : List InvocationMention) :
    invocationValidated false cbRebound nullDefault mentions = false := by
  rfl

theorem invocation_rebound_formal_refused
    (hasName nullDefault : Bool) (mentions : List InvocationMention) :
    invocationValidated hasName true nullDefault mentions = false := by
  cases hasName <;> rfl

theorem invocation_null_default_refused
    (hasName cbRebound : Bool) (mentions : List InvocationMention) :
    invocationValidated hasName cbRebound true mentions = false := by
  cases hasName <;> cases cbRebound <;> rfl

private theorem invocation_mention_admitted_of_validated
    {hasName cbRebound nullDefault : Bool} {mentions : List InvocationMention}
    (h : invocationValidated hasName cbRebound nullDefault mentions = true) :
    ∀ m ∈ mentions, invocationMentionAdmitted m = true := by
  unfold invocationValidated at h
  simp only [Bool.and_eq_true, List.all_eq_true] at h
  exact h.2

theorem invocation_hand_on_refused
    (hasName cbRebound nullDefault : Bool) (mentions : List InvocationMention)
    (hm : InvocationMention.handOn ∈ mentions) :
    invocationValidated hasName cbRebound nullDefault mentions = false := by
  cases hv : invocationValidated hasName cbRebound nullDefault mentions with
  | false => rfl
  | true =>
      have := invocation_mention_admitted_of_validated hv .handOn hm
      simp [invocationMentionAdmitted] at this

theorem invocation_stored_refused
    (hasName cbRebound nullDefault : Bool) (mentions : List InvocationMention)
    (hm : InvocationMention.stored ∈ mentions) :
    invocationValidated hasName cbRebound nullDefault mentions = false := by
  cases hv : invocationValidated hasName cbRebound nullDefault mentions with
  | false => rfl
  | true =>
      have := invocation_mention_admitted_of_validated hv .stored hm
      simp [invocationMentionAdmitted] at this

theorem invocation_wrong_arity_refused
    (hasName cbRebound nullDefault : Bool) (mentions : List InvocationMention)
    (hm : InvocationMention.wrongArity ∈ mentions) :
    invocationValidated hasName cbRebound nullDefault mentions = false := by
  cases hv : invocationValidated hasName cbRebound nullDefault mentions with
  | false => rfl
  | true =>
      have := invocation_mention_admitted_of_validated hv .wrongArity hm
      simp [invocationMentionAdmitted] at this

theorem invocation_bad_actual_refused
    (hasName cbRebound nullDefault : Bool) (mentions : List InvocationMention)
    (hm : InvocationMention.badActual ∈ mentions) :
    invocationValidated hasName cbRebound nullDefault mentions = false := by
  cases hv : invocationValidated hasName cbRebound nullDefault mentions with
  | false => rfl
  | true =>
      have := invocation_mention_admitted_of_validated hv .badActual hm
      simp [invocationMentionAdmitted] at this

theorem invocation_other_mention_refused
    (hasName cbRebound nullDefault : Bool) (mentions : List InvocationMention)
    (hm : InvocationMention.other ∈ mentions) :
    invocationValidated hasName cbRebound nullDefault mentions = false := by
  cases hv : invocationValidated hasName cbRebound nullDefault mentions with
  | false => rfl
  | true =>
      have := invocation_mention_admitted_of_validated hv .other hm
      simp [invocationMentionAdmitted] at this

theorem invocation_non_admitted_actual_refused :
    actualAdmitted .paramRebound = false ∧
      actualAdmitted .paramMismatch = false ∧
      actualAdmitted .suppliedNamesCb = false ∧
      actualAdmitted .element = false :=
  ⟨rfl, rfl, rfl, rfl⟩

theorem validated_invocation_calls_only_directly
    (hasName cbRebound nullDefault : Bool) (mentions : List InvocationMention)
    (h : invocationValidated hasName cbRebound nullDefault mentions = true) :
    hasName = true ∧ cbRebound = false ∧ nullDefault = false ∧
      ∀ m ∈ mentions, m = .directCallMatch ∨ m = .derefCallMatch := by
  unfold invocationValidated at h
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.all_eq_true] at h
  refine ⟨h.1.1.1, h.1.1.2, h.1.2, ?_⟩
  intro m hm
  have ha := h.2 m hm
  cases m <;> simp [invocationMentionAdmitted] at ha ⊢

/-! ## Registration theorems -/

theorem registration_missing_name_refused
    (hasCb hasHolder cbRebound holderRebound : Bool)
    (mentions : List RegistrationMention)
    (h : hasCb = false ∨ hasHolder = false) :
    registrationValidated hasCb hasHolder cbRebound holderRebound mentions = false := by
  rcases h with rfl | rfl
  · rfl
  · cases hasCb <;> rfl

theorem registration_rebound_refused
    (hasCb hasHolder cbRebound holderRebound : Bool)
    (mentions : List RegistrationMention)
    (h : cbRebound = true ∨ holderRebound = true) :
    registrationValidated hasCb hasHolder cbRebound holderRebound mentions = false := by
  rcases h with rfl | rfl
  · cases hasCb <;> cases hasHolder <;> rfl
  · cases hasCb <;> cases hasHolder <;> cases cbRebound <;> rfl

theorem registration_zero_stores_refused
    (hasCb hasHolder cbRebound holderRebound : Bool) :
    registrationValidated hasCb hasHolder cbRebound holderRebound [] = false := by
  cases hasCb <;> cases hasHolder <;> cases cbRebound <;> cases holderRebound <;> rfl

theorem registration_non_store_mention_refused
    (hasCb hasHolder cbRebound holderRebound : Bool)
    (mentions : List RegistrationMention)
    (m : RegistrationMention) (hm : m ∈ mentions) (hne : m ≠ .holderMemberStore) :
    registrationValidated hasCb hasHolder cbRebound holderRebound mentions = false := by
  cases hv : registrationValidated hasCb hasHolder cbRebound holderRebound mentions with
  | false => rfl
  | true =>
      unfold registrationValidated at hv
      simp only [Bool.and_eq_true, List.all_eq_true, beq_iff_eq] at hv
      exact absurd (hv.2 m hm) hne

theorem validated_registration_stores_only_in_holder
    (hasCb hasHolder cbRebound holderRebound : Bool)
    (mentions : List RegistrationMention)
    (h : registrationValidated hasCb hasHolder cbRebound holderRebound mentions = true) :
    hasCb = true ∧ hasHolder = true ∧ cbRebound = false ∧ holderRebound = false ∧
      mentions ≠ [] ∧ ∀ m ∈ mentions, m = .holderMemberStore := by
  unfold registrationValidated at h
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.all_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1, h.1.1.1.1.2, h.1.1.1.2, h.1.1.2, ?_, h.2⟩
  intro hemp
  subst hemp
  simp at h

end QCore.CallbackBodyValidation
