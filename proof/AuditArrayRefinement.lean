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
