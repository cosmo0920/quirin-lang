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

import QCore.PtrNullnessHandoff
import QCore.Vectors.PtrNullnessHandoffVectors

-- Card U12 (§C04.14.3): Pointer-Nullness Conditional Ownership Transfer
-- (`resource_consumed_on_nonnull_result(p, nullable|nonnull)`).

-- Concrete semantic soundness theorems
#print axioms QCore.PtrNullnessHandoff.branch_soundness
#print axioms QCore.PtrNullnessHandoff.branch_soundness_nonnull
#print axioms QCore.PtrNullnessHandoff.branch_soundness_null

-- Non-null consumption and double-free refusal theorems
#print axioms QCore.PtrNullnessHandoff.nonnull_result_consumes_live_owned
#print axioms QCore.PtrNullnessHandoff.nonnull_result_caller_free_is_double_free
#print axioms QCore.PtrNullnessHandoff.consumed_by_result_safe_iff

-- Null-branch leak detection and cleanup safety theorems
#print axioms QCore.PtrNullnessHandoff.null_result_keeps_caller_owned_and_cleanup_safe
#print axioms QCore.PtrNullnessHandoff.null_result_missing_free_is_leak
#print axioms QCore.PtrNullnessHandoff.still_caller_owned_safe_iff
#print axioms QCore.PtrNullnessHandoff.split_branch_canonical_pattern_safe
#print axioms QCore.PtrNullnessHandoff.split_branch_live_owned_safe_iff

-- Nullability and precondition violation theorems
#print axioms QCore.PtrNullnessHandoff.nullable_null_param_is_noop_safe
#print axioms QCore.PtrNullnessHandoff.nonnull_null_param_is_unsafe
#print axioms QCore.PtrNullnessHandoff.released_param_always_unsafe

-- Fail-closed refusal theorems
#print axioms QCore.PtrNullnessHandoff.untested_result_live_owned_fails_closed
#print axioms QCore.PtrNullnessHandoff.unknown_param_always_fails_closed
#print axioms QCore.PtrNullnessHandoff.refuse_unknown_never_safe

-- Verdict lattice and monotonicity theorems
#print axioms QCore.PtrNullnessHandoff.join_verdict_comm
#print axioms QCore.PtrNullnessHandoff.join_verdict_assoc
#print axioms QCore.PtrNullnessHandoff.join_verdict_idem
#print axioms QCore.PtrNullnessHandoff.join_verdict_unsafe_absorbs
#print axioms QCore.PtrNullnessHandoff.join_verdict_safe_iff
#print axioms QCore.PtrNullnessHandoff.join_verdict_monotone
#print axioms QCore.PtrNullnessHandoff.nullability_strengthening_monotone
#print axioms QCore.PtrNullnessHandoff.forgetting_result_nullness_never_promotes_to_safe
#print axioms QCore.PtrNullnessHandoff.forgetting_param_state_never_promotes_to_safe

-- Exhaustive domain completeness and single-sourced decision vectors
#print axioms QCore.PtrNullnessHandoff.all_handoff_inputs_complete
#print axioms QCore.PtrNullnessHandoff.all_branch_inputs_complete
#print axioms QCore.PtrNullnessHandoff.all_verdict_pairs_complete
#print axioms QCore.Vectors.PtrNullnessHandoffVectors.handoff_decision_vectors_hold
#print axioms QCore.Vectors.PtrNullnessHandoffVectors.handoff_decision_vectors_count
#print axioms QCore.Vectors.PtrNullnessHandoffVectors.branch_verdict_vectors_hold
#print axioms QCore.Vectors.PtrNullnessHandoffVectors.branch_verdict_vectors_count
#print axioms QCore.Vectors.PtrNullnessHandoffVectors.join_verdict_vectors_hold
#print axioms QCore.Vectors.PtrNullnessHandoffVectors.join_verdict_vectors_count
