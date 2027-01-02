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

import QCore.ConditionCallRefusedShapes

/-! Audited companion to `W44-CONDITION-CALL-REFUSED-SHAPES`. -/

-- Classification boundary theorems.
#print axioms QCore.ConditionCallRefusedShapes.indirect_member_call_refused
#print axioms QCore.ConditionCallRefusedShapes.indirect_expr_call_refused
#print axioms QCore.ConditionCallRefusedShapes.gnu_stmt_expr_with_call_refused
#print axioms QCore.ConditionCallRefusedShapes.increment_beside_call_refused
#print axioms QCore.ConditionCallRefusedShapes.nested_connective_beside_call_refused
#print axioms QCore.ConditionCallRefusedShapes.call_in_type_operand_refused
#print axioms QCore.ConditionCallRefusedShapes.withdrawn_callee_in_condition_refused
#print axioms QCore.ConditionCallRefusedShapes.shadowed_callee_in_condition_refused
#print axioms QCore.ConditionCallRefusedShapes.fp_formal_callee_in_condition_refused
#print axioms QCore.ConditionCallRefusedShapes.uncontracted_callee_in_condition_refused
#print axioms QCore.ConditionCallRefusedShapes.admitted_iff_clean_direct_contracted

-- Verdict lattice helpers.
#print axioms QCore.ConditionCallRefusedShapes.joinVerdict_unknown_left
#print axioms QCore.ConditionCallRefusedShapes.joinVerdict_unknown_right
#print axioms QCore.ConditionCallRefusedShapes.joinVerdict_never_safe_of_unknown_right
#print axioms QCore.ConditionCallRefusedShapes.joinVerdict_safe_safe

-- Fail-closed verdict theorems and positive controls.
#print axioms QCore.ConditionCallRefusedShapes.refused_shape_yields_unknown
#print axioms QCore.ConditionCallRefusedShapes.program_with_refused_condition_never_safe
#print axioms QCore.ConditionCallRefusedShapes.direct_contracted_call_certifies_safe
#print axioms QCore.ConditionCallRefusedShapes.program_with_direct_contracted_condition_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.ConditionCallRefusedShapes.concrete_condition_call_refused_shapes_witness
