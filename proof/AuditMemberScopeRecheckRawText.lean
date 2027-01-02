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

import QCore.MemberScopeRecheckRawText

/-! Audited companion to card `MEMBER-SCOPE-RECHECK-RAW-TEXT`. -/

#print axioms QCore.MemberScopeRecheckRawText.rawToken_implies_preprocessedToken
#print axioms QCore.MemberScopeRecheckRawText.rawAbsent_eq_preprocessedAbsent_of_noSynthesis
#print axioms QCore.MemberScopeRecheckRawText.rawAbsent_implies_preprocessedAbsent_of_noSynthesis
#print axioms QCore.MemberScopeRecheckRawText.pasting_can_hide_token_from_raw_text
#print axioms QCore.MemberScopeRecheckRawText.absentHeader_can_hide_token_from_raw_text
#print axioms QCore.MemberScopeRecheckRawText.preprocessedAvailable_catches_pasted_token
#print axioms QCore.MemberScopeRecheckRawText.preprocessedAvailable_catches_raw_token
#print axioms QCore.MemberScopeRecheckRawText.preprocessedAvailable_failed_preproc_drops
#print axioms QCore.MemberScopeRecheckRawText.rawFallback_failed_evidence_drops
#print axioms QCore.MemberScopeRecheckRawText.rawFallback_named_raw_token_drops
#print axioms QCore.MemberScopeRecheckRawText.recheckHolds_preprocessedAvailable_sound
#print axioms QCore.MemberScopeRecheckRawText.recheckHolds_rawFallback_sound_of_noSynthesis
#print axioms QCore.MemberScopeRecheckRawText.dropped_unreadable_exclusion_opens_closure
#print axioms QCore.MemberScopeRecheckRawText.held_exclusions_keep_run_set_under_premise
