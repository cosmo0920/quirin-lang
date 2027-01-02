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

import QCore.MemberCandidateDependencies

/-! Audited companion to `MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED` (Batch 80):
proves that a member-invocation decision depends on every candidate contract in
the closed member closure, records every outer and composed inner candidate in
the deciding row's dependency set (and transitively for callers of in-unit
summaries), fails closed on open/empty closures or unseen run-closure
candidates, and is invalidated when any candidate in the closure is withdrawn
or changed to an inadmissible contract. -/

#print axioms QCore.MemberCandidateDependencies.open_closure_is_always_refused
#print axioms QCore.MemberCandidateDependencies.empty_unit_closure_is_refused
#print axioms QCore.MemberCandidateDependencies.refused_records_no_relied_candidates
#print axioms QCore.MemberCandidateDependencies.decided_requires_every_candidate_admissible
#print axioms QCore.MemberCandidateDependencies.every_candidate_in_closure_is_relied
#print axioms QCore.MemberCandidateDependencies.every_closure_candidate_is_a_row_dependency
#print axioms QCore.MemberCandidateDependencies.summary_closure_candidate_propagates_to_caller
#print axioms QCore.MemberCandidateDependencies.changing_any_candidate_to_inadmissible_invalidates_decision
#print axioms QCore.MemberCandidateDependencies.withdrawing_any_candidate_invalidates_decision
#print axioms QCore.MemberCandidateDependencies.changing_any_candidate_to_effectful_invalidates_decision
#print axioms QCore.MemberCandidateDependencies.withdrawing_any_candidate_clears_relied
#print axioms QCore.MemberCandidateDependencies.expanding_closure_with_uncontracted_candidate_invalidates_decision
#print axioms QCore.MemberCandidateDependencies.expanding_closure_with_effectful_candidate_invalidates_decision
#print axioms QCore.MemberCandidateDependencies.two_envs_agreeing_on_closure_give_same_decision
#print axioms QCore.MemberCandidateDependencies.outer_candidate_in_composed_relied
#print axioms QCore.MemberCandidateDependencies.inner_candidate_in_composed_relied
#print axioms QCore.MemberCandidateDependencies.composed_inner_candidate_is_a_row_dependency
#print axioms QCore.MemberCandidateDependencies.unseen_run_candidate_demotes_row
#print axioms QCore.MemberCandidateDependencies.contained_run_closure_keeps_row
