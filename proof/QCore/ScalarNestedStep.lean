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
Card `SCALAR-FORMS-NESTED-STEP` (Batch 49):
A scalar index step (`index++`, `++index`, `index--`, `--index`) nested inside
a store or a contracted call actual (`result[index++] = val`, `f(..., idx++)`),
lowered as a sequenced scalar-forget piece when:

1. The enclosing statement is a store or a direct call.
2. There is at least one nested step, and no step sits inside a conditional or
   unevaluated sub-expression.
3. Every stepped variable is a plain non-volatile, non-atomic, non-custody
   automatic scalar local (not a formal, not address-taken, not shadowed).
4. No stepped variable is modified twice or referenced elsewhere in the same
   statement.
5. The enclosing store or call (with the step rewritten to a plain read) is
   admitted by its own rule.

Every pointer step, custody variable, formal parameter, volatile local,
address-taken local, static/file-scope variable, shadowed name,
double-modified/unsequenced variable, conditional/unevaluated step, or
unmodeled enclosing statement stays fail-closed (`Unknown`).

Mirrors `crates/qcore-c-gateway/src/scalar_nested_step.rs`.
-/

namespace QCore.ScalarNestedStep

/-- Enclosing statement form (`scalar_nested_step::EnclosingForm`). -/
inductive EnclosingForm where
  | store
  | call
  | other
  deriving DecidableEq, Repr

/-- Stepped variable classification (`scalar_nested_step::SteppedVarClass`). -/
inductive SteppedVarClass where
  | plainAutoScalarLocal
  | formal
  | pointer
  | volatile
  | custody
  | addressTaken
  | nonAutoStorage
  | shadowed
  | other
  deriving DecidableEq, Repr

/-- Fail-closed refusal reasons (`scalar_nested_step::Refusal`). -/
inductive Refusal where
  | unmodeledEnclosing
  | noNestedStep
  | stepInConditionalOrUnevaluated
  | pointerStep
  | formalStep
  | volatileStep
  | custodyStep
  | addressTakenStep
  | nonAutoStorageStep
  | shadowedStep
  | otherTargetStep
  | doubleModifiedOrAliasedUse
  | enclosingNotAdmitted
  deriving DecidableEq, Repr

/-- Check a single stepped variable class. -/
def checkStepClass : SteppedVarClass → Option Refusal
  | .plainAutoScalarLocal => none
  | .pointer => some .pointerStep
  | .formal => some .formalStep
  | .volatile => some .volatileStep
  | .custody => some .custodyStep
  | .addressTaken => some .addressTakenStep
  | .nonAutoStorage => some .nonAutoStorageStep
  | .shadowed => some .shadowedStep
  | .other => some .otherTargetStep

/-- Check every stepped variable class in order, returning the first refusal. -/
def checkAllSteps : List SteppedVarClass → Option Refusal
  | [] => none
  | c :: cs =>
    match checkStepClass c with
    | some r => some r
    | none => checkAllSteps cs

/-- Inputs to the decision (`scalar_nested_step::DecisionInput`). -/
structure DecisionInput where
  enclosing : EnclosingForm
  steps : List SteppedVarClass
  stepInConditionalOrUnevaluated : Bool
  steppedVarUsedElsewhere : Bool
  enclosingAdmitted : Bool
  deriving DecidableEq, Repr

/-- Pure decision function (`scalar_nested_step::decide`): `none` admits,
    `some r` refuses fail-closed. -/
def decide (inp : DecisionInput) : Option Refusal :=
  if inp.enclosing == .other then
    some .unmodeledEnclosing
  else if inp.stepInConditionalOrUnevaluated then
    some .stepInConditionalOrUnevaluated
  else if inp.steps.isEmpty then
    some .noNestedStep
  else
    match checkAllSteps inp.steps with
    | some r => some r
    | none =>
      if inp.steppedVarUsedElsewhere then
        some .doubleModifiedOrAliasedUse
      else if !inp.enclosingAdmitted then
        some .enclosingNotAdmitted
      else
        none

/-- An admission certifies every precondition simultaneously. -/
theorem decide_admit_sound (inp : DecisionInput) (h : decide inp = none) :
    inp.enclosing ≠ .other ∧
    inp.stepInConditionalOrUnevaluated = false ∧
    inp.steps ≠ [] ∧
    (∀ c ∈ inp.steps, c = .plainAutoScalarLocal) ∧
    inp.steppedVarUsedElsewhere = false ∧
    inp.enclosingAdmitted = true := by
  cases inp with
  | mk enc steps cond used adm =>
    have hEnc : enc ≠ .other := by
      intro hEq
      subst hEq
      simp [decide] at h
    have hCond : cond = false := by
      cases cond
      · rfl
      · cases enc <;> simp_all [decide]
    have hNonEmpty : steps ≠ [] := by
      intro hNil
      subst hNil
      cases enc <;> simp_all [decide]
    have hAllNone : checkAllSteps steps = none := by
      cases hCheck : checkAllSteps steps with
      | none => rfl
      | some r =>
        cases enc <;> cases steps <;> simp_all [decide]
    have hUsed : used = false := by
      cases used
      · rfl
      · cases enc <;> cases steps <;> simp_all [decide]
    have hAdm : adm = true := by
      cases adm
      · cases enc <;> cases steps <;> simp_all [decide]
      · rfl
    refine ⟨hEnc, hCond, hNonEmpty, ?_, hUsed, hAdm⟩
    intro c hc
    have aux : ∀ l : List SteppedVarClass, checkAllSteps l = none →
        ∀ x ∈ l, x = .plainAutoScalarLocal := by
      intro l
      induction l with
      | nil => intro _ _ hx; cases hx
      | cons y ys ih =>
        intro hys x hx
        unfold checkAllSteps at hys
        cases y <;> simp [checkStepClass] at hys
        cases hx with
        | head => rfl
        | tail _ hmem => exact ih hys x hmem
    exact aux steps hAllNone c hc

theorem unmodeled_enclosing_refuses (steps : List SteppedVarClass) (c u a : Bool) :
    decide ⟨.other, steps, c, u, a⟩ = some .unmodeledEnclosing := by
  simp [decide]

theorem conditional_step_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other)
    (steps : List SteppedVarClass) (u a : Bool) :
    decide ⟨enc, steps, true, u, a⟩ = some .stepInConditionalOrUnevaluated := by
  cases enc <;> simp_all [decide]

theorem empty_steps_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other) (u a : Bool) :
    decide ⟨enc, [], false, u, a⟩ = some .noNestedStep := by
  cases enc <;> simp_all [decide]

theorem pointer_step_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other)
    (rest : List SteppedVarClass) (u a : Bool) :
    decide ⟨enc, .pointer :: rest, false, u, a⟩ = some .pointerStep := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

theorem formal_step_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other)
    (rest : List SteppedVarClass) (u a : Bool) :
    decide ⟨enc, .formal :: rest, false, u, a⟩ = some .formalStep := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

theorem volatile_step_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other)
    (rest : List SteppedVarClass) (u a : Bool) :
    decide ⟨enc, .volatile :: rest, false, u, a⟩ = some .volatileStep := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

theorem custody_step_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other)
    (rest : List SteppedVarClass) (u a : Bool) :
    decide ⟨enc, .custody :: rest, false, u, a⟩ = some .custodyStep := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

theorem address_taken_step_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other)
    (rest : List SteppedVarClass) (u a : Bool) :
    decide ⟨enc, .addressTaken :: rest, false, u, a⟩ = some .addressTakenStep := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

theorem double_modified_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other) (a : Bool) :
    decide ⟨enc, [.plainAutoScalarLocal], false, true, a⟩ = some .doubleModifiedOrAliasedUse := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

theorem unmodeled_enclosing_rule_refuses (enc : EnclosingForm) (hEnc : enc ≠ .other) :
    decide ⟨enc, [.plainAutoScalarLocal], false, false, false⟩ = some .enclosingNotAdmitted := by
  cases enc <;> simp_all [decide, checkAllSteps, checkStepClass]

/-!
## Abstract state refinement for sequenced `ForgetScalar`

An abstract state splits into a custody component `Custody` and a scalar-fact
map `Name → Option Int`. Forgetting a non-custody scalar local `v` clears only
`scalars v` and leaves `custody` and every other scalar fact untouched.
-/

structure AbsState (Custody : Type) where
  custody : Custody
  scalars : String → Option Int

/-- `ForgetScalar v`: drops any tracked scalar fact on `v`, preserving custody. -/
def forgetScalar {C : Type} (v : String) (s : AbsState C) : AbsState C :=
  { custody := s.custody
  , scalars := fun x => if x == v then none else s.scalars x }

/-- Sequenced forgetting of a list of stepped locals. -/
def forgetAll {C : Type} : List String → AbsState C → AbsState C
  | [], s => s
  | v :: vs, s => forgetAll vs (forgetScalar v s)

/-- Forgetting a scalar local preserves the custody state identically. -/
theorem forgetScalar_preserves_custody {C : Type} (v : String) (s : AbsState C) :
    (forgetScalar v s).custody = s.custody := by
  rfl

/-- Sequenced forgetting of any list of scalar locals preserves custody. -/
theorem forgetAll_preserves_custody {C : Type} (vs : List String) (s : AbsState C) :
    (forgetAll vs s).custody = s.custody := by
  induction vs generalizing s with
  | nil => rfl
  | cons v rest ih =>
    simp [forgetAll, ih, forgetScalar_preserves_custody]

/-- Forgetting two distinct scalar locals commutes. -/
theorem forgetScalar_commutes {C : Type} (u v : String) (s : AbsState C) :
    forgetScalar u (forgetScalar v s) = forgetScalar v (forgetScalar u s) := by
  cases s with
  | mk c sc =>
    simp only [forgetScalar, AbsState.mk.injEq, true_and]
    funext x
    by_cases h1 : (x == u) = true <;> by_cases h2 : (x == v) = true <;> simp [h1, h2]

/-- A custody-only transition (depending on and updating only `custody`) commutes
    with `forgetScalar v`. -/
theorem forgetScalar_commutes_with_custody_step {C : Type}
    (v : String) (f : C → C) (s : AbsState C) :
    forgetScalar v { custody := f s.custody, scalars := s.scalars } =
      { custody := f (forgetScalar v s).custody, scalars := (forgetScalar v s).scalars } := by
  rfl

end QCore.ScalarNestedStep
