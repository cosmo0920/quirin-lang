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

import QCore.SchedDestroyerPremises

/-! Audited companion to `SCHED-DESTROYER-PREMISES`. -/

-- Seven open source-truth premises inventory.
#print axioms QCore.SchedDestroyerPremises.allSchedPremises_length
#print axioms QCore.SchedDestroyerPremises.mem_allSchedPremises
#print axioms QCore.SchedDestroyerPremises.atomName_injective

-- Envelope coverage and obligation encoding.
#print axioms QCore.SchedDestroyerPremises.destroyerCarried_preserves_all_seven
#print axioms QCore.SchedDestroyerPremises.uncovered_premise_is_open
#print axioms QCore.SchedDestroyerPremises.uncovered_premise_makes_hasOpen_true
#print axioms QCore.SchedDestroyerPremises.empty_envelope_hasOpen
#print axioms QCore.SchedDestroyerPremises.full_envelope_hasOpen_false
#print axioms QCore.SchedDestroyerPremises.coversAll_iff_not_hasOpen

-- Rule 51 helper-composition gate.
#print axioms QCore.SchedDestroyerPremises.helperComposition_closed_empty_not_open
#print axioms QCore.SchedDestroyerPremises.helperComposition_unread_is_open
#print axioms QCore.SchedDestroyerPremises.helperComposition_opened_is_open
#print axioms QCore.SchedDestroyerPremises.helperComposition_nonempty_is_open
#print axioms QCore.SchedDestroyerPremises.combined_hasOpen_of_uncovered_premise
#print axioms QCore.SchedDestroyerPremises.combined_hasOpen_of_non_closed_empty_cb

-- Declaration-grain reachability, propagation, fail-closedness, and isolation.
#print axioms QCore.SchedDestroyerPremises.direct_caller_reaches
#print axioms QCore.SchedDestroyerPremises.transitive_caller_reaches
#print axioms QCore.SchedDestroyerPremises.reaching_row_carries_all_seven_premises
#print axioms QCore.SchedDestroyerPremises.reaching_row_carries_helper_composition
#print axioms QCore.SchedDestroyerPremises.reaching_row_uncovered_premise_never_safe
#print axioms QCore.SchedDestroyerPremises.reaching_row_empty_envelope_moves_safe_to_unknown
#print axioms QCore.SchedDestroyerPremises.reaching_row_non_closed_empty_cb_never_safe
#print axioms QCore.SchedDestroyerPremises.applySchedRow_never_improves
#print axioms QCore.SchedDestroyerPremises.applySchedRow_preserves_unsafe
#print axioms QCore.SchedDestroyerPremises.non_reaching_row_unaffected
#print axioms QCore.SchedDestroyerPremises.applySchedRow_preserves_wellFormed

-- Concrete conformance witness.
#print axioms QCore.SchedDestroyerPremises.concrete_sched_destroyer_premises_witness
