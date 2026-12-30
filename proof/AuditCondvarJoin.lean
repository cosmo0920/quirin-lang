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

import QCore.CondvarJoin
import QCore.Vectors.CondvarJoinVectors

/-! Card **W47-CONDVAR-JOIN-PUBLICATION** (gateway rule 10q, contract
specification §C04.10, the narrowed amendment of constraint 27): condition
variable publication (C4) and join before release (C5).

Five directions are audited.

**Publication through the condvar edge.** A wait releases and reacquires its
mutex; sections run atomically in the order the mutex serialises them. On the
Cycle 14 lifetime model (`QCore.Concurrency.Lifetime`) the wait is the
waiter's unlock and relock around the publisher's section: the
publish/await/join shape is an accepted trace, and a release before the join
is refused. Before
the publication the predicate is unset, so no recheck claims; after it, every
recheck that sees the predicate reads the published snapshot, provided the
publisher alone writes the predicate and the results.

**The waiter (NC8).** Only an observed predicate claims; a spurious or early
wakeup waits again; a timeout that leaves the loop claims nothing.

**Join before release.** A thread acts only while live and only a checked join
ends it; a released object's retaining threads started before the release
never access it afterwards. A timeout, a publication, an unchecked or a failed
join change nothing.

**Kept refusals refuse.** Broadcast, a wait outside a predicate loop, a signal
without the mutex, one condvar with two mutexes and every other kept shape;
a discharged wait is in a predicate loop under its mutex; a discharged signal
holds the paired mutex; the per-unit route never discharges.

**Release decisions.** A discharged release saw a checked join on every path;
one unchecked, failed or absent join refuses.

**Stop paths (card W47-CONDVAR-JOIN-STOP-PATHS).** A null arm is dropped
only with every part of its derivation, and under P-DEREF a field
dereferenced before the test and written after it only by pre-publication
stores is non-null at the test; a store to a reachable object can null it.
Under P-POSIX-JOIN an unchecked first join succeeds when its four cases are
excluded; a detached target, a repeated join and a self join never succeed,
and an underived case does not count. A live descendant that retains the
object blocks its release; a discharged release joined every descendant; a
repeated join, an unresolved or a never-joined descendant refuse the
discharge. The old test's release shapes and the fixed test's stay not
discharged.

**The strictly paired lifecycle (cards W47-FLB-LIB-LIFECYCLE and
W47-FLB-LIB-STRICT-PAIRING).** A stop is admitted only from started-ok; a stop
after a failed start, a second stop, a stop of a never-started context, a
double start, a restart and a destroy of a running context are refused, and a
refused history never discharges its release. A destroy after a failed start
is admitted. An accepted history stops at most once, so with L2 in force a
conforming path joins the engine thread exactly once, its first join. The
fixed test's failed-start path is refused; its conforming paths and the old
test's shapes stay not discharged.

**Which threads count (card CONDVAR-RETAINER-PATHS).** A thread left out of a
release uses no other object; a discharged release joined or excluded every
live thread and so meets the operational release rule; a thread no reading
matches never helps admit. The former file table admits a running thread that
uses the storage. **Loops (card CONDVAR-PATH-LOOP-ITERATIONS).** A site the
one-iteration reading admits has admitted evidence only at every iteration
count.

The lexical census reading, its binding tables, P-SYNC-INSTANCE,
P-JOIN-IDENTITY, P-RETAIN, P-CHECK and the Rust correspondence are trust
boundary 28's premises, pinned by `crates/qcore-core/tests/unit/condvar_join.rs`
and `crates/quirin-source-analysis/tests/condvar_join_census.rs`. -/

-- Publication through the condvar edge.
#print axioms QCore.CondvarJoin.the_condvar_edge_is_an_accepted_lifetime_trace
#print axioms QCore.CondvarJoin.a_release_before_the_join_is_refused_by_the_lifetime_model
#print axioms QCore.CondvarJoin.no_claim_before_publication
#print axioms QCore.CondvarJoin.after_publication_the_snapshot_holds
#print axioms QCore.CondvarJoin.observed_done_reads_the_published_snapshot

-- The waiter (NC8).
#print axioms QCore.CondvarJoin.a_claim_needs_the_predicate
#print axioms QCore.CondvarJoin.a_wakeup_without_the_predicate_claims_nothing
#print axioms QCore.CondvarJoin.a_spurious_wakeup_waits_again
#print axioms QCore.CondvarJoin.a_timeout_that_leaves_claims_nothing
#print axioms QCore.CondvarJoin.a_run_claims_only_at_an_observed_predicate

-- Join before release.
#print axioms QCore.CondvarJoin.a_timeout_is_not_a_join
#print axioms QCore.CondvarJoin.publication_is_not_a_join
#print axioms QCore.CondvarJoin.an_unchecked_or_failed_join_grants_nothing
#print axioms QCore.CondvarJoin.an_accepted_release_joined_every_retainer
#print axioms QCore.CondvarJoin.ended_stays_ended
#print axioms QCore.CondvarJoin.an_ended_thread_never_acts
#print axioms QCore.CondvarJoin.join_before_release_leaves_no_access_after_it

-- Kept refusals refuse.
#print axioms QCore.CondvarJoin.every_kept_refusal_refuses
#print axioms QCore.CondvarJoin.a_wait_outside_a_predicate_loop_refuses
#print axioms QCore.CondvarJoin.one_condvar_with_two_mutexes_refuses_a_wait
#print axioms QCore.CondvarJoin.a_discharged_wait_rechecks_under_its_mutex
#print axioms QCore.CondvarJoin.a_broadcast_refuses
#print axioms QCore.CondvarJoin.a_signal_without_the_mutex_refuses
#print axioms QCore.CondvarJoin.a_discharged_signal_holds_the_paired_mutex
#print axioms QCore.CondvarJoin.the_per_unit_route_refuses_every_synchronization_call

-- Release decisions and composition.
#print axioms QCore.CondvarJoin.a_discharged_release_saw_a_checked_join_on_every_path
#print axioms QCore.CondvarJoin.publication_timeout_or_an_unchecked_join_refuses
#print axioms QCore.CondvarJoin.only_a_discharge_admits
#print axioms QCore.CondvarJoin.a_join_is_no_less_severe
#print axioms QCore.CondvarJoin.a_joined_discharge_needs_both

-- Stop paths (W47-CONDVAR-JOIN-STOP-PATHS).
#print axioms QCore.CondvarJoin.a_pre_publication_store_leaves_a_reachable_field
#print axioms QCore.CondvarJoin.pre_publication_stores_leave_a_reachable_field
#print axioms QCore.CondvarJoin.the_null_arm_is_infeasible_after_a_dereference
#print axioms QCore.CondvarJoin.a_published_store_can_null_the_field
#print axioms QCore.CondvarJoin.a_dropped_null_arm_had_its_derivation
#print axioms QCore.CondvarJoin.without_a_dominating_dereference_the_null_arm_stays
#print axioms QCore.CondvarJoin.a_store_after_publication_keeps_the_null_arm
#print axioms QCore.CondvarJoin.an_unchecked_first_join_with_every_case_excluded_succeeds
#print axioms QCore.CondvarJoin.a_detached_thread_join_never_succeeds
#print axioms QCore.CondvarJoin.a_repeated_join_never_succeeds
#print axioms QCore.CondvarJoin.a_join_from_the_thread_itself_never_succeeds
#print axioms QCore.CondvarJoin.an_underived_case_does_not_count
#print axioms QCore.CondvarJoin.a_discharged_release_joined_every_descendant
#print axioms QCore.CondvarJoin.a_repeated_join_refuses
#print axioms QCore.CondvarJoin.an_unchecked_first_join_counts_only_with_every_case_excluded
#print axioms QCore.CondvarJoin.an_unresolved_descendant_blocks_the_discharge
#print axioms QCore.CondvarJoin.a_never_joined_descendant_refuses
#print axioms QCore.CondvarJoin.a_live_descendant_blocks_the_release
#print axioms QCore.CondvarJoin.the_fixed_test_release_is_not_discharged
#print axioms QCore.CondvarJoin.the_old_test_stays_not_discharged
#print axioms QCore.CondvarJoin.the_repeated_join_alone_keeps_the_fixed_test_not_discharged

-- The strictly paired start/stop lifecycle (W47-FLB-LIB-LIFECYCLE,
-- W47-FLB-LIB-STRICT-PAIRING).
#print axioms QCore.CondvarJoin.lrun_append
#print axioms QCore.CondvarJoin.a_refused_step_rejects_the_history
#print axioms QCore.CondvarJoin.starting_twice_is_rejected
#print axioms QCore.CondvarJoin.a_restart_after_a_stop_is_rejected
#print axioms QCore.CondvarJoin.nothing_follows_a_destroy
#print axioms QCore.CondvarJoin.a_stop_is_admitted_only_from_started_ok
#print axioms QCore.CondvarJoin.a_stop_after_a_failed_start_is_a_violation
#print axioms QCore.CondvarJoin.a_second_stop_is_a_violation
#print axioms QCore.CondvarJoin.a_stop_of_a_never_started_context_is_a_violation
#print axioms QCore.CondvarJoin.an_accepted_start_began_created
#print axioms QCore.CondvarJoin.an_accepted_destroy_was_not_running
#print axioms QCore.CondvarJoin.destroying_a_running_context_is_rejected
#print axioms QCore.CondvarJoin.a_destroy_after_a_failed_start_is_admitted
#print axioms QCore.CondvarJoin.the_strict_sequences_are_accepted
#print axioms QCore.CondvarJoin.a_history_with_a_double_start_is_rejected
#print axioms QCore.CondvarJoin.an_accepted_step_spends_its_stop
#print axioms QCore.CondvarJoin.an_accepted_history_stays_within_its_stop_budget
#print axioms QCore.CondvarJoin.a_conforming_history_stops_at_most_once
#print axioms QCore.CondvarJoin.the_first_stop_clause_is_in_force_only_if_every_path_joins_the_started_thread_once
#print axioms QCore.CondvarJoin.the_failed_start_clause_is_in_force_only_if_no_return_leaves_a_thread
#print axioms QCore.CondvarJoin.no_followed_path_holds_the_clause
#print axioms QCore.CondvarJoin.a_conforming_path_has_exactly_one_engine_join
#print axioms QCore.CondvarJoin.a_lifecycle_violation_blocks_the_release
#print axioms QCore.CondvarJoin.without_a_violation_the_release_is_unchanged
#print axioms QCore.CondvarJoin.a_refused_history_never_discharges
#print axioms QCore.CondvarJoin.a_stop_after_a_failed_start_or_a_second_stop_never_discharges
#print axioms QCore.CondvarJoin.the_fixed_test_under_the_strict_pair
#print axioms QCore.CondvarJoin.the_old_and_fixed_test_shapes_stay_not_discharged
#print axioms QCore.CondvarJoin.rstep_unresolved_mono
#print axioms QCore.CondvarJoin.rstep_slot_other
#print axioms QCore.CondvarJoin.cstep_join_latest
#print axioms QCore.CondvarJoin.cstep_join_running
#print axioms QCore.CondvarJoin.bounds_step
#print axioms QCore.CondvarJoin.the_reader_bounds_every_running_thread
#print axioms QCore.CondvarJoin.an_unmarked_all_joined_path_has_no_running_thread
#print axioms QCore.CondvarJoin.the_unmarked_reading_of_a_double_spawn_collapses
#print axioms QCore.CondvarJoin.a_double_spawn_never_discharges
#print axioms QCore.CondvarJoin.a_respawn_after_a_checked_join_is_not_marked
#print axioms QCore.CondvarJoin.a_respawn_after_an_unchecked_join_is_marked
#print axioms QCore.CondvarJoin.an_uncut_run_is_the_complete_reading
#print axioms QCore.CondvarJoin.completeSeen_mono
#print axioms QCore.CondvarJoin.a_budgeted_run_records_only_what_the_complete_one_does
#print axioms QCore.CondvarJoin.a_cut_run_never_discharges
#print axioms QCore.CondvarJoin.a_cut_reading_admits_only_what_the_complete_reading_admits
#print axioms QCore.CondvarJoin.forgetting_the_cut_admits_a_refused_site
#print axioms QCore.CondvarJoin.an_excluded_thread_uses_no_other_object
#print axioms QCore.CondvarJoin.a_discharged_release_joined_or_excluded_every_thread
#print axioms QCore.CondvarJoin.a_discharged_release_satisfies_the_release_rule
#print axioms QCore.CondvarJoin.an_unmatched_thread_never_helps_admit
#print axioms QCore.CondvarJoin.a_table_that_misses_the_file_admits_a_running_thread
#print axioms QCore.CondvarJoin.completeSeen_append_left
#print axioms QCore.CondvarJoin.completeSeen_append_of_unchanged
#print axioms QCore.CondvarJoin.a_loop_reading_admits_only_what_every_iteration_count_admits
#print axioms QCore.CondvarJoin.reading_the_body_once_admits_what_the_second_iteration_refuses
#print axioms QCore.CondvarJoin.an_open_path_stays_open
#print axioms QCore.CondvarJoin.a_closed_path_records_every_running_thread
#print axioms QCore.CondvarJoin.a_discharged_path_has_no_running_thread
#print axioms QCore.CondvarJoin.the_unmarked_reading_admits_an_unseen_thread
#print axioms QCore.CondvarJoin.a_set_value_is_true
#print axioms QCore.CondvarJoin.the_remembered_values_are_true
#print axioms QCore.CondvarJoin.a_write_keeps_every_other_local
#print axioms QCore.CondvarJoin.the_head_values_are_true_after_any_iterations
#print axioms QCore.CondvarJoin.a_dropped_arm_is_not_taken
#print axioms QCore.CondvarJoin.a_kept_value_drops_the_arm_that_runs
#print axioms QCore.CondvarJoin.a_joined_exit_is_the_threads_own
#print axioms QCore.CondvarJoin.the_first_exit_of_a_shared_name_admits_the_other
#print axioms QCore.CondvarJoin.a_first_step_runs_before_the_rest
#print axioms QCore.CondvarJoin.every_run_is_read
#print axioms QCore.CondvarJoin.a_joined_verdict_discharges_only_with_each
#print axioms QCore.CondvarJoin.no_thread_runs_where_every_reading_discharges
#print axioms QCore.CondvarJoin.a_call_always_made_admits_a_running_thread
#print axioms QCore.CondvarJoin.a_kept_value_is_the_stored_one
#print axioms QCore.CondvarJoin.an_error_number_stays_nonzero
#print axioms QCore.CondvarJoin.a_decimal_reading_of_an_octal_literal_differs
#print axioms QCore.CondvarJoin.an_unconverted_value_drops_the_arm_that_runs
#print axioms QCore.CondvarJoin.the_counted_starts_bound_every_run
#print axioms QCore.CondvarJoin.a_true_predicate_was_published
#print axioms QCore.CondvarJoin.no_signal_follows_the_observed_predicate
#print axioms QCore.CondvarJoin.a_discharged_destroy_follows_the_last_use
#print axioms QCore.CondvarJoin.two_starts_leave_a_signal_after_the_observation
#print axioms QCore.CondvarJoin.another_waiter_still_uses_the_condvar
#print axioms QCore.CondvarJoin.an_allowed_name_is_not_destroyed
#print axioms QCore.CondvarJoin.a_covered_reading_holds
#print axioms QCore.CondvarJoin.a_join_covers_both
#print axioms QCore.CondvarJoin.a_joined_reading_holds_after_either_path
#print axioms QCore.CondvarJoin.a_reading_holds_as_time_passes
#print axioms QCore.CondvarJoin.a_read_step_is_sound
#print axioms QCore.CondvarJoin.a_settled_loop_is_covered
#print axioms QCore.CondvarJoin.a_read_program_uses_no_destroyed_condvar
#print axioms QCore.CondvarJoin.reading_a_loop_once_admits_the_second_destroy
#print axioms QCore.CondvarJoin.an_init_of_another_name_makes_nothing
#print axioms QCore.CondvarJoin.a_covered_reading_is_made
#print axioms QCore.CondvarJoin.a_join_covers_both_readings
#print axioms QCore.CondvarJoin.a_joined_reading_is_made_after_either_path
#print axioms QCore.CondvarJoin.a_renamed_reading_is_made
#print axioms QCore.CondvarJoin.a_read_step_is_made
#print axioms QCore.CondvarJoin.a_settled_loop_covers_its_body
#print axioms QCore.CondvarJoin.a_read_program_uses_only_initialised_condvars
#print axioms QCore.CondvarJoin.a_new_object_read_as_ready_admits_a_raw_use
#print axioms QCore.CondvarJoin.an_init_some_path_misses_makes_nothing
#print axioms QCore.CondvarJoin.an_allowed_init_is_not_initialised
#print axioms QCore.CondvarJoin.a_covered_reinit_reading_holds
#print axioms QCore.CondvarJoin.a_reinit_join_covers_both
#print axioms QCore.CondvarJoin.a_joined_reinit_reading_holds_after_either_path
#print axioms QCore.CondvarJoin.a_reinit_reading_holds_as_time_passes
#print axioms QCore.CondvarJoin.a_reinit_read_step_is_sound
#print axioms QCore.CondvarJoin.a_settled_reinit_loop_is_covered
#print axioms QCore.CondvarJoin.a_read_program_never_reinitialises_a_condvar
#print axioms QCore.CondvarJoin.two_inits_in_a_row_are_refused
#print axioms QCore.CondvarJoin.reading_a_loop_once_admits_the_second_init
#print axioms QCore.CondvarJoin.a_destroy_of_another_name_cleans_nothing
#print axioms QCore.CondvarJoin.an_unkeyed_wait_withholds_pairing
#print axioms QCore.CondvarJoin.a_paired_condvar_has_one_mutex_across_all_waits
#print axioms QCore.CondvarJoin.dropping_unkeyed_waits_admits_a_second_mutex
#print axioms QCore.CondvarJoin.a_resolved_signal_wrapper_preserves_every_call_key
#print axioms QCore.CondvarJoin.an_unresolved_signal_wrapper_withholds_every_condvar
#print axioms QCore.CondvarJoin.a_resolved_signal_wrapper_does_not_signal_other_condvars
#print axioms QCore.CondvarJoin.an_incomplete_or_empty_wait_wrapper_withholds_pairing
#print axioms QCore.CondvarJoin.a_resolved_wait_wrapper_separates_conflict_and_unrelated
#print axioms QCore.CondvarJoin.merged_complete_preserves_evidence
#print axioms QCore.CondvarJoin.scoped_uncut_run_matches_complete_evidence
#print axioms QCore.CondvarJoin.scoped_budgeted_admits_only_what_complete_admits
#print axioms QCore.CondvarJoin.scoped_budgeted_never_discharges_a_refused_site
#print axioms QCore.CondvarJoin.pre_cut_release_discharges_while_post_cut_stays_unresolved
#print axioms QCore.Vectors.CondvarJoinVectors.control_verdict_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.control_verdict_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.retention_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.retention_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.start_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.start_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.constant_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.constant_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.entry_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.entry_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.conditional_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.conditional_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.value_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.value_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.last_use_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.last_use_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.existence_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.existence_control_vectors_count
#print axioms QCore.Vectors.CondvarJoinVectors.initialisation_control_vectors_hold
#print axioms QCore.Vectors.CondvarJoinVectors.initialisation_control_vectors_count
