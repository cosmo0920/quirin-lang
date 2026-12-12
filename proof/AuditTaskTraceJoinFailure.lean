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

import QCore.TaskTraceJoinFailure

-- Card `CTP-7`: conservative F02 join-failure alphabet extension.
#print axioms QCore.TaskTraceJoinFailure.declare_agrees_on_embedded
#print axioms QCore.TaskTraceJoinFailure.relate_agrees_on_embedded
#print axioms QCore.TaskTraceJoinFailure.mixTrace_agrees_on_the_embedded_alphabet
#print axioms QCore.TaskTraceJoinFailure.the_pinned_domain_one_verdicts_are_carried
#print axioms QCore.TaskTraceJoinFailure.join_failure_free_traces_are_embedded
#print axioms QCore.TaskTraceJoinFailure.join_failure_free_traces_relate_exactly_as_before
#print axioms QCore.TaskTraceJoinFailure.a_join_failure_run_is_admitted
#print axioms QCore.TaskTraceJoinFailure.a_join_failure_with_unreclaimed_buffer_is_admitted
#print axioms QCore.TaskTraceJoinFailure.a_root_result_after_join_failure_is_refused
#print axioms QCore.TaskTraceJoinFailure.a_reclamation_after_join_failure_is_refused
#print axioms QCore.TaskTraceJoinFailure.a_root_result_before_join_failure_is_refused
#print axioms QCore.TaskTraceJoinFailure.a_child_completion_before_join_failure_is_refused
#print axioms QCore.TaskTraceJoinFailure.a_join_failure_for_unknown_child_is_refused
#print axioms QCore.TaskTraceJoinFailure.a_join_failure_after_successful_join_is_refused
#print axioms QCore.TaskTraceJoinFailure.reordering_join_failure_before_spawn_is_refused
#print axioms QCore.TaskTraceJoinFailure.unattributable_always_false
#print axioms QCore.TaskTraceJoinFailure.admitted_traces_have_distinct_occurrences
#print axioms QCore.TaskTraceJoinFailure.admitted_traces_have_same_length
#print axioms QCore.TaskTraceJoinFailure.admitted_traces_subset
#print axioms QCore.TaskTraceJoinFailure.admitted_traces_preserve_projection
#print axioms QCore.TaskTraceJoinFailure.single_actor_admitted_rendering_eq
