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

import QCore.ArrayRefinement
import QCore.Vectors.ArrayRefinementVectors

#print axioms QCore.ArrayRefinement.safe_implies_in_bounds
#print axioms QCore.ArrayRefinement.unknown_extent_never_safe
#print axioms QCore.ArrayRefinement.join_sound_left
#print axioms QCore.ArrayRefinement.join_sound_right
#print axioms QCore.ArrayRefinement.subsumes_sound
#print axioms QCore.ArrayRefinement.narrowGe_sound
#print axioms QCore.ArrayRefinement.narrowLe_sound
#print axioms QCore.ArrayRefinement.narrowLt_sound
#print axioms QCore.ArrayRefinement.c11_unsigned_lt_implies_nonneg
#print axioms QCore.ArrayRefinement.narrow_unsigned_lt_sound
#print axioms QCore.ArrayRefinement.unsigned_field_guarded_in_bounds
#print axioms QCore.ArrayRefinement.short_circuit_and_sound
#print axioms QCore.ArrayRefinement.short_circuit_or_sound
#print axioms QCore.ArrayRefinement.nul_terminated_scan_in_bounds
#print axioms QCore.ArrayRefinement.bounded_loop_inc_sound
#print axioms QCore.ArrayRefinement.ternary_narrow_sound
#print axioms QCore.ArrayRefinement.ptr_within_remaining_nonneg
#print axioms QCore.ArrayRefinement.ptr_within_offset_nonneg
#print axioms QCore.ArrayRefinement.addConst_sound
#print axioms QCore.ArrayRefinement.scalePos_sound
#print axioms QCore.ArrayRefinement.modPos_sound
#print axioms QCore.ArrayRefinement.clamp_in_place_sound
#print axioms QCore.ArrayRefinement.do_while_monotone_entry_sound
#print axioms QCore.ArrayRefinement.monotone_loop_preserves_lo_sound
#print axioms QCore.ArrayRefinement.addr_of_one_past_end_sound
#print axioms QCore.ArrayRefinement.range_survives_sound
#print axioms QCore.ArrayRefinement.range_survives_iff_unchangeable
#print axioms QCore.ArrayRefinement.kept_range_admits_out_of_bounds
#print axioms QCore.ArrayRefinement.wrapTo_of_in_range
#print axioms QCore.ArrayRefinement.wrapTo_in_range
#print axioms QCore.ArrayRefinement.converted_sound
#print axioms QCore.ArrayRefinement.kept_range_across_narrowing_is_out_of_bounds
#print axioms QCore.ArrayRefinement.unsigned_decrement_wraps
#print axioms QCore.ArrayRefinement.unsigned_increment_loses_lower_bound
#print axioms QCore.ArrayRefinement.loop_invariant_sound
#print axioms QCore.ArrayRefinement.first_pass_range_is_not_invariant
#print axioms QCore.ArrayRefinement.post_loop_bound_sound
#print axioms QCore.ArrayRefinement.post_loop_bound_needs_an_unwritten_counter
#print axioms QCore.ArrayRefinement.compared_sum_sound
#print axioms QCore.ArrayRefinement.compared_wrapped_sum_is_no_bound
#print axioms QCore.ArrayRefinement.terminated_length_bounded
#print axioms QCore.ArrayRefinement.store_ends_the_length
#print axioms QCore.ArrayRefinement.masked_le_both
#print axioms QCore.ArrayRefinement.store_ends_an_element_bound
#print axioms QCore.ArrayRefinement.narrow_counter_turns_negative
#print axioms QCore.ArrayRefinement.nonneg_difference_narrows_to_negative

#print axioms QCore.Vectors.ArrayRefinementVectors.range_survives_vectors_count
#print axioms QCore.Vectors.ArrayRefinementVectors.range_survives_vectors_hold
#print axioms QCore.Vectors.ArrayRefinementVectors.range_survives_dest_only_call_vectors_count
#print axioms QCore.Vectors.ArrayRefinementVectors.range_survives_dest_only_call_vectors_hold
#print axioms QCore.Vectors.ArrayRefinementVectors.converted_vectors_count
#print axioms QCore.Vectors.ArrayRefinementVectors.converted_vectors_hold
#print axioms QCore.ArrayRefinement.c_bool_index_in_bounds
#print axioms QCore.ArrayRefinement.two_pass_validated_prefix_in_bounds
#print axioms QCore.ArrayRefinement.store_ends_a_validated_prefix
#print axioms QCore.ArrayRefinement.stepped_over_element_is_not_validated
#print axioms QCore.ArrayRefinement.negated_operand_sum_is_out_of_bounds
#print axioms QCore.ArrayRefinement.range_survives_dest_only_call_sound
#print axioms QCore.ArrayRefinement.range_survives_dest_only_call_iff_unchangeable
#print axioms QCore.ArrayRefinement.dest_only_call_disjoint_local_array_preserves_address_taken
#print axioms QCore.ArrayRefinement.dest_only_call_overlap_or_unknown_dst_invalidates
#print axioms QCore.ArrayRefinement.const_plus_index_sound
#print axioms QCore.ArrayRefinement.unsigned_for_lower_bound_invariant
#print axioms QCore.ArrayRefinement.unsigned_for_at_max_wraps_to_zero
#print axioms QCore.ArrayRefinement.countdown_for_upper_bound_invariant
#print axioms QCore.ArrayRefinement.unsigned_countdown_at_zero_wraps
#print axioms QCore.ArrayRefinement.while_step_post_bound_sound
#print axioms QCore.ArrayRefinement.while_break_misses_exit_lower_bound
#print axioms QCore.ArrayRefinement.separate_counter_for_bound_sound
#print axioms QCore.ArrayRefinement.separate_counter_double_increment_exceeds_bound
#print axioms QCore.ArrayRefinement.forward_label_join_sound
#print axioms QCore.ArrayRefinement.backward_goto_breaks_forward_join
#print axioms QCore.ArrayRefinement.cast_unsigned_or_guard_in_bounds
#print axioms QCore.ArrayRefinement.narrowing_unsigned_cast_admits_oob
#print axioms QCore.ArrayRefinement.unsigned_cast_lower_bound_admits_negative
#print axioms QCore.ArrayRefinement.nonneg_sum_upper_bound_sound
#print axioms QCore.ArrayRefinement.bounded_unsigned_sum_upper_bound_sound
#print axioms QCore.ArrayRefinement.sum_with_negative_operand_admits_oob
#print axioms QCore.ArrayRefinement.sum_upper_bound_does_not_imply_nonneg
#print axioms QCore.ArrayRefinement.call_ret_le_arg_in_bounds
#print axioms QCore.ArrayRefinement.call_ret_lt_arg_in_bounds
#print axioms QCore.ArrayRefinement.call_ret_wrong_bound_admits_oob
#print axioms QCore.ArrayRefinement.call_ret_signed_neg_one_admits_oob
#print axioms QCore.ArrayRefinement.admits_iff_satisfies
#print axioms QCore.ArrayRefinement.snprintf_return_unbounded_by_size
#print axioms QCore.ArrayRefinement.classifySnprintfWrite_safe_implies_in_bounds
#print axioms QCore.ArrayRefinement.classifySnprintfWrite_unsafe_has_witness
#print axioms QCore.ArrayRefinement.classifySnprintfWrite_guarded_safe
#print axioms QCore.ArrayRefinement.classifySnprintfWrite_unproved_guard_unknown
#print axioms QCore.ArrayRefinement.classifySnprintfWrite_unproved_len_unknown
#print axioms QCore.ArrayRefinement.classifySnprintfWrite_short_len_unknown
#print axioms QCore.ArrayRefinement.cmt_log_vsnprintf_overrun_trichotomy
