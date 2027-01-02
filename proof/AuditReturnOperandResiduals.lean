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

import QCore.ReturnOperandResiduals

/-! Audited companion to CG03-RETURN-OPERAND-RESIDUALS (gateway rule 10u). -/

-- Bridge to QCore.CallInstantiation.accept.
#print axioms QCore.ReturnOperandResiduals.callAccepted_implies_accept_tested
#print axioms QCore.ReturnOperandResiduals.callAccepted_implies_resource_free_and_non_recursive

-- Residual Class 1: uncontracted callee.
#print axioms QCore.ReturnOperandResiduals.uncontracted_callee_not_accepted
#print axioms QCore.ReturnOperandResiduals.uncontracted_callee_refused

-- Residual Class 2: custody-returning callee in arithmetic / cast to scalar.
#print axioms QCore.ReturnOperandResiduals.owned_result_not_accepted
#print axioms QCore.ReturnOperandResiduals.reallocated_result_not_accepted
#print axioms QCore.ReturnOperandResiduals.removed_result_not_accepted
#print axioms QCore.ReturnOperandResiduals.cast_acquiring_call_refused
#print axioms QCore.ReturnOperandResiduals.owned_result_in_single_leaf_refused

-- Residual Class 3: custody-taking place or address actual.
#print axioms QCore.ReturnOperandResiduals.custody_place_actual_refused
#print axioms QCore.ReturnOperandResiduals.custody_address_actual_refused
#print axioms QCore.ReturnOperandResiduals.unmodeled_actual_refused

-- Residual Class 4: two non-identity calls in one return.
#print axioms QCore.ReturnOperandResiduals.two_non_identity_calls_refused
#print axioms QCore.ReturnOperandResiduals.two_releasing_calls_refused
#print axioms QCore.ReturnOperandResiduals.two_identity_borrowed_calls_admitted

-- Residual Class 5: short-circuiting connective in return.
#print axioms QCore.ReturnOperandResiduals.short_circuit_connective_refused_by_cg03
#print axioms QCore.ReturnOperandResiduals.short_circuit_conditional_release_never_safe
#print axioms QCore.ReturnOperandResiduals.short_circuit_local_release_is_unsafe

-- Residual Class 6: recursive callee and entry guards.
#print axioms QCore.ReturnOperandResiduals.recursive_callee_refused
#print axioms QCore.ReturnOperandResiduals.non_scalar_result_refused
#print axioms QCore.ReturnOperandResiduals.reserved_place_spelled_refused
#print axioms QCore.ReturnOperandResiduals.opaque_callee_refused
#print axioms QCore.ReturnOperandResiduals.residual_address_refused
#print axioms QCore.ReturnOperandResiduals.non_scalar_residual_refused

-- Flow violation on an admitted call.
#print axioms QCore.ReturnOperandResiduals.releasing_freed_pointer_is_unsafe

-- Positive controls.
#print axioms QCore.ReturnOperandResiduals.borrowed_declared_call_admitted
#print axioms QCore.ReturnOperandResiduals.borrowed_validated_local_call_admitted
#print axioms QCore.ReturnOperandResiduals.released_formal_call_admitted

-- Sticky fail-closed function-level composition.
#print axioms QCore.ReturnOperandResiduals.joinVerdict_non_safe_left
#print axioms QCore.ReturnOperandResiduals.joinVerdict_non_safe_right
#print axioms QCore.ReturnOperandResiduals.foldl_joinVerdict_non_safe
#print axioms QCore.ReturnOperandResiduals.functionVerdict_refuses_on_any_refusal
