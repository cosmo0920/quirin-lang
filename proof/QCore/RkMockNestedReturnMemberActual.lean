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
`admits_return_refusal` and `Parser::nested_call_return`):

When a whole-call `return` such as
`return outer(inner(mcluster->ops, rko, -1));` contains a member-path actual
inside a nested call, the lexical indirect-access gate refuses the synthetic
assignment first (`GATE_REFUSAL`) before the nested-call classifier runs, and
W43 re-attributes that refusal onto the `return`.

Consulting `nested_call_return` after `GATE_REFUSAL` lets rule 10y decompose
the call tree inside-out and instantiate each call through rule 10u
(`Parser::instantiate_call`), which applies rule W44
(`QCore.CallArgumentAccess`) to the inner call:

* **Base read obligation before the inner call.** Every base dereferenced by a
  used `Borrowed` member-path actual (`mcluster`) carries W44's typed read and
  second obligation before the inner call, which precedes the outer call and
  the return exit
  (`admitted_lowering_runs_reads_before_inner_before_outer_before_exit`,
  `released_base_is_refused_and_accused_before_inner_call`).
* **Fail-closed controls.** Non-nested returns (`non_nested_gate_refusal_keeps_refusal`),
  other return refusals (`other_refusal_never_consults_nested_return`),
  uncontracted outer or inner callees (`uncontracted_outer_keeps_refusal`,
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
open QCore.IndirectScalarAccess (Binding Flags accuses)
open QCore.ReturnCallCustody (ResultMode escapesOnlyFreshCustody)

/-- The prior refusal attached to a `Statement::Return`'s `returned_evaluation`. -/
inductive ReturnRefusal where
  | nestedRefusal
  | gateRefusal
  | otherRefusal
  deriving DecidableEq, Repr

/-- `legacy_nested_call::admits_return_refusal`: rule 10y's return consumer is
consulted after either the nested-call refusal or the lexical gate's
indirect-access refusal. -/
def admitsReturnRefusal : ReturnRefusal → Bool
  | .nestedRefusal => true
  | .gateRefusal => true
  | .otherRefusal => false

/-- The decision inputs for a whole-call nested return
`return outer(inner(actuals));`. -/
structure NestedReturn where
  refusal : ReturnRefusal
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
  admitsReturnRefusal r.refusal &&
    r.isNested &&
    r.outerContracted &&
    r.innerContracted &&
    r.innerStmt.admitted &&
    escapesOnlyFreshCustody r.outerResult

/-- One lowered step of the nested return. -/
inductive Node where
  | innerInstr (i : Instr)
  | outerCall
  | exit (escapes : Bool)
  | refusal
  deriving DecidableEq, Repr

/-- Lowering of the nested whole-call return: W44's inner-call block (reads
then inner call), followed by the outer call and the return exit; otherwise
the original refusal stands. -/
def lowerNestedReturn (r : NestedReturn) : List Node :=
  if admitted r then
    (lower r.innerStmt).map Node.innerInstr ++ [.outerCall, .exit true]
  else
    [.refusal]

theorem gate_refusal_consults_nested_return :
    admitsReturnRefusal .gateRefusal = true := rfl

theorem nested_refusal_consults_nested_return :
    admitsReturnRefusal .nestedRefusal = true := rfl

theorem other_refusal_never_consults_nested_return :
    admitsReturnRefusal .otherRefusal = false := rfl

/-- An admitted nested return runs the inner call's typed base read and second
obligation first, then the inner call, then the outer call, then the exit. -/
theorem admitted_lowering_runs_reads_before_inner_before_outer_before_exit
    (r : NestedReturn) (h : admitted r = true) :
    lowerNestedReturn r =
      [ .innerInstr (.typedRead r.innerStmt.bases),
        .innerInstr (.argumentReads r.innerStmt.names r.innerStmt.pointerBases
          r.innerStmt.pointerPlaces),
        .innerInstr .call,
        .outerCall,
        .exit true ] := by
  have hs : r.innerStmt.admitted = true := by
    simp only [admitted, Bool.and_eq_true] at h
    exact h.1.2
  simp [lowerNestedReturn, h, lower, hs]

/-- A non-nested return refused by the lexical gate keeps its refusal. -/
theorem non_nested_gate_refusal_keeps_refusal (r : NestedReturn)
    (h : r.isNested = false) :
    lowerNestedReturn r = [.refusal] := by
  simp [lowerNestedReturn, admitted, h]

/-- Any refusal other than nested/gate keeps its refusal. -/
theorem other_refusal_keeps_refusal (r : NestedReturn)
    (h : r.refusal = .otherRefusal) :
    lowerNestedReturn r = [.refusal] := by
  simp [lowerNestedReturn, admitted, admitsReturnRefusal, h]

/-- An uncontracted outer callee keeps its refusal. -/
theorem uncontracted_outer_keeps_refusal (r : NestedReturn)
    (h : r.outerContracted = false) :
    lowerNestedReturn r = [.refusal] := by
  simp [lowerNestedReturn, admitted, h]

/-- An uncontracted inner callee keeps its refusal. -/
theorem uncontracted_inner_keeps_refusal (r : NestedReturn)
    (h : r.innerContracted = false) :
    lowerNestedReturn r = [.refusal] := by
  simp [lowerNestedReturn, admitted, h]

/-- When W44 refuses the inner call (for example, a union member or a
custody-taking formal with no admitted actual), the nested return keeps its
refusal. -/
theorem w44_refused_inner_actual_keeps_refusal (r : NestedReturn)
    (h : r.innerStmt.admitted = false) :
    lowerNestedReturn r = [.refusal] := by
  simp [lowerNestedReturn, admitted, h]

/-- A reallocated outer result keeps its refusal. -/
theorem reallocated_outer_result_keeps_refusal (r : NestedReturn) (p : Nat)
    (h : r.outerResult = .reallocated p) :
    lowerNestedReturn r = [.refusal] := by
  simp [lowerNestedReturn, admitted, escapesOnlyFreshCustody, h]

/-- No custody-taking formal of the inner call is ever used by W44. -/
theorem custody_formal_is_never_used_in_inner_call (r : NestedReturn) (a : Actual)
    (ha : a ∈ r.innerStmt.used) :
    a.position.takesCustody = false :=
  QCore.CallArgumentAccess.a_custody_position_is_never_used r.innerStmt a ha

/-- A released base dereferenced by a used inner member-path actual
(`mcluster->ops`) is refused and accused (`use_after_release`) by the leading
typed read before the inner call runs. -/
theorem released_base_is_refused_and_accused_before_inner_call
    (f : Facts) (r : NestedReturn) (a : Actual) (base site : Nat)
    (b : Binding) (flags : Flags)
    (ha : a ∈ r.innerStmt.used)
    (hbase : base ∈ a.shape.bases)
    (hb : f.state.binding base = some b)
    (ht : b.targets = [site])
    (hk : b.unknown = false)
    (hs : f.state.status site = some flags)
    (hr : flags.released = true)
    (hu : f.state.unresolved site = false) :
    Diagnostic.unknownAlias base ∈ readDiagnostics f r.innerStmt ∧
      accuses f.state base = some site :=
  QCore.CallArgumentAccess.a_released_base_refuses_and_is_accused
    f r.innerStmt base site b flags
    (QCore.CallArgumentAccess.every_used_base_is_obligated r.innerStmt a base ha hbase)
    hb ht hk hs hr hu

/-- Concrete positive control matching `return outer(inner(mcluster->ops, rko, -1));`:
`mcluster->ops` at `Borrowed` (base `0`, place `1`), outer returning `none`. -/
def mockClusterNestedReturn : NestedReturn :=
  { refusal := .gateRefusal
    isNested := true
    outerContracted := true
    innerContracted := true
    innerStmt :=
      { gateRefused := true
        readsDescriptor := false
        contracted := true
        actuals :=
          [ { position := .borrowed
              access := true
              shape := .pointer (some 0) (some 1)
              names := [0] } ]
        probeIsCall := true }
    outerResult := .none }

theorem mock_cluster_nested_return_is_admitted :
    admitted mockClusterNestedReturn = true := rfl

theorem mock_cluster_nested_return_reads_base_before_calls :
    lowerNestedReturn mockClusterNestedReturn =
      [ .innerInstr (.typedRead [0]),
        .innerInstr (.argumentReads [0] [0] [1]),
        .innerInstr .call,
        .outerCall,
        .exit true ] := rfl

end QCore.RkMockNestedReturnMemberActual
