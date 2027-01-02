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

import QCore.ConditionAcquisition

/-!
# Unconsulted condition leaves fail-closed boundary (card CG04-UNCONSULTED-CONDITION-LEAVES)

Formalizes the fail-closed conformance boundary for branch, loop, and switch
controlling expressions that neither the older whole-condition routes
(`legacy_condition_routes.rs`), nor condition desugaring
(`legacy_condition_desugar.rs` / `condition_acquisition.rs`), nor the expression
elaborator (`elaboration.rs` / `legacy_elaboration.rs`) answers.

## Boundary

1. **Fail-closed fallback**: when every route in the condition consultation
   chain declines a controlling expression, the position's refusal remains in
   force (`Unknown`, never `Safe`).
2. **Unconsulted / refused leaves**:
   * indirect function-pointer calls (`if (cb(p))`, `if ((*cb)(p))`),
   * uncontracted calls in any controlling position (`while (opaque_cond(p))`,
     `for (; opaque_cond(p); )`),
   * GNU statement expressions and braced compound literals (`if (({ int k =
     opaque_i(); k; }))`, `if ((struct S){ 1 }.a)`),
   * unmodeled pointer-arithmetic dereferences (`if (*(int *)((char *)p + 4))`),
   * unsplit custody calls (`if (q_alloc() != 0)`, `if ((p = q_alloc()) != (void *)1)`),
   * and any other unmodeled leaf
   stay refused fail-closed (`Unknown`, never `Safe`).
3. **Side-effectful acquisition split**: `if ((p = q_alloc()) != 0)` is
   admitted for non-`switch` positions only with its custody obligation
   tracked; if the acquired obligation is not discharged (leak), the verdict is
   `Unsafe` (never `Safe`). In a `switch` controlling expression, a non-`NoOp`
   decision is refused (`Unknown`).
4. **Positive controls**: clean contracted borrowed condition calls
   (`if (r_borrow_code(p) != 0)`) and plain null tests (`if (p != 0)`) certify
   `Safe`.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.UnconsultedConditionLeaves

/-- Controlling-expression positions in `legacy_condition_desugar.rs`. -/
inductive Position where
  | branch
  | loop
  | forLoop
  | doWhile
  | switch
  deriving DecidableEq, Repr

/-- Abstract classification of a condition leaf at the consultation boundary. -/
inductive ConditionLeaf where
  /-- Plain pointer null test (`p != 0`, `!p`). -/
  | nullTest
  /-- Clean contracted borrowed call (`r_borrow_code(p) != 0`). -/
  | contractedBorrowedCall
  /-- Assigned custody acquisition split on its failure sentinel
  (`(p = q_alloc()) != 0`). -/
  | splitAcquisition
  /-- Indirect function-pointer call (`cb(p)`, `(*cb)(p)`, `s->cb(p)`). -/
  | indirectCall
  /-- Direct call to an uncontracted callee (`opaque_cond(p)`). -/
  | uncontractedCall
  /-- GNU statement expression or braced compound literal (`({ ... })`, `(struct S){ 1 }.a`). -/
  | statementExprOrBraces
  /-- Unmodeled pointer-arithmetic dereference (`*(int *)((char *)p + 4)`). -/
  | unmodeledPointerArithDeref
  /-- Custody-returning call without a valid split (`q_alloc() != 0`, `(p = q_alloc()) != (void *)1`). -/
  | unsplitCustodyCall
  /-- Any other unmodeled leaf outside every route's admitted table. -/
  | unmodeledOther
  deriving DecidableEq, Repr

/-- Abstract verdict (`Safe` only when admitted with all obligations
discharged; `Unsafe` on an undischarged obligation such as a leak; `Unknown`
on any refusal). -/
inductive Verdict where
  | safe
  | unsafe_
  | unknown
  deriving DecidableEq, Repr

def Verdict.isSafe : Verdict → Bool
  | .safe => true
  | .unsafe_ => false
  | .unknown => false

/-- Answer of one route in the condition consultation chain. -/
inductive RouteAnswer where
  | admitted (obligationsDischarged : Bool)
  deriving DecidableEq, Repr

/-- Older whole-condition routes (`supported_expression`, `null_condition`,
`condition_call_instruction`, `condition_access`). -/
def olderRoutes : ConditionLeaf → Option RouteAnswer
  | .nullTest => some (.admitted true)
  | .contractedBorrowedCall => some (.admitted true)
  | _ => none

/-- Condition desugaring route (`planned_condition_routes` / `condition_plan` /
`leaf_plan`): refuses braces, indirect/uncontracted/unsplit custody calls, and
unmodeled call-free leaves; admits `splitAcquisition` only outside `switch`
positions while preserving custody obligations (`discharged`). -/
def desugarRoute (pos : Position) (leaf : ConditionLeaf) (discharged : Bool) :
    Option RouteAnswer :=
  match leaf with
  | .splitAcquisition =>
    if pos == .switch then none else some (.admitted discharged)
  | _ => none

/-- Expression elaborator route (`elaborated_condition` / `elaborated_leaf`):
declines braces (`contains_braces`), calls (`calls_outside_type_queries` /
`opaque_callee`), pointer-arithmetic dereferences (CG16), and unlisted forms. -/
def elaboratorRoute : ConditionLeaf → Option RouteAnswer
  | _ => none

/-- Full fail-closed consultation chain for a controlling expression:
1. older whole-condition routes,
2. condition desugaring,
3. expression elaborator,
4. fail-closed fallback to `.unknown`. -/
def evaluateCondition (pos : Position) (leaf : ConditionLeaf) (discharged : Bool) : Verdict :=
  let answer :=
    match olderRoutes leaf with
    | some a => some a
    | none =>
      match desugarRoute pos leaf discharged with
      | some a => some a
      | none => elaboratorRoute leaf
  match answer with
  | some (.admitted true) => .safe
  | some (.admitted false) => .unsafe_
  | none => .unknown

/-- Whenever no route in the consultation chain answers, the verdict is
fail-closed `.unknown` (never `.safe`). -/
theorem unconsulted_fallback_is_unknown (pos : Position) (leaf : ConditionLeaf)
    (discharged : Bool)
    (hOld : olderRoutes leaf = none)
    (hDes : desugarRoute pos leaf discharged = none)
    (hElab : elaboratorRoute leaf = none) :
    evaluateCondition pos leaf discharged = .unknown ∧
      (evaluateCondition pos leaf discharged).isSafe = false := by
  simp [evaluateCondition, hOld, hDes, hElab, Verdict.isSafe]

/-- Negative control: an indirect function-pointer call (`if (cb(p))`) is
refused fail-closed (`Unknown`, never `Safe`) in every controlling position. -/
theorem indirect_call_in_condition_refused (pos : Position) (discharged : Bool) :
    evaluateCondition pos .indirectCall discharged = .unknown ∧
      (evaluateCondition pos .indirectCall discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Negative control: an uncontracted call (`while (opaque_cond(p))`,
`for (; opaque_cond(p); )`) is refused fail-closed (`Unknown`, never `Safe`) in
every controlling position. -/
theorem uncontracted_call_in_condition_refused (pos : Position) (discharged : Bool) :
    evaluateCondition pos .uncontractedCall discharged = .unknown ∧
      (evaluateCondition pos .uncontractedCall discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Negative control: a GNU statement expression or braced compound literal in
a controlling expression is refused fail-closed (`Unknown`, never `Safe`) in
every position. -/
theorem braced_or_stmt_expr_in_condition_refused (pos : Position) (discharged : Bool) :
    evaluateCondition pos .statementExprOrBraces discharged = .unknown ∧
      (evaluateCondition pos .statementExprOrBraces discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Negative control: an unmodeled pointer-arithmetic dereference
(`if (*(int *)((char *)p + 4))`) is refused fail-closed (`Unknown`, never
`Safe`) in every controlling position. -/
theorem pointer_arith_deref_in_condition_refused (pos : Position) (discharged : Bool) :
    evaluateCondition pos .unmodeledPointerArithDeref discharged = .unknown ∧
      (evaluateCondition pos .unmodeledPointerArithDeref discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Negative control: an unsplit custody-returning call (`if (q_alloc() != 0)`,
`if ((p = q_alloc()) != (void *)1)`) is refused fail-closed (`Unknown`, never
`Safe`) in every controlling position. -/
theorem unsplit_custody_call_in_condition_refused (pos : Position) (discharged : Bool) :
    evaluateCondition pos .unsplitCustodyCall discharged = .unknown ∧
      (evaluateCondition pos .unsplitCustodyCall discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Negative control: any other unmodeled leaf is refused fail-closed
(`Unknown`, never `Safe`) in every controlling position. -/
theorem unmodeled_other_leaf_refused (pos : Position) (discharged : Bool) :
    evaluateCondition pos .unmodeledOther discharged = .unknown ∧
      (evaluateCondition pos .unmodeledOther discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Side-effectful acquisition split (`if ((p = q_alloc()) != 0) { }`) without
discharging the acquired obligation produces `Unsafe` (never `Safe`) for every
non-`switch` controlling position. -/
theorem split_acquisition_with_leak_is_unsafe (pos : Position) (hNotSwitch : pos ≠ .switch) :
    evaluateCondition pos .splitAcquisition false = .unsafe_ ∧
      (evaluateCondition pos .splitAcquisition false).isSafe = false := by
  cases pos <;> simp_all [evaluateCondition, olderRoutes, desugarRoute, Verdict.isSafe]

/-- A split acquisition in a `switch` controlling expression is refused
fail-closed (`Unknown`, never `Safe`) because `switch` requires a `NoOp`
decision. -/
theorem split_acquisition_in_switch_refused (discharged : Bool) :
    evaluateCondition .switch .splitAcquisition discharged = .unknown ∧
      (evaluateCondition .switch .splitAcquisition discharged).isSafe = false := by
  simp [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute, Verdict.isSafe]

/-- Positive control for split acquisition: when the acquired obligation is
discharged on a non-`switch` position, the verdict is `Safe`. -/
theorem split_acquisition_discharged_non_switch_safe (pos : Position) (hNotSwitch : pos ≠ .switch) :
    evaluateCondition pos .splitAcquisition true = .safe := by
  cases pos <;> simp_all [evaluateCondition, olderRoutes, desugarRoute]

/-- Positive control: a clean contracted borrowed call in a controlling
expression (`if (r_borrow_code(p) != 0)`) certifies `Safe`. -/
theorem contracted_borrowed_call_certifies_safe (pos : Position) (discharged : Bool) :
    evaluateCondition pos .contractedBorrowedCall discharged = .safe := by
  simp [evaluateCondition, olderRoutes]

/-- Positive control: a plain null test (`if (p != 0)`) certifies `Safe`. -/
theorem null_test_certifies_safe (pos : Position) (discharged : Bool) :
    evaluateCondition pos .nullTest discharged = .safe := by
  simp [evaluateCondition, olderRoutes]

/-- Exhaustive safety characterization: `evaluateCondition` returns `.safe`
only for an explicitly admitted leaf (`nullTest`, `contractedBorrowedCall`, or
a non-`switch` `splitAcquisition` with all obligations discharged). Every other
leaf is strictly non-`Safe`. -/
theorem safe_only_for_admitted_leaves (pos : Position) (leaf : ConditionLeaf)
    (discharged : Bool) (hSafe : evaluateCondition pos leaf discharged = .safe) :
    leaf = .nullTest ∨
    leaf = .contractedBorrowedCall ∨
    (leaf = .splitAcquisition ∧ pos ≠ .switch ∧ discharged = true) := by
  cases leaf <;> cases pos <;> cases discharged <;>
    simp_all [evaluateCondition, olderRoutes, desugarRoute, elaboratorRoute]

/-- Alignment with `QCore.ConditionAcquisition`: an unsplit custody result
keeps its `custodyResult` refusal at the single call-instantiation point. -/
theorem alignment_with_condition_acquisition_unsplit_refused
    (s : QCore.CallInstantiation.Standing) (hs : s ≠ .recursive)
    (bound : Bool) (t : QCore.ConditionAcquisition.Test)
    (h : bound = false ∨ t = .none) (identity : Bool) :
    QCore.CallInstantiation.accept s .owned identity
        (QCore.ConditionAcquisition.leafUse bound t) = .custodyResult ∧
      QCore.CallInstantiation.accept s .reallocated identity
        (QCore.ConditionAcquisition.leafUse bound t) = .custodyResult :=
  QCore.ConditionAcquisition.an_unsplit_custody_result_keeps_its_refusal s hs bound t h identity

/-- Alignment with `QCore.ConditionAcquisition`: `leafRoute` admits only listed
leaf shapes and refuses every unlisted combination. -/
theorem alignment_with_condition_acquisition_leaf_route
    (f : QCore.ConditionAcquisition.LeafFeatures) :
    (QCore.ConditionAcquisition.leafRoute f = .calls ↔
        f.call = true ∧ f.callInTypeOperand = false ∧ f.increment = false ∧
          f.connective = false) ∧
      (QCore.ConditionAcquisition.leafRoute f = .callFree ↔
        f.call = false ∧ f.callInTypeOperand = false) :=
  QCore.ConditionAcquisition.only_listed_leaves_are_admitted f

end QCore.UnconsultedConditionLeaves
