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

import QCore.ScalarAccessorReturn
#print axioms QCore.ScalarAccessorReturn.vectors_match
#print axioms QCore.ScalarAccessorReturn.admission_needs_every_fact
#print axioms QCore.ScalarAccessorReturn.admission_is_the_condition_admission
#print axioms QCore.ScalarAccessorReturn.a_pointer_result_function_refuses
#print axioms QCore.ScalarAccessorReturn.an_unread_pointee_refuses
#print axioms QCore.ScalarAccessorReturn.a_custody_result_refuses
#print axioms QCore.ScalarAccessorReturn.a_local_body_refuses
#print axioms QCore.ScalarAccessorReturn.call_errors_and_state_survive
#print axioms QCore.ScalarAccessorReturn.the_exit_keeps_the_complete_post_call_state
#print axioms QCore.ScalarAccessorReturn.the_value_decides_nothing
#print axioms QCore.ScalarAccessorReturn.bare_and_paren_extract_same_callee
#print axioms QCore.ScalarAccessorReturn.strip_parens_preserves_callee
#print axioms QCore.ScalarAccessorReturn.other_shape_never_extracts
#print axioms QCore.ScalarAccessorReturn.bare_and_paren_admit_identically
#print axioms QCore.ScalarAccessorReturn.bare_admission_requires_all_premises
#print axioms QCore.ScalarAccessorReturn.bare_non_scalar_result_refuses
#print axioms QCore.ScalarAccessorReturn.bare_custody_result_refuses
#print axioms QCore.ScalarAccessorReturn.bare_unread_pointee_refuses
#print axioms QCore.ScalarAccessorReturn.return_position_is_not_declaration_boundary
#print axioms QCore.ScalarAccessorReturn.return_position_never_poisons_declaration
#print axioms QCore.ScalarAccessorReturn.expression_position_never_poisons_declaration
#print axioms QCore.ScalarAccessorReturn.declaration_boundary_reads_candidate
#print axioms QCore.ScalarAccessorReturn.unary_preserves_callee
#print axioms QCore.ScalarAccessorReturn.scalar_cast_preserves_callee
#print axioms QCore.ScalarAccessorReturn.negated_paren_extracts_callee
#print axioms QCore.ScalarAccessorReturn.write_shape_never_extracts
#print axioms QCore.ScalarAccessorReturn.ptr_without_deref_never_extracts
#print axioms QCore.ScalarAccessorReturn.pointer_cast_never_extracts
#print axioms QCore.ScalarAccessorReturn.write_shape_never_admits
#print axioms QCore.ScalarAccessorReturn.ptr_without_deref_never_admits
#print axioms QCore.ScalarAccessorReturn.pointer_cast_never_admits
#print axioms QCore.ScalarAccessorReturn.wrapped_admission_requires_all_premises
#print axioms QCore.ScalarAccessorReturn.negated_value_decides_nothing
