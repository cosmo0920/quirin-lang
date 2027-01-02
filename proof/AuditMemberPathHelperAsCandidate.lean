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

import QCore.MemberPathHelperAsCandidate

/-! Audited companion to `MEMBER-PATH-HELPER-AS-CANDIDATE`. -/

-- Verdict lattice helpers.
#print axioms QCore.MemberPathHelperAsCandidate.joinStatus_safe_left
#print axioms QCore.MemberPathHelperAsCandidate.joinStatus_unknown_never_safe

-- Candidate classification (uncontracted, helper destroyer, borrowed, withdrawn).
#print axioms QCore.MemberPathHelperAsCandidate.uncontracted_helper_classified_missing
#print axioms QCore.MemberPathHelperAsCandidate.contracted_helper_destroyer_classified_missing
#print axioms QCore.MemberPathHelperAsCandidate.contracted_borrowed_classified_identity
#print axioms QCore.MemberPathHelperAsCandidate.withdrawn_plain_member_path_classified_missing

-- Fail-closed refusal of helper destroyers and open sets as callback member candidates.
#print axioms QCore.MemberPathHelperAsCandidate.open_member_set_refuses
#print axioms QCore.MemberPathHelperAsCandidate.uncontracted_helper_as_candidate_refuses
#print axioms QCore.MemberPathHelperAsCandidate.uncontracted_helper_as_candidate_never_safe
#print axioms QCore.MemberPathHelperAsCandidate.contracted_helper_destroyer_as_candidate_refuses
#print axioms QCore.MemberPathHelperAsCandidate.contracted_helper_destroyer_as_candidate_never_safe
#print axioms QCore.MemberPathHelperAsCandidate.adding_uncontracted_candidate_never_promotes
#print axioms QCore.MemberPathHelperAsCandidate.adding_helper_destroyer_never_promotes
#print axioms QCore.MemberPathHelperAsCandidate.mixed_borrowed_and_uncontracted_helper_never_safe
#print axioms QCore.MemberPathHelperAsCandidate.mixed_borrowed_and_helper_destroyer_never_safe

-- Positive controls for member callback invocation.
#print axioms QCore.MemberPathHelperAsCandidate.all_contracted_borrowed_certifies_safe
#print axioms QCore.MemberPathHelperAsCandidate.empty_closed_member_set_certifies_safe

-- Direct-call vs. callback-candidate asymmetry.
#print axioms QCore.MemberPathHelperAsCandidate.direct_call_uncontracted_helper_refuses
#print axioms QCore.MemberPathHelperAsCandidate.direct_call_contracted_helper_destroyer_closed_empty_safe
#print axioms QCore.MemberPathHelperAsCandidate.direct_call_contracted_helper_destroyer_open_refuses
#print axioms QCore.MemberPathHelperAsCandidate.direct_call_contracted_helper_destroyer_unread_refuses
#print axioms QCore.MemberPathHelperAsCandidate.helper_destroyer_direct_vs_candidate_asymmetry

-- Concrete conformance witness.
#print axioms QCore.MemberPathHelperAsCandidate.concrete_member_path_helper_as_candidate_witness
