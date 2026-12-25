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

import QCore.EventLoopConcurrency
import QCore.Vectors.EventLoopConcurrencyVectors

-- Card U16: Monkey/libevent Event-Loop Registration Custody (with bounded 256-seat
-- budget) & Channel Happens-Before Concurrency Model (`QCore.EventLoopConcurrency`).

-- Verdict algebra and default seat capacity
#print axioms QCore.EventLoopConcurrency.default_capacity_is_256
#print axioms QCore.EventLoopConcurrency.verdict_join_comm
#print axioms QCore.EventLoopConcurrency.verdict_join_assoc
#print axioms QCore.EventLoopConcurrency.verdict_join_safe_left
#print axioms QCore.EventLoopConcurrency.verdict_join_unsafe_left

-- Event-loop registration custody decision-table soundness, capacity-full, and monotonicity
#print axioms QCore.EventLoopConcurrency.free_unregistered_is_safe
#print axioms QCore.EventLoopConcurrency.free_registered_same_live_is_uaf
#print axioms QCore.EventLoopConcurrency.free_registered_other_live_is_uaf
#print axioms QCore.EventLoopConcurrency.free_unknown_reg_fails_closed
#print axioms QCore.EventLoopConcurrency.free_dangling_fails_closed
#print axioms QCore.EventLoopConcurrency.free_safe_iff_unregistered
#print axioms QCore.EventLoopConcurrency.add_from_unregistered_available_registers
#print axioms QCore.EventLoopConcurrency.add_from_unregistered_full_keeps_unregistered
#print axioms QCore.EventLoopConcurrency.add_from_unregistered_unknown_seats_fails_closed
#print axioms QCore.EventLoopConcurrency.del_from_registered_unregisters
#print axioms QCore.EventLoopConcurrency.del_from_unregistered_idempotent
#print axioms QCore.EventLoopConcurrency.del_from_other_loop_fails_closed
#print axioms QCore.EventLoopConcurrency.loop_destroy_registered_dangles
#print axioms QCore.EventLoopConcurrency.del_after_loop_destroy_is_dangling_violation
#print axioms QCore.EventLoopConcurrency.add_then_del_then_free_is_safe
#print axioms QCore.EventLoopConcurrency.add_then_free_is_uaf
#print axioms QCore.EventLoopConcurrency.unknown_reg_never_transitions_safe
#print axioms QCore.EventLoopConcurrency.free_verdict_monotone_unknown_ge_unregistered
#print axioms QCore.EventLoopConcurrency.free_verdict_monotone_registered_live_ge_unknown

-- Channel/pipe race decision-table soundness and monotonicity
#print axioms QCore.EventLoopConcurrency.read_read_always_race_free
#print axioms QCore.EventLoopConcurrency.ordered_channel_always_race_free
#print axioms QCore.EventLoopConcurrency.common_lock_always_race_free
#print axioms QCore.EventLoopConcurrency.conflicting_unordered_unlocked_is_data_race
#print axioms QCore.EventLoopConcurrency.conflicting_unknown_channel_unlocked_fails_closed
#print axioms QCore.EventLoopConcurrency.conflicting_unordered_unknown_lock_fails_closed
#print axioms QCore.EventLoopConcurrency.conflicting_race_free_iff
#print axioms QCore.EventLoopConcurrency.decide_race_monotone_channel
#print axioms QCore.EventLoopConcurrency.decide_race_monotone_lock

-- Relational Happens-Before properties and concrete Fluent Bit traces
#print axioms QCore.EventLoopConcurrency.direct_edge_lt
#print axioms QCore.EventLoopConcurrency.happens_before_lt
#print axioms QCore.EventLoopConcurrency.happens_before_irrefl
#print axioms QCore.EventLoopConcurrency.happens_before_asym
#print axioms QCore.EventLoopConcurrency.happens_before_trans
#print axioms QCore.EventLoopConcurrency.ordered_channel_handoff_establishes_hb
#print axioms QCore.EventLoopConcurrency.ordered_channel_handoff_is_race_free
#print axioms QCore.EventLoopConcurrency.asymmetric_teardown_no_edge_2_3
#print axioms QCore.EventLoopConcurrency.asymmetric_teardown_unordered
#print axioms QCore.EventLoopConcurrency.asymmetric_teardown_is_data_race

-- Operational bounded-capacity state machine, seat-budget invariant, and lifecycle proofs
#print axioms QCore.EventLoopConcurrency.run_custody_append
#print axioms QCore.EventLoopConcurrency.init_seat_budget_invariant
#print axioms QCore.EventLoopConcurrency.step_custody_preserves_seat_budget
#print axioms QCore.EventLoopConcurrency.run_custody_preserves_seat_budget
#print axioms QCore.EventLoopConcurrency.step_custody_preserves_refused
#print axioms QCore.EventLoopConcurrency.run_custody_preserves_refused
#print axioms QCore.EventLoopConcurrency.step_custody_preserves_violated
#print axioms QCore.EventLoopConcurrency.run_custody_preserves_violated
#print axioms QCore.EventLoopConcurrency.custody_refused_never_safe
#print axioms QCore.EventLoopConcurrency.custody_violated_is_unsafe
#print axioms QCore.EventLoopConcurrency.operational_free_while_registered_is_uaf
#print axioms QCore.EventLoopConcurrency.operational_del_before_free_is_safe
#print axioms QCore.EventLoopConcurrency.operational_add_when_full_keeps_unregistered_and_capacity
#print axioms QCore.EventLoopConcurrency.operational_del_wrong_loop_fails_closed
#print axioms QCore.EventLoopConcurrency.operational_loop_destroy_then_del_is_dangling_violation
#print axioms QCore.EventLoopConcurrency.operational_unknown_registration_free_fails_closed

-- Exhaustive finite state-space coverage and single-sourced decision vectors
#print axioms QCore.EventLoopConcurrency.all_reg_states_complete
#print axioms QCore.EventLoopConcurrency.all_loop_states_complete
#print axioms QCore.EventLoopConcurrency.all_seat_statuses_complete
#print axioms QCore.EventLoopConcurrency.all_event_ops_complete
#print axioms QCore.EventLoopConcurrency.all_access_kinds_complete
#print axioms QCore.EventLoopConcurrency.all_channel_order_statuses_complete
#print axioms QCore.EventLoopConcurrency.all_lock_statuses_complete
#print axioms QCore.EventLoopConcurrency.all_free_inputs_count
#print axioms QCore.EventLoopConcurrency.all_transition_inputs_count
#print axioms QCore.EventLoopConcurrency.all_race_inputs_count
#print axioms QCore.EventLoopConcurrency.all_free_inputs_complete
#print axioms QCore.EventLoopConcurrency.all_transition_inputs_complete
#print axioms QCore.EventLoopConcurrency.all_race_inputs_complete
#print axioms QCore.Vectors.EventLoopConcurrencyVectors.free_decision_vectors_hold
#print axioms QCore.Vectors.EventLoopConcurrencyVectors.free_decision_vectors_count
#print axioms QCore.Vectors.EventLoopConcurrencyVectors.register_transition_vectors_hold
#print axioms QCore.Vectors.EventLoopConcurrencyVectors.register_transition_vectors_count
#print axioms QCore.Vectors.EventLoopConcurrencyVectors.race_decision_vectors_hold
#print axioms QCore.Vectors.EventLoopConcurrencyVectors.race_decision_vectors_count
