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

import QCore.ChainSubscript

/-! Audited Lean companion to card W44-CHAIN-SUBSCRIPT. -/

#print axioms QCore.ChainSubscript.bad_subscript_step_fails_closed
#print axioms QCore.ChainSubscript.non_scalar_index_fails_closed
#print axioms QCore.ChainSubscript.mutating_index_fails_closed
#print axioms QCore.ChainSubscript.call_index_fails_closed
#print axioms QCore.ChainSubscript.nested_subscript_index_fails_closed
#print axioms QCore.ChainSubscript.union_array_fails_closed
#print axioms QCore.ChainSubscript.incomplete_struct_fails_closed
#print axioms QCore.ChainSubscript.ambiguous_struct_fails_closed
#print axioms QCore.ChainSubscript.volatile_array_fails_closed
#print axioms QCore.ChainSubscript.flexible_or_multidim_array_fails_closed
#print axioms QCore.ChainSubscript.incomplete_final_record_fails_closed
#print axioms QCore.ChainSubscript.union_final_record_fails_closed
#print axioms QCore.ChainSubscript.beyond_selection_limit_fails_closed
#print axioms QCore.ChainSubscript.embedded_array_subscript_same_object
#print axioms QCore.ChainSubscript.pointer_subscript_carries_deref_obligation
#print axioms QCore.ChainSubscript.walkSubscriptSteps_eq_walk_derefLinks
#print axioms QCore.ChainSubscript.resolvesSubscriptSteps_eq_resolves
#print axioms QCore.ChainSubscript.released_or_invalid_root_before_subscript_refuses
#print axioms QCore.ChainSubscript.released_root_accused_identically_to_arrow
#print axioms QCore.ChainSubscript.unlinked_pointer_member_before_subscript_refuses
#print axioms QCore.ChainSubscript.released_child_before_subscript_refuses
#print axioms QCore.ChainSubscript.admits_root_subscript_chain
#print axioms QCore.ChainSubscript.admits_embedded_array_member_subscript_chain
#print axioms QCore.ChainSubscript.tracked_live_root_embedded_subscript_resolves
#print axioms QCore.ChainSubscript.tracked_live_child_pointer_subscript_resolves
#print axioms QCore.ChainSubscript.tracked_released_child_pointer_subscript_refuses
