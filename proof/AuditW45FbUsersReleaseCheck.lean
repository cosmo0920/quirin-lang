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

import QCore.W45FbUsersReleaseCheck

/-! Audited companion to `W45-FB-USERS-RELEASE-CHECK`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45FbUsersReleaseCheck.joinStatus_safe_left
#print axioms QCore.W45FbUsersReleaseCheck.joinStatus_safe_right
#print axioms QCore.W45FbUsersReleaseCheck.joinStatus_unknown_never_safe_left
#print axioms QCore.W45FbUsersReleaseCheck.joinStatus_unknown_never_safe_right
#print axioms QCore.W45FbUsersReleaseCheck.joinStatus_unsafe_absorbs_right

-- Literal-argument premise boundary.
#print axioms QCore.W45FbUsersReleaseCheck.usersDec_zero_satisfies_premise
#print axioms QCore.W45FbUsersReleaseCheck.usersDec_one_refused_outside_premise
#print axioms QCore.W45FbUsersReleaseCheck.usersDec_nonliteral_refused_outside_premise
#print axioms QCore.W45FbUsersReleaseCheck.usersDec_nonZero_never_applies_contract

-- Borrowed-formal may-destroy soundness and fail-closed refusal.
#print axioms QCore.W45FbUsersReleaseCheck.no_v1_custody_mode_sound_for_may_destroy
#print axioms QCore.W45FbUsersReleaseCheck.borrowed_custody_sound_for_zero_arm
#print axioms QCore.W45FbUsersReleaseCheck.usersDec_may_destroy_fails_closed_resource
#print axioms QCore.W45FbUsersReleaseCheck.usersRelease_fails_closed_resource
#print axioms QCore.W45FbUsersReleaseCheck.usersDec_outside_premise_undecides_counted_users
#print axioms QCore.W45FbUsersReleaseCheck.usersRelease_undecides_counted_users
#print axioms QCore.W45FbUsersReleaseCheck.may_destroy_caller_never_safe

-- Post-release-check use refusal in counted-users.
#print axioms QCore.W45FbUsersReleaseCheck.post_release_check_operation_is_undecided
#print axioms QCore.W45FbUsersReleaseCheck.use_after_release_check_is_undecided
#print axioms QCore.W45FbUsersReleaseCheck.use_after_drop_checked_is_undecided

-- Concrete conformance witness.
#print axioms QCore.W45FbUsersReleaseCheck.concrete_w45_fb_users_release_check_witness
