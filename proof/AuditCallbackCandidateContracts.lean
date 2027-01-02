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

import QCore.CallbackCandidateContracts

/-! Audited companion to CG22-CALLBACK-CANDIDATE-CONTRACTS (gateway rules 4a amended, 11p, 13u). -/

-- Join helpers.
#print axioms QCore.CallbackCandidateContracts.join_unsafe_right
#print axioms QCore.CallbackCandidateContracts.join_safe_left
#print axioms QCore.CallbackCandidateContracts.foldl_join_all_safe
#print axioms QCore.CallbackCandidateContracts.joinOver_all_safe
#print axioms QCore.CallbackCandidateContracts.joinOver_has_unsafe
#print axioms QCore.CallbackCandidateContracts.foldl_join_le_unknown
#print axioms QCore.CallbackCandidateContracts.joinOver_unknown_when_bounded

-- Open and empty candidate sets stay fail-closed.
#print axioms QCore.CallbackCandidateContracts.open_candidate_set_is_unknown
#print axioms QCore.CallbackCandidateContracts.empty_candidate_set_is_unknown

-- Uncontracted candidate refusal theorems.
#print axioms QCore.CallbackCandidateContracts.uncontracted_candidate_prevents_safe
#print axioms QCore.CallbackCandidateContracts.uncontracted_without_release_is_unknown
#print axioms QCore.CallbackCandidateContracts.mixed_borrowed_uncontracted_is_unknown

-- Releasing candidate + caller free catches double-release (Unsafe).
#print axioms QCore.CallbackCandidateContracts.releasing_candidate_with_caller_free_is_unsafe
#print axioms QCore.CallbackCandidateContracts.mixed_borrowed_released_with_caller_free_is_unsafe

-- Positive control and exact Safe characterization.
#print axioms QCore.CallbackCandidateContracts.all_borrowed_nonempty_is_safe
#print axioms QCore.CallbackCandidateContracts.two_borrowed_candidates_is_safe
#print axioms QCore.CallbackCandidateContracts.safe_implies_closed_nonempty_all_borrowed

-- Equivalence with route-G branch rewrite + may-released join.
#print axioms QCore.CallbackCandidateContracts.branch_join_agrees_with_candidate_join
