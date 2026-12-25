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

import QCore.ConditionalRelease
import QCore.Vectors.ConditionalReleaseVectors

-- Card U15 (§C04.25.2): Return-Correlated Conditional Destructor
-- (`resource_released_on_return(p, op, val, nullable|nonnull)`).

-- Comparison operator and return-predicate theorems
#print axioms QCore.ConditionalRelease.negate_cmp_involutive
#print axioms QCore.ConditionalRelease.eval_cmp_negate
#print axioms QCore.ConditionalRelease.eval_cmp_eq_zero_iff
#print axioms QCore.ConditionalRelease.eval_cmp_eq_zero_neg_one_false
#print axioms QCore.ConditionalRelease.classify_return_consistent

-- Concrete semantic soundness theorems
#print axioms QCore.ConditionalRelease.branch_soundness
#print axioms QCore.ConditionalRelease.branch_soundness_release
#print axioms QCore.ConditionalRelease.branch_soundness_keep
#print axioms QCore.ConditionalRelease.branch_soundness_concrete_return

-- Release-branch discharge and double-free detection theorems
#print axioms QCore.ConditionalRelease.release_branch_discharges_live_owned
#print axioms QCore.ConditionalRelease.release_branch_caller_free_is_double_free
#print axioms QCore.ConditionalRelease.released_outcome_safe_iff

-- Keep-branch leak detection and retry-free safety theorems
#print axioms QCore.ConditionalRelease.keep_branch_retains_ownership_and_retry_free_safe
#print axioms QCore.ConditionalRelease.keep_branch_missing_free_is_leak
#print axioms QCore.ConditionalRelease.still_owned_outcome_safe_iff
#print axioms QCore.ConditionalRelease.split_branch_canonical_pattern_safe
#print axioms QCore.ConditionalRelease.split_branch_live_owned_safe_iff

-- Nullability and precondition violation theorems
#print axioms QCore.ConditionalRelease.nullable_null_param_is_noop_safe
#print axioms QCore.ConditionalRelease.nonnull_null_param_is_unsafe
#print axioms QCore.ConditionalRelease.released_param_always_unsafe

-- Fail-closed refusal theorems
#print axioms QCore.ConditionalRelease.untested_return_live_owned_fails_closed
#print axioms QCore.ConditionalRelease.unknown_param_always_fails_closed
#print axioms QCore.ConditionalRelease.refuse_unknown_never_safe

-- Verdict lattice and monotonicity theorems
#print axioms QCore.ConditionalRelease.join_verdict_comm
#print axioms QCore.ConditionalRelease.join_verdict_assoc
#print axioms QCore.ConditionalRelease.join_verdict_idem
#print axioms QCore.ConditionalRelease.join_verdict_unsafe_absorbs
#print axioms QCore.ConditionalRelease.join_verdict_safe_iff
#print axioms QCore.ConditionalRelease.join_verdict_monotone
#print axioms QCore.ConditionalRelease.nullability_strengthening_monotone
#print axioms QCore.ConditionalRelease.forgetting_return_knowledge_never_promotes_to_safe
#print axioms QCore.ConditionalRelease.forgetting_param_state_never_promotes_to_safe

-- Exhaustive domain completeness and single-sourced decision vectors
#print axioms QCore.ConditionalRelease.all_cmp_ops_complete
#print axioms QCore.ConditionalRelease.all_release_inputs_complete
#print axioms QCore.ConditionalRelease.all_branch_inputs_complete
#print axioms QCore.ConditionalRelease.all_verdict_pairs_complete
#print axioms QCore.Vectors.ConditionalReleaseVectors.cmp_eval_vectors_hold
#print axioms QCore.Vectors.ConditionalReleaseVectors.cmp_eval_vectors_count
#print axioms QCore.Vectors.ConditionalReleaseVectors.release_decision_vectors_hold
#print axioms QCore.Vectors.ConditionalReleaseVectors.release_decision_vectors_count
#print axioms QCore.Vectors.ConditionalReleaseVectors.branch_verdict_vectors_hold
#print axioms QCore.Vectors.ConditionalReleaseVectors.branch_verdict_vectors_count
#print axioms QCore.Vectors.ConditionalReleaseVectors.join_verdict_vectors_hold
#print axioms QCore.Vectors.ConditionalReleaseVectors.join_verdict_vectors_count
