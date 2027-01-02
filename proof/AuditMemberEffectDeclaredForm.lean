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

import QCore.MemberEffectDeclaredForm

/-! Audited companion to card `MEMBER-EFFECT-DECLARED-FORM`. -/

#print axioms QCore.MemberEffectDeclaredForm.handoff_decl_refuses
#print axioms QCore.MemberEffectDeclaredForm.non_plain_decl_refuses
#print axioms QCore.MemberEffectDeclaredForm.withdrawn_decl_refuses
#print axioms QCore.MemberEffectDeclaredForm.maybe_state_refuses
#print axioms QCore.MemberEffectDeclaredForm.overlapping_path_returns_none
#print axioms QCore.MemberEffectDeclaredForm.overlapping_path_refuses
#print axioms QCore.MemberEffectDeclaredForm.ambiguous_target_refuses
#print axioms QCore.MemberEffectDeclaredForm.non_live_target_refuses
#print axioms QCore.MemberEffectDeclaredForm.gone_releases_once_and_unlinks
#print axioms QCore.MemberEffectDeclaredForm.taken_releases_once_and_marks_stale
#print axioms QCore.MemberEffectDeclaredForm.release_after_taken_refuses
#print axioms QCore.MemberEffectDeclaredForm.second_call_after_taken_refuses
#print axioms QCore.MemberEffectDeclaredForm.undeclared_member_stays
#print axioms QCore.MemberEffectDeclaredForm.cover_requires_non_withdrawn
#print axioms QCore.MemberEffectDeclaredForm.cover_requires_no_handoff
#print axioms QCore.MemberEffectDeclaredForm.cover_refuses_stale_by_released
#print axioms QCore.MemberEffectDeclaredForm.cover_sound
#print axioms QCore.MemberEffectDeclaredForm.cover_refuses_maybe_only
