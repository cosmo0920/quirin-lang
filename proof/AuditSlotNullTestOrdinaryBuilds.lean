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

import QCore.SlotNullTestOrdinaryBuilds

/-! Audited companion to SLOT-NULL-TEST-ORDINARY-BUILDS. -/

#print axioms QCore.SlotNullTestOrdinaryBuilds.eligibility_vectors_hold
#print axioms QCore.SlotNullTestOrdinaryBuilds.refinement_vectors_hold
#print axioms QCore.SlotNullTestOrdinaryBuilds.non_out_formal_is_never_eligible
#print axioms QCore.SlotNullTestOrdinaryBuilds.reassigned_slot_pointer_is_never_eligible
#print axioms QCore.SlotNullTestOrdinaryBuilds.aliased_slot_pointer_is_never_eligible
#print axioms QCore.SlotNullTestOrdinaryBuilds.eligible_slot_requires_out_stable_unaliased
#print axioms QCore.SlotNullTestOrdinaryBuilds.unwritten_slot_fails_closed
#print axioms QCore.SlotNullTestOrdinaryBuilds.ambiguous_slot_fails_closed
#print axioms QCore.SlotNullTestOrdinaryBuilds.null_const_nonnull_edge_infeasible
#print axioms QCore.SlotNullTestOrdinaryBuilds.null_const_null_edge_refined
#print axioms QCore.SlotNullTestOrdinaryBuilds.live_nonnull_null_edge_infeasible
#print axioms QCore.SlotNullTestOrdinaryBuilds.live_nonnull_nonnull_edge_refined
#print axioms QCore.SlotNullTestOrdinaryBuilds.live_nullable_partitions_edges
#print axioms QCore.SlotNullTestOrdinaryBuilds.ineligible_slot_fails_closed_and_records_no_premise
#print axioms QCore.SlotNullTestOrdinaryBuilds.admitted_refinement_records_deref_premise
#print axioms QCore.SlotNullTestOrdinaryBuilds.soundness_refined_implies_written_and_eligible
