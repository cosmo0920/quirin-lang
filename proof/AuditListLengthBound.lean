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

import QCore.ListLengthBound

/-! Audited companion to W45-FB-LIST-FINITENESS-PREMISE (a list-length bound under a declared list-finiteness premise, gateway rule 48). -/

#print axioms QCore.ListLengthBound.a_link_preserving_frame_fixes_the_links
#print axioms QCore.ListLengthBound.cursor_is_the_walk
#print axioms QCore.ListLengthBound.safe_cursor_is_the_plain_cursor
#print axioms QCore.ListLengthBound.a_prefix_of_a_run_is_a_run
#print axioms QCore.ListLengthBound.the_loop_exits_after_the_length
#print axioms QCore.ListLengthBound.the_full_run_has_the_length
#print axioms QCore.ListLengthBound.run_length_bounded
#print axioms QCore.ListLengthBound.safe_run_length_bounded
#print axioms QCore.ListLengthBound.measure_positive_while_running
#print axioms QCore.ListLengthBound.measure_decreases_by_one
#print axioms QCore.ListLengthBound.appending_cursor
#print axioms QCore.ListLengthBound.walk_appending
#print axioms QCore.ListLengthBound.every_inserted_state_is_well_formed
#print axioms QCore.ListLengthBound.an_inserting_body_never_exits
#print axioms QCore.ListLengthBound.an_ill_formed_list_never_exits
#print axioms QCore.ListLengthBound.the_ill_formed_list_has_no_length
#print axioms QCore.ListLengthBound.an_admitted_shape_meets_the_premises
#print axioms QCore.ListLengthBound.an_undeclared_head_is_refused
#print axioms QCore.ListLengthBound.a_frame_writing_links_is_refused
#print axioms QCore.ListLengthBound.a_frame_writing_head_is_refused
#print axioms QCore.ListLengthBound.an_undefined_callee_is_refused
#print axioms QCore.ListLengthBound.a_non_traversal_is_refused
#print axioms QCore.ListLengthBound.recording_a_fact_keeps_the_verdict
#print axioms QCore.ListLengthBound.recording_facts_keeps_the_verdict
#print axioms QCore.ListLengthBound.decide_vectors_hold
#print axioms QCore.ListLengthBound.walk_add
#print axioms QCore.ListLengthBound.walk_nodes_distinct
#print axioms QCore.ListLengthBound.concrete_unlink_preserves_suffix
#print axioms QCore.ListLengthBound.frame_keeps_links_implies_concrete_unlink
#print axioms QCore.ListLengthBound.suffix_links_preserved
#print axioms QCore.ListLengthBound.safe_pair_under_unlink_current
#print axioms QCore.ListLengthBound.safe_unlink_current_preserves_saved
#print axioms QCore.ListLengthBound.safe_unlink_current_exits_after_length
#print axioms QCore.ListLengthBound.safe_unlink_current_run_bounded
#print axioms QCore.ListLengthBound.safe_concrete_unlink_run_bounded
#print axioms QCore.ListLengthBound.safe_unlink_current_measure_positive
#print axioms QCore.ListLengthBound.safe_unlink_current_measure_decreases
#print axioms QCore.ListLengthBound.unlinkCurrent_well_formed
#print axioms QCore.ListLengthBound.unlinkCurrent_is_concrete_unlink
#print axioms QCore.ListLengthBound.unlinkCurrent_safe_exits
#print axioms QCore.ListLengthBound.plain_unlink_current_never_exits
#print axioms QCore.ListLengthBound.unlinkSaved_well_formed
#print axioms QCore.ListLengthBound.safe_unlink_saved_never_exits
#print axioms QCore.ListLengthBound.unlink_current_admitted_iff
#print axioms QCore.ListLengthBound.non_safe_unlink_refused
#print axioms QCore.ListLengthBound.non_current_unlink_refused
#print axioms QCore.ListLengthBound.extra_link_write_refused
#print axioms QCore.ListLengthBound.unlink_current_vectors_hold
#print axioms QCore.ListLengthBound.root_stable_fixes_root
#print axioms QCore.ListLengthBound.frame_keeps_chain_fields_fixes_field
#print axioms QCore.ListLengthBound.follow_chain_invariant
#print axioms QCore.ListLengthBound.chain_head_invariant
#print axioms QCore.ListLengthBound.chain_head_run_bounded
#print axioms QCore.ListLengthBound.safe_chain_head_run_bounded
#print axioms QCore.ListLengthBound.chainCounter_well_formed
#print axioms QCore.ListLengthBound.chainCounter_keeps_links
#print axioms QCore.ListLengthBound.rewritten_chain_head_not_invariant
#print axioms QCore.ListLengthBound.rewritten_chain_never_exits
#print axioms QCore.ListLengthBound.merge_duplicate_is_ambiguous
#print axioms QCore.ListLengthBound.compose_refuses_unread
#print axioms QCore.ListLengthBound.compose_refuses_interposable
#print axioms QCore.ListLengthBound.compose_refuses_ambiguous
#print axioms QCore.ListLengthBound.compose_refuses_duplicate_merge
#print axioms QCore.ListLengthBound.compose_refuses_link_write
#print axioms QCore.ListLengthBound.compose_refuses_opaque
#print axioms QCore.ListLengthBound.compose_refuses_head_write
#print axioms QCore.ListLengthBound.compose_worklist_sound
#print axioms QCore.ListLengthBound.fold_links_invariant
#print axioms QCore.ListLengthBound.fold_deref_invariant
#print axioms QCore.ListLengthBound.external_frame_keeps_links
#print axioms QCore.ListLengthBound.external_frame_keeps_chain_fields
#print axioms QCore.ListLengthBound.external_frame_chain_head_run_bounded
#print axioms QCore.ListLengthBound.clean_cross_unit_cycle_terminates_and_admits
#print axioms QCore.ListLengthBound.dirty_link_cross_unit_cycle_refused
#print axioms QCore.ListLengthBound.dirty_opaque_cross_unit_cycle_refused
