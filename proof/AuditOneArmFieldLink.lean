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

import QCore.OneArmFieldLink
import QCore.Vectors.OneArmFieldLinkVectors

/-! Audited companion to W44-CALL-RESULT-ONE-ARM-LINK (one-arm conditional field links at owner escape). -/

#print axioms QCore.OneArmFieldLink.join_side_comm
#print axioms QCore.OneArmFieldLink.join_side_assoc
#print axioms QCore.OneArmFieldLink.join_side_idem
#print axioms QCore.OneArmFieldLink.join_preserves_carries_when_present
#print axioms QCore.OneArmFieldLink.one_arm_absent_other_side_is_conditional
#print axioms QCore.OneArmFieldLink.one_arm_present_other_side_is_partial
#print axioms QCore.OneArmFieldLink.overwrite_on_one_arm_downgrades_conditional_to_partial
#print axioms QCore.OneArmFieldLink.conditional_stays_partial_for_read
#print axioms QCore.Vectors.OneArmFieldLinkVectors.join_link_vectors_hold
#print axioms QCore.Vectors.OneArmFieldLinkVectors.escape_step_vectors_hold
#print axioms QCore.OneArmFieldLink.escape_only_when_not_partial_and_live_only
#print axioms QCore.OneArmFieldLink.partial_never_escapes_live
#print axioms QCore.OneArmFieldLink.mixed_status_never_escapes
#print axioms QCore.OneArmFieldLink.contained_under_conditional_refuses_live
#print axioms QCore.OneArmFieldLink.a_decided_escape_leaves_no_live_child
#print axioms QCore.OneArmFieldLink.concrete_escape_discharges_iff
#print axioms QCore.OneArmFieldLink.partial_link_discharges_live_child_iff
#print axioms QCore.OneArmFieldLink.one_arm_absent_escapes_cleanly
#print axioms QCore.OneArmFieldLink.child_live_before_branch_refuses
