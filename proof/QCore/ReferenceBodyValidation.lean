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

import QCore.ReferenceCount

/-!
# Reference keep/drop body validation (card GLP-3, gateway rule 13c)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_reference_count.rs`
(`reference_route::validated` and `reference_route::settle_clauses`), complementing
`QCore.ReferenceCount` (rule 13b and withdrawal refusal).

In a unit that defines a keep or drop declaration's body, the declaration stands
only where its body validates it structurally:
* the referenced formal has a readable name and the body contains no `goto`;
* every `return` returns the formal alone (`return p;`) for an alias keep, and
  returns nothing (`return;`) for every other keep or drop;
* every mention of the formal is a member access (`p->f`), `return p`, a null
  test, or a whole actual of a call — never an assignment, store, address-of,
  or other use;
* the body touches the object (a member access, or a whole actual at the same
  reference position of a declared callee);
* for a nullable drop without a leading null-return guard, member accesses are
  refused and only a forward to a declared nullable drop counts as touching.

Otherwise the declaration is marked withdrawn (`references_withdrawn`) in that
unit, and every call there refuses (`reference-withdrawn`) without falling back
to inference (`QCore.ReferenceCount.the_neutral_reading_is_not_admitted`).

Bound to `legacy_reference_count::validated` by single-source vectors in
`crates/qcore-c-gateway/tests/vectors/reference_body_validation.vectors.json`
(`QCore.Vectors.ReferenceBodyValidationVectors`).

## What this is not

A model of C tokenisation or of the reference-count arithmetic inside the body
(which remains a declared assumption pinned to the body, trust boundary 28).
-/

namespace QCore.ReferenceBodyValidation

/-- Reference clause operation (`ReferenceOperation`). -/
inductive Operation where
  | kept
  | dropped
  deriving DecidableEq, Repr

/-- The shape of one `return` statement in the body. -/
inductive ReturnShape where
  | empty
  | formal
  | other
  deriving DecidableEq, Repr

/-- One classified mention of the referenced formal in the body. -/
inductive Mention where
  | memberAccess
  | returnFormal
  | nullTest
  | callActual
  | forwardNonNullable
  | forwardNullable
  | assigned
  | stored
  | addressTaken
  | other
  deriving DecidableEq, Repr

/-- Whether one `return` statement is admitted for `(op, alias)`. -/
def returnAdmitted (op : Operation) (alias : Bool) : ReturnShape → Bool
  | .formal => op == .kept && alias
  | .empty => !(op == .kept && alias)
  | .other => false

/-- Whether one mention of the formal is admitted under `unguarded`
(`nullable && !nullGuarded`). -/
def mentionAdmitted (unguarded : Bool) : Mention → Bool
  | .memberAccess => !unguarded
  | .returnFormal => true
  | .nullTest => true
  | .callActual => true
  | .forwardNonNullable => true
  | .forwardNullable => true
  | .assigned => false
  | .stored => false
  | .addressTaken => false
  | .other => false

/-- Whether one mention counts as touching the object under `unguarded`. -/
def mentionTouches (unguarded : Bool) : Mention → Bool
  | .memberAccess => !unguarded
  | .forwardNonNullable => !unguarded
  | .forwardNullable => true
  | _ => false

/-- Rule 13c's structural body check (`legacy_reference_count::validated`). -/
def bodyValidated
    (hasName hasGoto : Bool)
    (op : Operation)
    (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape)
    (mentions : List Mention) : Bool :=
  let unguarded := nullable && !nullGuarded
  hasName && !hasGoto &&
    returns.all (returnAdmitted op alias) &&
    mentions.all (mentionAdmitted unguarded) &&
    mentions.any (mentionTouches unguarded)

theorem a_missing_name_is_refused
    (hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention) :
    bodyValidated false hasGoto op nullable nullGuarded alias returns mentions = false := by
  rfl

theorem a_goto_is_refused
    (hasName : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention) :
    bodyValidated hasName true op nullable nullGuarded alias returns mentions = false := by
  cases hasName <;> rfl

private theorem body_validated_mention_admitted
    {hasName hasGoto : Bool} {op : Operation} {nullable nullGuarded alias : Bool}
    {returns : List ReturnShape} {mentions : List Mention}
    (h : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = true) :
    ∀ m ∈ mentions, mentionAdmitted (nullable && !nullGuarded) m = true := by
  unfold bodyValidated at h
  simp only [Bool.and_eq_true, List.all_eq_true] at h
  exact h.1.2

theorem an_assigned_formal_is_refused
    (hasName hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (hm : Mention.assigned ∈ mentions) :
    bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = false := by
  cases hv : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions with
  | false => rfl
  | true =>
      have := body_validated_mention_admitted hv .assigned hm
      simp [mentionAdmitted] at this

theorem a_stored_formal_is_refused
    (hasName hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (hm : Mention.stored ∈ mentions) :
    bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = false := by
  cases hv : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions with
  | false => rfl
  | true =>
      have := body_validated_mention_admitted hv .stored hm
      simp [mentionAdmitted] at this

theorem an_address_taken_formal_is_refused
    (hasName hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (hm : Mention.addressTaken ∈ mentions) :
    bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = false := by
  cases hv : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions with
  | false => rfl
  | true =>
      have := body_validated_mention_admitted hv .addressTaken hm
      simp [mentionAdmitted] at this

theorem an_other_mention_is_refused
    (hasName hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (hm : Mention.other ∈ mentions) :
    bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = false := by
  cases hv : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions with
  | false => rfl
  | true =>
      have := body_validated_mention_admitted hv .other hm
      simp [mentionAdmitted] at this

theorem an_untouched_body_is_refused
    (hasName hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (h : ∀ m ∈ mentions, mentionTouches (nullable && !nullGuarded) m = false) :
    bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = false := by
  cases hv : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions with
  | false => rfl
  | true =>
      unfold bodyValidated at hv
      simp only [Bool.and_eq_true, List.any_eq_true] at hv
      obtain ⟨m, hm, ht⟩ := hv.2
      rw [h m hm] at ht
      cases ht

theorem a_drop_never_returns_a_value
    (hasName hasGoto nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (h : bodyValidated hasName hasGoto .dropped nullable nullGuarded alias returns mentions = true) :
    ∀ r ∈ returns, r = .empty := by
  unfold bodyValidated at h
  simp only [Bool.and_eq_true, List.all_eq_true] at h
  intro r hr
  have hra := h.1.1.2 r hr
  cases r with
  | empty => rfl
  | formal => simp [returnAdmitted] at hra
  | other => simp [returnAdmitted] at hra

theorem an_alias_keep_returns_only_the_formal
    (hasName hasGoto nullable nullGuarded : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (h : bodyValidated hasName hasGoto .kept nullable nullGuarded true returns mentions = true) :
    ∀ r ∈ returns, r = .formal := by
  unfold bodyValidated at h
  simp only [Bool.and_eq_true, List.all_eq_true] at h
  intro r hr
  have hra := h.1.1.2 r hr
  cases r with
  | empty => simp [returnAdmitted] at hra
  | formal => rfl
  | other => simp [returnAdmitted] at hra

theorem a_non_alias_keep_never_returns_a_value
    (hasName hasGoto nullable nullGuarded : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (h : bodyValidated hasName hasGoto .kept nullable nullGuarded false returns mentions = true) :
    ∀ r ∈ returns, r = .empty := by
  unfold bodyValidated at h
  simp only [Bool.and_eq_true, List.all_eq_true] at h
  intro r hr
  have hra := h.1.1.2 r hr
  cases r with
  | empty => rfl
  | formal => simp [returnAdmitted] at hra
  | other => simp [returnAdmitted] at hra

theorem an_unguarded_nullable_drop_never_dereferences
    (hasName hasGoto alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (hm : Mention.memberAccess ∈ mentions) :
    bodyValidated hasName hasGoto .dropped true false alias returns mentions = false := by
  cases hv : bodyValidated hasName hasGoto .dropped true false alias returns mentions with
  | false => rfl
  | true =>
      have := body_validated_mention_admitted hv .memberAccess hm
      simp [mentionAdmitted] at this

theorem an_unguarded_nullable_drop_needs_nullable_forward
    (hasName hasGoto alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (h : bodyValidated hasName hasGoto .dropped true false alias returns mentions = true) :
    Mention.forwardNullable ∈ mentions := by
  unfold bodyValidated at h
  simp only [Bool.and_eq_true, List.any_eq_true] at h
  obtain ⟨m, hm, ht⟩ := h.2
  cases m <;> simp [mentionTouches] at ht
  exact hm

theorem validated_body_has_no_goto_and_touches_object
    (hasName hasGoto : Bool) (op : Operation) (nullable nullGuarded alias : Bool)
    (returns : List ReturnShape) (mentions : List Mention)
    (h : bodyValidated hasName hasGoto op nullable nullGuarded alias returns mentions = true) :
    hasName = true ∧ hasGoto = false ∧
      ∃ m ∈ mentions, mentionTouches (nullable && !nullGuarded) m = true := by
  unfold bodyValidated at h
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.any_eq_true] at h
  exact ⟨h.1.1.1.1, h.1.1.1.2, h.2⟩

/-- A declaration whose body fails validation is withdrawn in that unit: every
call to it refuses (`reference-withdrawn`) and no path through it is `Safe`. -/
theorem withdrawn_declaration_refuses_in_replay
    (pre post : List QCore.ReferenceCount.Event) (n : Nat) :
    QCore.ReferenceCount.outcome
      ((pre ++ .withdrawn n :: post).foldl QCore.ReferenceCount.step
        QCore.ReferenceCount.State.empty) ≠ .safe := by
  have hr : (QCore.ReferenceCount.step
      (pre.foldl QCore.ReferenceCount.step QCore.ReferenceCount.State.empty)
      (.withdrawn n)).refused = true := rfl
  have := QCore.ReferenceCount.foldl_keeps_refused _ post hr
  rw [List.foldl_append, List.foldl_cons]
  unfold QCore.ReferenceCount.outcome
  generalize List.foldl QCore.ReferenceCount.step
    (QCore.ReferenceCount.step
      (List.foldl QCore.ReferenceCount.step QCore.ReferenceCount.State.empty pre)
      (.withdrawn n)) post = st at this
  cases hv : st.violation <;> simp [this]

end QCore.ReferenceBodyValidation
