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

import QCore.CommaOperandResiduals

/-! Audited companion to CG02-COMMA-OPERAND-RESIDUALS (gateway rules 10s / 10v / 11b). -/

-- Bridge to PointerStoreSelfOrNeutral.commaReturn.
#print axioms QCore.CommaOperandResiduals.decideCommaReturn_safe_iff
#print axioms QCore.CommaOperandResiduals.decideCommaReturn_unknown_iff
#print axioms QCore.CommaOperandResiduals.commaReturn_refused_implies_not_safe

-- Residual Class 1: tracked / freed / unresolved owner, bound old value, const-dropped.
#print axioms QCore.CommaOperandResiduals.tracked_owner_pointer_store_refused
#print axioms QCore.CommaOperandResiduals.unresolved_owner_pointer_store_refused
#print axioms QCore.CommaOperandResiduals.non_untracked_owner_conditional_store_refused
#print axioms QCore.CommaOperandResiduals.bound_old_value_refused
#print axioms QCore.CommaOperandResiduals.const_dropped_owner_refused

-- Residual Class 2: non-constant or unmodeled right operand.
#print axioms QCore.CommaOperandResiduals.non_constant_right_operand_refused
#print axioms QCore.CommaOperandResiduals.unmodeled_call_right_operand_refused

-- Residual Class 3: non-admitted pointer value in left store.
#print axioms QCore.CommaOperandResiduals.non_neutral_value_refused
#print axioms QCore.CommaOperandResiduals.pointer_read_value_refused
#print axioms QCore.CommaOperandResiduals.call_value_refused
#print axioms QCore.CommaOperandResiduals.identity_carrying_value_refused

-- Residual Class 4: unmodeled value `?:` under a comma.
#print axioms QCore.CommaOperandResiduals.unmodeled_conditional_under_comma_refused

-- Residual Classes 5 & 6: non-scalar result, arity != 2, non-pointer store.
#print axioms QCore.CommaOperandResiduals.pointer_result_refused
#print axioms QCore.CommaOperandResiduals.non_two_operand_comma_refused
#print axioms QCore.CommaOperandResiduals.non_pointer_store_left_refused

-- Positive controls.
#print axioms QCore.CommaOperandResiduals.nanopb_pb_return_error_admitted
#print axioms QCore.CommaOperandResiduals.literal_store_comma_return_admitted
#print axioms QCore.CommaOperandResiduals.null_store_comma_return_admitted

-- Sticky fail-closed function-level composition.
#print axioms QCore.CommaOperandResiduals.joinVerdict_non_safe_left
#print axioms QCore.CommaOperandResiduals.joinVerdict_non_safe_right
#print axioms QCore.CommaOperandResiduals.foldl_joinVerdict_non_safe
#print axioms QCore.CommaOperandResiduals.functionVerdict_refuses_on_any_refusal
