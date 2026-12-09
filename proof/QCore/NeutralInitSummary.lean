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

import QCore.PointerStore

/-!
# Neutral struct initialiser summaries (card R134-4, gateway rule 116)

Rule 10v (`QCore.PointerStore`) admits a neutral pointer store into an
untracked owner inside the callee's own body, but withholds every W4 summary
so no caller reads `Borrowed` for an object whose slots were overwritten.
Rule 116 relaxes that gate for neutral struct initialisers whose every
pointer store writes a neutral constant (`Null`, `StringLiteral`, or
`Function`) into a member of an unrebound formal, taking no custody and
returning no custody.

The module has four parts:

1. **Neutral constants** (`isNeutralConstant`): only `.null`, `.string`, and
   `.function` qualify; each is neutral in `QCore.PointerStore` and adds no
   custody identity.
2. **The call-site decision table** (`ActualClass`, `CallDecision`,
   `decideCall`, bound to `neutral_init_summary.rs`'s `DECISION_VECTORS`):
   admitted only when the actual is an automatic untracked local aggregate
   (`&local`) carrying no tracked custody, retention, or undecided binding.
3. **Caller custody-state preservation** (`CallerState`, `Summary`,
   `applySummary`): applying a neutral-init summary at an admitted
   untracked-aggregate call site preserves the caller's owned set, active
   retentions, and every tracked member binding — no custody obligation is
   created, moved, or silently dropped.
4. **Counterexamples** (`tracked_owner_is_refused`,
   `aggregate_holding_custody_is_refused`): a caller passing a tracked owner
   or an aggregate whose member holds tracked custody is refused.

## What this is not

A model of the Clang AST extraction or CFG construction: that the formal is
unrebound, that `&local` names a single automatic non-pointer/non-array/
non-volatile local aggregate, and faithful Clang extraction are trust
boundary 28.
-/

namespace QCore.NeutralInitSummary

open QCore.PointerStore (Value storedIdentities)

/-! ## 1. Neutral constant values -/

/-- The three neutral constant value classes rule 116 admits in a summary:
`NULL`, string literal, and function designator. -/
def isNeutralConstant : Value → Bool
  | .null | .string | .function => true
  | _ => false

/-- Every rule-116 neutral constant is neutral under rule 10v and adds no
custody identity. -/
theorem neutral_constant_is_rule_10v_neutral (v : Value)
    (h : isNeutralConstant v = true) :
    v.neutral = true ∧ storedIdentities v = [] := by
  cases v <;> simp_all [isNeutralConstant, Value.neutral, storedIdentities]

/-- Every non-constant value class (including `formalPointer`, `localPointer`,
`selfAddress`, `interiorAddress`, `sameObjectDerived`) is rejected by rule 116. -/
theorem formal_pointer_not_neutral_constant :
    isNeutralConstant .formalPointer = false := rfl

/-! ## 2. Call-site decision table -/

/-- Classification of the caller's actual at an overwritten formal position. -/
inductive ActualClass where
  | untrackedAggregate
  | trackedOwner
  | formalPointer
  | other
  deriving DecidableEq, Repr

/-- Decision at a neutral-init summary call site. -/
inductive CallDecision where
  | admit
  | refuseActual
  | refuseCarried
  deriving DecidableEq, Repr

/-- `neutral_init_summary::decide_call`: pure function of actual class and
whether any tracked custody, unknown binding, or retention is rooted at the
aggregate. -/
def decideCall (a : ActualClass) (carries : Bool) : CallDecision :=
  match a with
  | .untrackedAggregate => if carries then .refuseCarried else .admit
  | .trackedOwner | .formalPointer | .other => .refuseActual

/-- The Rust `DECISION_VECTORS` in `neutral_init_summary.rs`. -/
def decisionVectors : List (ActualClass × Bool × CallDecision) := [
  (.untrackedAggregate, false, .admit),
  (.untrackedAggregate, true, .refuseCarried),
  (.trackedOwner, false, .refuseActual),
  (.trackedOwner, true, .refuseActual),
  (.formalPointer, false, .refuseActual),
  (.formalPointer, true, .refuseActual),
  (.other, false, .refuseActual),
  (.other, true, .refuseActual)
]

theorem decision_vectors_hold :
    decisionVectors.all (fun (a, c, d) => decideCall a c == d) = true := by
  decide

/-- Admitted iff the actual is an untracked aggregate carrying no custody. -/
theorem admitted_iff_untracked_aggregate_carrying_nothing (a : ActualClass) (c : Bool) :
    decideCall a c = .admit ↔ a = .untrackedAggregate ∧ c = false := by
  cases a <;> cases c <;> simp [decideCall]

/-! ## 3. Caller custody-state preservation -/

/-- A neutral-init summary: every overwritten field of the formal, with the
neutral constant stored there (all validated to satisfy `isNeutralConstant`). -/
structure Summary where
  overwrittenFields : List (Nat × Value)
  deriving DecidableEq, Repr

/-- Whether every store in `s` is a rule-116 neutral constant. -/
def Summary.valid (s : Summary) : Bool :=
  !s.overwrittenFields.isEmpty && s.overwrittenFields.all (fun (_, v) => isNeutralConstant v)

/-- Abstract custody state of a caller frame:
* `owned`: live owned resource identities;
* `retained`: active `(objectId, holderId)` retention records;
* `memberCustody`: tracked object identities stored in `(objectId, field)`. -/
structure CallerState where
  owned : List Nat
  retained : List (Nat × Nat)
  memberCustody : List (Nat × Nat × Nat)
  deriving DecidableEq, Repr

/-- Whether `aggId` carries any tracked custody, retention, or ownership in `st`. -/
def carriesCustody (st : CallerState) (aggId : Nat) : Bool :=
  (aggId ∈ st.owned)
    || st.retained.any (fun r => r.2 == aggId)
    || st.memberCustody.any (fun m => m.1 == aggId)

/-- Clear any member bindings of `aggId` for fields overwritten by `s`. -/
def clearOverwritten (bindings : List (Nat × Nat × Nat)) (aggId : Nat) (s : Summary) :
    List (Nat × Nat × Nat) :=
  bindings.filter (fun m => !(m.1 == aggId && s.overwrittenFields.any (fun fv => fv.1 == m.2.1)))

/-- Apply a neutral-init summary `s` at a call passing `(a, aggId)`.
Returns `none` when refused fail-closed; `some st'` when admitted. -/
def applySummary (s : Summary) (st : CallerState) (a : ActualClass) (aggId : Nat) :
    Option CallerState :=
  if !s.valid then none
  else
    match decideCall a (carriesCustody st aggId) with
    | .admit =>
        some {
          owned := st.owned
          retained := st.retained
          memberCustody := clearOverwritten st.memberCustody aggId s
        }
    | .refuseActual | .refuseCarried => none

/-- Helper: if no entry in `bindings` has `m.1 == aggId`, `clearOverwritten`
is the identity. -/
theorem clearOverwritten_eq_self_of_no_member (bindings : List (Nat × Nat × Nat))
    (aggId : Nat) (s : Summary)
    (h : bindings.any (fun m => m.1 == aggId) = false) :
    clearOverwritten bindings aggId s = bindings := by
  induction bindings with
  | nil => rfl
  | cons hd tl ih =>
    simp only [List.any_cons, Bool.or_eq_false_iff] at h
    unfold clearOverwritten at ih ⊢
    simp only [List.filter_cons, h.1, Bool.false_and, Bool.not_false, ↓reduceIte,
      List.cons.injEq, true_and]
    exact ih h.2

/-- **Main soundness theorem**: applying a neutral-init summary at an admitted
untracked-aggregate call site preserves the caller's entire custody state
(`owned`, `retained`, and `memberCustody`) identically — no custody obligation
is created, moved, or dropped. -/
theorem apply_admitted_preserves_caller_custody (s : Summary) (st st' : CallerState)
    (a : ActualClass) (aggId : Nat)
    (h : applySummary s st a aggId = some st') :
    st' = st := by
  unfold applySummary at h
  cases hv : s.valid <;> simp [hv] at h
  cases hd : decideCall a (carriesCustody st aggId) <;> simp [hd] at h
  have hc : carriesCustody st aggId = false :=
    ((admitted_iff_untracked_aggregate_carrying_nothing a (carriesCustody st aggId)).mp hd).2
  unfold carriesCustody at hc
  simp only [Bool.or_eq_false_iff] at hc
  have hclear := clearOverwritten_eq_self_of_no_member st.memberCustody aggId s hc.2
  cases h
  cases st
  simp only [CallerState.mk.injEq, true_and]
  exact hclear

/-- Applying a neutral-init summary preserves the caller's owned set and
retentions, and can only succeed when the actual is an untracked aggregate
carrying no custody. -/
theorem apply_admitted_requires_untracked_clean_aggregate (s : Summary) (st st' : CallerState)
    (a : ActualClass) (aggId : Nat)
    (h : applySummary s st a aggId = some st') :
    a = .untrackedAggregate ∧ carriesCustody st aggId = false ∧ s.valid = true := by
  unfold applySummary at h
  cases hv : s.valid <;> simp [hv] at h
  cases hd : decideCall a (carriesCustody st aggId) <;> simp [hd] at h
  have hac := (admitted_iff_untracked_aggregate_carrying_nothing a (carriesCustody st aggId)).mp hd
  exact ⟨hac.1, hac.2, rfl⟩

/-! ## 4. Counterexamples (fail-closed refusals) -/

/-- A caller passing a tracked owner (`q_alloc()`) is always refused,
preserving rule 10v's protection against silently overwriting owned fields. -/
theorem tracked_owner_is_refused (s : Summary) (st : CallerState) (aggId : Nat) :
    applySummary s st .trackedOwner aggId = none := by
  unfold applySummary
  cases s.valid <;> simp [decideCall]

/-- A caller passing a formal pointer is always refused. -/
theorem formal_pointer_is_refused (s : Summary) (st : CallerState) (aggId : Nat) :
    applySummary s st .formalPointer aggId = none := by
  unfold applySummary
  cases s.valid <;> simp [decideCall]

/-- A caller passing `&local` where a member of `local` holds tracked custody
is refused fail-closed. -/
theorem aggregate_holding_custody_is_refused (s : Summary) (st : CallerState)
    (aggId field childId : Nat)
    (hmem : (aggId, field, childId) ∈ st.memberCustody) :
    applySummary s st .untrackedAggregate aggId = none := by
  have hcarries : carriesCustody st aggId = true := by
    unfold carriesCustody
    have hany : st.memberCustody.any (fun m => m.1 == aggId) = true := by
      rw [List.any_eq_true]
      exact ⟨(aggId, field, childId), hmem, by simp⟩
    simp [hany]
  unfold applySummary
  cases s.valid <;> simp [hcarries, decideCall]

end QCore.NeutralInitSummary
