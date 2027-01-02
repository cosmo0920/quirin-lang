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

import QCore.StaticTableResiduals

/-! Audited companion to CG15-STATIC-TABLE-RESIDUALS (gateway rule 11h). -/

#print axioms QCore.StaticTableResiduals.decide_admitted_iff
#print axioms QCore.StaticTableResiduals.decide_refused_iff
#print axioms QCore.StaticTableResiduals.tagged_static_scalar_table_admitted
#print axioms QCore.StaticTableResiduals.static_const_string_array_admitted
#print axioms QCore.StaticTableResiduals.static_object_address_admitted
#print axioms QCore.StaticTableResiduals.untagged_anonymous_struct_table_refused
#print axioms QCore.StaticTableResiduals.pointer_bearing_table_mutation_refused
#print axioms QCore.StaticTableResiduals.tracked_store_into_static_buffer_refused
#print axioms QCore.StaticTableResiduals.volatile_static_custody_decision_refused
#print axioms QCore.StaticTableResiduals.refused_is_sticky
#print axioms QCore.StaticTableResiduals.run_refused_is_sticky
#print axioms QCore.StaticTableResiduals.admitted_static_op_preserves_frame
#print axioms QCore.StaticTableResiduals.refused_static_op_sets_refused
#print axioms QCore.StaticTableResiduals.refused_static_op_always_unknown
#print axioms QCore.StaticTableResiduals.refused_static_op_never_safe
#print axioms QCore.StaticTableResiduals.tracked_buffer_store_escapes_frame
#print axioms QCore.StaticTableResiduals.tracked_buffer_store_refuses_not_leak
#print axioms QCore.StaticTableResiduals.tracked_buffer_store_never_safe
#print axioms QCore.StaticTableResiduals.volatile_custody_decision_refuses
#print axioms QCore.StaticTableResiduals.volatile_custody_decision_never_safe
#print axioms QCore.StaticTableResiduals.volatile_neutral_branch_preserves_verdict
#print axioms QCore.StaticTableResiduals.tagged_scalar_table_read_is_safe
#print axioms QCore.StaticTableResiduals.static_const_string_array_read_is_safe
#print axioms QCore.StaticTableResiduals.static_object_address_borrow_is_safe
#print axioms QCore.StaticTableResiduals.admitted_static_read_with_local_alloc_free_is_safe
#print axioms QCore.StaticTableResiduals.admitted_static_read_does_not_mask_local_leak
#print axioms QCore.StaticTableResiduals.residual_table_names_unique
#print axioms QCore.StaticTableResiduals.unlisted_residual_refused
