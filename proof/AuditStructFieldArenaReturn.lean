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

import QCore.StructFieldArenaReturn
import QCore.Vectors.StructFieldArenaReturnVectors

-- Card U11 (§C04.24.2): `resource_return_arena_or_owned(builder.arena, nullable|nonnull)`.

-- Decision-table soundness and exact characterizations
#print axioms QCore.StructFieldArenaReturn.resolve_nonnull_proved_null_returns_owned
#print axioms QCore.StructFieldArenaReturn.resolve_nonnull_proved_nonnull_returns_arena_borrowed
#print axioms QCore.StructFieldArenaReturn.resolve_nonnull_mutated_refuses_fail_closed
#print axioms QCore.StructFieldArenaReturn.resolve_nonnull_unknown_field_refuses_fail_closed
#print axioms QCore.StructFieldArenaReturn.resolve_null_base_refuses_fail_closed
#print axioms QCore.StructFieldArenaReturn.resolve_unknown_base_refuses_fail_closed
#print axioms QCore.StructFieldArenaReturn.resolve_return_owned_iff
#print axioms QCore.StructFieldArenaReturn.resolve_return_arena_borrowed_iff
#print axioms QCore.StructFieldArenaReturn.resolve_refuse_unknown_iff
#print axioms QCore.StructFieldArenaReturn.destroy_arena_borrowed_is_unsafe
#print axioms QCore.StructFieldArenaReturn.drop_arena_borrowed_is_safe
#print axioms QCore.StructFieldArenaReturn.destroy_owned_is_safe
#print axioms QCore.StructFieldArenaReturn.drop_owned_is_unsafe
#print axioms QCore.StructFieldArenaReturn.destroy_and_drop_unknown_are_unknown

-- Monotonicity of fail-closed refusal and safety violation
#print axioms QCore.StructFieldArenaReturn.step_preserves_refused
#print axioms QCore.StructFieldArenaReturn.run_preserves_refused
#print axioms QCore.StructFieldArenaReturn.step_preserves_violated
#print axioms QCore.StructFieldArenaReturn.run_preserves_violated
#print axioms QCore.StructFieldArenaReturn.refused_never_safe
#print axioms QCore.StructFieldArenaReturn.violated_is_unsafe

-- Owned branch (`builder != NULL ∧ builder->arena == NULL`)
#print axioms QCore.StructFieldArenaReturn.owned_branch_mints_live_owned
#print axioms QCore.StructFieldArenaReturn.owned_branch_leak_never_safe
#print axioms QCore.StructFieldArenaReturn.owned_branch_leak_from_empty_is_unsafe
#print axioms QCore.StructFieldArenaReturn.owned_branch_destroy_before_exit_is_safe
#print axioms QCore.StructFieldArenaReturn.owned_branch_double_destroy_is_unsafe
#print axioms QCore.StructFieldArenaReturn.owned_branch_use_after_destroy_is_unsafe

-- Arena-borrowed branch (`builder != NULL ∧ builder->arena != NULL`)
#print axioms QCore.StructFieldArenaReturn.arena_borrowed_mints_no_owned_obligation
#print axioms QCore.StructFieldArenaReturn.arena_borrowed_drop_without_destroy_is_safe
#print axioms QCore.StructFieldArenaReturn.arena_borrowed_destroy_is_invalid_release
#print axioms QCore.StructFieldArenaReturn.arena_borrowed_destroy_stays_unsafe_under_continuation
#print axioms QCore.StructFieldArenaReturn.arena_borrowed_use_after_invalidation_is_unsafe
#print axioms QCore.StructFieldArenaReturn.arena_borrowed_dead_arena_is_unsafe

-- Fail-closed refusal (null/unknown builder, unknown/mutated field)
#print axioms QCore.StructFieldArenaReturn.fail_closed_sets_refused_and_preserves_owned
#print axioms QCore.StructFieldArenaReturn.fail_closed_never_safe_under_continuation
#print axioms QCore.StructFieldArenaReturn.mutated_field_refuses_unknown_from_empty
#print axioms QCore.StructFieldArenaReturn.null_or_unknown_base_refuses_unknown_from_empty

-- Exhaustive state-space coverage and single-sourced decision vectors
#print axioms QCore.StructFieldArenaReturn.all_state_inputs_complete
#print axioms QCore.StructFieldArenaReturn.exhaustive_table_covers_all_state_inputs
#print axioms QCore.StructFieldArenaReturn.exhaustive_decision_table_holds
#print axioms QCore.Vectors.StructFieldArenaReturnVectors.resolve_vectors_hold
#print axioms QCore.Vectors.StructFieldArenaReturnVectors.resolve_vectors_count
#print axioms QCore.Vectors.StructFieldArenaReturnVectors.destroy_action_vectors_hold
#print axioms QCore.Vectors.StructFieldArenaReturnVectors.destroy_action_vectors_count
#print axioms QCore.Vectors.StructFieldArenaReturnVectors.drop_action_vectors_hold
#print axioms QCore.Vectors.StructFieldArenaReturnVectors.drop_action_vectors_count
