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

import QCore.OneArmLinkJoin

#print axioms QCore.OneArmLinkJoin.join_cond_link_comm
#print axioms QCore.OneArmLinkJoin.partial_absorbs_left
#print axioms QCore.OneArmLinkJoin.partial_absorbs_right
#print axioms QCore.OneArmLinkJoin.join_vectors_hold
#print axioms QCore.OneArmLinkJoin.escape_vectors_hold
#print axioms QCore.OneArmLinkJoin.compose_vectors_hold
#print axioms QCore.OneArmLinkJoin.read_through_conditional_link_declines
#print axioms QCore.OneArmLinkJoin.a_decided_escape_leaves_no_live_child
#print axioms QCore.OneArmLinkJoin.a_conditional_join_guarantees_null_and_absent_on_unlinked_path
#print axioms QCore.OneArmLinkJoin.non_zero_init_other_arm_refuses
#print axioms QCore.OneArmLinkJoin.unstable_guard_refuses
#print axioms QCore.OneArmLinkJoin.live_child_on_unlinked_arm_refuses
#print axioms QCore.OneArmLinkJoin.non_returning_arm_raw_free_leaks
#print axioms QCore.OneArmLinkJoin.non_returning_arm_plain_free_refuses
