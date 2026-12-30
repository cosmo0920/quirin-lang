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

import QCore.MayAlias
import QCore.Vectors.MayAliasVectors

#print axioms QCore.Vectors.MayAliasVectors.access_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.access_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.pointed_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.pointed_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.related_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.related_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.source_read_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.source_read_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.pair_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.pair_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.live_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.live_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.held_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.held_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.owned_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.owned_vectors_count
#print axioms QCore.Vectors.MayAliasVectors.takes_over_vectors_hold
#print axioms QCore.Vectors.MayAliasVectors.takes_over_vectors_count
#print axioms QCore.MayAlias.every_dereference_is_refused_as_the_arrow
#print axioms QCore.MayAlias.the_arrow_reading_missed_an_element
#print axioms QCore.MayAlias.classes_of_one_object_are_related
#print axioms QCore.MayAlias.a_nameless_read_of_a_released_object_is_refused
#print axioms QCore.MayAlias.a_source_read_of_another_record_is_not_refused
#print axioms QCore.MayAlias.no_release_refuses_no_source_read
#print axioms QCore.MayAlias.a_file_scope_name_obliges
#print axioms QCore.MayAlias.the_rule_over_names_missed_a_file_scope_read
#print axioms QCore.MayAlias.a_loaded_read_obliges
#print axioms QCore.MayAlias.the_rule_over_names_missed_a_loaded_read
#print axioms QCore.MayAlias.a_read_through_a_name_of_a_released_object_is_refused
#print axioms QCore.MayAlias.a_source_read_of_a_name_is_refused_as_the_rule_over_names
#print axioms QCore.MayAlias.a_test_of_a_pointer_member_is_refused
#print axioms QCore.MayAlias.exact_zero_offset_is_comparable
#print axioms QCore.MayAlias.nonzero_or_unknown_offset_is_not_comparable
#print axioms QCore.MayAlias.a_nonzero_offset_read_is_not_discharged_by_inequality
#print axioms QCore.MayAlias.an_exact_zero_offset_read_is_discharged_by_inequality
#print axioms QCore.MayAlias.provenance_still_discharges_nonzero_offset_read
#print axioms QCore.MayAlias.element_inequality_distinction_is_load_bearing
#print axioms QCore.MayAlias.a_released_place_obliges
#print axioms QCore.MayAlias.a_read_after_a_release_of_a_place_is_refused
#print axioms QCore.MayAlias.provenance_discharges_a_released_place
#print axioms QCore.MayAlias.the_rule_over_names_missed_a_released_place
#print axioms QCore.MayAlias.a_void_release_without_provenance_is_unread
#print axioms QCore.MayAlias.a_fresh_local_void_release_keeps_its_declared_classes
#print axioms QCore.MayAlias.a_non_void_release_keeps_its_declared_classes
#print axioms QCore.MayAlias.a_void_release_without_provenance_refuses_any_record_read
#print axioms QCore.MayAlias.a_nameless_read_after_a_void_release_is_refused
#print axioms QCore.MayAlias.a_fresh_local_void_release_does_not_refuse_unrelated_record
#print axioms QCore.MayAlias.void_release_only_adds_refusals
#print axioms QCore.MayAlias.provenance_of_read_still_discharges_a_void_release
#print axioms QCore.MayAlias.the_rule_before_void_release_missed_a_released_void_pointer
#print axioms QCore.MayAlias.a_callee_released_member_is_in_place_classes
#print axioms QCore.MayAlias.a_callee_released_member_refuses_matching_read
#print axioms QCore.MayAlias.a_callee_released_member_transitively_refuses
#print axioms QCore.MayAlias.an_assigned_fresh_result_is_the_initialised_one
#print axioms QCore.MayAlias.another_assigned_value_withholds_the_fresh_local
#print axioms QCore.MayAlias.a_mutated_or_otherwise_declared_local_is_not_fresh
#print axioms QCore.MayAlias.an_unassigned_local_is_not_fresh
#print axioms QCore.MayAlias.a_callee_released_member_does_not_refuse_unrelated_record
#print axioms QCore.MayAlias.provenance_discharges_a_callee_released_member
#print axioms QCore.MayAlias.callee_released_member_only_adds_refusals
#print axioms QCore.MayAlias.the_rule_before_callee_release_missed_member_release
#print axioms QCore.MayAlias.a_jump_free_run_does_not_jump
#print axioms QCore.MayAlias.a_block_that_ends_in_return_is_left_by_return
#print axioms QCore.MayAlias.a_jump_leaves_the_block_without_returning
#print axioms QCore.MayAlias.a_node_after_a_call_has_a_run_through_it
#print axioms QCore.MayAlias.a_node_reached_around_the_cut_has_a_run_around_it
