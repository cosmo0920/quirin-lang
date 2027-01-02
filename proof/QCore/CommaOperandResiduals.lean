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

import QCore.PointerStoreSelfOrNeutral

/-!
# Comma-return operand residuals (card CG02-COMMA-OPERAND-RESIDUALS)

Formalizes the fail-closed conformance boundary across
`crates/qcore-c-gateway/src/elaboration.rs`,
`crates/qcore-c-gateway/src/legacy_elaboration.rs` (`elaborate_return`),
`crates/qcore-c-gateway/src/legacy_store_comma_return.rs`
(`store_and_constant`, `store_comma_return`, `typed_comma_store`),
`crates/qcore-c-gateway/src/pointer_store.rs` (`decide`),
`crates/qcore-c-gateway/src/pointer_store_self_or_neutral.rs` (`read`), and
`crates/qcore-c-gateway/src/legacy_pointer_store.rs` (`transfer`).

Gateway rule 10s (CG02) splits comma returns, and rule 10v amended (FQ-17 /
K3-SELF-OR-LITERAL-ERRMSG-STORE) lowers `return (P = V), K;` into the store
`P = V;` followed by `return K;` when and only when:

1. the return expression (under parentheses and integral conversions) is a
   two-operand comma;
2. the left operand is a plain `=` into a pointer place;
3. the right operand `K` is an integer constant (literal or negated literal);
4. the enclosing function declares a scalar result; and
5. the store itself is admitted by rule 10v (`decideStore = .admit`), with an
   untracked owner, no bound place rooted at the destination's root, and no
   const-dropped base (and for a value `?:`, the conditional is admitted by
   `PointerStoreSelfOrNeutral.read`).

Every operand residual outside this boundary stays refused fail-closed
(`≠ .safe`):
- tracked, freed, or unresolved owner (or bound old value / const-dropped base);
- non-constant or unmodeled right operand (variable, call, pointer expression);
- non-admitted pointer value in the left store (`s->p = t->p`, `s->p = q_alloc()`,
  `s->p = q` / local pointer carrying identity, arithmetic, other address);
- unmodeled value `?:` under a comma (condition not testing `P`, another
  object's member in arm, non-neutral arm, or both arms own);
- non-scalar return result (e.g. pointer-returning function);
- multi-operand comma (`A, B, K`) or non-pointer-store left operand.

Every theorem is audited in `proof/AuditCommaOperandResiduals.lean` with
`#print axioms` (zero `sorry`, zero project axioms).
-/

namespace QCore.CommaOperandResiduals

open QCore.PointerStore (Value OwnerClass Decision decideStore)
open QCore.PointerStoreSelfOrNeutral (Facts Reading CommaFacts Lowering read valueOf commaReturn)

/-! ## Verdict model -/

/-- Gateway verdict for a comma-return conformance obligation. -/
inductive CommaVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Sticky fail-closed verdict join (`safe < unknown < unsafe_`). -/
def joinVerdict : CommaVerdict → CommaVerdict → CommaVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Function-level verdict over a list of comma-return outcomes. -/
def functionVerdict (outcomes : List CommaVerdict) : CommaVerdict :=
  outcomes.foldl joinVerdict .safe

/-! ## Comma-return operand model -/

/-- Top-level comma arity under parentheses and integral conversions
(`legacy_store_comma_return.rs`: `store_and_constant`). -/
inductive CommaArity where
  | twoOperands
  | threeOrMoreOperands
  | notComma
  deriving DecidableEq, Repr

/-- Classification of the comma's right operand (`integer_constant`). -/
inductive RightOperand where
  | integerConstant
  | nonConstantLocal
  | unmodeledCall
  | pointerExpression
  | other
  deriving DecidableEq, Repr

/-- Declared result kind of the enclosing function (`return_facts.scalar_result`). -/
inductive ResultKind where
  | scalarResult
  | pointerResult
  deriving DecidableEq, Repr

/-- Classification of the comma's left operand (`store_comma_return` /
`pointer_store.rs` / `pointer_store_self_or_neutral.rs` / `legacy_pointer_store.rs`). -/
inductive LeftStore where
  /-- Plain `=` into a pointer place with a classified value and flow state. -/
  | pointerStore
      (value : Value)
      (carries : Bool)
      (owner : OwnerClass)
      (oldValueBound : Bool)
      (constDropped : Bool)
  /-- Plain `=` into a pointer place whose RHS is a value `?:` conditional. -/
  | conditionalStore
      (facts : Facts)
      (owner : OwnerClass)
      (oldValueBound : Bool)
      (constDropped : Bool)
  /-- Anything that is not a plain `=` into a pointer place. -/
  | nonPointerStore
  deriving DecidableEq, Repr

/-- Complete abstract description of a comma return consulted at
`elaborate_return`'s FQ-17 fallback hook. -/
structure CommaReturnSite where
  arity : CommaArity
  left : LeftStore
  right : RightOperand
  resultKind : ResultKind
  deriving DecidableEq, Repr

/-- Whether the left store is admitted by rule 10v's flow (`legacy_pointer_store.rs`). -/
def leftStoreAdmitted : LeftStore → Bool
  | .pointerStore value carries owner oldValueBound constDropped =>
      decide (decideStore value carries owner = .admit) && !oldValueBound && !constDropped
  | .conditionalStore facts owner oldValueBound constDropped =>
      decide (decideStore (valueOf (read facts)) false owner = .admit) &&
        !oldValueBound && !constDropped
  | .nonPointerStore => false

/-- Whether the left operand is syntactically a plain `=` into a pointer place. -/
def leftIsPointerStore : LeftStore → Bool
  | .pointerStore _ _ _ _ _ => true
  | .conditionalStore _ _ _ _ => true
  | .nonPointerStore => false

/-- Projection into `QCore.PointerStoreSelfOrNeutral.CommaFacts`. -/
def toCommaFacts (site : CommaReturnSite) : CommaFacts where
  twoOperands := decide (site.arity = .twoOperands)
  pointerStore := leftIsPointerStore site.left
  integerConstant := decide (site.right = .integerConstant)
  scalarResult := decide (site.resultKind = .scalarResult)
  storeAdmitted := leftStoreAdmitted site.left

/-- Complete fail-closed decision for a comma-return site. -/
def decideCommaReturn (site : CommaReturnSite) : CommaVerdict :=
  match commaReturn (toCommaFacts site) with
  | .storeThenConstant => .safe
  | .refused => .unknown

/-! ## Bridge to `QCore.PointerStoreSelfOrNeutral.commaReturn` -/

theorem decideCommaReturn_safe_iff (site : CommaReturnSite) :
    decideCommaReturn site = .safe ↔ commaReturn (toCommaFacts site) = .storeThenConstant := by
  unfold decideCommaReturn
  cases h : commaReturn (toCommaFacts site) <;> simp

theorem decideCommaReturn_unknown_iff (site : CommaReturnSite) :
    decideCommaReturn site = .unknown ↔ commaReturn (toCommaFacts site) = .refused := by
  unfold decideCommaReturn
  cases h : commaReturn (toCommaFacts site) <;> simp

theorem commaReturn_refused_implies_not_safe (site : CommaReturnSite)
    (h : commaReturn (toCommaFacts site) = .refused) :
    decideCommaReturn site ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  simp [h] at hsafe

/-! ## Residual Class 1: Tracked, freed, or unresolved owner (and bound old value / const-dropped) -/

theorem tracked_owner_pointer_store_refused
    (arity : CommaArity) (v : Value) (carries : Bool) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore v carries .tracked oldBound constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hdec : decideStore v carries .tracked ≠ .admit := by
    cases v <;> cases carries <;> simp [decideStore, Value.neutral]
  have hadm : leftStoreAdmitted (.pointerStore v carries .tracked oldBound constDrop) = false := by
    simp [leftStoreAdmitted, hdec]
  have href : commaReturn (toCommaFacts
      { arity, left := .pointerStore v carries .tracked oldBound constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

theorem unresolved_owner_pointer_store_refused
    (arity : CommaArity) (v : Value) (carries : Bool) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore v carries .unresolved oldBound constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hdec : decideStore v carries .unresolved ≠ .admit := by
    cases v <;> cases carries <;> simp [decideStore, Value.neutral]
  have hadm : leftStoreAdmitted (.pointerStore v carries .unresolved oldBound constDrop) = false := by
    simp [leftStoreAdmitted, hdec]
  have href : commaReturn (toCommaFacts
      { arity, left := .pointerStore v carries .unresolved oldBound constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

theorem non_untracked_owner_conditional_store_refused
    (arity : CommaArity) (f : Facts) (owner : OwnerClass) (howner : owner ≠ .untracked)
    (oldBound constDrop : Bool) (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .conditionalStore f owner oldBound constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hdec : decideStore (valueOf (read f)) false owner ≠ .admit := by
    cases hr : read f <;> cases owner <;> simp_all [valueOf, decideStore, Value.neutral]
  have hadm : leftStoreAdmitted (.conditionalStore f owner oldBound constDrop) = false := by
    simp [leftStoreAdmitted, hdec]
  have href : commaReturn (toCommaFacts
      { arity, left := .conditionalStore f owner oldBound constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

theorem bound_old_value_refused
    (arity : CommaArity) (v : Value) (carries : Bool) (owner : OwnerClass) (constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore v carries owner true constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hadm : leftStoreAdmitted (.pointerStore v carries owner true constDrop) = false := by
    simp [leftStoreAdmitted]
  have href : commaReturn (toCommaFacts
      { arity, left := .pointerStore v carries owner true constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

theorem const_dropped_owner_refused
    (arity : CommaArity) (v : Value) (carries : Bool) (owner : OwnerClass) (oldBound : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore v carries owner oldBound true, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hadm : leftStoreAdmitted (.pointerStore v carries owner oldBound true) = false := by
    simp [leftStoreAdmitted]
  have href : commaReturn (toCommaFacts
      { arity, left := .pointerStore v carries owner oldBound true, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

/-! ## Residual Class 2: Non-constant or unmodeled right operand -/

theorem non_constant_right_operand_refused (site : CommaReturnSite)
    (h : site.right ≠ .integerConstant) :
    decideCommaReturn site ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hconst : (toCommaFacts site).integerConstant = false := by
    simp [toCommaFacts, h]
  have href : commaReturn (toCommaFacts site) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_non_constant_value_keeps_the_return_refused _ hconst
  simp [href] at hsafe

theorem unmodeled_call_right_operand_refused
    (arity : CommaArity) (left : LeftStore) (res : ResultKind) :
    decideCommaReturn { arity, left, right := .unmodeledCall, resultKind := res } ≠ .safe :=
  non_constant_right_operand_refused _ (by simp)

/-! ## Residual Class 3: Non-admitted pointer value in the left store -/

theorem non_neutral_value_refused
    (arity : CommaArity) (v : Value) (hv : v.neutral = false) (carries : Bool)
    (owner : OwnerClass) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore v carries owner oldBound constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hdec : decideStore v carries owner ≠ .admit := by
    cases v <;> cases carries <;> cases owner <;> simp_all [decideStore, Value.neutral]
  have hadm : leftStoreAdmitted (.pointerStore v carries owner oldBound constDrop) = false := by
    simp [leftStoreAdmitted, hdec]
  have href : commaReturn (toCommaFacts
      { arity, left := .pointerStore v carries owner oldBound constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

theorem pointer_read_value_refused
    (arity : CommaArity) (carries : Bool) (owner : OwnerClass) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore .pointerRead carries owner oldBound constDrop, right, resultKind := res } ≠ .safe :=
  non_neutral_value_refused arity .pointerRead rfl carries owner oldBound constDrop right res

theorem call_value_refused
    (arity : CommaArity) (carries : Bool) (owner : OwnerClass) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore .call carries owner oldBound constDrop, right, resultKind := res } ≠ .safe :=
  non_neutral_value_refused arity .call rfl carries owner oldBound constDrop right res

theorem identity_carrying_value_refused
    (arity : CommaArity) (v : Value) (owner : OwnerClass) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .pointerStore v true owner oldBound constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hdec : decideStore v true owner ≠ .admit := by
    cases v <;> cases owner <;> simp [decideStore, Value.neutral]
  have hadm : leftStoreAdmitted (.pointerStore v true owner oldBound constDrop) = false := by
    simp [leftStoreAdmitted, hdec]
  have href : commaReturn (toCommaFacts
      { arity, left := .pointerStore v true owner oldBound constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

/-! ## Residual Class 4: Unmodeled value `?:` under a comma -/

theorem unmodeled_conditional_under_comma_refused
    (arity : CommaArity) (f : Facts) (hf : read f = .refused)
    (owner : OwnerClass) (oldBound constDrop : Bool)
    (right : RightOperand) (res : ResultKind) :
    decideCommaReturn
      { arity, left := .conditionalStore f owner oldBound constDrop, right, resultKind := res } ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hdec : decideStore (valueOf (read f)) false owner = .valueShape := by
    rw [hf]
    exact QCore.PointerStoreSelfOrNeutral.a_refused_reading_keeps_the_refusal owner
  have hadm : leftStoreAdmitted (.conditionalStore f owner oldBound constDrop) = false := by
    simp [leftStoreAdmitted, hdec]
  have href : commaReturn (toCommaFacts
      { arity, left := .conditionalStore f owner oldBound constDrop, right, resultKind := res }) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused _ hadm
  simp [href] at hsafe

/-! ## Residual Class 5: Non-scalar return result & Residual Class 6: Arity / non-pointer store -/

theorem pointer_result_refused (site : CommaReturnSite)
    (h : site.resultKind = .pointerResult) :
    decideCommaReturn site ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hres : (toCommaFacts site).scalarResult = false := by
    simp [toCommaFacts, h]
  have href : commaReturn (toCommaFacts site) = .refused :=
    QCore.PointerStoreSelfOrNeutral.a_pointer_result_keeps_the_return_refused _ hres
  simp [href] at hsafe

theorem non_two_operand_comma_refused (site : CommaReturnSite)
    (h : site.arity ≠ .twoOperands) :
    decideCommaReturn site ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have harity : (toCommaFacts site).twoOperands = false := by
    simp [toCommaFacts, h]
  simp [commaReturn, harity] at hsafe

theorem non_pointer_store_left_refused (site : CommaReturnSite)
    (h : site.left = .nonPointerStore) :
    decideCommaReturn site ≠ .safe := by
  intro hsafe
  rw [decideCommaReturn_safe_iff] at hsafe
  have hleft : (toCommaFacts site).pointerStore = false := by
    simp [toCommaFacts, leftIsPointerStore, h]
  simp [commaReturn, hleft] at hsafe

/-! ## Positive controls -/

/-- Positive control 1: nanopb `PB_RETURN_ERROR` (`return (s->errmsg = s->errmsg ? s->errmsg : "err"), 0;`)
on an untracked formal in a scalar-result function certifies `.safe`. -/
theorem nanopb_pb_return_error_admitted :
    decideCommaReturn
      { arity := .twoOperands
        left := .conditionalStore ⟨true, true, true, false, false, true⟩ .untracked false false
        right := .integerConstant
        resultKind := .scalarResult } = .safe := by
  decide

/-- Positive control 2: direct string-literal store comma return (`return (s->errmsg = "err"), 0;`)
on an untracked formal in a scalar-result function certifies `.safe`. -/
theorem literal_store_comma_return_admitted :
    decideCommaReturn
      { arity := .twoOperands
        left := .pointerStore .string false .untracked false false
        right := .integerConstant
        resultKind := .scalarResult } = .safe := by
  decide

/-- Positive control 3: null-literal store comma return (`return (s->errmsg = 0), -1;`)
on an untracked formal in a scalar-result function certifies `.safe`. -/
theorem null_store_comma_return_admitted :
    decideCommaReturn
      { arity := .twoOperands
        left := .pointerStore .null false .untracked false false
        right := .integerConstant
        resultKind := .scalarResult } = .safe := by
  decide

/-! ## Sticky fail-closed function-level composition -/

theorem joinVerdict_non_safe_left (a b : CommaVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : CommaVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : CommaVerdict) (xs : List CommaVerdict)
    (h : acc ≠ .safe) :
    xs.foldl joinVerdict acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
      simp only [List.foldl]
      exact ih (joinVerdict acc x) (joinVerdict_non_safe_left acc x h)

/-- Any refused comma-return residual in a function body makes the function
verdict non-`Safe`. -/
theorem functionVerdict_refuses_on_any_refusal (outcomes : List CommaVerdict)
    (v : CommaVerdict) (hmem : v ∈ outcomes) (hv : v ≠ .safe) :
    functionVerdict outcomes ≠ .safe := by
  unfold functionVerdict
  induction outcomes with
  | nil => cases hmem
  | cons x rest ih =>
      simp only [List.foldl]
      cases hmem with
      | head =>
          exact foldl_joinVerdict_non_safe (joinVerdict .safe v) rest
            (joinVerdict_non_safe_right .safe v hv)
      | tail _ hrest =>
          cases x with
          | safe =>
              simpa [joinVerdict] using ih hrest
          | unknown =>
              exact foldl_joinVerdict_non_safe .unknown rest (by decide)
          | unsafe_ =>
              exact foldl_joinVerdict_non_safe .unsafe_ rest (by decide)

end QCore.CommaOperandResiduals
