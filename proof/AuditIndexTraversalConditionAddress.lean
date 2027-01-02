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

import QCore.IndexTraversalConditionAddress

/-! Audited Lean companion to card W43-INDEX-TRAVERSAL-CONDITION-ADDRESS. -/

#print axioms QCore.IndexTraversalConditionAddress.call_in_condition_refuses
#print axioms QCore.IndexTraversalConditionAddress.braces_in_condition_refuses
#print axioms QCore.IndexTraversalConditionAddress.write_or_step_in_condition_refuses
#print axioms QCore.IndexTraversalConditionAddress.non_equality_op_refuses
#print axioms QCore.IndexTraversalConditionAddress.other_address_kind_refuses
#print axioms QCore.IndexTraversalConditionAddress.undeclared_pointer_refuses
#print axioms QCore.IndexTraversalConditionAddress.untyped_root_refuses
#print axioms QCore.IndexTraversalConditionAddress.union_or_unaddressable_member_refuses
#print axioms QCore.IndexTraversalConditionAddress.descriptor_refuses
#print axioms QCore.IndexTraversalConditionAddress.deref_member_emits_base_obligation
#print axioms QCore.IndexTraversalConditionAddress.object_member_emits_no_base_obligation
#print axioms QCore.IndexTraversalConditionAddress.deref_chain_emits_base_and_chain_obligations
#print axioms QCore.IndexTraversalConditionAddress.released_base_deref_refuses
#print axioms QCore.IndexTraversalConditionAddress.unchecked_nullable_base_deref_refuses
#print axioms QCore.IndexTraversalConditionAddress.live_nonnull_base_deref_is_clean
#print axioms QCore.IndexTraversalConditionAddress.unbound_base_deref_is_clean
#print axioms QCore.IndexTraversalConditionAddress.object_member_preserves_state_cleanly
#print axioms QCore.IndexTraversalConditionAddress.invalid_chain_link_refuses
#print axioms QCore.IndexTraversalConditionAddress.desugared_condition_preserves_short_circuit_address_check
#print axioms QCore.IndexTraversalConditionAddress.admission_vectors_hold
