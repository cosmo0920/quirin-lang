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

import QCore.OutSlotRewriteAfterOwnTest

/-! Audited companion to OUT-SLOT-REWRITE-AFTER-OWN-TEST (gateway rule 74l,
amended in place). -/

#print axioms QCore.OutSlotRewriteAfterOwnTest.rewrite_vectors_hold
#print axioms QCore.OutSlotRewriteAfterOwnTest.the_restore_arm_reads_the_slot_null
#print axioms QCore.OutSlotRewriteAfterOwnTest.the_scalar_part_is_not_needed
#print axioms QCore.OutSlotRewriteAfterOwnTest.the_rows_shape_overwrites_nothing
#print axioms QCore.OutSlotRewriteAfterOwnTest.a_published_mode_has_no_leak
#print axioms QCore.OutSlotRewriteAfterOwnTest.a_published_body_ends_with_one_object_or_null
#print axioms QCore.OutSlotRewriteAfterOwnTest.only_mode_b_is_published
#print axioms QCore.OutSlotRewriteAfterOwnTest.a_restore_over_a_live_object_leaks
#print axioms QCore.OutSlotRewriteAfterOwnTest.a_borrowed_or_released_first_object_publishes_nothing
