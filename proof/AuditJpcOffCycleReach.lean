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

import QCore.JpcOffCycleReach
#print axioms QCore.JpcOffCycleReach.reachPlus_extends_reach
#print axioms QCore.JpcOffCycleReach.reachPlus_implies_steps
#print axioms QCore.JpcOffCycleReach.steps_implies_reachPlus
#print axioms QCore.JpcOffCycleReach.off_cycle_node_cannot_reenter_in_execution
#print axioms QCore.JpcOffCycleReach.trace_mem_implies_reach
#print axioms QCore.JpcOffCycleReach.reach_iff_exists_trace
#print axioms QCore.JpcOffCycleReach.trace_head_reachable_from_tail
#print axioms QCore.JpcOffCycleReach.off_cycle_node_visited_at_most_once
#print axioms QCore.JpcOffCycleReach.off_cycle_site_sound_in_cyclic_graph
#print axioms QCore.JpcOffCycleReach.on_cycle_site_filtered_vacuously_sound
#print axioms QCore.JpcOffCycleReach.cyclicExample_has_no_global_rank
#print axioms QCore.JpcOffCycleReach.cyclicExample_node0_visited_at_most_once
#print axioms QCore.JpcOffCycleReach.cyclicExample_node3_visited_at_most_once
#print axioms QCore.JpcOffCycleReach.cyclicExample_node1_can_be_visited_twice
