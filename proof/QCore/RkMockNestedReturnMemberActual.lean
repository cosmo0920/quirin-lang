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

import QCore.CallArgumentAccess
import QCore.ReturnCallCustody

/-!
# Borrowed member-path actual inside a nested whole-call `return`
(card `RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL`)

Models the extension to rule 10y's return consumer
(`crates/qcore-c-gateway/src/legacy_nested_call.rs`,
`return_refusal_mode` and `Parser::nested_call_return`):

When a nested whole-call `return` such as
`return outer(inner(mcluster->ops, rko, -1));` carries a member-path actual
inside a nested call, the lexical indirect-access gate refuses the synthetic
assignment first (`GATE_REFUSAL`) before the nested-call classifier runs.

Consulting `nested_call_return` after `GATE_REFUSAL` in **whole-call-only**
mode (`ReturnRefusalMode.wholeCallOnly`) lets rule 10y decompose a nested
whole-call return inside-out and instantiate each call through rule 10u
(`Parser::instantiate_call`), which applies rule W44
(`QCore.CallArgumentAccess`) to the inner call:

* **Whole-call-only gate restriction.** A prior `GATE_REFUSAL` is permitted
  only for a nested whole-call return (`ReturnShape.wholeCall`), never for
  rule 10y's scalar `read_data` branch (`ReturnShape.scalarData`). Non-nested
  returns and cast-call returns that rule 12i deliberately refused (such as
  `return (unsigned)h(s->um, 1);`) keep their refusal byte for byte
  (`gate_refusal_never_admits_scalar_data_return`,
  `non_nested_gate_refusal_keeps_refusal`).
* **Base read obligation before the inner call.** Every base dereferenced by a
  used `Borrowed` member-path actual (`mcluster`) carries W44's typed read and
  second obligation before the inner call, which precedes the outer call and
  the return exit
  (`admitted_lowering_runs_reads_before_inner_before_outer_before_exit`,
  `released_base_is_refused_and_accused_before_inner_call`,
  `null_base_is_refused_before_inner_call`).
* **Fail-closed controls.** Other return refusals
  (`other_refusal_never_consults_nested_return`), uncontracted outer or inner
  callees (`uncontracted_outer_keeps_refusal`,
  `uncontracted_inner_keeps_refusal`), union or unrecognised member actuals
  (`w44_refused_inner_actual_keeps_refusal`), custody-taking formals
  (`custody_formal_is_never_used_in_inner_call`), and reallocated outer results
  (`reallocated_outer_result_keeps_refusal`) all keep the refusal.

## What this is not

A model of Clang AST extraction or the flow checker's full abstract state.
Faithful token/AST extraction and Rust correspondence remain trust boundary 28.
-/

namespace QCore.RkMockNestedReturnMemberActual

open QCore.CallArgumentAccess (Actual Diagnostic Facts Instr Position Statement lower
  readDiagnostics)
open QCore.IndirectScalarAccess (Binding Flags accuses resolves)
open QCore.ReturnCallCustody (ResultMode escapesOnlyFreshCustody)

/-- The prior refusal attached to a `Statement::Return`'s `returned_evaluation`. -/
inductive ReturnRefusal where
  | nestedRefusal
  | gateRefusal
  | otherRefusal
  deriving DecidableEq, Repr

/-- `legacy_nested_call::ReturnRefusalMode`: which lowering branches of
`lower_nested_return` a prior return refusal may enter. -/
inductive ReturnRefusalMode where
  | nestedOrData
  | wholeCallOnly
  deriving DecidableEq, Repr

/-- `legacy_nested_call::return_refusal_mode`. -/
def returnRefusalMode : ReturnRefusal → Option ReturnRefusalMode
  | .nestedRefusal => some .nestedOrData
  | .gateRefusal => some .wholeCallOnly
  | .otherRefusal => none

/-- The syntactic shape of the return expression seen by `lower_nested_return`. -/
inductive ReturnShape where
  /-- A bare whole-call return `return outer(...);` (`through(node)` with
  `start == 0 && end == expression.len()`). -/
  | wholeCall
  /-- Any other scalar expression holding calls (`read_data`, e.g.
  `return (unsigned)h(s->um, 1);` or `return f(p->m) + 1;`). -/
  | scalarData
  deriving DecidableEq, Repr

/-- Whether `refusal` permits rule 10y to lower `shape`. -/
def returnRefusalPermitsShape (refusal : ReturnRefusal) (shape : ReturnShape) : Bool :=
  match returnRefusalMode refusal, shape with
  | some .nestedOrData, _ => true
  | some .wholeCallOnly, .wholeCall => true
  | some .wholeCallOnly, .scalarData => false
  | none, _ => false

/-- The decision inputs for a nested return `return outer(inner(actuals));`. -/
structure NestedReturn where
  refusal : ReturnRefusal
  shape : ReturnShape
  /-- Whether the outer call actually holds a nested call (`!NotNested`). -/
  isNested : Bool
  /-- Whether the outer callee has a contract in force. -/
  outerContracted : Bool
  /-- Whether the inner callee has a contract in force. -/
  innerContracted : Bool
  /-- Rule W44's statement decision for the inner call when instantiated by
  rule 10u (`Parser::instantiate_call`). -/
  innerStmt : Statement
  /-- The outer callee's return mode. -/
  outerResult : ResultMode
  deriving DecidableEq, Repr

/-- Whether rule 10y admits the nested whole-call return. -/
def admitted (r : NestedReturn) : Bool :=
  returnRefusalPermitsShape r.refusal r.shape &&
    r.isNested &&
    r.outerContracted &&
    r.innerContracted &&
    r.innerStmt.admitted &&
    escapesOnlyFreshCustody r.outerResult

/-- One lowered step of the nested return. -/
inductive Node where
  | innerInstr (i : Instr)
  | outerCall
  | returnExit
  | refusal
  deriving DecidableEq, Repr

/-- The lowered instruction sequence: when admitted, W44's inner lowering
(typed base read, second obligation, inner call), then the outer call, then the
return exit; otherwise the original refusal is kept unchanged. -/
def lowerReturn (r : NestedReturn) : List Node :=
  if admitted r then
    (lower r.innerStmt).map Node.innerInstr ++ [.outerCall, .returnExit]
  else
    [.refusal]

/-! ## Fail-closed theorems -/

/-- A prior `GATE_REFUSAL` never enters the scalar `read_data` branch, so
cast-call and scalar-expression returns refused by rule 12i keep their refusal. -/
theorem gate_refusal_never_admits_scalar_data_return (r : NestedReturn)
    (href : r.refusal = .gateRefusal) (hshape : r.shape = .scalarData) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, returnRefusalPermitsShape, returnRefusalMode, href, hshape]

/-- Any refusal other than nested-call or gate refusal is never consulted. -/
theorem other_refusal_never_consults_nested_return (r : NestedReturn)
    (h : r.refusal = .otherRefusal) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, returnRefusalPermitsShape, returnRefusalMode, h]

/-- A non-nested return refused by the gate keeps the refusal (never bypasses
rule 12i). -/
theorem non_nested_gate_refusal_keeps_refusal (r : NestedReturn)
    (h : r.isNested = false) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, h]

/-- An uncontracted outer callee keeps the refusal. -/
theorem uncontracted_outer_keeps_refusal (r : NestedReturn)
    (h : r.outerContracted = false) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, h]

/-- An uncontracted inner callee keeps the refusal. -/
theorem uncontracted_inner_keeps_refusal (r : NestedReturn)
    (h : r.innerContracted = false) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, h]

/-- Any inner call refused by rule W44 (union member, custody-taking formal,
descriptor read, declined probe) keeps the refusal. -/
theorem w44_refused_inner_actual_keeps_refusal (r : NestedReturn)
    (h : r.innerStmt.admitted = false) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, h]

/-- A reallocated outer result keeps the refusal. -/
theorem reallocated_outer_result_keeps_refusal (r : NestedReturn) (param : Nat)
    (h : r.outerResult = .reallocated param) :
    lowerReturn r = [.refusal] := by
  simp [lowerReturn, admitted, escapesOnlyFreshCustody, h]

/-- No actual at a custody-taking formal (`Owned`, `Consumed`, `Released`,
`Out`, `Stored`, `Removed`) is ever used in the inner call. -/
theorem custody_formal_is_never_used_in_inner_call (r : NestedReturn) (a : Actual)
    (ha : a ∈ r.innerStmt.used) :
    a.position.takesCustody = false :=
  QCore.CallArgumentAccess.a_custody_position_is_never_used r.innerStmt a ha

/-! ## Sequencing and base-obligation soundness -/

/-- When admitted, the lowering runs W44's typed base read and second
obligation before the inner call, which precedes the outer call and the return
exit. -/
theorem admitted_lowering_runs_reads_before_inner_before_outer_before_exit
    (r : NestedReturn) (h : admitted r = true) :
    lowerReturn r =
      [ .innerInstr (.typedRead r.innerStmt.bases)
      , .innerInstr (.argumentReads r.innerStmt.names r.innerStmt.pointerBases
          r.innerStmt.pointerPlaces)
      , .innerInstr .call
      , .outerCall
      , .returnExit ] := by
  have hstmt : r.innerStmt.admitted = true := by
    simp only [admitted, Bool.and_eq_true] at h
    exact h.1.2
  simp [lowerReturn, h, lower, hstmt]

/-- Every base dereferenced by a used `Borrowed` member-path actual in the
inner call carries W44's typed read obligation before the inner call runs. -/
theorem inner_used_base_is_obligated_before_inner_call
    (r : NestedReturn) (a : Actual) (base : Nat)
    (ha : a ∈ r.innerStmt.used) (hb : base ∈ a.shape.bases) :
    base ∈ r.innerStmt.bases :=
  QCore.CallArgumentAccess.every_used_base_is_obligated r.innerStmt a base ha hb

/-- A base settled on a released identity is refused (`unknownAlias`) and
accused (`accuses = some site`) by W44's typed read before the inner call runs. -/
theorem released_base_is_refused_and_accused_before_inner_call
    (r : NestedReturn) (f : Facts) (base site : Nat) (b : Binding) (flags : Flags)
    (hb : base ∈ r.innerStmt.bases)
    (hbind : f.state.binding base = some b)
    (ht : b.targets = [site])
    (hk : b.unknown = false)
    (hstat : f.state.status site = some flags)
    (hrel : flags.released = true)
    (hunres : f.state.unresolved site = false) :
    Diagnostic.unknownAlias base ∈ readDiagnostics f r.innerStmt ∧
      accuses f.state base = some site :=
  QCore.CallArgumentAccess.a_released_base_refuses_and_is_accused
    f r.innerStmt base site b flags hb hbind ht hk hstat hrel hunres

/-- A base whose binding may be NULL is refused (`unknownAlias`) by W44's typed
read before the inner call runs. -/
theorem null_base_is_refused_before_inner_call
    (r : NestedReturn) (f : Facts) (base : Nat) (b : Binding)
    (hb : base ∈ r.innerStmt.bases)
    (hbind : f.state.binding base = some b)
    (hnull : b.mayBeNull = true) :
    Diagnostic.unknownAlias base ∈ readDiagnostics f r.innerStmt := by
  have hres : resolves f.state base = false := by
    simp [resolves, hbind, hnull]
  simp [readDiagnostics, hb, hres]

end QCore.RkMockNestedReturnMemberActual
