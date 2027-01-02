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

import QCore.StatementExpressions

/-! Card **CG07-STATEMENT-EXPRESSION-POSITIONS** (gateway rule 11g):
formalizes the exact 4-position admission boundary for GNU statement
expressions `({ ... })` in `crates/qcore-c-gateway/src/statement_expression.rs`
and `crates/qcore-c-gateway/src/legacy_statement_expression.rs`.

Only four syntactic positions admit statement-expression lowering:
1. `discarded` — a discarded expression statement;
2. `wholeSingleDeclInit` — the whole initializer of a single-declarator
   declaration;
3. `wholeNamedAssign` — the whole right operand of an assignment to a plain
   named object (`x = ({ ... })`);
4. `wholeReturn` — the whole operand of a `return` statement.

Every position outside those four (`ternaryArm`, `callActual`, `memberAssign`,
`castOperand`, `binaryOperand`) refuses fail-closed (`Unknown`, never `Safe`). -/
namespace QCore.StatementExpressionPositions

/-- Syntactic positions where a GNU statement expression `({ ... })` may occur. -/
inductive Position where
  | discarded
  | wholeSingleDeclInit
  | wholeNamedAssign
  | wholeReturn
  | ternaryArm
  | callActual
  | memberAssign
  | castOperand
  | binaryOperand
  deriving DecidableEq, Repr

/-- Whether a position is one of the four admitted CG07 positions. -/
def positionAdmitted : Position → Bool
  | .discarded => true
  | .wholeSingleDeclInit => true
  | .wholeNamedAssign => true
  | .wholeReturn => true
  | .ternaryArm => false
  | .callActual => false
  | .memberAssign => false
  | .castOperand => false
  | .binaryOperand => false

/-- Whether the position consumes the value of the statement expression. -/
def usesValue : Position → Bool
  | .discarded => false
  | .wholeSingleDeclInit => true
  | .wholeNamedAssign => true
  | .wholeReturn => true
  | .ternaryArm => true
  | .callActual => true
  | .memberAssign => true
  | .castOperand => true
  | .binaryOperand => true

/-- The CG07 `statement_expression.rs` position-table label for each position. -/
def positionLabel : Position → String
  | .discarded => "discarded"
  | .wholeSingleDeclInit => "initializer"
  | .wholeNamedAssign => "assigned"
  | .wholeReturn => "returned"
  | .ternaryArm => "condition"
  | .callActual => "call actual"
  | .memberAssign => "assigned path"
  | .castOperand => "cast value"
  | .binaryOperand => "operand"

/-- The non-position premises checked by `statement_expression::decide`. -/
structure Premises where
  hygienic : Bool
  automatic : Bool
  addressTaken : Bool
  lastIsValue : Bool
  deriving DecidableEq, Repr

/-- Outcome of the CG07 statement-expression lowering gate. -/
inductive LoweringDecision where
  | lower
  | refuseFailClosed
  deriving DecidableEq, Repr

/-- Four-value verdict lattice (§L21.2) for fail-closed refusal checks. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Full CG07 position-gated decision matching `statement_expression::admit`. -/
def decide (pos : Position) (p : Premises) : LoweringDecision :=
  if QCore.StatementExpressions.admit
      (positionAdmitted pos) p.hygienic p.automatic (usesValue pos) p.addressTaken p.lastIsValue
  then .lower
  else .refuseFailClosed

/-- When the fallback declines a statement expression, the enclosing gateway
    refusal stands fail-closed as `Unknown`. -/
def fallbackVerdict (d : LoweringDecision) (loweredVerdict : Verdict) : Verdict :=
  match d with
  | .lower => loweredVerdict
  | .refuseFailClosed => .unknown

/-- Complete enumeration of all modeled positions. -/
def allPositions : List Position := [
  .discarded,
  .wholeSingleDeclInit,
  .wholeNamedAssign,
  .wholeReturn,
  .ternaryArm,
  .callActual,
  .memberAssign,
  .castOperand,
  .binaryOperand
]

/-- The admitted subset of `allPositions`. -/
def admittedPositions : List Position :=
  allPositions.filter positionAdmitted

/-- The refused subset of `allPositions`. -/
def refusedPositions : List Position :=
  allPositions.filter (fun pos => !positionAdmitted pos)

theorem exact_four_admitted_positions :
    admittedPositions =
      [.discarded, .wholeSingleDeclInit, .wholeNamedAssign, .wholeReturn] := by
  decide

theorem exact_five_refused_positions :
    refusedPositions =
      [.ternaryArm, .callActual, .memberAssign, .castOperand, .binaryOperand] := by
  decide

theorem admitted_count_is_four : admittedPositions.length = 4 := by
  decide

theorem refused_count_is_five : refusedPositions.length = 5 := by
  decide

theorem admitted_iff_four_positions (pos : Position) :
    positionAdmitted pos = true ↔
      (pos = .discarded ∨ pos = .wholeSingleDeclInit ∨
        pos = .wholeNamedAssign ∨ pos = .wholeReturn) := by
  cases pos <;> simp [positionAdmitted]

theorem refused_iff_five_positions (pos : Position) :
    positionAdmitted pos = false ↔
      (pos = .ternaryArm ∨ pos = .callActual ∨ pos = .memberAssign ∨
        pos = .castOperand ∨ pos = .binaryOperand) := by
  cases pos <;> simp [positionAdmitted]

theorem position_label_agrees_with_cg07_table (pos : Position) :
    QCore.StatementExpressions.positionAdmits (positionLabel pos) = positionAdmitted pos := by
  cases pos <;> decide

theorem non_admitted_always_refuses_fail_closed (pos : Position) (p : Premises)
    (h : positionAdmitted pos = false) :
    decide pos p = .refuseFailClosed := by
  simp [decide, QCore.StatementExpressions.admit, h]

theorem ternary_arm_refuses (p : Premises) :
    decide .ternaryArm p = .refuseFailClosed :=
  non_admitted_always_refuses_fail_closed .ternaryArm p rfl

theorem call_actual_refuses (p : Premises) :
    decide .callActual p = .refuseFailClosed :=
  non_admitted_always_refuses_fail_closed .callActual p rfl

theorem member_assign_refuses (p : Premises) :
    decide .memberAssign p = .refuseFailClosed :=
  non_admitted_always_refuses_fail_closed .memberAssign p rfl

theorem cast_operand_refuses (p : Premises) :
    decide .castOperand p = .refuseFailClosed :=
  non_admitted_always_refuses_fail_closed .castOperand p rfl

theorem binary_operand_refuses (p : Premises) :
    decide .binaryOperand p = .refuseFailClosed :=
  non_admitted_always_refuses_fail_closed .binaryOperand p rfl

theorem lower_implies_admitted_position (pos : Position) (p : Premises)
    (h : decide pos p = .lower) :
    positionAdmitted pos = true := by
  cases hpos : positionAdmitted pos with
  | true => rfl
  | false =>
    rw [non_admitted_always_refuses_fail_closed pos p hpos] at h
    cases h

theorem admitted_lowers_when_premises_hold (pos : Position)
    (h : positionAdmitted pos = true) :
    decide pos ⟨true, true, false, true⟩ = .lower := by
  cases pos <;> simp_all [positionAdmitted, decide, QCore.StatementExpressions.admit, usesValue]

theorem discarded_lowers_without_value_premises (addr last : Bool) :
    decide .discarded ⟨true, true, addr, last⟩ = .lower := by
  simp [decide, positionAdmitted, usesValue, QCore.StatementExpressions.admit]

theorem non_admitted_verdict_is_unknown (pos : Position) (p : Premises) (v : Verdict)
    (h : positionAdmitted pos = false) :
    fallbackVerdict (decide pos p) v = .unknown := by
  rw [non_admitted_always_refuses_fail_closed pos p h]
  rfl

theorem non_admitted_verdict_never_safe (pos : Position) (p : Premises) (v : Verdict)
    (h : positionAdmitted pos = false) :
    fallbackVerdict (decide pos p) v ≠ .safe := by
  rw [non_admitted_verdict_is_unknown pos p v h]
  intro hEq
  cases hEq

end QCore.StatementExpressionPositions
