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
# Lexical-gate non-access fail-closed boundary (card W46-LEXICAL-GATE-NON-ACCESS)

Formalizes the fail-closed conformance boundary between the lexical statement
classifier (`crates/qcore-c-gateway/src/legacy_classify.rs`), the opaque
statement boundary gate (`crates/qcore-c-gateway/src/call_exits.rs`,
`legacy_call_exits.rs`), the lexical scalar reader
(`crates/qcore-c-gateway/src/typed_field_access.rs`), and the Clang-typed
access-path reader (`crates/qcore-c-gateway/src/typed_access_path.rs`,
`legacy_c.rs::typed_plan_instruction`):

* Statements carrying no typed memory access that the boundary or lexical gate
  refuses — inline assembly (`__asm__ volatile("")`), GNU label-address
  (`void *t = &&done;`), opaque pointer-to-integer arithmetic
  (`void *q = (void *)((__SIZE_TYPE__)p ^ 1);`), braced statement expressions
  / compound literals (`({ int x = 1; x; })`), and any other unmodeled
  non-access construct — stay refused fail-closed (`Verdict.unknown`, never
  `Verdict.safe`) and are never misclassified as neutral `NoOp` by
  `typed_path_statement` or `typed_field_access`.
* `typed_plan_instruction` lowers a zero-access `StatementPlan` to `NoOp` or
  `ForgetScalar` ONLY when the Clang-typed AST reader positively admitted the
  whole statement (`admitted = true`, `pointerStore = false`); an unmodeled
  AST node (`AsmStmt`, `AddrLabelExpr`, `StmtExpr`, `IntegralToPointer`, etc.)
  returns `none` and preserves the `Unknown` refusal.
* Positive controls — clean typed scalar member writes (`s->a = 1;`) and clean
  local scalar arithmetic (`int x = a + b;`) — lower to their exact modeled
  instructions (`indirectScalarAccess` / `forgetScalar`) and certify
  `Verdict.safe`.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain stated
review premises (trust boundary 28).
-/

namespace QCore.LexicalGateNonAccess

/-- Four-value verdict slice relevant to this boundary (`Safe` vs fail-closed
`Unknown`; no route in this boundary fabricates `Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
deriving DecidableEq, Repr

/-- Statement classes exercised at the lexical-gate non-access boundary. -/
inductive StmtKind where
  | inlineAsm
  | labelAddress
  | opaquePtrIntArith
  | bracedStmtExpr
  | typedScalarMemberWrite
  | localScalarArith
  | unmodeledNonAccess
deriving DecidableEq, Repr

/-- Predicate identifying the opaque non-access statements that carry no typed
access yet must stay refused fail-closed. -/
def isOpaqueNonAccess : StmtKind → Bool
  | .inlineAsm => true
  | .labelAddress => true
  | .opaquePtrIntArith => true
  | .bracedStmtExpr => true
  | .unmodeledNonAccess => true
  | .typedScalarMemberWrite => false
  | .localScalarArith => false

/-- Named opaque statement boundaries intercepted before `classify_simple` by
`call_exits::statement_boundary` (`legacy_call_exits.rs`). -/
inductive StatementBoundary where
  | inlineAssembly
  | labelAddress
deriving DecidableEq, Repr

/-- Models `call_exits::statement_boundary`. -/
def statementBoundary : StmtKind → Option StatementBoundary
  | .inlineAsm => some .inlineAssembly
  | .labelAddress => some .labelAddress
  | _ => none

/-- Models `legacy_token_shapes::contains_braces`. -/
def containsBraces : StmtKind → Bool
  | .bracedStmtExpr => true
  | _ => false

/-- Refusal descriptions produced by `classify_simple_base`, distinguishing
those listed in `TYPED_SCALAR_CONSULTED` from non-consulted refusals. -/
inductive RefusalDesc where
  | indirectAccess
  | unsupportedAssignment
  | unrecognizedDestination
  | unmodeledIncrement
  | bracedNotModeled
  | boundaryOpaque
deriving DecidableEq, Repr

/-- Models `TYPED_SCALAR_CONSULTED.contains(&description)` in
`legacy_token_shapes.rs` / `legacy_classify.rs`. -/
def inTypedScalarConsulted : RefusalDesc → Bool
  | .indirectAccess => true
  | .unsupportedAssignment => true
  | .unrecognizedDestination => true
  | .unmodeledIncrement => true
  | .bracedNotModeled => false
  | .boundaryOpaque => false

/-- Lowered instruction produced by the statement classifier, corresponding to
the relevant variants of `LegacyInstruction`. -/
inductive LoweredInstruction where
  | unknown (desc : RefusalDesc)
  | indirectScalarAccess
  | forgetScalar
  | noOp
deriving DecidableEq, Repr

/-- Models `classify_simple_base` in `legacy_classify.rs`. -/
def classifySimpleBase : StmtKind → LoweredInstruction
  | .inlineAsm => .unknown .boundaryOpaque
  | .labelAddress => .unknown .unsupportedAssignment
  | .opaquePtrIntArith => .unknown .unsupportedAssignment
  | .bracedStmtExpr => .unknown .bracedNotModeled
  | .typedScalarMemberWrite => .indirectScalarAccess
  | .localScalarArith => .forgetScalar
  | .unmodeledNonAccess => .unknown .indirectAccess

/-- Models `typed_field_access::typed_scalar_statement_tokens`: positively
admits only typed scalar statements without braces or opaque constructs. -/
def typedScalarStatement (s : StmtKind) : Option LoweredInstruction :=
  if containsBraces s then
    none
  else
    match s with
    | .typedScalarMemberWrite => some .indirectScalarAccess
    | _ => none

/-- Abstract `StatementPlan` returned by `typed_access_path::Reader::statement`.
`admitted = false` corresponds to `Reader::statement` returning `None`. -/
structure TypedPathPlan where
  admitted : Bool
  accesses : Nat
  hasPointerStore : Bool
  hasScalarDest : Bool
deriving DecidableEq, Repr

/-- Models `typed_access_path::Reader::statement` (closed AST whitelist).
Every opaque non-access node (`AsmStmt`, `AddrLabelExpr`, `StmtExpr`,
`IntegralToPointer` cast, etc.) hits the `_ => None` arm (`admitted = false`). -/
def typedPathPlan : StmtKind → TypedPathPlan
  | .typedScalarMemberWrite =>
      { admitted := true, accesses := 1, hasPointerStore := false, hasScalarDest := false }
  | .localScalarArith =>
      { admitted := true, accesses := 0, hasPointerStore := false, hasScalarDest := true }
  | .inlineAsm =>
      { admitted := false, accesses := 0, hasPointerStore := false, hasScalarDest := false }
  | .labelAddress =>
      { admitted := false, accesses := 0, hasPointerStore := false, hasScalarDest := false }
  | .opaquePtrIntArith =>
      { admitted := false, accesses := 0, hasPointerStore := false, hasScalarDest := false }
  | .bracedStmtExpr =>
      { admitted := false, accesses := 0, hasPointerStore := false, hasScalarDest := false }
  | .unmodeledNonAccess =>
      { admitted := false, accesses := 0, hasPointerStore := false, hasScalarDest := false }

/-- Models `legacy_c.rs::typed_plan_instruction`. A zero-access plan lowers to
`NoOp` or `ForgetScalar` ONLY when `admitted = true` and `hasPointerStore = false`. -/
def typedPlanInstruction (plan : TypedPathPlan) : Option LoweredInstruction :=
  if !plan.admitted then
    none
  else if plan.accesses == 0 then
    if plan.hasPointerStore then
      none
    else if plan.hasScalarDest then
      some .forgetScalar
    else
      some .noOp
  else
    some .indirectScalarAccess

/-- Models `legacy_c.rs::typed_path_statement`. -/
def typedPathStatement (s : StmtKind) : Option LoweredInstruction :=
  typedPlanInstruction (typedPathPlan s)

/-- Models the complete statement pipeline:
1. `call_exit_boundary` (`call_exits::statement_boundary`) first,
2. `classify_simple_base`,
3. if refused with a `TYPED_SCALAR_CONSULTED` description and `!containsBraces`,
   consult `typed_scalar_statement_tokens` then `typed_path_statement`. -/
def classifyStatement (s : StmtKind) : LoweredInstruction :=
  match statementBoundary s with
  | some _ => .unknown .boundaryOpaque
  | none =>
      let base := classifySimpleBase s
      match base with
      | .unknown desc =>
          if !inTypedScalarConsulted desc || containsBraces s then
            base
          else
            match typedScalarStatement s with
            | some instr => instr
            | none =>
                match typedPathStatement s with
                | some instr => instr
                | none => base
      | admitted => admitted

/-- Verdict of a function body containing a single statement `s`. -/
def verdictOf (s : StmtKind) : Verdict :=
  match classifyStatement s with
  | .unknown _ => .unknown
  | .indirectScalarAccess | .forgetScalar | .noOp => .safe

-- ---------------------------------------------------------------------------
-- Fail-closed boundary theorems
-- ---------------------------------------------------------------------------

/-- `inlineAsm` and `labelAddress` are intercepted by `statementBoundary`
before the lexical classifier and always lower to `unknown` (`Verdict.unknown`). -/
theorem boundary_gate_refuses_asm_and_label :
    statementBoundary .inlineAsm = some .inlineAssembly ∧
    statementBoundary .labelAddress = some .labelAddress ∧
    classifyStatement .inlineAsm = .unknown .boundaryOpaque ∧
    classifyStatement .labelAddress = .unknown .boundaryOpaque ∧
    verdictOf .inlineAsm = .unknown ∧
    verdictOf .labelAddress = .unknown := by
  decide

/-- Braced statement expressions / compound literals are refused at every gate:
`containsBraces = true`, refusal description is not in `TYPED_SCALAR_CONSULTED`,
`typedScalarStatement = none`, and `typedPathStatement = none`. -/
theorem braced_expr_blocked_at_every_gate :
    containsBraces .bracedStmtExpr = true ∧
    inTypedScalarConsulted .bracedNotModeled = false ∧
    typedScalarStatement .bracedStmtExpr = none ∧
    typedPathStatement .bracedStmtExpr = none ∧
    classifyStatement .bracedStmtExpr = .unknown .bracedNotModeled ∧
    verdictOf .bracedStmtExpr = .unknown := by
  decide

/-- Opaque pointer-to-integer arithmetic (`(void *)((__SIZE_TYPE__)p ^ 1)`)
enters `TYPED_SCALAR_CONSULTED` via `unsupportedAssignment`, yet both
`typedScalarStatement` and `typedPathStatement` refuse it and it never lowers
to `noOp` or `forgetScalar`. -/
theorem opaque_ptr_int_arith_stays_refused :
    inTypedScalarConsulted .unsupportedAssignment = true ∧
    typedScalarStatement .opaquePtrIntArith = none ∧
    typedPathStatement .opaquePtrIntArith = none ∧
    classifyStatement .opaquePtrIntArith = .unknown .unsupportedAssignment ∧
    classifyStatement .opaquePtrIntArith ≠ .noOp ∧
    verdictOf .opaquePtrIntArith = .unknown := by
  decide

/-- Zero accesses alone never suffices to produce `NoOp`: `typedPlanInstruction`
returns `some .noOp` only when the AST reader positively admitted the statement
(`admitted = true`, `accesses = 0`, `hasPointerStore = false`,
`hasScalarDest = false`). -/
theorem typed_plan_noop_requires_positive_admission (plan : TypedPathPlan)
    (h : typedPlanInstruction plan = some .noOp) :
    plan.admitted = true ∧
    plan.accesses = 0 ∧
    plan.hasPointerStore = false ∧
    plan.hasScalarDest = false := by
  cases plan with
  | mk admitted accesses hasPointerStore hasScalarDest =>
      cases admitted <;> cases accesses <;> cases hasPointerStore <;> cases hasScalarDest <;>
        simp [typedPlanInstruction] at h ⊢

/-- Every opaque non-access statement stays refused fail-closed (`Verdict.unknown`)
and is never misclassified as neutral `NoOp` or `ForgetScalar`. -/
theorem non_access_opaque_never_noop (s : StmtKind) (h : isOpaqueNonAccess s = true) :
    (∃ d, classifyStatement s = .unknown d) ∧
    classifyStatement s ≠ .noOp ∧
    classifyStatement s ≠ .forgetScalar ∧
    verdictOf s = .unknown := by
  cases s <;> simp [isOpaqueNonAccess] at h
  · exact ⟨⟨.boundaryOpaque, rfl⟩, by decide, by decide, rfl⟩
  · exact ⟨⟨.boundaryOpaque, rfl⟩, by decide, by decide, rfl⟩
  · exact ⟨⟨.unsupportedAssignment, rfl⟩, by decide, by decide, rfl⟩
  · exact ⟨⟨.bracedNotModeled, rfl⟩, by decide, by decide, rfl⟩
  · exact ⟨⟨.indirectAccess, rfl⟩, by decide, by decide, rfl⟩

/-- Positive controls certify `Safe` with their exact modeled instructions. -/
theorem positive_controls_certify_safe :
    classifyStatement .typedScalarMemberWrite = .indirectScalarAccess ∧
    verdictOf .typedScalarMemberWrite = .safe ∧
    classifyStatement .localScalarArith = .forgetScalar ∧
    verdictOf .localScalarArith = .safe := by
  decide

/-- Soundness summary: any statement certifying `Verdict.safe` is guaranteed
not to be an opaque non-access construct. -/
theorem safe_implies_not_opaque_non_access (s : StmtKind) (h : verdictOf s = .safe) :
    isOpaqueNonAccess s = false := by
  cases s <;> simp [verdictOf, classifyStatement, statementBoundary, classifySimpleBase,
    inTypedScalarConsulted, containsBraces, typedScalarStatement, typedPathStatement,
    typedPlanInstruction, typedPathPlan] at h
  · rfl
  · rfl

end QCore.LexicalGateNonAccess
