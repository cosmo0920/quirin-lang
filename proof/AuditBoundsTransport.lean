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

import QCore.BoundsTransport

/-! Audited companion to CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS (gateway rules 14h-14j). -/

#print axioms QCore.BoundsTransport.the_empty_table_changes_nothing
#print axioms QCore.BoundsTransport.its_own_body_keeps_it
#print axioms QCore.BoundsTransport.a_refuted_declaration_is_withdrawn
#print axioms QCore.BoundsTransport.a_withdrawal_never_accuses
#print axioms QCore.BoundsTransport.a_caller_of_a_refuted_declaration_is_never_safe
#print axioms QCore.BoundsTransport.mem_bounds_table_iff
#print axioms QCore.BoundsTransport.the_table_is_stable_across_phases
#print axioms QCore.BoundsTransport.bounds_publication_settled_iff
#print axioms QCore.BoundsTransport.a_bounds_refutation_outside_the_table_refuses
#print axioms QCore.BoundsTransport.a_settled_bounds_publication_never_certifies_a_refuted_caller
#print axioms QCore.BoundsTransport.a_bounds_phase_refuting_less_is_settled
#print axioms QCore.BoundsTransport.a_stable_bounds_table_is_always_settled
#print axioms QCore.BoundsTransport.an_unsettled_bounds_phase_would_have_certified_its_caller
#print axioms QCore.BoundsTransport.a_tip_is_in_force_iff
#print axioms QCore.BoundsTransport.an_out_of_force_tip_is_held
#print axioms QCore.BoundsTransport.a_tip_assumption_is_listed_iff_in_force
#print axioms QCore.BoundsTransport.checkpoint_reused_iff_identity_equal
#print axioms QCore.BoundsTransport.changed_bounds_env_refuses_reuse
#print axioms QCore.BoundsTransport.changed_bounds_table_refuses_reuse
#print axioms QCore.BoundsTransport.selection_mismatch_refuses_reuse
#print axioms QCore.BoundsTransport.composition_refuses_bounds_without_carried_selection
#print axioms QCore.BoundsTransport.composition_admits_bounds_when_carried
#print axioms QCore.BoundsTransport.agreement_preserves_review_hold
#print axioms QCore.BoundsTransport.inherited_review_marker_holds_child
#print axioms QCore.BoundsTransport.changed_parent_invalidates_child_pin
#print axioms QCore.BoundsTransport.disagreeing_quant_pred_refused
#print axioms QCore.BoundsTransport.disagreeing_count_refused
#print axioms QCore.BoundsTransport.dropped_review_marker_refused
#print axioms QCore.BoundsTransport.tip_vectors_hold
#print axioms QCore.BoundsTransport.tip_vectors_count
#print axioms QCore.BoundsTransport.checkpoint_vectors_hold
#print axioms QCore.BoundsTransport.checkpoint_vectors_count
