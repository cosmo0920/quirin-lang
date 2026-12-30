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

import QCore.WidenedOutSlotDelivery
import QCore.Vectors.WidenedOutSlotDeliveryVectors

/-! Audited companion to CUSTODY-BREAKAGE-OUT-PARAMETER-SINK: per-site
delivery for a sanctioned out slot holding a join of mutually exclusive fresh
sites. -/

#print axioms QCore.WidenedOutSlotDelivery.recordCoLive_monotone
#print axioms QCore.WidenedOutSlotDelivery.recordCoLive_marks_existing_live
#print axioms QCore.WidenedOutSlotDelivery.recordCoLive_marks_self_reacquisition
#print axioms QCore.WidenedOutSlotDelivery.joinCoLive_comm
#print axioms QCore.WidenedOutSlotDelivery.joinCoLive_assoc
#print axioms QCore.WidenedOutSlotDelivery.joinCoLive_idem
#print axioms QCore.WidenedOutSlotDelivery.joinCoLive_monotone_left
#print axioms QCore.WidenedOutSlotDelivery.joinCoLive_monotone_right
#print axioms QCore.WidenedOutSlotDelivery.disjoint_branches_stay_mutually_exclusive
#print axioms QCore.WidenedOutSlotDelivery.sequential_acquisitions_refute_mutual_exclusivity
#print axioms QCore.WidenedOutSlotDelivery.self_reacquisition_refutes_mutual_exclusivity
#print axioms QCore.WidenedOutSlotDelivery.mutually_exclusive_at_most_one_live
#print axioms QCore.WidenedOutSlotDelivery.slotDeliverable_requires_sanctioned
#print axioms QCore.WidenedOutSlotDelivery.slotDeliverable_requires_known
#print axioms QCore.WidenedOutSlotDelivery.slotDeliverable_requires_mutually_exclusive
#print axioms QCore.WidenedOutSlotDelivery.slotDeliverable_requires_all_live
#print axioms QCore.WidenedOutSlotDelivery.slotDeliverable_requires_all_fresh
#print axioms QCore.WidenedOutSlotDelivery.slotDeliverable_requires_disjoint_claims
#print axioms QCore.Vectors.WidenedOutSlotDeliveryVectors.slot_vectors_hold
