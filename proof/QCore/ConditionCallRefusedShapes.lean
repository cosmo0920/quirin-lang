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
# Refused call-bearing condition shapes (card `W44-CONDITION-CALL-REFUSED-SHAPES`)

Formalizes the fail-closed conformance boundary for
`W44-CONDITION-CALL-REFUSED-SHAPES`: out-of-projection call-bearing controlling
expressions stay refused fail-closed (`Unknown`, never `Safe`), while a clean
direct call to a contracted function in a controlling expression is admitted
and certifies `Safe`.

Covered refused shapes:
1. **Indirect call through a member or expression** (`f->cb(x)`, `s.cb(x)`,
   `(*fp)(x)`, `fns[i](x)`), even when the member identifier coincides with a
   contracted function name (`Refusal.indirectCallee`).
2. **GNU statement expression with a call in a condition**
   (`if (({ int r = f(x); r; }))`), regardless of whether the inner callee is
   uncontracted or contracted (`Refusal.braces`).
3. **Unsequenced increment or decrement beside a call in one condition leaf**
   (`if (f(x) + i++)`, `if (f(x) == ++i)`) (`Refusal.incrementBesideCall`),
   plus nested connectives beside a call (`Refusal.connectiveBesideCall`) and
   calls inside unevaluated type-operator operands (`Refusal.callInTypeOperand`).
4. **Withdrawn, shadowed, function-pointer-formal, or uncontracted callee**
   in a condition (`Refusal.callRefusedWithdrawn`, `Refusal.callRefusedShadowed`,
   `Refusal.callRefusedFpFormal`, `Refusal.callRefusedUncontracted`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`
  (`condition_plan_unguarded`, `leaf_plan`, `call_bearing_leaf_plan`,
  `top_level_calls`, `Refusal`)
* `crates/qcore-c-gateway/src/condition_acquisition.rs`
  (`LeafFeatures`, `leaf_route`, `Refusal::IncrementBesideCall`,
  `Refusal::ConnectiveBesideCall`, `Refusal::CallInTypeOperand`)
* `crates/qcore-c-gateway/src/legacy_condition_call.rs`
  (`unconditional_call_token_span`)
* `crates/qcore-c-gateway/src/called_function_pointer_formal.rs`
  (interception of function-pointer formals before contract lookup)
-/

namespace QCore.ConditionCallRefusedShapes

/-! ## 1. Controlling-expression positions, callee standing, and call shapes -/

/-- Controlling-expression positions governed by the condition-call gateway. -/
inductive ConditionPosition where
  | ifBranch
  | whileLoop
  | forLoop
  | doWhile
  | switchExpr
  deriving DecidableEq, Repr

/-- Resolution standing of a syntactic identifier callee in a condition leaf. -/
inductive CalleeStanding where
  /-- Direct external contracted function, not shadowed and not withdrawn. -/
  | contractedDirect
  /-- Contract was withdrawn (e.g. review hold / pin hold / withdrawal). -/
  | withdrawnContract
  /-- Identifier is shadowed by a local declaration or parameter. -/
  | shadowedByLocalOrFormal
  /-- Identifier names a function-pointer formal parameter `R (*fp)(A)`. -/
  | functionPointerFormal
  /-- No contract in force for the identifier. -/
  | uncontracted
  deriving DecidableEq, Repr

/-- Call-bearing condition leaf shapes classified by the condition-call gateway. -/
inductive ConditionCallShape where
  /-- Direct identifier call `f(...)`, with flags for unsequenced increment
      (`++`/`--`) or nested connective (`&&`/`||`/`?:`) in the same leaf. -/
  | directCall
      (standing : CalleeStanding)
      (hasIncrement : Bool)
      (hasNestedConnective : Bool)
  /-- Indirect call through a struct/union member (`f->cb(x)` or `s.cb(x)`),
      tagged with the member identifier. -/
  | indirectMemberCall (memberId : Nat)
  /-- Indirect call through an expression (`(*fp)(x)`, `fns[i](x)`, `get_fn()(x)`). -/
  | indirectExprCall
  /-- GNU statement expression containing a call (`({ int r = f(x); r; })`). -/
  | gnuStmtExprWithCall (innerStanding : CalleeStanding)
  /-- Call inside an unevaluated type-operator operand (`sizeof(f(x))`). -/
  | callInTypeOperand
  deriving DecidableEq, Repr

/-- Refusal reason mirroring `legacy_condition_desugar::Refusal` and
    `condition_acquisition::Refusal`. -/
inductive RefusalReason where
  | braces
  | indirectCallee
  | incrementBesideCall
  | connectiveBesideCall
  | callInTypeOperand
  | callRefusedWithdrawn
  | callRefusedShadowed
  | callRefusedFpFormal
  | callRefusedUncontracted
  deriving DecidableEq, Repr

/-- Admission decision for one call-bearing condition leaf. -/
inductive ClassificationDecision where
  | admitted
  | refused (reason : RefusalReason)
  deriving DecidableEq, Repr

/-- Classify a call-bearing condition leaf fail-closed.

    Mirrors the ordered guards in `legacy_condition_desugar.rs`:
    1. Braces / GNU statement expressions refuse with `.braces`.
    2. Calls in type-operator operands refuse with `.callInTypeOperand`.
    3. Indirect member or expression callees refuse with `.indirectCallee`.
    4. Unsequenced increments beside a call refuse with `.incrementBesideCall`.
    5. Nested connectives beside a call refuse with `.connectiveBesideCall`.
    6. Only a direct contracted, unshadowed, non-withdrawn callee admits. -/
def classifyConditionCall : ConditionCallShape → ClassificationDecision
  | .gnuStmtExprWithCall _ => .refused .braces
  | .callInTypeOperand => .refused .callInTypeOperand
  | .indirectMemberCall _ => .refused .indirectCallee
  | .indirectExprCall => .refused .indirectCallee
  | .directCall _ true _ => .refused .incrementBesideCall
  | .directCall _ false true => .refused .connectiveBesideCall
  | .directCall .contractedDirect false false => .admitted
  | .directCall .withdrawnContract false false => .refused .callRefusedWithdrawn
  | .directCall .shadowedByLocalOrFormal false false => .refused .callRefusedShadowed
  | .directCall .functionPointerFormal false false => .refused .callRefusedFpFormal
  | .directCall .uncontracted false false => .refused .callRefusedUncontracted

/-! ## 2. Classification boundary theorems -/

/-- Indirect member calls (`f->cb(x)` / `s.cb(x)`) always refuse with
    `.indirectCallee`, regardless of the member name. -/
theorem indirect_member_call_refused (memberId : Nat) :
    classifyConditionCall (.indirectMemberCall memberId) = .refused .indirectCallee := rfl

/-- Indirect expression calls (`(*fp)(x)`, `fns[i](x)`) always refuse with
    `.indirectCallee`. -/
theorem indirect_expr_call_refused :
    classifyConditionCall .indirectExprCall = .refused .indirectCallee := rfl

/-- GNU statement expressions with a call in a condition always refuse with
    `.braces`, regardless of the inner callee's contract standing. -/
theorem gnu_stmt_expr_with_call_refused (standing : CalleeStanding) :
    classifyConditionCall (.gnuStmtExprWithCall standing) = .refused .braces := rfl

/-- An unsequenced increment or decrement beside a call in one condition leaf
    always refuses with `.incrementBesideCall`, even for a contracted direct
    callee. -/
theorem increment_beside_call_refused (standing : CalleeStanding) (hasConnective : Bool) :
    classifyConditionCall (.directCall standing true hasConnective) =
      .refused .incrementBesideCall := rfl

/-- A nested connective beside a call in one condition leaf refuses with
    `.connectiveBesideCall`. -/
theorem nested_connective_beside_call_refused (standing : CalleeStanding) :
    classifyConditionCall (.directCall standing false true) =
      .refused .connectiveBesideCall := rfl

/-- A call inside an unevaluated type-operator operand refuses with
    `.callInTypeOperand`. -/
theorem call_in_type_operand_refused :
    classifyConditionCall .callInTypeOperand = .refused .callInTypeOperand := rfl

/-- A withdrawn contract callee in a condition refuses fail-closed. -/
theorem withdrawn_callee_in_condition_refused :
    classifyConditionCall (.directCall .withdrawnContract false false) =
      .refused .callRefusedWithdrawn := rfl

/-- A shadowed callee in a condition refuses fail-closed. -/
theorem shadowed_callee_in_condition_refused :
    classifyConditionCall (.directCall .shadowedByLocalOrFormal false false) =
      .refused .callRefusedShadowed := rfl

/-- A call through a function-pointer formal in a condition refuses fail-closed. -/
theorem fp_formal_callee_in_condition_refused :
    classifyConditionCall (.directCall .functionPointerFormal false false) =
      .refused .callRefusedFpFormal := rfl

/-- An uncontracted callee in a condition refuses fail-closed. -/
theorem uncontracted_callee_in_condition_refused :
    classifyConditionCall (.directCall .uncontracted false false) =
      .refused .callRefusedUncontracted := rfl

/-- Exact admission characterization: a call-bearing condition leaf is admitted
    if and only if it is a direct contracted call with no increment and no
    nested connective in the same leaf. -/
theorem admitted_iff_clean_direct_contracted (shape : ConditionCallShape) :
    classifyConditionCall shape = .admitted ↔
      shape = .directCall .contractedDirect false false := by
  cases shape with
  | gnuStmtExprWithCall s => simp [classifyConditionCall]
  | callInTypeOperand => simp [classifyConditionCall]
  | indirectMemberCall m => simp [classifyConditionCall]
  | indirectExprCall => simp [classifyConditionCall]
  | directCall standing inc conn =>
      cases standing <;> cases inc <;> cases conn <;> simp [classifyConditionCall]

/-! ## 3. Four-valued verdict lattice (`Safe < Pending < Unknown < Unsafe`) -/

/-- Four-valued verdict lattice (`§L21.2`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Lattice join for `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_unknown_left (v : Verdict) (h : v ≠ .unsafeVerdict) :
    joinVerdict .unknown v = .unknown := by
  cases v <;> simp_all [joinVerdict]

theorem joinVerdict_unknown_right (v : Verdict) (h : v ≠ .unsafeVerdict) :
    joinVerdict v .unknown = .unknown := by
  cases v <;> simp_all [joinVerdict]

theorem joinVerdict_never_safe_of_unknown_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_safe_safe :
    joinVerdict .safe .safe = .safe := rfl

/-- Map a condition-call classification decision to a four-valued verdict:
    admitted direct contracted calls discharge to `.safe`; every refusal maps
    fail-closed to `.unknown` across all controlling-expression positions. -/
def verdictOfDecision : ClassificationDecision → Verdict
  | .admitted => .safe
  | .refused _ => .unknown

/-- Evaluate a call-bearing condition shape at any controlling-expression
    position. -/
def evalConditionShape (_pos : ConditionPosition) (shape : ConditionCallShape) : Verdict :=
  verdictOfDecision (classifyConditionCall shape)

/-- Function-level verdict combining surrounding custody obligations (e.g.
    `q_alloc` / `q_free`) with the controlling expression's verdict. -/
def programVerdict
    (custodyVerdict : Verdict)
    (pos : ConditionPosition)
    (shape : ConditionCallShape) : Verdict :=
  joinVerdict custodyVerdict (evalConditionShape pos shape)

/-! ## 4. Fail-closed verdict theorems and positive controls -/

/-- Every refused condition shape yields `Verdict.unknown` (never `Safe`) at
    every controlling-expression position. -/
theorem refused_shape_yields_unknown
    (pos : ConditionPosition) (shape : ConditionCallShape) (reason : RefusalReason)
    (h : classifyConditionCall shape = .refused reason) :
    evalConditionShape pos shape = .unknown ∧ evalConditionShape pos shape ≠ .safe := by
  simp [evalConditionShape, verdictOfDecision, h]

/-- Composing any surrounding custody verdict with a refused condition shape
    never certifies `Safe`; when surrounding custody is `Safe`, the function
    verdict is `Unknown`. -/
theorem program_with_refused_condition_never_safe
    (custody : Verdict) (pos : ConditionPosition) (shape : ConditionCallShape)
    (reason : RefusalReason)
    (h : classifyConditionCall shape = .refused reason) :
    programVerdict custody pos shape ≠ .safe ∧
    (custody = .safe → programVerdict custody pos shape = .unknown) := by
  have heval : evalConditionShape pos shape = .unknown :=
    (refused_shape_yields_unknown pos shape reason h).1
  refine ⟨?_, ?_⟩
  · simp [programVerdict, heval, joinVerdict_never_safe_of_unknown_right]
  · intro hc
    simp [programVerdict, hc, heval, joinVerdict]

/-- Positive control: a plain direct contracted call in a condition certifies
    `Verdict.safe` at every controlling-expression position. -/
theorem direct_contracted_call_certifies_safe (pos : ConditionPosition) :
    evalConditionShape pos (.directCall .contractedDirect false false) = .safe := rfl

/-- Positive control: a function with `Safe` surrounding custody and a clean
    direct contracted call in its controlling expression certifies `Safe`. -/
theorem program_with_direct_contracted_condition_certifies_safe
    (pos : ConditionPosition) :
    programVerdict .safe pos (.directCall .contractedDirect false false) = .safe := rfl

/-- Concrete conformance witness checking all four refused shape families and
    the positive direct contracted call control in `if` position. -/
theorem concrete_condition_call_refused_shapes_witness :
    programVerdict .safe .ifBranch (.indirectMemberCall 42) = .unknown ∧
    programVerdict .safe .ifBranch .indirectExprCall = .unknown ∧
    programVerdict .safe .ifBranch (.gnuStmtExprWithCall .uncontracted) = .unknown ∧
    programVerdict .safe .ifBranch (.gnuStmtExprWithCall .contractedDirect) = .unknown ∧
    programVerdict .safe .ifBranch (.directCall .contractedDirect true false) = .unknown ∧
    programVerdict .safe .ifBranch (.directCall .withdrawnContract false false) = .unknown ∧
    programVerdict .safe .ifBranch (.directCall .shadowedByLocalOrFormal false false) = .unknown ∧
    programVerdict .safe .ifBranch (.directCall .functionPointerFormal false false) = .unknown ∧
    programVerdict .safe .ifBranch (.directCall .contractedDirect false false) = .safe := by
  decide

end QCore.ConditionCallRefusedShapes
