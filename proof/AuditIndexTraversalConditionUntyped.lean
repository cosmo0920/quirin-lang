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

import QCore.IndexTraversalConditionUntyped

/-! Audited companion to `W43-INDEX-TRAVERSAL-CONDITION-UNTYPED`. -/

-- Verdict lattice helpers.
#print axioms QCore.IndexTraversalConditionUntyped.joinVerdict_safe_safe
#print axioms QCore.IndexTraversalConditionUntyped.joinVerdict_unknown_left
#print axioms QCore.IndexTraversalConditionUntyped.joinVerdict_unknown_right
#print axioms QCore.IndexTraversalConditionUntyped.joinVerdict_unknown_never_safe_left
#print axioms QCore.IndexTraversalConditionUntyped.joinVerdict_unknown_never_safe_right

-- Exact admission characterization.
#print axioms QCore.IndexTraversalConditionUntyped.conditionVerdict_safe_iff

-- Negative fail-closed controls.
#print axioms QCore.IndexTraversalConditionUntyped.unreadable_declarations_refused
#print axioms QCore.IndexTraversalConditionUntyped.call_or_brace_refused
#print axioms QCore.IndexTraversalConditionUntyped.empty_accesses_refused
#print axioms QCore.IndexTraversalConditionUntyped.any_untyped_access_refused
#print axioms QCore.IndexTraversalConditionUntyped.void_ptr_cast_refused
#print axioms QCore.IndexTraversalConditionUntyped.computed_byte_ptr_offset_refused
#print axioms QCore.IndexTraversalConditionUntyped.multi_star_base_refused
#print axioms QCore.IndexTraversalConditionUntyped.union_member_refused
#print axioms QCore.IndexTraversalConditionUntyped.bitfield_member_refused
#print axioms QCore.IndexTraversalConditionUntyped.incomplete_record_refused
#print axioms QCore.IndexTraversalConditionUntyped.unread_typedef_refused
#print axioms QCore.IndexTraversalConditionUntyped.writing_index_refused
#print axioms QCore.IndexTraversalConditionUntyped.undischarged_base_obligation_refused

-- Positive controls, composition, and frame preservation.
#print axioms QCore.IndexTraversalConditionUntyped.typed_scalar_member_arrow_certifies_safe
#print axioms QCore.IndexTraversalConditionUntyped.typed_scalar_member_dot_certifies_safe
#print axioms QCore.IndexTraversalConditionUntyped.typed_scalar_subscript_certifies_safe
#print axioms QCore.IndexTraversalConditionUntyped.typed_scalar_deref_certifies_safe
#print axioms QCore.IndexTraversalConditionUntyped.all_typed_scalar_accesses_certify_safe
#print axioms QCore.IndexTraversalConditionUntyped.admitted_condition_read_preserves_custody_frame
#print axioms QCore.IndexTraversalConditionUntyped.refused_condition_poisons_function_verdict
#print axioms QCore.IndexTraversalConditionUntyped.positive_conditions_compose_safe

-- Concrete conformance witness.
#print axioms QCore.IndexTraversalConditionUntyped.concrete_w43_index_traversal_condition_untyped_witness
