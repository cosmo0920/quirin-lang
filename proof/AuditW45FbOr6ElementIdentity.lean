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

import QCore.W45FbOr6ElementIdentity

/-! Audited companion to `W45-FB-OR6-ELEMENT-IDENTITY`. -/

-- Verdict lattice.
#print axioms QCore.W45FbOr6ElementIdentity.joinStatus_safe_left
#print axioms QCore.W45FbOr6ElementIdentity.joinStatus_safe_right
#print axioms QCore.W45FbOr6ElementIdentity.joinStatus_unknown_never_safe
#print axioms QCore.W45FbOr6ElementIdentity.joinStatus_unknown_left_never_safe
#print axioms QCore.W45FbOr6ElementIdentity.joinStatus_comm

-- Rule 10f & Rule 46 (2): Foreign element identity and container unlink tracking.
#print axioms QCore.W45FbOr6ElementIdentity.foreignMemberAdmits_none_false
#print axioms QCore.W45FbOr6ElementIdentity.foreignMemberAdmits_empty_false
#print axioms QCore.W45FbOr6ElementIdentity.foreignMemberAdmits_mismatch_false
#print axioms QCore.W45FbOr6ElementIdentity.foreignMemberAdmits_matching_singleton_true
#print axioms QCore.W45FbOr6ElementIdentity.foreign_unlink_missing_member_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.foreign_unlink_mismatch_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.foreign_unlink_admitted_tracks_identity
#print axioms QCore.W45FbOr6ElementIdentity.republished_element_read_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.unlinked_not_republished_read_safe

-- Rule 46 (3) & Rule 91: Member destroyer actual vs carried formal.
#print axioms QCore.W45FbOr6ElementIdentity.member_destroyer_actual_always_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.uninitialised_held_destroyer_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.killed_held_destroyer_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.spent_carried_formal_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.matching_carried_formal_admits
#print axioms QCore.W45FbOr6ElementIdentity.matching_held_initialised_admits
#print axioms QCore.W45FbOr6ElementIdentity.member_destroyer_actual_never_safe

-- Rule 43 & Mutually recursive `ElementsReleased` component refusal.
#print axioms QCore.W45FbOr6ElementIdentity.requiredFormalRoots_unnamed_withholds
#print axioms QCore.W45FbOr6ElementIdentity.mutually_recursive_elements_released_withholds
#print axioms QCore.W45FbOr6ElementIdentity.mutually_recursive_flush_pair_fails_closed
#print axioms QCore.W45FbOr6ElementIdentity.non_recursive_formal_rooted_publishes
#print axioms QCore.W45FbOr6ElementIdentity.non_recursive_unnamed_root_withholds

-- Concrete conformance witness.
#print axioms QCore.W45FbOr6ElementIdentity.concrete_w45_fb_or6_element_identity_witness
