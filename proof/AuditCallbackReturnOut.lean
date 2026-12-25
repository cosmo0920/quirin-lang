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

import QCore.CallbackReturnOut
import QCore.Vectors.CallbackReturnOutVectors

-- Card U14 (§C04.19.5): Callback-Member Invocation with Return-Correlated Out-Param.

-- Decision-table soundness and exact characterizations
#print axioms QCore.CallbackReturnOut.resolve_inert_success_returns_out_owned
#print axioms QCore.CallbackReturnOut.resolve_inert_failure_returns_out_unwritten
#print axioms QCore.CallbackReturnOut.resolve_inert_untested_refuses_fail_closed
#print axioms QCore.CallbackReturnOut.resolve_open_callback_refuses_fail_closed
#print axioms QCore.CallbackReturnOut.resolve_unproved_mutating_refuses_fail_closed
#print axioms QCore.CallbackReturnOut.resolve_known_violating_is_unsafe_callback
#print axioms QCore.CallbackReturnOut.resolve_out_owned_iff
#print axioms QCore.CallbackReturnOut.resolve_out_unwritten_iff
#print axioms QCore.CallbackReturnOut.resolve_unsafe_callback_iff
#print axioms QCore.CallbackReturnOut.resolve_refuse_unknown_iff
#print axioms QCore.CallbackReturnOut.free_out_owned_is_safe
#print axioms QCore.CallbackReturnOut.drop_out_owned_is_unsafe
#print axioms QCore.CallbackReturnOut.free_out_unwritten_is_unsafe
#print axioms QCore.CallbackReturnOut.drop_out_unwritten_is_safe
#print axioms QCore.CallbackReturnOut.free_and_drop_refuse_unknown_are_unknown
#print axioms QCore.CallbackReturnOut.free_and_drop_unsafe_callback_are_unsafe

-- Inert-callback gate
#print axioms QCore.CallbackReturnOut.inert_callback_required_for_out_owned
#print axioms QCore.CallbackReturnOut.inert_callback_required_for_out_unwritten

-- Monotonicity of fail-closed refusal and safety violation
#print axioms QCore.CallbackReturnOut.step_preserves_refused
#print axioms QCore.CallbackReturnOut.run_preserves_refused
#print axioms QCore.CallbackReturnOut.step_preserves_violated
#print axioms QCore.CallbackReturnOut.run_preserves_violated
#print axioms QCore.CallbackReturnOut.refused_never_safe
#print axioms QCore.CallbackReturnOut.violated_is_unsafe

-- Success-branch ownership, leak, double-free, and use-after-free
#print axioms QCore.CallbackReturnOut.success_branch_mints_live_owned
#print axioms QCore.CallbackReturnOut.success_branch_leak_never_safe
#print axioms QCore.CallbackReturnOut.success_branch_leak_from_empty_is_unsafe
#print axioms QCore.CallbackReturnOut.success_branch_free_before_exit_is_safe
#print axioms QCore.CallbackReturnOut.success_branch_double_free_is_unsafe
#print axioms QCore.CallbackReturnOut.success_branch_use_after_free_is_unsafe

-- Failure-branch unwritten safety and uninit-free / uninit-use violations
#print axioms QCore.CallbackReturnOut.failure_branch_mints_no_owned_obligation
#print axioms QCore.CallbackReturnOut.failure_branch_drop_without_free_is_safe
#print axioms QCore.CallbackReturnOut.failure_branch_free_is_unsafe
#print axioms QCore.CallbackReturnOut.failure_branch_use_is_unsafe
#print axioms QCore.CallbackReturnOut.failure_branch_free_stays_unsafe_under_continuation

-- Fail-closed refusal and violating-callback soundness
#print axioms QCore.CallbackReturnOut.fail_closed_sets_refused_and_preserves_owned
#print axioms QCore.CallbackReturnOut.fail_closed_never_safe_under_continuation
#print axioms QCore.CallbackReturnOut.untested_return_refuses_unknown_from_empty
#print axioms QCore.CallbackReturnOut.unproved_or_open_callback_refuses_unknown_from_empty
#print axioms QCore.CallbackReturnOut.violating_callback_is_unsafe_under_continuation

-- Exhaustive state-space coverage and single-sourced decision vectors
#print axioms QCore.CallbackReturnOut.all_state_inputs_complete
#print axioms QCore.CallbackReturnOut.exhaustive_table_covers_all_state_inputs
#print axioms QCore.CallbackReturnOut.exhaustive_decision_table_holds
#print axioms QCore.Vectors.CallbackReturnOutVectors.resolve_vectors_hold
#print axioms QCore.Vectors.CallbackReturnOutVectors.resolve_vectors_count
#print axioms QCore.Vectors.CallbackReturnOutVectors.free_action_vectors_hold
#print axioms QCore.Vectors.CallbackReturnOutVectors.free_action_vectors_count
#print axioms QCore.Vectors.CallbackReturnOutVectors.drop_action_vectors_hold
#print axioms QCore.Vectors.CallbackReturnOutVectors.drop_action_vectors_count
