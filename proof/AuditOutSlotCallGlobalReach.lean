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

import QCore.OutSlotCallGlobalReach
import QCore.Vectors.OutSlotCallGlobalReachVectors

/-! Audited companion to card FQ-30 (gateway rule 11ra): a callee that may
write a non-automatic object poisons a bound out slot. -/

#print axioms QCore.OutSlotCallGlobalReach.no_kept_call_designates
#print axioms QCore.OutSlotCallGlobalReach.transfer_sound
#print axioms QCore.OutSlotCallGlobalReach.a_reaching_callee_poisons
#print axioms QCore.OutSlotCallGlobalReach.an_unread_call_poisons
#print axioms QCore.OutSlotCallGlobalReach.kept_only_when_all_excluded
#print axioms QCore.OutSlotCallGlobalReach.agrees_with_eleven_r_eight
#print axioms QCore.OutSlotCallGlobalReach.refines_eleven_r_eight
#print axioms QCore.OutSlotCallGlobalReach.the_old_reading_is_unsound
#print axioms QCore.OutSlotCallGlobalReach.the_reset_shape_poisons
#print axioms QCore.OutSlotCallGlobalReach.a_bodiless_scalar_call_keeps
#print axioms QCore.OutSlotCallGlobalReach.a_global_free_helper_keeps
#print axioms QCore.OutSlotCallGlobalReach.classify_global_free_iff
#print axioms QCore.OutSlotCallGlobalReach.a_static_mention_reaches
#print axioms QCore.OutSlotCallGlobalReach.an_indirect_call_reaches
#print axioms QCore.OutSlotCallGlobalReach.rests_on_borrow_frame_implies_kept
#print axioms QCore.OutSlotCallGlobalReach.no_borrow_frame_without_bodiless
#print axioms QCore.OutSlotCallGlobalReach.bodiless_kept_call_rests_on_borrow_frame
#print axioms QCore.OutSlotCallGlobalReach.global_free_only_needs_no_borrow_frame
#print axioms QCore.OutSlotCallGlobalReach.no_kept_call_designates_without_borrow_frame
#print axioms QCore.Vectors.OutSlotCallGlobalReachVectors.keep_vectors_hold
#print axioms QCore.Vectors.OutSlotCallGlobalReachVectors.mention_vectors_hold
#print axioms QCore.Vectors.OutSlotCallGlobalReachVectors.rests_on_borrow_frame_vectors_hold
