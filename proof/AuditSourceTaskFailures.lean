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

import QCore.SourceTaskFailures
import QCore.SourceTaskSharing
import QCore.Vectors.SourceTaskFailuresVectors
import QCore.Vectors.SourceTaskSharingVectors

-- Card TASK-TRACE-FAILURE-SCRIPTS: a theorem over every program of a scoped-task
-- source fragment and every script of refused allocations and creations. It is
-- about the Lean lowering; the Rust route is bound to that lowering by
-- `source_task_failure.vectors.json`, and nothing here is about the emitted C.

-- A prefix reading of the unedited CTP-1 order check, sound for arbitrary
-- traces, writes and read loans included.
#print axioms QCore.TaskTraceFailureMonitor.monitored_nil
#print axioms QCore.TaskTraceFailureMonitor.monitored_snoc
#print axioms QCore.TaskTraceFailureMonitor.monitored_closed_trace_is_ordered
#print axioms QCore.TaskTraceFailureMonitor.every_trace_is_attributable
#print axioms QCore.TaskTraceFailureMonitor.monitored_single_occurrences_are_distinct
#print axioms QCore.TaskTraceFailureMonitor.monitored_closed_trace_class
#print axioms QCore.TaskTraceFailureMonitor.monitored_closed_trace_is_declared

-- The invariant, every run, acceptance, and the first slice as the empty script.
#print axioms QCore.SourceTaskFailures.initial_invariant
#print axioms QCore.SourceTaskFailures.run_is_monitored_and_closed
#print axioms QCore.SourceTaskFailures.accepted_code_runs
#print axioms QCore.SourceTaskFailures.accepted_program_runs
#print axioms QCore.SourceTaskFailures.refusal_ignores_the_script
#print axioms QCore.SourceTaskFailures.scripted_run_is_monitored_and_closed
#print axioms QCore.SourceTaskFailures.scripted_trace_is_ordered
#print axioms QCore.SourceTaskFailures.scripted_trace_class
#print axioms QCore.SourceTaskFailures.scripted_trace_is_declared
#print axioms QCore.SourceTaskFailures.all_success_run_is_the_first_slice
#print axioms QCore.SourceTaskFailures.all_success_lowering_is_the_first_slice
#print axioms QCore.SourceTaskFailures.ct12_program_runs_under_both_creation_decisions
#print axioms QCore.SourceTaskFailures.recovery_program_takes_the_buffer_back
#print axioms QCore.SourceTaskFailures.defective_failure_arms_are_refused
#print axioms QCore.SourceTaskFailures.single_refusals_are_needed

-- Decision vectors, shared with the compiled route.
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_0_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_1_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_2_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_3_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_4_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.workers_4_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_0_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_1_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_2_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_3_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_4_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.arms_4_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_0_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_1_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_2_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_3_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_4_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_4_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_5_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.random_5_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.defective_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.defective_0_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.defective_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.defective_1_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.defective_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.defective_2_vectors_count
#print axioms QCore.Vectors.SourceTaskFailuresVectors.named_vectors_hold
#print axioms QCore.Vectors.SourceTaskFailuresVectors.named_vectors_count

-- Card TASK-TRACE-LOANS-WRITES: what the writes and read loans of a trace mean.
#print axioms QCore.SourceTaskSharing.a_lent_buffer_is_not_altered
#print axioms QCore.SourceTaskSharing.a_read_reports_the_current_value
#print axioms QCore.SourceTaskSharing.a_loan_is_returned_after_the_join
#print axioms QCore.SourceTaskSharing.sharing_program_lends_and_takes_back
#print axioms QCore.SourceTaskSharing.defective_loans_are_refused
#print axioms QCore.SourceTaskSharing.the_order_check_admits_a_write_under_a_loan

-- Its decision vectors, shared with the compiled route.
#print axioms QCore.Vectors.SourceTaskSharingVectors.writes_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.writes_0_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.writes_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.writes_1_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.borrowers_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.borrowers_0_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.borrowers_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.borrowers_1_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.borrowers_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.borrowers_2_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.shares_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.shares_0_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.shares_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.shares_1_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_0_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_1_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_2_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_3_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_4_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_4_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_5_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.random_5_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.defective_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.defective_0_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.defective_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.defective_1_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.defective_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.defective_2_vectors_count
#print axioms QCore.Vectors.SourceTaskSharingVectors.named_vectors_hold
#print axioms QCore.Vectors.SourceTaskSharingVectors.named_vectors_count
