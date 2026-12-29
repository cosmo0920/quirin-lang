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
import QCore.SourceTaskLeases
import QCore.SourceTaskAbortedJoin
import QCore.Vectors.SourceTaskFailuresVectors
import QCore.Vectors.SourceTaskSharingVectors
import QCore.Vectors.SourceTaskLeasesVectors
import QCore.Vectors.SourceTaskAbortedJoinVectors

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

-- Card TASK-TRACE-LOANS-WRITES, range write leases: what a disciplined observation
-- is, for arbitrary observations, over the ranges of the one Lean ledger.
#print axioms QCore.TaskLeaseDiscipline.after_append
#print axioms QCore.TaskLeaseDiscipline.admitsAll_append
#print axioms QCore.TaskLeaseDiscipline.admitted_at
#print axioms QCore.TaskLeaseDiscipline.stays_out
#print axioms QCore.TaskLeaseDiscipline.was_opened
#print axioms QCore.TaskLeaseDiscipline.joined_after
#print axioms QCore.TaskLeaseDiscipline.leases_out_together_are_disjoint
#print axioms QCore.TaskLeaseDiscipline.no_whole_access_under_a_lease
#print axioms QCore.TaskLeaseDiscipline.a_leased_byte_has_one_user
#print axioms QCore.TaskLeaseDiscipline.a_byte_access_is_inside_its_lease
#print axioms QCore.TaskLeaseDiscipline.a_lease_is_returned_after_the_join
#print axioms QCore.TaskLeaseDiscipline.refused_at_a_lease_or_an_owner_byte
#print axioms QCore.TaskLeaseDiscipline.refused_at_the_first_lease
#print axioms QCore.TaskLeaseDiscipline.leasable_is_the_ledgers_rule
#print axioms QCore.TaskLeaseDiscipline.defective_runs_are_not_disciplined

-- Every run of an accepted lease program is disciplined, and `referenceTrace`
-- refuses it at its first lease; a program without leases keeps its trace.
#print axioms QCore.SourceTaskLeases.byte_written
#print axioms QCore.SourceTaskLeases.written_payload_is_an_i32
#print axioms QCore.SourceTaskLeases.initial_invariant
#print axioms QCore.SourceTaskLeases.run_is_kept
#print axioms QCore.SourceTaskLeases.accepted_code_runs
#print axioms QCore.SourceTaskLeases.accepted_program_runs
#print axioms QCore.SourceTaskLeases.refusal_ignores_the_script
#print axioms QCore.SourceTaskLeases.scripted_observation_is_disciplined
#print axioms QCore.SourceTaskLeases.lease_run_is_refused_at_its_first_lease
#print axioms QCore.SourceTaskLeases.refusal_is_a_lease_or_an_owner_byte
#print axioms QCore.SourceTaskLeases.lease_free_acceptance
#print axioms QCore.SourceTaskLeases.lease_free_run
#print axioms QCore.SourceTaskLeases.lease_free_lowering_is_the_earlier_one
#print axioms QCore.SourceTaskLeases.lease_free_trace_is_encoded
#print axioms QCore.SourceTaskLeases.halves_program_runs
#print axioms QCore.SourceTaskLeases.refused_creations_open_no_lease
#print axioms QCore.SourceTaskLeases.an_owner_byte_is_refused_before_the_lease
#print axioms QCore.SourceTaskLeases.defective_leases_are_refused

-- Their decision vectors, shared with the compiled route.
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_0_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_1_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_2_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.ranges_3_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.footprints_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.footprints_0_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.footprints_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.footprints_1_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.writers_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.writers_0_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.writers_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.writers_1_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.writers_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.writers_2_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.under_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.under_0_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.under_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.under_1_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_0_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_1_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_2_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_3_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_4_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_4_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_5_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.random_5_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_0_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_1_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_2_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.defective_3_vectors_count
#print axioms QCore.Vectors.SourceTaskLeasesVectors.named_vectors_hold
#print axioms QCore.Vectors.SourceTaskLeasesVectors.named_vectors_count

-- Card TASK-TRACE-ABORTED-JOIN: prefix monitor over `QCore.TaskTraceJoinFailure.JEvent`
-- admitting terminal `joinFailed` events, join-failure script decisions
-- (`join_outcomes`), and shared decision vectors comparing aborted runs.
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_nil
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_snoc
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_embed
#print axioms QCore.TaskTraceJoinFailureMonitor.closed_embed
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_finished_trace_is_ordered
#print axioms QCore.TaskTraceJoinFailureMonitor.every_trace_is_attributable
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_single_occurrences_are_distinct
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_finished_trace_class
#print axioms QCore.TaskTraceJoinFailureMonitor.monitored_finished_trace_is_declared

#print axioms QCore.SourceTaskFailures.runJoin_is_monitored_and_finished
#print axioms QCore.SourceTaskFailures.accepted_code_runs_with_joins
#print axioms QCore.SourceTaskFailures.accepted_program_runs_with_joins
#print axioms QCore.SourceTaskFailures.join_refusal_ignores_the_script
#print axioms QCore.SourceTaskFailures.scripted_join_run_is_monitored_and_finished
#print axioms QCore.SourceTaskFailures.scripted_join_trace_is_ordered
#print axioms QCore.SourceTaskFailures.scripted_join_trace_class
#print axioms QCore.SourceTaskFailures.scripted_join_trace_is_declared
#print axioms QCore.SourceTaskFailures.ct12_program_aborts_on_join_failure
#print axioms QCore.SourceTaskFailures.two_borrower_program_aborts_on_either_join

#print axioms QCore.Vectors.SourceTaskAbortedJoinVectors.aborted_owned_vectors_hold
#print axioms QCore.Vectors.SourceTaskAbortedJoinVectors.aborted_owned_vectors_count
#print axioms QCore.Vectors.SourceTaskAbortedJoinVectors.aborted_shared_vectors_hold
#print axioms QCore.Vectors.SourceTaskAbortedJoinVectors.aborted_shared_vectors_count
