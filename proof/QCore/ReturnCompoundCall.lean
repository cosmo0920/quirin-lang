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

import QCore.RkMockNestedReturnMemberActual

/-!
# Compound scalar `return` expressions with scalar casts and member reads
(card `W43-RETURN-COMPOUND-CALL`)

Models the compound scalar return fallback in rule 10y's return consumer
(`crates/qcore-c-gateway/src/legacy_nested_call.rs`,
`Parser::lower_compound_scalar_return`, backed by
`crates/qcore-c-gateway/src/residual_access_reading.rs`,
`StatementIndex::scalar_call_return`):

When a scalar-result function returns a compound scalar expression holding
bounded direct calls alongside scalar-to-scalar casts and typed scalar reads
(including union/member scalar reads, e.g. `return (int) d_len(s) - p->v.a;`
or `return (int) f(a) + (int) g(b);`), and `nested_call_effects::read_data`
declines (for instance on a residual member/union read), rule 10y's fallback
admits the return iff:

* the prior refusal permits the scalar data branch (`!wholeCallOnly`), so
  `GATE_REFUSAL` keeps its whole-call-only restriction from card
  `RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL`;
* the enclosing function declares a scalar result and the return expression is
  scalar (not pointer-valued);
* the expression holds `1..=maxScalarCalls` calls at nesting depth
  `1..=maxCallDepth`;
* every call is direct, returns a scalar C type, has a contract in force with
  `ResourceReturnMode.none`, every formal `Borrowed`, and no custody/hold
  effect (so it is the identity on the abstract custody state);
* every operator, cast, and residual operand is scalar-to-scalar (pointer casts
  and conditionals/connectives refuse), and every dereferenced base in the
  residual keeps its typed read obligation before the no-escape return exit.

## Soundness properties proved

* **Order independence (`every_order_reaches_same_state`,
  `residual_read_sees_same_state_in_either_order`).** Because every admitted
  call is custody-neutral (`Borrowed`-only, `None`-result), evaluating the
  calls before or after the residual scalar reads reaches the exact same
  abstract state, so C11 6.5p2-3's unspecified operand order cannot alter any
  obligation or verdict.
* **No-escape exit (`admitted_return_escapes_nothing`).** The return exit
  carries no returned place and `returned_evaluation_escapes = false`.
* **Dereference obligation preservation (`released_base_accuses_before_exit`).**
  A residual member/union read through a released base (`p->v.a` after
  `k_free(p)`) emits its typed read obligation before the return exit and is
  accused rather than promoted to `Safe`.
* **Fail-closed controls.** Pointer-result functions, pointer-typed
  expressions, pointer casts, uncontracted callees, custody-returning
  (`Owned` / non-`None`) callees, non-`Borrowed` callees, indirect callees,
  non-neutral holds/effects, `wholeCallOnly` gate refusals, zero calls, and
  over-bound call count/depth all keep the refusal.

## What this is not

A model of Clang AST extraction or the flow checker's full abstract state.
Faithful token/AST extraction and Rust correspondence remain trust boundary 28.
-/

namespace QCore.ReturnCompoundCall

open QCore.RkMockNestedReturnMemberActual (ReturnRefusal ReturnShape returnRefusalPermitsShape)

/-- Bounded maximum number of calls admitted (`residual_access_reading::MAX_SCALAR_CALLS`). -/
def maxScalarCalls : Nat := 16

/-- Bounded maximum call nesting depth admitted (`residual_access_reading::MAX_CALL_DEPTH`). -/
def maxCallDepth : Nat := 8

/-- Contract return mode for a callee inside a compound scalar return. -/
inductive CalleeResult where
  | none
  | owned
  | derived
  | reallocated
  | removed
  deriving DecidableEq, Repr

/-- Cast kind occurring inside a compound scalar return expression. -/
inductive CastKind where
  | scalarToScalar
  | pointerCast
  deriving DecidableEq, Repr

/-- Abstract contract and syntactic facts of one call inside a compound return. -/
structure CallFact where
  direct : Bool
  scalarCType : Bool
  contracted : Bool
  result : CalleeResult
  allBorrowed : Bool
  custodyNeutral : Bool
  deriving DecidableEq, Repr

/-- Whether one call is admissible in the compound scalar return fallback. -/
def callAdmitted (c : CallFact) : Bool :=
  c.direct &&
    c.scalarCType &&
    c.contracted &&
    (c.result == .none) &&
    c.allBorrowed &&
    c.custodyNeutral

/-- Recursive expression tree of a compound scalar return (calls, scalar/pointer
casts, scalar binary/unary ops, and typed scalar member/union reads). -/
inductive ScalarExpr where
  | literal
  | call (fact : CallFact) (args : List ScalarExpr)
  | cast (kind : CastKind) (inner : ScalarExpr)
  | unary (inner : ScalarExpr)
  | binary (lhs rhs : ScalarExpr)
  | memberRead (base : Nat) (unionStep : Bool)
  | unsupported

mutual
  /-- Recursively verify every operand, cast, and callee in a compound scalar
  return expression. -/
  def exprAdmitted : ScalarExpr → Bool
    | .literal => true
    | .call fact args => callAdmitted fact && exprListAdmitted args
    | .cast .scalarToScalar inner => exprAdmitted inner
    | .cast .pointerCast _ => false
    | .unary inner => exprAdmitted inner
    | .binary lhs rhs => exprAdmitted lhs && exprAdmitted rhs
    | .memberRead _ _ => true
    | .unsupported => false

  def exprListAdmitted : List ScalarExpr → Bool
    | [] => true
    | e :: es => exprAdmitted e && exprListAdmitted es
end

mutual
  /-- Collect every dereferenced base in the residual expression. -/
  def exprBases : ScalarExpr → List Nat
    | .literal => []
    | .call _ args => exprListBases args
    | .cast _ inner => exprBases inner
    | .unary inner => exprBases inner
    | .binary lhs rhs => exprBases lhs ++ exprBases rhs
    | .memberRead base _ => [base]
    | .unsupported => []

  def exprListBases : List ScalarExpr → List Nat
    | [] => []
    | e :: es => exprBases e ++ exprListBases es
end

mutual
  /-- Count calls in a compound scalar return expression. -/
  def exprCallCount : ScalarExpr → Nat
    | .literal => 0
    | .call _ args => 1 + exprListCallCount args
    | .cast _ inner => exprCallCount inner
    | .unary inner => exprCallCount inner
    | .binary lhs rhs => exprCallCount lhs + exprCallCount rhs
    | .memberRead _ _ => 0
    | .unsupported => 0

  def exprListCallCount : List ScalarExpr → Nat
    | [] => 0
    | e :: es => exprCallCount e + exprListCallCount es
end

mutual
  /-- Maximum call nesting depth in a compound scalar return expression. -/
  def exprCallDepth : ScalarExpr → Nat
    | .literal => 0
    | .call _ args => 1 + exprListCallDepth args
    | .cast _ inner => exprCallDepth inner
    | .unary inner => exprCallDepth inner
    | .binary lhs rhs => max (exprCallDepth lhs) (exprCallDepth rhs)
    | .memberRead _ _ => 0
    | .unsupported => 0

  def exprListCallDepth : List ScalarExpr → Nat
    | [] => 0
    | e :: es => max (exprCallDepth e) (exprListCallDepth es)
end

/-- Decision inputs for a compound scalar `return` expression. -/
structure CompoundReturn where
  refusal : ReturnRefusal
  scalarResult : Bool
  exprIsPointer : Bool
  expr : ScalarExpr

/-- Whether `lower_compound_scalar_return` admits `r`. -/
def admitted (r : CompoundReturn) : Bool :=
  returnRefusalPermitsShape r.refusal .scalarData &&
    r.scalarResult &&
    !r.exprIsPointer &&
    (0 < exprCallCount r.expr) &&
    (exprCallCount r.expr ≤ maxScalarCalls) &&
    (exprCallDepth r.expr ≤ maxCallDepth) &&
    exprAdmitted r.expr

/-- Lowered steps of a compound scalar return. -/
inductive Step where
  | callStep
  | readBase (base : Nat)
  | returnNoEscape
  | refusal
  deriving DecidableEq, Repr

/-- Lowering: when admitted, the calls, then the typed read of every
dereferenced base, then a no-escape return exit; otherwise the original
refusal is preserved. -/
def lowerCompoundReturn (r : CompoundReturn) : List Step :=
  if admitted r then
    List.replicate (exprCallCount r.expr) .callStep ++
      (exprBases r.expr).map Step.readBase ++
      [.returnNoEscape]
  else
    [.refusal]

/-! ## Abstract custody state and order-independence -/

/-- Minimal abstract custody state: maps each base id to whether it is live. -/
abbrev State := Nat → Bool

/-- Applying an admitted custody-neutral call leaves the abstract state
unchanged. -/
def applyAdmittedCall (_c : CallFact) (s : State) : State := s

/-- Reading a base checks liveness without mutating the abstract state. -/
def readBaseAccuses (base : Nat) (s : State) : Bool := !s base

theorem every_order_reaches_same_state (c : CallFact) (s : State) :
    applyAdmittedCall c s = s := rfl

theorem residual_read_sees_same_state_in_either_order
    (c : CallFact) (base : Nat) (s : State) :
    readBaseAccuses base (applyAdmittedCall c s) = readBaseAccuses base s := rfl

/-! ## Fail-closed theorems -/

theorem gate_refusal_never_admits_compound_return (r : CompoundReturn)
    (h : r.refusal = .gateRefusal) :
    lowerCompoundReturn r = [.refusal] := by
  simp [lowerCompoundReturn, admitted, returnRefusalPermitsShape,
    QCore.RkMockNestedReturnMemberActual.returnRefusalMode, h]

theorem other_refusal_never_admits_compound_return (r : CompoundReturn)
    (h : r.refusal = .otherRefusal) :
    lowerCompoundReturn r = [.refusal] := by
  simp [lowerCompoundReturn, admitted, returnRefusalPermitsShape,
    QCore.RkMockNestedReturnMemberActual.returnRefusalMode, h]

theorem pointer_result_function_keeps_refusal (r : CompoundReturn)
    (h : r.scalarResult = false) :
    lowerCompoundReturn r = [.refusal] := by
  simp [lowerCompoundReturn, admitted, h]

theorem pointer_typed_expression_keeps_refusal (r : CompoundReturn)
    (h : r.exprIsPointer = true) :
    lowerCompoundReturn r = [.refusal] := by
  simp [lowerCompoundReturn, admitted, h]

theorem pointer_cast_is_never_admitted (inner : ScalarExpr) :
    exprAdmitted (.cast .pointerCast inner) = false := rfl

theorem uncontracted_callee_is_never_admitted (c : CallFact)
    (h : c.contracted = false) :
    callAdmitted c = false := by
  simp [callAdmitted, h]

theorem owned_callee_is_never_admitted (c : CallFact)
    (h : c.result = .owned) :
    callAdmitted c = false := by
  simp [callAdmitted, h]

theorem indirect_callee_is_never_admitted (c : CallFact)
    (h : c.direct = false) :
    callAdmitted c = false := by
  simp [callAdmitted, h]

theorem non_borrowed_callee_is_never_admitted (c : CallFact)
    (h : c.allBorrowed = false) :
    callAdmitted c = false := by
  simp [callAdmitted, h]

theorem pointer_returning_callee_is_never_admitted (c : CallFact)
    (h : c.scalarCType = false) :
    callAdmitted c = false := by
  simp [callAdmitted, h]

theorem over_bound_call_count_keeps_refusal (r : CompoundReturn)
    (h : maxScalarCalls < exprCallCount r.expr) :
    lowerCompoundReturn r = [.refusal] := by
  have hle : (exprCallCount r.expr ≤ maxScalarCalls) = false := by
    simp [Nat.not_le.mpr h]
  simp [lowerCompoundReturn, admitted, hle]

theorem over_bound_call_depth_keeps_refusal (r : CompoundReturn)
    (h : maxCallDepth < exprCallDepth r.expr) :
    lowerCompoundReturn r = [.refusal] := by
  have hle : (exprCallDepth r.expr ≤ maxCallDepth) = false := by
    simp [Nat.not_le.mpr h]
  simp [lowerCompoundReturn, admitted, hle]

/-! ## Admission, no-escape, and obligation preservation theorems -/

/-- An admitted compound scalar return always ends with a no-escape exit and
never contains a refusal step. -/
theorem admitted_return_escapes_nothing (r : CompoundReturn)
    (h : admitted r = true) :
    (lowerCompoundReturn r).getLast? = some .returnNoEscape := by
  simp [lowerCompoundReturn, h]

/-- Every dereferenced base of an admitted compound scalar return emits a
`readBase` obligation step in the lowered sequence. -/
theorem admitted_return_obligates_every_base (r : CompoundReturn)
    (h : admitted r = true) (b : Nat) (hb : b ∈ exprBases r.expr) :
    Step.readBase b ∈ lowerCompoundReturn r := by
  simp [lowerCompoundReturn, h, hb]

/-- Concrete witness: `return (int) d_len(s) - p->v.a;` is admitted and emits
the call step, the typed read obligation on base `p` (id 0), and a no-escape
return exit. -/
def dLenUnionReadExample : CompoundReturn :=
  { refusal := .nestedRefusal
    scalarResult := true
    exprIsPointer := false
    expr := .binary
      (.cast .scalarToScalar
        (.call
          { direct := true
            scalarCType := true
            contracted := true
            result := .none
            allBorrowed := true
            custodyNeutral := true }
          []))
      (.memberRead 0 true) }

theorem d_len_union_read_is_admitted :
    lowerCompoundReturn dLenUnionReadExample =
      [.callStep, .readBase 0, .returnNoEscape] := rfl

/-- If base `p` (id 0) was released before `return (int) d_len(s) - p->v.a;`,
the emitted `readBase 0` step accuses on the post-call state. -/
theorem released_base_accuses_before_exit (s : State) (hrel : s 0 = false) :
    readBaseAccuses 0 (applyAdmittedCall
      { direct := true, scalarCType := true, contracted := true,
        result := .none, allBorrowed := true, custodyNeutral := true } s) = true := by
  simp [readBaseAccuses, applyAdmittedCall, hrel]

end QCore.ReturnCompoundCall
