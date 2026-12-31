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

import QCore.ChainNestedAggregate

/-! Audited Lean companion to card W44-CHAIN-NESTED-AGGREGATE. -/

#print axioms QCore.ChainNestedAggregate.bad_step_fails_closed
#print axioms QCore.ChainNestedAggregate.union_embedded_field_fails_closed
#print axioms QCore.ChainNestedAggregate.incomplete_embedded_struct_fails_closed
#print axioms QCore.ChainNestedAggregate.ambiguous_embedded_struct_fails_closed
#print axioms QCore.ChainNestedAggregate.volatile_embedded_field_fails_closed
#print axioms QCore.ChainNestedAggregate.array_embedded_field_fails_closed
#print axioms QCore.ChainNestedAggregate.pointer_with_dot_fails_closed
#print axioms QCore.ChainNestedAggregate.embedded_struct_with_arrow_fails_closed
#print axioms QCore.ChainNestedAggregate.incomplete_final_record_fails_closed
#print axioms QCore.ChainNestedAggregate.union_final_record_fails_closed
#print axioms QCore.ChainNestedAggregate.ambiguous_final_record_fails_closed
#print axioms QCore.ChainNestedAggregate.beyond_depth_limit_fails_closed
#print axioms QCore.ChainNestedAggregate.single_selection_is_not_nested_chain
#print axioms QCore.ChainNestedAggregate.dot_step_stays_in_same_object
#print axioms QCore.ChainNestedAggregate.walkSteps_eq_walk_derefLinks
#print axioms QCore.ChainNestedAggregate.resolvesSteps_eq_resolves
#print axioms QCore.ChainNestedAggregate.arrow_before_dot_retains_obligation
#print axioms QCore.ChainNestedAggregate.arrow_after_dot_retains_obligation
#print axioms QCore.ChainNestedAggregate.tracked_root_refusal_preserved_across_dot
#print axioms QCore.ChainNestedAggregate.tracked_link_after_dot_needs_bound_place
#print axioms QCore.ChainNestedAggregate.tracked_link_before_dot_refuses_released_child
#print axioms QCore.ChainNestedAggregate.admits_arrow_dot_chain
#print axioms QCore.ChainNestedAggregate.admits_arrow_dot_arrow_chain
#print axioms QCore.ChainNestedAggregate.tracked_live_root_dot_resolves
#print axioms QCore.ChainNestedAggregate.tracked_live_child_then_dot_resolves
#print axioms QCore.ChainNestedAggregate.tracked_released_child_then_dot_refuses
