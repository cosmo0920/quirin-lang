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
Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: truth and NULL tests of
function-pointer struct members in controlling expressions.

A function-pointer member holds a code address, never a tracked resource
custody site. Reading one solely as a truth or NULL value in a condition
(`s->cb != NULL`, `s->cb == 0`, `if (s->cb)`, `if (!s->cb)`, `if (p && p->init)`,
`s.cb != NULL`, `a->b->cb != NULL`) leaves the abstract state unchanged and
refines no custody edge, while carrying every dereferenced base's resolution
obligation (so an unchecked nullable or released base fails closed).

Everything outside a condition truth/NULL test stays refused:
- calling through the member (`s->cb(...)`, rule 11p open call),
- assigning, copying, returning, or passing `s->cb` as a value,
- `volatile` / `_Atomic` function-pointer members,
- non-NULL comparisons or arithmetic.

Lexical token extraction and Rust-to-Lean correspondence are premises (trust
boundary 28), not proved here.
-/
namespace QCore.FunctionPointerMemberTest

/-- Disjoint member classifications in `TypedAccessModel`. -/
inductive FieldClass where
  | scalar
  | borrowablePointer
  | functionPointer
  | unclassified
  deriving DecidableEq

/-- Classification of a function-pointer member declaration: unqualified
    function pointers join `functionPointer`; `volatile`/`_Atomic` or
    incomplete/union/ambiguous records stay `unclassified`. -/
def classifyFunctionPointerMember (completeRecord isUnion uniqueDef qualified : Bool) : FieldClass :=
  if completeRecord && !isUnion && uniqueDef && !qualified then
    .functionPointer
  else
    .unclassified

/-- Whether a field class is borrowable as a data value (actual, store, return). -/
def isBorrowable : FieldClass → Bool
  | .scalar => true
  | .borrowablePointer => true
  | .functionPointer => false
  | .unclassified => false

/-- Syntactic positions where a member expression can appear. -/
inductive Position where
  | condition
  | assignment
  | returnExpr
  | callArgument
  | indirectCall
  deriving DecidableEq

/-- Expression shapes for a function-pointer member read. -/
inductive TestShape where
  | truth
  | negated
  | nullEq
  | nullNe
  | other
  deriving DecidableEq

def TestShape.isTruthOrNull : TestShape → Bool
  | .truth => true
  | .negated => true
  | .nullEq => true
  | .nullNe => true
  | .other => false

/-- Pure admission predicate matching `function_pointer_member_test::admits`. -/
def admits (pos : Position) (shape : TestShape) (cls : FieldClass) : Bool :=
  (pos == .condition) && shape.isTruthOrNull && (cls == .functionPointer)

/-- Abstract base status relevant to the dereference obligation. -/
inductive BaseStatus where
  | liveNonNull
  | mayBeNull
  | released
  | unknownAlias
  deriving DecidableEq

/-- A dereferenced base resolves only when it is live and non-null. -/
def baseResolves : BaseStatus → Bool
  | .liveNonNull => true
  | .mayBeNull => false
  | .released => false
  | .unknownAlias => false

/-- Dereference obligation over all dereferenced bases of a member test. -/
def obligationHolds {Base : Type} (status : Base → BaseStatus) (bases : List Base) : Bool :=
  bases.all (fun b => baseResolves (status b))

/-- Refining `p` to non-null on the true edge of `if (p && p->cb)`. -/
def refineNonNull {Base : Type} [DecidableEq Base]
    (status : Base → BaseStatus) (p : Base) : Base → BaseStatus :=
  fun b =>
    if b = p then
      match status p with
      | .mayBeNull => .liveNonNull
      | other => other
    else
      status b

/-- The transfer of an admitted function-pointer truth/NULL test is the
    identity on the abstract state (no destination, no write frame). -/
def transfer {σ : Type} (s : σ) : σ := s

/-- Branching on a function-pointer truth/NULL test refines no custody edge. -/
def branchEdges {σ : Type} (s : σ) : List (Bool × σ) := [(true, s), (false, s)]

/-! ### Theorems -/

theorem qualified_member_is_unclassified (c u d : Bool) :
    classifyFunctionPointerMember c u d true = .unclassified := by
  simp [classifyFunctionPointerMember]

theorem union_member_is_unclassified (c d q : Bool) :
    classifyFunctionPointerMember c true d q = .unclassified := by
  simp [classifyFunctionPointerMember]

theorem incomplete_record_is_unclassified (u d q : Bool) :
    classifyFunctionPointerMember false u d q = .unclassified := by
  simp [classifyFunctionPointerMember]

theorem function_pointer_not_borrowable :
    isBorrowable .functionPointer = false := rfl

theorem admits_iff (pos : Position) (shape : TestShape) (cls : FieldClass) :
    admits pos shape cls = true ↔
      pos = .condition ∧ shape.isTruthOrNull = true ∧ cls = .functionPointer := by
  cases pos <;> cases shape <;> cases cls <;> simp [admits, TestShape.isTruthOrNull]

theorem qualified_never_admits (pos : Position) (shape : TestShape) (c u d : Bool) :
    admits pos shape (classifyFunctionPointerMember c u d true) = false := by
  rw [qualified_member_is_unclassified]
  cases pos <;> cases shape <;> rfl

theorem indirect_call_refused (shape : TestShape) (cls : FieldClass) :
    admits .indirectCall shape cls = false := by
  cases shape <;> cases cls <;> rfl

theorem assignment_refused (shape : TestShape) (cls : FieldClass) :
    admits .assignment shape cls = false := by
  cases shape <;> cases cls <;> rfl

theorem return_refused (shape : TestShape) (cls : FieldClass) :
    admits .returnExpr shape cls = false := by
  cases shape <;> cases cls <;> rfl

theorem call_argument_refused (shape : TestShape) (cls : FieldClass) :
    admits .callArgument shape cls = false := by
  cases shape <;> cases cls <;> rfl

theorem non_null_test_shape_refused (pos : Position) (cls : FieldClass) :
    admits pos .other cls = false := by
  cases pos <;> cases cls <;> rfl

theorem transfer_is_identity {σ : Type} (s : σ) : transfer s = s := rfl

theorem branch_refines_no_edge {σ : Type} (s : σ) (edge : Bool) :
    (edge, s) ∈ branchEdges s := by
  cases edge <;> simp [branchEdges]

theorem unchecked_nullable_base_fails {Base : Type}
    (status : Base → BaseStatus) (b : Base) (h : status b = .mayBeNull) :
    obligationHolds status [b] = false := by
  simp [obligationHolds, h, baseResolves]

theorem released_base_fails {Base : Type}
    (status : Base → BaseStatus) (b : Base) (h : status b = .released) :
    obligationHolds status [b] = false := by
  simp [obligationHolds, h, baseResolves]

theorem short_circuit_and_discharges_nullable_base {Base : Type} [DecidableEq Base]
    (status : Base → BaseStatus) (p : Base) (h : status p = .mayBeNull) :
    obligationHolds (refineNonNull status p) [p] = true := by
  simp [obligationHolds, refineNonNull, h, baseResolves]

theorem short_circuit_and_never_revives_released_base {Base : Type} [DecidableEq Base]
    (status : Base → BaseStatus) (p : Base) (h : status p = .released) :
    obligationHolds (refineNonNull status p) [p] = false := by
  simp [obligationHolds, refineNonNull, h, baseResolves]

theorem dot_access_has_no_base_obligation {Base : Type} (status : Base → BaseStatus) :
    obligationHolds status ([] : List Base) = true := rfl

end QCore.FunctionPointerMemberTest
