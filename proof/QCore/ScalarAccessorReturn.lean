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

import QCore.ScalarAccessorCondition

/-!
FQ-18 (follow-up AG3-ERRNO-RETURN): an external zero-argument scalar
accessor's dereference as a whole scalar `return` value, `return errno;`
after glibc's preprocessing (`return (*__errno_location ());`).

The admission is W48-BOTTOM-UP-BATCH3's condition admission
(`QCore.ScalarAccessorCondition.eligible`) at a second position, plus the
enclosing function's scalar result. The ordinary checked call is retained
before an exit that escapes nothing. The returned scalar is never read: no
value, pointer identity, nullness or summary fact follows from it.
Source/type extraction, contract truth and Rust correspondence remain
premises (trust boundary 28), not proved here.
-/
namespace QCore.ScalarAccessorReturn

def eligible (scalarResult external scalar empty none identity : Bool) : Bool :=
  scalarResult && QCore.ScalarAccessorCondition.eligible external scalar empty none identity

def vectors : List Bool := [false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, true]

def evaluatedVectors : List Bool :=
  [false, true].flatMap fun r => [false, true].flatMap fun a =>
  [false, true].flatMap fun b => [false, true].flatMap fun c =>
  [false, true].flatMap fun d => [false, true].map fun e => eligible r a b c d e

theorem vectors_match : evaluatedVectors = vectors := by decide

theorem admission_needs_every_fact (r a b c d e : Bool)
    (h : eligible r a b c d e = true) :
    r = true ∧ a = true ∧ b = true ∧ c = true ∧ d = true ∧ e = true := by
  simpa [eligible, QCore.ScalarAccessorCondition.eligible, Bool.and_eq_true, and_assoc]
    using h

/-- The return admission is exactly the condition admission in a
    scalar-result function: it widens no fact the condition route checks. -/
theorem admission_is_the_condition_admission (a b c d e : Bool) :
    eligible true a b c d e = QCore.ScalarAccessorCondition.eligible a b c d e := by
  simp [eligible]

theorem a_pointer_result_function_refuses (a b c d e : Bool) :
    eligible false a b c d e = false := by simp [eligible]

theorem an_unread_pointee_refuses (r a c d e : Bool) :
    eligible r a false c d e = false := by
  simp [eligible, QCore.ScalarAccessorCondition.eligible]

theorem a_custody_result_refuses (r a b c e : Bool) :
    eligible r a b c false e = false := by
  simp [eligible, QCore.ScalarAccessorCondition.eligible]

theorem a_local_body_refuses (r b c d e : Bool) :
    eligible r false b c d e = false := by
  simp [eligible, QCore.ScalarAccessorCondition.eligible]

/-- The exit after the retained call. `value` is the dereferenced scalar,
    which the exit never reads. -/
def returned {σ ε : Type} (_value : Int) :
    QCore.ScalarAccessorCondition.Outcome σ ε → Except (σ × List ε) σ
  | .refused state errors => .error (state, errors)
  | .checked state => .ok state

/-- A refused ordinary call keeps its complete state and diagnostics: the
    return route manufactures no success. -/
theorem call_errors_and_state_survive {σ ε : Type} (value : Int) (state : σ)
    (errors : List ε) :
    returned value (QCore.ScalarAccessorCondition.Outcome.refused state errors)
      = .error (state, errors) := by rfl

/-- The exit keeps the complete post-call state. -/
theorem the_exit_keeps_the_complete_post_call_state {σ ε : Type} (value : Int)
    (state : σ) :
    returned value (QCore.ScalarAccessorCondition.Outcome.checked state : QCore.ScalarAccessorCondition.Outcome σ ε)
      = .ok state := by rfl

/-- No fact depends on the returned scalar: every value gives the same exit. -/
theorem the_value_decides_nothing {σ ε : Type} (v w : Int)
    (o : QCore.ScalarAccessorCondition.Outcome σ ε) :
    returned v o = returned w o := by
  cases o <;> rfl

/-!
## Bare spelling (`AG3-ERRNO-RETURN-BARE-SPELLING`)

`return *F();` and `return (*F());` are the same return operand after stripping
redundant whole-operand parentheses, and are admitted under the exact same
`eligible` premises. The bare spelling was previously refused because the
declared-ABI reader (`legacy_declared_abi::read_declaration`) did not require
a declaration boundary (`start == 0` or preceding `;`, `{`, `}`), so it misread
`return *F();` as a second declaration with `result: None` and withdrew `F`'s
contract as `AmbiguousDeclaration`.
-/

/-- Pure scalar unary arithmetic wrapper admitted around a dereferenced scalar
    accessor in a `return` operand (`+` or `-`; never mutating `++`/`--`). -/
inductive ScalarUnaryOp where
  | plus
  | minus
  deriving DecidableEq, Repr

/-- The syntactic shape of a scalar `return` operand seen by
    `scalar_accessor_return::callee`. -/
inductive ReturnOperand where
  | bare (callee : String)
  | paren (inner : ReturnOperand)
  | unary (op : ScalarUnaryOp) (inner : ReturnOperand)
  | scalarCast (inner : ReturnOperand)
  | write (inner : ReturnOperand)
  | ptrWithoutDeref (callee : String)
  | pointerCast (inner : ReturnOperand)
  | other
  deriving DecidableEq, Repr

/-- Extract the accessor name from `*F()`, optionally wrapped in redundant
    whole-operand parentheses, unary `+`/`-`, or built-in scalar casts `(T)`.
    Writes, non-dereferenced pointer returns, pointer casts, and every other
    shape return `none`. -/
def extractCallee : ReturnOperand → Option String
  | .bare name => some name
  | .paren inner => extractCallee inner
  | .unary _ inner => extractCallee inner
  | .scalarCast inner => extractCallee inner
  | .write _ => none
  | .ptrWithoutDeref _ => none
  | .pointerCast _ => none
  | .other => none

/-- Combined operand + premise admission for scalar accessor returns. -/
def admitOperand (op : ReturnOperand) (r a b c d e : Bool) : Option String :=
  if eligible r a b c d e then extractCallee op else none

theorem bare_and_paren_extract_same_callee (name : String) :
    extractCallee (.bare name) = extractCallee (.paren (.bare name)) := by rfl

theorem strip_parens_preserves_callee (op : ReturnOperand) :
    extractCallee (.paren op) = extractCallee op := by rfl

theorem other_shape_never_extracts :
    extractCallee .other = none := by rfl

theorem bare_and_paren_admit_identically (name : String) (r a b c d e : Bool) :
    admitOperand (.bare name) r a b c d e =
      admitOperand (.paren (.bare name)) r a b c d e := by
  rfl

theorem bare_admission_requires_all_premises (name : String) (r a b c d e : Bool)
    (h : (admitOperand (.bare name) r a b c d e).isSome = true) :
    r = true ∧ a = true ∧ b = true ∧ c = true ∧ d = true ∧ e = true := by
  unfold admitOperand at h
  cases he : eligible r a b c d e
  · simp [he] at h
  · exact admission_needs_every_fact r a b c d e he

theorem bare_non_scalar_result_refuses (name : String) (a b c d e : Bool) :
    admitOperand (.bare name) false a b c d e = none := by
  simp [admitOperand, eligible]

theorem bare_custody_result_refuses (name : String) (r a b c e : Bool) :
    admitOperand (.bare name) r a b c false e = none := by
  simp [admitOperand, eligible, QCore.ScalarAccessorCondition.eligible]

theorem bare_unread_pointee_refuses (name : String) (r a c d e : Bool) :
    admitOperand (.bare name) r a false c d e = none := by
  simp [admitOperand, eligible, QCore.ScalarAccessorCondition.eligible]

/-- The token immediately preceding a candidate declaration prefix in
    `legacy_declared_abi::read_declaration`. -/
inductive BoundaryToken where
  | startOfUnit
  | semicolon
  | lbrace
  | rbrace
  | returnKeyword
  | expressionToken
  deriving DecidableEq, Repr

/-- A C function declaration starts the translation unit or follows `;`, `{`
    or `}`. Expression-position tokens (`return`, `=`, etc.) never start one. -/
def isDeclarationBoundary : BoundaryToken → Bool
  | .startOfUnit | .semicolon | .lbrace | .rbrace => true
  | .returnKeyword | .expressionToken => false

/-- Candidate declaration reading gated by the declaration boundary. -/
def readCandidate {α : Type} (prev : BoundaryToken) (candidate : α) : Option α :=
  if isDeclarationBoundary prev then some candidate else none

/-- Composing an existing unit declaration reading with an optional candidate
    site reading. -/
def combineReading {α : Type} (existing : Option α) (site : Option α)
    (merge : α → α → α) : Option α :=
  match existing, site with
  | none, s => s
  | some a, none => some a
  | some a, some b => some (merge a b)

theorem return_position_is_not_declaration_boundary :
    isDeclarationBoundary .returnKeyword = false := by rfl

theorem return_position_never_poisons_declaration {α : Type}
    (existing : Option α) (spurious : α) (merge : α → α → α) :
    combineReading existing (readCandidate .returnKeyword spurious) merge = existing := by
  cases existing <;> rfl

theorem expression_position_never_poisons_declaration {α : Type}
    (existing : Option α) (spurious : α) (merge : α → α → α) :
    combineReading existing (readCandidate .expressionToken spurious) merge = existing := by
  cases existing <;> rfl

theorem declaration_boundary_reads_candidate {α : Type}
    (prev : BoundaryToken) (candidate : α)
    (h : isDeclarationBoundary prev = true) :
    readCandidate prev candidate = some candidate := by
  simp [readCandidate, h]

/-!
## Unary sign and scalar-cast wrappers (`AG3-ERRNO-RETURN`)

Admitting pure scalar wrappers (unary `+`/`-` and built-in scalar casts `(T)`)
around `*F()` preserves all six `eligible` premises, keeps writes, pointer
returns without dereference, and pointer casts strictly refused, and preserves
the post-call state because the returned scalar decides nothing.
-/

theorem unary_preserves_callee (op : ScalarUnaryOp) (operand : ReturnOperand) :
    extractCallee (.unary op operand) = extractCallee operand := by rfl

theorem scalar_cast_preserves_callee (operand : ReturnOperand) :
    extractCallee (.scalarCast operand) = extractCallee operand := by rfl

theorem negated_paren_extracts_callee (name : String) :
    extractCallee (.unary .minus (.paren (.bare name))) = some name := by rfl

theorem write_shape_never_extracts (operand : ReturnOperand) :
    extractCallee (.write operand) = none := by rfl

theorem ptr_without_deref_never_extracts (name : String) :
    extractCallee (.ptrWithoutDeref name) = none := by rfl

theorem pointer_cast_never_extracts (operand : ReturnOperand) :
    extractCallee (.pointerCast operand) = none := by rfl

theorem write_shape_never_admits (operand : ReturnOperand) (r a b c d e : Bool) :
    admitOperand (.write operand) r a b c d e = none := by
  simp [admitOperand, extractCallee]

theorem ptr_without_deref_never_admits (name : String) (r a b c d e : Bool) :
    admitOperand (.ptrWithoutDeref name) r a b c d e = none := by
  simp [admitOperand, extractCallee]

theorem pointer_cast_never_admits (operand : ReturnOperand) (r a b c d e : Bool) :
    admitOperand (.pointerCast operand) r a b c d e = none := by
  simp [admitOperand, extractCallee]

theorem wrapped_admission_requires_all_premises (op : ReturnOperand)
    (r a b c d e : Bool) (h : (admitOperand op r a b c d e).isSome = true) :
    r = true ∧ a = true ∧ b = true ∧ c = true ∧ d = true ∧ e = true := by
  unfold admitOperand at h
  cases he : eligible r a b c d e
  · simp [he] at h
  · exact admission_needs_every_fact r a b c d e he

theorem negated_value_decides_nothing {σ ε : Type} (v : Int)
    (o : QCore.ScalarAccessorCondition.Outcome σ ε) :
    returned (-v) o = returned v o :=
  the_value_decides_nothing (-v) v o

end QCore.ScalarAccessorReturn
