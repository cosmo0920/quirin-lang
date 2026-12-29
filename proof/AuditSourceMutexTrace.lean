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

import QCore.SourceMutexTrace
import QCore.Vectors.SourceMutexTraceVectors

-- Cards MUTEX-SOURCE-TRACE-FRAGMENT, MUTEX-SOURCE-TRACE-WIDER-FRAGMENT,
-- MUTEX-SOURCE-TRACE-NESTED-FORMS and MUTEX-SOURCE-TRACE-REMAINING-FORMS: theorems
-- over every program of a mutex-route source fragment, not over one fixture's
-- digest. They are about the Lean
-- lowering and the Lean checker model; the Rust route is bound to that lowering
-- by `source_mutex_trace.vectors.json`, and nothing here is about the emitted C.

-- Every program the lowering states a trace for: the checker model runs the
-- trace exactly when the fragment accepts the program, and ends quiescent.
#print axioms QCore.SourceMutexTrace.accepted_program_trace_runs
#print axioms QCore.SourceMutexTrace.refused_program_trace_is_refused
#print axioms QCore.SourceMutexTrace.lowered_trace_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.accepted_program_is_certified

-- Card MUTEX-SOURCE-TRACE-NESTED-FORMS: the same decision written out for a
-- program that declares lock ranks (`runRanked`) and for one that does not
-- (`run`), and the order in which an accepted ranked program nests.
#print axioms QCore.SourceMutexTrace.ranked_trace_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.unranked_trace_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.trace_without_a_growth_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.accepted_ranked_program_nests_in_rank_order

-- Card MUTEX-RAISE-CONTINUES-THE-TRACE: a raise ends its task. No statement of
-- that task may follow it, and only compiler-emitted cleanup does.
#print axioms QCore.SourceMutexTrace.error_exit_is_followed_by_cleanup_only
#print axioms QCore.SourceMutexTrace.entry_statement_after_a_raise_is_refused
#print axioms QCore.SourceMutexTrace.worker_statement_after_a_raise_is_refused
#print axioms QCore.SourceMutexTrace.enclosing_statement_after_an_inner_raise_is_refused
#print axioms QCore.SourceMutexTrace.worker_enclosing_statement_after_an_inner_raise_is_refused
#print axioms QCore.SourceMutexTrace.entry_continues_after_a_worker_raises

-- Card MUTEX-SOURCE-TRACE-REMAINING-FORMS: an accepted program acquires every
-- mutex it announced a wait for, afterwards and in the same task.
#print axioms QCore.SourceMutexTrace.accepted_program_acquires_what_it_announces
#print axioms QCore.SourceMutexTrace.waiting_program_lowers_to_its_whole_trace
#print axioms QCore.SourceMutexTrace.announcements_accepted_and_not

-- The same card: protection growth, and how long a fact lasts beside it.
#print axioms QCore.SourceMutexTrace.growing_program_lowers_to_its_whole_trace
#print axioms QCore.SourceMutexTrace.growths_accepted_and_not

-- The same card: workers inside workers, and what a declared crossing means for
-- every task created below it.
#print axioms QCore.SourceMutexTrace.a_declared_crossing_bounds_its_subtree
#print axioms QCore.SourceMutexTrace.workers_in_a_worker_lower_to_their_whole_trace
#print axioms QCore.SourceMutexTrace.workers_in_a_worker_accepted_and_not

-- The same card: `protected TYPE` typed payloads (fail-closed for `isize`/`usize`
-- without a recorded target, identical to `protected BYTES` once sized).
#print axioms QCore.SourceMutexTrace.payload_type_size_in_bounds
#print axioms QCore.SourceMutexTrace.fixed_width_payload_independent_of_target
#print axioms QCore.SourceMutexTrace.target_width_payload_without_target_is_refused
#print axioms QCore.SourceMutexTrace.typed_payload_equals_byte_payload_of_same_size
#print axioms QCore.SourceMutexTrace.lowered_typed_trace_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.typed_payloads_accepted_and_not

-- The same card: shadowed/rebound scope-level names and enclosing-guard references.
#print axioms QCore.SourceMutexTrace.duplicate_payload_binding_is_refused
#print axioms QCore.SourceMutexTrace.duplicate_mutex_binding_is_refused
#print axioms QCore.SourceMutexTrace.duplicate_fact_binding_is_refused
#print axioms QCore.SourceMutexTrace.enclosing_guard_reference_is_refused
#print axioms QCore.SourceMutexTrace.lowered_named_trace_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.shadowed_bindings_and_enclosing_guard_refused

-- The same card: guard-local children (`thread scope c under g { … }`) and plain
-- children inside critical sections, checked against `stepGuardLocalJoin` with
-- `GuardLedger` threaded through `runTrace`.
#print axioms QCore.SourceMutexTrace.runTrace_append
#print axioms QCore.SourceMutexTrace.runTrace_program
#print axioms QCore.SourceMutexTrace.runsTrace_program
#print axioms QCore.SourceMutexTrace.plain_child_in_section_is_always_refused
#print axioms QCore.SourceMutexTrace.nested_guard_local_child_is_always_refused
#print axioms QCore.SourceMutexTrace.noisy_guard_local_child_is_refused
#print axioms QCore.SourceMutexTrace.quiet_guard_local_child_runs_and_preserves_section
#print axioms QCore.SourceMutexTrace.open_or_borrowed_guard_local_child_is_refused
#print axioms QCore.SourceMutexTrace.guard_local_child_runs_exactly_when_accepted
#print axioms QCore.SourceMutexTrace.guard_local_children_accepted_and_not

-- Recorded traces, how long a fact lasts, and one-defect programs of both
-- refusal kinds.
#print axioms QCore.SourceMutexTrace.guarded_program_lowers_to_the_recorded_trace
#print axioms QCore.SourceMutexTrace.two_mutex_program_lowers_to_its_whole_trace
#print axioms QCore.SourceMutexTrace.fact_program_lowers_to_fresh_identities
#print axioms QCore.SourceMutexTrace.fact_lifetimes
#print axioms QCore.SourceMutexTrace.nested_program_lowers_to_its_whole_trace
#print axioms QCore.SourceMutexTrace.inner_raise_unwinds_the_enclosing_sections
#print axioms QCore.SourceMutexTrace.unranked_nested_section_is_unsupported
#print axioms QCore.SourceMutexTrace.nested_sections_accepted_and_not
#print axioms QCore.SourceMutexTrace.nesting_follows_the_declared_ranks
#print axioms QCore.SourceMutexTrace.defective_programs_are_not_accepted
#print axioms QCore.SourceMutexTrace.unstatable_programs_are_refused

-- Decision vectors, shared with the compiled route.
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_8_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_8_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_9_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_9_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_10_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_10_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_11_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_11_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_12_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_12_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_13_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_13_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_14_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_14_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_15_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.short_15_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_8_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_8_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_9_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.facts_9_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.accepted_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.accepted_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.accepted_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.accepted_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.accepted_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.accepted_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.edited_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.nested_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.ranked_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.reranked_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.waits_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_8_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.grows_8_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_0_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_0_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_1_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_1_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_2_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_2_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_3_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_3_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_4_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_4_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_5_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_5_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_6_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_6_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_7_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.workers_7_vectors_count
#print axioms QCore.Vectors.SourceMutexTraceVectors.named_vectors_hold
#print axioms QCore.Vectors.SourceMutexTraceVectors.named_vectors_count
