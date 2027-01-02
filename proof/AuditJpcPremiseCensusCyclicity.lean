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

import QCore.JpcPremiseCensusCyclicity

/-! Audited companion to card `JPC-PREMISE-CENSUS-BLIND-TO-CYCLICITY`:
per-function cyclicity tagging, non-interference with the fail-closed
`release_site` gate, and cyclic vs acyclic consumer attribution. -/

#print axioms QCore.JpcPremiseCensusCyclicity.armOf_cyclic_iff
#print axioms QCore.JpcPremiseCensusCyclicity.armOf_acyclic_iff
#print axioms QCore.JpcPremiseCensusCyclicity.arms_disjoint
#print axioms QCore.JpcPremiseCensusCyclicity.recordVisit_preserves_function
#print axioms QCore.JpcPremiseCensusCyclicity.recordVisit_preserves_arm
#print axioms QCore.JpcPremiseCensusCyclicity.recordVisit_settles_iff_gate
#print axioms QCore.JpcPremiseCensusCyclicity.cyclicity_tag_never_changes_gate_decision
#print axioms QCore.JpcPremiseCensusCyclicity.recordVisit_fail_closed_on_any_premise
#print axioms QCore.JpcPremiseCensusCyclicity.cyclic_acyclic_partition_count
#print axioms QCore.JpcPremiseCensusCyclicity.cyclic_acyclic_visits_disjoint
#print axioms QCore.JpcPremiseCensusCyclicity.consumed_partition_count
#print axioms QCore.JpcPremiseCensusCyclicity.cyclic_consumed_requires_cyclic_and_settled
#print axioms QCore.JpcPremiseCensusCyclicity.acyclic_consumed_requires_acyclic_and_settled
#print axioms QCore.JpcPremiseCensusCyclicity.untagged_census_blind_to_cyclicity
#print axioms QCore.JpcPremiseCensusCyclicity.on_cycle_unattributed_site_never_consumed
