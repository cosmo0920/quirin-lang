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

import QCore.Ct15JoinFailure

-- Card `CTP-6`: CT15 join-failure non-reclamation proof leg.
#print axioms QCore.Ct15JoinFailure.ct15_join_failure_digest
#print axioms QCore.Ct15JoinFailure.step_after_abort_is_refused
#print axioms QCore.Ct15JoinFailure.reclaim_without_quiescence_is_refused
#print axioms QCore.Ct15JoinFailure.publish_without_quiescence_is_refused
#print axioms QCore.Ct15JoinFailure.join_failure_establishes_no_quiescence_and_reclaims_nothing
#print axioms QCore.Ct15JoinFailure.step_preserves_join_failure_invariant
#print axioms QCore.Ct15JoinFailure.replay_preserves_join_failure_invariant
#print axioms QCore.Ct15JoinFailure.ct15_join_failure_aborts_without_quiescence_or_reclamation
#print axioms QCore.Ct15JoinFailure.ct15_join_failure_refuses_post_join_return
#print axioms QCore.Ct15JoinFailure.ct15_join_failure_refuses_env_reclamation
#print axioms QCore.Ct15JoinFailure.ct15_join_failure_refuses_result_publication
#print axioms QCore.Ct15JoinFailure.ct15_join_success_control_reaches_quiescence_and_reclaims
#print axioms QCore.Ct15JoinFailure.reclaiming_on_join_failure_violates_invariant
#print axioms QCore.Ct15JoinFailure.quiescence_on_join_failure_violates_invariant
#print axioms QCore.Ct15JoinFailure.publication_on_join_failure_violates_invariant
#print axioms QCore.Ct15JoinFailure.ct15_collect_order_discharges
#print axioms QCore.Ct15JoinFailure.free_before_abort_is_refused
#print axioms QCore.Ct15JoinFailure.read_before_abort_is_refused
#print axioms QCore.Ct15JoinFailure.missing_abort_is_refused

-- Card `CTP-7`: F02 join-failure reference-executor binding and state-machine agreement.
#print axioms QCore.Ct15JoinFailure.ct15_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct15JoinFailure.ct15_control_run_is_an_admitted_causal_order
#print axioms QCore.Ct15JoinFailure.ct15_reference_trace_digest_pin
#print axioms QCore.Ct15JoinFailure.ct15_reference_run_discharges_join_failure_trace
#print axioms QCore.Ct15JoinFailure.stepEvent_preserves_join_failure_invariant
#print axioms QCore.Ct15JoinFailure.replayTrace_preserves_join_failure_invariant
#print axioms QCore.Ct15JoinFailure.ct15_reference_trace_agrees_with_state_machine
#print axioms QCore.Ct15JoinFailure.ct15_control_trace_agrees_with_state_machine
#print axioms QCore.Ct15JoinFailure.an_admitted_ct15_rendering_is_the_reference_run
#print axioms QCore.Ct15JoinFailure.every_admitted_ct15_rendering_discharges_and_agrees
#print axioms QCore.Ct15JoinFailure.ct15_control_trace_is_refused_as_join_failure
#print axioms QCore.Ct15JoinFailure.ct15_reclamation_after_join_failure_trace_is_refused
#print axioms QCore.Ct15JoinFailure.ct15_post_join_return_trace_is_refused
#print axioms QCore.Ct15JoinFailure.ct15_reclamation_after_join_failure_refused_by_state_machine
