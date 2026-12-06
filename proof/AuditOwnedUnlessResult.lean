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

import QCore.OwnedUnlessResult

/-! Audited companion to R130-CFL-ARENA-EXT (gateway rule 111). -/

#print axioms QCore.OwnedUnlessResult.safe_is_correct_on_every_arm
#print axioms QCore.OwnedUnlessResult.unsafe_only_on_the_decided_heap_arm
#print axioms QCore.OwnedUnlessResult.unsafe_is_a_violation_on_every_arm
#print axioms QCore.OwnedUnlessResult.an_undecided_selection_is_never_unsafe
#print axioms QCore.OwnedUnlessResult.a_decided_arena_arm_is_never_unsafe
#print axioms QCore.OwnedUnlessResult.the_join_keeps_every_arm
#print axioms QCore.OwnedUnlessResult.the_undecided_join_is_safe_only_when_both_arms_are
#print axioms QCore.OwnedUnlessResult.one_release_is_safe_on_both_arms
#print axioms QCore.OwnedUnlessResult.a_hand_off_is_safe_on_both_arms
#print axioms QCore.OwnedUnlessResult.a_live_result_is_a_leak_on_the_decided_heap_arm
#print axioms QCore.OwnedUnlessResult.a_live_result_owes_nothing_on_the_decided_arena_arm
#print axioms QCore.OwnedUnlessResult.a_live_result_refuses_undecided
#print axioms QCore.OwnedUnlessResult.a_double_release_is_accused_only_on_the_decided_heap_arm
#print axioms QCore.OwnedUnlessResult.a_use_after_the_arenas_end_is_never_safe
#print axioms QCore.OwnedUnlessResult.an_undecided_arenas_end_refuses
#print axioms QCore.OwnedUnlessResult.the_heap_arm_is_the_owned_reading
#print axioms QCore.OwnedUnlessResult.owned_unless_vectors_hold
