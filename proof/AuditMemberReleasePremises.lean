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

import QCore.MemberReleasePremises

/-! Audited Lean companion to card **W45-MEMBER-RELEASE-PREMISES**
(`crates/qcore-c-gateway/src/legacy_member_release.rs`). -/

#print axioms QCore.MemberReleasePremises.immediate_nullify_leaves_null
#print axioms QCore.MemberReleasePremises.guarded_clear_leaves_null
#print axioms QCore.MemberReleasePremises.loop_from_null_is_noop
#print axioms QCore.MemberReleasePremises.loop_guarded_clear_sound
#print axioms QCore.MemberReleasePremises.omitting_nullify_leaves_dangling
#print axioms QCore.MemberReleasePremises.loop_without_nullify_double_frees
#print axioms QCore.MemberReleasePremises.dangling_without_nullify_or_base_release_refused
#print axioms QCore.MemberReleasePremises.loop_without_nullify_refused
#print axioms QCore.MemberReleasePremises.loop_nullify_outside_loop_refused
#print axioms QCore.MemberReleasePremises.loop_unguarded_refused
#print axioms QCore.MemberReleasePremises.use_after_release_before_nullify_refused
#print axioms QCore.MemberReleasePremises.non_null_test_after_nullify_refused
#print axioms QCore.MemberReleasePremises.double_release_refused
#print axioms QCore.MemberReleasePremises.unguarded_nonnull_refused
#print axioms QCore.MemberReleasePremises.copied_base_refused
#print axioms QCore.MemberReleasePremises.non_local_jump_refused
#print axioms QCore.MemberReleasePremises.callee_touch_refused
#print axioms QCore.MemberReleasePremises.witness_member_clear_admitted
#print axioms QCore.MemberReleasePremises.witness_loop_guarded_clear_admitted
