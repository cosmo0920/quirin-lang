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

import QCore.CtComposedEpochProofLegs

-- Card CTP-5: audit of the composed-epoch proof legs (CT22, CT23, CT25).
#print axioms QCore.CtComposedEpochProofLegs.mixNats
#print axioms QCore.CtComposedEpochProofLegs.ct22PublishedFigures
#print axioms QCore.CtComposedEpochProofLegs.ct23RefusalFigures
#print axioms QCore.CtComposedEpochProofLegs.ct25PublishedFigures

-- CT22
#print axioms QCore.CtComposedEpochProofLegs.ct22_credit_split_conserved
#print axioms QCore.CtComposedEpochProofLegs.ct22_no_child_live_at_opening
#print axioms QCore.CtComposedEpochProofLegs.ct22_opening_discards_parent_local_remainder
#print axioms QCore.CtComposedEpochProofLegs.ct22_region_erases
#print axioms QCore.CtComposedEpochProofLegs.ct22_before_join_control_has_live_child
#print axioms QCore.CtComposedEpochProofLegs.ct22_spent_out_control_abandons_zero
#print axioms QCore.CtComposedEpochProofLegs.ct22_composed_digest

-- CT23
#print axioms QCore.CtComposedEpochProofLegs.ct23_abandoning_plan_refused
#print axioms QCore.CtComposedEpochProofLegs.ct23_restored_control_admitted
#print axioms QCore.CtComposedEpochProofLegs.ct23_partial_control_conserved
#print axioms QCore.CtComposedEpochProofLegs.ct23_minted_control_refused
#print axioms QCore.CtComposedEpochProofLegs.ct23_refusal_digest

-- CT25
#print axioms QCore.CtComposedEpochProofLegs.ct25_credit_split_conserved
#print axioms QCore.CtComposedEpochProofLegs.ct25_loan_refuses_release_and_join_restores_destruction
#print axioms QCore.CtComposedEpochProofLegs.ct25_adopted_then_dropped_control_erases_duty
#print axioms QCore.CtComposedEpochProofLegs.ct25_composed_digest
