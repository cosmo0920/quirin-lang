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
# Designator actual & builtin refusal attribution in elaboration (card `CG22-DESIGNATOR-ACTUAL-ELABORATION`)

Models the refusal classification in `crates/qcore-c-gateway/src/elaboration.rs`
(`Elaborator::implicit_cast`, `Elaborator::call`, `direct_callee`,
`builtin_callee`, and `Refusal::reason`).

## Problem

Previously `elaboration.rs` collapsed three distinct non-direct expression
classes under the single refusal label `"indirect call (CG22)"`:

1. `builtinCall`: compiler builtins decaying via Clang's `BuiltinFnToFnPtr`
   (e.g. `__builtin_expect`, `__builtin_clz`, `__builtin_alloca`), which belong
   to card CG21's builtin boundary.
2. `designatorActual`: function designators decaying via
   `FunctionToPointerDecay` outside a `CallExpr` callee position (e.g. passing
   a callback actual `register_cb(my_cb)`).
3. `genuineIndirectCall`: calls whose callee is neither a direct function
   designator nor a builtin (e.g. `fp(x)`, `(*fp)(x)`, `s->cb(x)`).

## Key properties proved

1. **Strict fail-closed refusal**: all three classes (`builtinCall`,
   `designatorActual`, `genuineIndirectCall`) remain strictly refused
   (`all_three_classes_strictly_refused`, `non_direct_never_safe`).
2. **Zero `Unknown -> Safe` flips**: the refined classifier refuses the exact
   same set of classes as the previous classifier (`refusal_set_preserved`).
3. **Pairwise distinct refusal tags and labels**: the three refused classes
   receive pairwise distinct `RefusalTag` values and rendered diagnostic labels
   (`builtin_ne_designator_tag`, `builtin_ne_indirect_tag`,
   `designator_ne_indirect_tag`, `refusal_tag_injective_on_refused`,
   `refusal_label_injective`).
4. **Direct callee admission**: only `directFunctionCallee` is admitted into
   `Event::Call` (`only_direct_callee_admitted`).
-/

namespace QCore.DesignatorActualElaboration

/-- The four callee / function-decay classes seen by `elaboration.rs`. -/
inductive CalleeOrDecayClass where
  /-- Direct `CallExpr` callee (`direct_callee` returns `Some`). -/
  | directFunctionCallee
  /-- Compiler builtin call (`BuiltinFnToFnPtr`, `builtin_callee` returns `Some`). -/
  | builtinCall
  /-- Function designator decaying to a pointer in a value/actual position
      (`FunctionToPointerDecay` reaching `implicit_cast`). -/
  | designatorActual
  /-- Genuine indirect call (`fp(x)`, `(*fp)(x)`, `s->cb(x)`). -/
  | genuineIndirectCall
  deriving DecidableEq, Repr

/-- Distinct refusal tags emitted by `elaboration::Refusal`. -/
inductive RefusalTag where
  /-- `Refusal::BuiltinCall(_)` -> `"builtin call `<name>` (CG21)"`. -/
  | builtinBoundaryCG21
  /-- `Refusal::FunctionDesignator` -> `"function designator value (CG22)"`. -/
  | functionDesignatorValueCG22
  /-- `Refusal::Form("indirect call", "CG22")` -> `"indirect call (CG22)"`. -/
  | indirectCallCG22
  deriving DecidableEq, Repr

/-- Outcome of elaborating one `CalleeOrDecayClass`. -/
inductive ElaborationOutcome where
  | admittedDirectCall
  | refused (tag : RefusalTag)
  deriving DecidableEq, Repr

/-- Gateway verdict abstraction for a single-expression elaboration decision. -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Previous classifier before card `CG22-DESIGNATOR-ACTUAL-ELABORATION`:
all three non-direct classes collapsed to `indirectCallCG22`. -/
def previousClassify : CalleeOrDecayClass → ElaborationOutcome
  | .directFunctionCallee => .admittedDirectCall
  | .builtinCall => .refused .indirectCallCG22
  | .designatorActual => .refused .indirectCallCG22
  | .genuineIndirectCall => .refused .indirectCallCG22

/-- Refined classifier after card `CG22-DESIGNATOR-ACTUAL-ELABORATION`. -/
def classify : CalleeOrDecayClass → ElaborationOutcome
  | .directFunctionCallee => .admittedDirectCall
  | .builtinCall => .refused .builtinBoundaryCG21
  | .designatorActual => .refused .functionDesignatorValueCG22
  | .genuineIndirectCall => .refused .indirectCallCG22

/-- Extract the refusal tag, if refused. -/
def refusalTag? (c : CalleeOrDecayClass) : Option RefusalTag :=
  match classify c with
  | .admittedDirectCall => none
  | .refused tag => some tag

/-- Canonical diagnostic label prefix for each refusal tag. -/
def refusalLabel : RefusalTag → String
  | .builtinBoundaryCG21 => "builtin call (CG21)"
  | .functionDesignatorValueCG22 => "function designator value (CG22)"
  | .indirectCallCG22 => "indirect call (CG22)"

/-- Whether an elaboration outcome is a fail-closed refusal. -/
def isRefused : ElaborationOutcome → Bool
  | .admittedDirectCall => false
  | .refused _ => true

/-- Fail-closed verdict mapping: any refusal maps unconditionally to `unknown`. -/
def outcomeVerdict (obligationsDischarged : Bool) : ElaborationOutcome → Verdict
  | .admittedDirectCall => if obligationsDischarged then .safe else .unsafeVerdict
  | .refused _ => .unknown

-- ---------------------------------------------------------------------------
-- Core soundness and attribution theorems
-- ---------------------------------------------------------------------------

theorem direct_callee_admitted :
    classify .directFunctionCallee = .admittedDirectCall := rfl

theorem builtin_call_refused :
    classify .builtinCall = .refused .builtinBoundaryCG21 := rfl

theorem designator_actual_refused :
    classify .designatorActual = .refused .functionDesignatorValueCG22 := rfl

theorem genuine_indirect_call_refused :
    classify .genuineIndirectCall = .refused .indirectCallCG22 := rfl

/-- All three non-direct classes are strictly refused fail-closed. -/
theorem all_three_classes_strictly_refused :
    isRefused (classify .builtinCall) = true ∧
    isRefused (classify .designatorActual) = true ∧
    isRefused (classify .genuineIndirectCall) = true := by
  decide

/-- Only `directFunctionCallee` is admitted; every other class is refused. -/
theorem only_direct_callee_admitted (c : CalleeOrDecayClass) :
    classify c = .admittedDirectCall ↔ c = .directFunctionCallee := by
  cases c <;> simp [classify]

/-- No non-direct class can ever produce a `safe` verdict, regardless of
whether other obligations discharged. -/
theorem non_direct_never_safe
    (c : CalleeOrDecayClass) (h : c ≠ .directFunctionCallee) (discharged : Bool) :
    outcomeVerdict discharged (classify c) = .unknown := by
  cases c with
  | directFunctionCallee => exact absurd rfl h
  | builtinCall => rfl
  | designatorActual => rfl
  | genuineIndirectCall => rfl

/-- Fail-closed preservation: refining the refusal tags flips zero `Unknown`
cases to `Safe` (the refused set is byte-for-byte identical). -/
theorem refusal_set_preserved (c : CalleeOrDecayClass) :
    isRefused (classify c) = isRefused (previousClassify c) := by
  cases c <;> rfl

/-- `builtinCall` and `designatorActual` have distinct refusal tags. -/
theorem builtin_ne_designator_tag :
    refusalTag? .builtinCall ≠ refusalTag? .designatorActual := by
  decide

/-- `builtinCall` and `genuineIndirectCall` have distinct refusal tags. -/
theorem builtin_ne_indirect_tag :
    refusalTag? .builtinCall ≠ refusalTag? .genuineIndirectCall := by
  decide

/-- `designatorActual` and `genuineIndirectCall` have distinct refusal tags. -/
theorem designator_ne_indirect_tag :
    refusalTag? .designatorActual ≠ refusalTag? .genuineIndirectCall := by
  decide

/-- Refusal tags are injective across the three refused classes. -/
theorem refusal_tag_injective_on_refused
    (c₁ c₂ : CalleeOrDecayClass)
    (h₁ : c₁ ≠ .directFunctionCallee)
    (h₂ : c₂ ≠ .directFunctionCallee)
    (htag : refusalTag? c₁ = refusalTag? c₂) :
    c₁ = c₂ := by
  cases c₁ <;> cases c₂ <;> simp_all [refusalTag?, classify]

/-- Distinct refusal tags render to distinct diagnostic labels. -/
theorem refusal_label_injective (t₁ t₂ : RefusalTag)
    (h : refusalLabel t₁ = refusalLabel t₂) :
    t₁ = t₂ := by
  cases t₁ <;> cases t₂ <;> simp_all [refusalLabel]

-- ---------------------------------------------------------------------------
-- Concrete witnesses
-- ---------------------------------------------------------------------------

theorem witness_builtin_unknown :
    outcomeVerdict true (classify .builtinCall) = .unknown := rfl

theorem witness_designator_actual_unknown :
    outcomeVerdict true (classify .designatorActual) = .unknown := rfl

theorem witness_genuine_indirect_unknown :
    outcomeVerdict true (classify .genuineIndirectCall) = .unknown := rfl

theorem witness_direct_safe :
    outcomeVerdict true (classify .directFunctionCallee) = .safe := rfl

theorem witness_direct_undischarged_unsafe :
    outcomeVerdict false (classify .directFunctionCallee) = .unsafeVerdict := rfl

end QCore.DesignatorActualElaboration
