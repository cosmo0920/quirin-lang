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

import QCore.LinkStandingMemberCallType

/-! Audited companion to card `LINK-STANDING-MEMBER-CALL-TYPE`. -/

#print axioms QCore.LinkStandingMemberCallType.allLayoutsAgree_iff
#print axioms QCore.LinkStandingMemberCallType.missing_member_reads_none
#print axioms QCore.LinkStandingMemberCallType.non_fn_ptr_member_reads_none
#print axioms QCore.LinkStandingMemberCallType.no_proto_member_reads_none
#print axioms QCore.LinkStandingMemberCallType.unrenderable_member_reads_none
#print axioms QCore.LinkStandingMemberCallType.readMemberCallType_some_iff
#print axioms QCore.LinkStandingMemberCallType.callSigAgrees_iff
#print axioms QCore.LinkStandingMemberCallType.member_missing_refuses
#print axioms QCore.LinkStandingMemberCallType.member_non_fn_ptr_refuses
#print axioms QCore.LinkStandingMemberCallType.member_no_proto_refuses
#print axioms QCore.LinkStandingMemberCallType.member_unrenderable_refuses
#print axioms QCore.LinkStandingMemberCallType.member_home_missing_refuses
#print axioms QCore.LinkStandingMemberCallType.member_signature_mismatch_refuses
#print axioms QCore.LinkStandingMemberCallType.member_layout_mismatch_refuses
#print axioms QCore.LinkStandingMemberCallType.member_agrees_sound
#print axioms QCore.LinkStandingMemberCallType.all_delivering_members_agree_iff
#print axioms QCore.LinkStandingMemberCallType.any_mismatched_delivering_member_refuses
#print axioms QCore.LinkStandingMemberCallType.any_missing_delivering_member_refuses
#print axioms QCore.LinkStandingMemberCallType.candidate_admitted_implies_every_delivering_member_agrees
#print axioms QCore.LinkStandingMemberCallType.candidate_admitted_implies_direct_decl_agrees_when_present
#print axioms QCore.LinkStandingMemberCallType.matching_caller_decl_cannot_override_mismatched_member
#print axioms QCore.LinkStandingMemberCallType.matching_caller_decl_cannot_override_missing_member
#print axioms QCore.LinkStandingMemberCallType.member_only_candidate_admitted_without_name_decl
#print axioms QCore.LinkStandingMemberCallType.mismatched_member_blocks_derived_admission
#print axioms QCore.LinkStandingMemberCallType.missing_member_blocks_derived_admission
