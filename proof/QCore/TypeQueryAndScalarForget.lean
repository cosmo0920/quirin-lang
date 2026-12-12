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
# Fixed scalar type queries and scalar-mutation forgetting (gateway rule 5a)

Abstract rule model for `crates/qcore-c-gateway/src/type_query.rs`
(`scalar_operands`) and the scalar-mutation classification in
`crates/qcore-c-gateway/src/legacy_classify.rs` (`ForgetScalar` vs refusal):

1. A fixed C `sizeof`/`_Alignof` query's operand-class marker is never a
   computed value: `admitTypeQueryOperand` admits only a readable function's
   parenthesised scalar type name or (for `sizeof`) a declared scalar local,
   and lowers admitted queries to an abstract operand-class marker rather than
   a numeric value.
2. Standalone declared scalar increments/decrements and custody-neutral single
   scalar assignments lower to `ForgetScalar` (never `NoOp`), so stale scalar
   facts cannot survive; multiple scalar writes and expression-position
   mutations stay refused.

Faithful C token/type extraction and Rust–Lean correspondence remain explicit
review premises (constraint 28), bound by `decision-vectors/1`.
-/

namespace QCore.TypeQueryAndScalarForget

/-- Admission predicate matching `type_query::scalar_operands`. -/
def admitTypeQueryOperand
    (readable isSizeof parenthesised scalarTypeName declaredScalarName : Bool) : Bool :=
  readable &&
    ((parenthesised && scalarTypeName) || (isSizeof && declaredScalarName))

/-- Result of normalizing a fixed scalar type query: either an abstract
operand-class marker (never a computed numeric value) or refusal. -/
inductive QueryResult where
  | marker
  | refused
  deriving DecidableEq, Repr

def normalizeTypeQuery
    (readable isSizeof parenthesised scalarTypeName declaredScalarName : Bool) : QueryResult :=
  if admitTypeQueryOperand readable isSizeof parenthesised scalarTypeName declaredScalarName then
    .marker
  else
    .refused

theorem unreadable_declarations_refuse_type_query
    (isSizeof parenthesised scalarTypeName declaredScalarName : Bool) :
    admitTypeQueryOperand false isSizeof parenthesised scalarTypeName declaredScalarName = false := by
  simp [admitTypeQueryOperand]

theorem alignof_without_parens_refuses (readable scalarTypeName declaredScalarName : Bool) :
    admitTypeQueryOperand readable false false scalarTypeName declaredScalarName = false := by
  simp [admitTypeQueryOperand]

theorem alignof_variable_operand_refuses (readable parenthesised declaredScalarName : Bool) :
    admitTypeQueryOperand readable false parenthesised false declaredScalarName = false := by
  simp [admitTypeQueryOperand]

theorem non_scalar_operand_refuses (readable isSizeof parenthesised : Bool) :
    admitTypeQueryOperand readable isSizeof parenthesised false false = false := by
  simp [admitTypeQueryOperand]

theorem sizeof_scalar_type_admitted :
    admitTypeQueryOperand true true true true false = true := by
  rfl

theorem sizeof_declared_scalar_admitted :
    admitTypeQueryOperand true true false false true = true := by
  rfl

theorem alignof_scalar_type_admitted :
    admitTypeQueryOperand true false true true false = true := by
  rfl

theorem admitted_query_yields_marker_not_refused
    (readable isSizeof parenthesised scalarTypeName declaredScalarName : Bool)
    (h : admitTypeQueryOperand readable isSizeof parenthesised scalarTypeName declaredScalarName = true) :
    normalizeTypeQuery readable isSizeof parenthesised scalarTypeName declaredScalarName = .marker := by
  simp [normalizeTypeQuery, h]

/-- Outcome of classifying a scalar mutation statement under rule 5a:
either `forgetScalar` (forgetting any prior scalar fact) or `refused`. -/
inductive ScalarMutationOutcome where
  | forgetScalar
  | refused
  deriving DecidableEq, Repr

def classifyScalarMutation
    (declaredScalar standaloneUnaryIncDec singleSimpleAssign multipleWrites exprPositionMutation : Bool) :
    ScalarMutationOutcome :=
  if declaredScalar && !multipleWrites && !exprPositionMutation &&
      (standaloneUnaryIncDec || singleSimpleAssign) then
    .forgetScalar
  else
    .refused

theorem multiple_scalar_writes_stay_refused
    (declaredScalar standaloneUnaryIncDec singleSimpleAssign exprPositionMutation : Bool) :
    classifyScalarMutation declaredScalar standaloneUnaryIncDec singleSimpleAssign true exprPositionMutation =
      .refused := by
  simp [classifyScalarMutation]

theorem expression_position_mutation_stays_refused
    (declaredScalar standaloneUnaryIncDec singleSimpleAssign multipleWrites : Bool) :
    classifyScalarMutation declaredScalar standaloneUnaryIncDec singleSimpleAssign multipleWrites true =
      .refused := by
  simp [classifyScalarMutation]

theorem non_scalar_mutation_stays_refused
    (standaloneUnaryIncDec singleSimpleAssign multipleWrites exprPositionMutation : Bool) :
    classifyScalarMutation false standaloneUnaryIncDec singleSimpleAssign multipleWrites exprPositionMutation =
      .refused := by
  simp [classifyScalarMutation]

theorem every_admitted_scalar_mutation_forgets
    (declaredScalar standaloneUnaryIncDec singleSimpleAssign multipleWrites exprPositionMutation : Bool)
    (h : classifyScalarMutation declaredScalar standaloneUnaryIncDec singleSimpleAssign multipleWrites
      exprPositionMutation ≠ .refused) :
    classifyScalarMutation declaredScalar standaloneUnaryIncDec singleSimpleAssign multipleWrites
      exprPositionMutation = .forgetScalar := by
  cases ho : classifyScalarMutation declaredScalar standaloneUnaryIncDec singleSimpleAssign
    multipleWrites exprPositionMutation with
  | forgetScalar => rfl
  | refused => exact False.elim (h ho)

theorem standalone_scalar_inc_dec_forgets :
    classifyScalarMutation true true false false false = .forgetScalar := by
  rfl

theorem single_scalar_assign_forgets :
    classifyScalarMutation true false true false false = .forgetScalar := by
  rfl

end QCore.TypeQueryAndScalarForget
