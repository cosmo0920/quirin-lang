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

import QCore.Vectors.UntrackedNullTestVectors

/-! Audited companion to CG10-BOUND-ROOT-NULLABLE-OR-TRACKED (gateway rule 77a). -/

#print axioms QCore.UntrackedNullTest.the_test_is_decided_exactly_under_its_premises
#print axioms QCore.UntrackedNullTest.an_ineligible_name_is_refused
#print axioms QCore.UntrackedNullTest.a_bound_name_is_refused
#print axioms QCore.UntrackedNullTest.a_refused_path_stays_refused
#print axioms QCore.UntrackedNullTest.a_tracking_path_is_refused
#print axioms QCore.UntrackedNullTest.a_decided_test_reports_nothing_and_leaves_the_old_state
#print axioms QCore.UntrackedNullTest.a_refused_test_is_the_old_guard
#print axioms QCore.UntrackedNullTest.the_test_moves_no_obligation
#print axioms QCore.UntrackedNullTest.the_test_narrows_only_its_name
#print axioms QCore.UntrackedNullTest.an_untracked_value_stays_untracked
#print axioms QCore.UntrackedNullTest.a_value_held_before_any_acquisition_is_never_tracked
#print axioms QCore.UntrackedNullTest.a_tracked_start_admits_an_alias
#print axioms QCore.UntrackedNullTest.the_non_null_edge_is_not_null
#print axioms QCore.UntrackedNullTest.a_join_with_an_untested_path_may_be_null
#print axioms QCore.UntrackedNullTest.a_join_with_the_null_edge_may_be_null
#print axioms QCore.UntrackedNullTest.a_rebound_name_may_be_null
#print axioms QCore.UntrackedNullTest.the_return_is_decided_exactly_under_its_premises
#print axioms QCore.UntrackedNullTest.an_owned_return_contract_refuses_untracked_return
#print axioms QCore.UntrackedNullTest.a_value_that_is_no_load_refuses_untracked_return
#print axioms QCore.UntrackedNullTest.a_tracking_path_refuses_untracked_return
#print axioms QCore.UntrackedNullTest.a_refused_path_refuses_untracked_return
#print axioms QCore.UntrackedNullTest.a_decided_return_escapes_nothing
#print axioms QCore.UntrackedNullTest.a_refused_return_keeps_the_old_report
#print axioms QCore.UntrackedNullTest.a_decided_return_still_refuses_release

#print axioms QCore.Vectors.UntrackedNullTestVectors.decision_vectors_hold
