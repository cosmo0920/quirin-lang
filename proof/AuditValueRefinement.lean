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

import QCore.ValueRefinement

#print axioms QCore.ValueRefinement.checkRange_top_is_unknown
#print axioms QCore.ValueRefinement.checkRange_safe_implies_in_domain
#print axioms QCore.ValueRefinement.checkRange_unsafe_implies_out_of_domain
#print axioms QCore.ValueRefinement.join_contains_left
#print axioms QCore.ValueRefinement.join_contains_right
#print axioms QCore.ValueRefinement.add_interval_sound
#print axioms QCore.ValueRefinement.sub_interval_sound
#print axioms QCore.ValueRefinement.checkAdd_safe_no_overflow
#print axioms QCore.ValueRefinement.checkSub_safe_no_overflow
#print axioms QCore.ValueRefinement.checkCast_safe_preserves_value
#print axioms QCore.ValueRefinement.base_join_preserves_left
#print axioms QCore.ValueRefinement.base_join_preserves_right
#print axioms QCore.ValueRefinement.derived_value_refinement_inherits_base_bounds
