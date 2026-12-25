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

import QCore.DistinctTypeDisjointness
import QCore.Vectors.DistinctTypeDisjointnessVectors

-- Card U17 (Rule 11rb): C11 §6.5(7) Strict-Aliasing Distinct-Struct-Type Disjointness.

-- Relation orientation and symmetry theorems
#print axioms QCore.DistinctTypeDisjointness.flip_relation_involutive
#print axioms QCore.DistinctTypeDisjointness.flip_relation_distinct_unrelated
#print axioms QCore.DistinctTypeDisjointness.flip_relation_same_type
#print axioms QCore.DistinctTypeDisjointness.flip_relation_unknown
#print axioms QCore.DistinctTypeDisjointness.decide_alias_symm
#print axioms QCore.DistinctTypeDisjointness.may_alias_c11_symm

-- Exact characterization and fail-closed refusal theorems
#print axioms QCore.DistinctTypeDisjointness.decide_alias_named_structs_distinct
#print axioms QCore.DistinctTypeDisjointness.decide_alias_disjoint_iff
#print axioms QCore.DistinctTypeDisjointness.char_left_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.char_right_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.void_left_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.void_right_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.union_left_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.union_right_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.unknown_left_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.unknown_right_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.same_type_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.left_embeds_right_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.right_embeds_left_always_possible_alias
#print axioms QCore.DistinctTypeDisjointness.unknown_relation_always_possible_alias

-- C11 §6.5(7) soundness and concrete storage non-interference theorems
#print axioms QCore.DistinctTypeDisjointness.decide_alias_c11_soundness
#print axioms QCore.DistinctTypeDisjointness.decide_alias_disjoint_iff_not_may_alias
#print axioms QCore.DistinctTypeDisjointness.disjoint_implies_distinct_addresses
#print axioms QCore.DistinctTypeDisjointness.disjoint_storage_write_preserves_other

-- Precision-order monotonicity theorems
#print axioms QCore.DistinctTypeDisjointness.kind_le_refl
#print axioms QCore.DistinctTypeDisjointness.kind_le_trans
#print axioms QCore.DistinctTypeDisjointness.rel_le_refl
#print axioms QCore.DistinctTypeDisjointness.rel_le_trans
#print axioms QCore.DistinctTypeDisjointness.decision_le_refl
#print axioms QCore.DistinctTypeDisjointness.decide_alias_monotone
#print axioms QCore.DistinctTypeDisjointness.forgetting_left_kind_never_promotes
#print axioms QCore.DistinctTypeDisjointness.forgetting_right_kind_never_promotes
#print axioms QCore.DistinctTypeDisjointness.forgetting_relation_never_promotes

-- Composition across multiple call arguments and verdict mapping theorems
#print axioms QCore.DistinctTypeDisjointness.compose_decision_comm
#print axioms QCore.DistinctTypeDisjointness.compose_decision_assoc
#print axioms QCore.DistinctTypeDisjointness.compose_decision_idem
#print axioms QCore.DistinctTypeDisjointness.compose_decision_possible_alias_absorbs_left
#print axioms QCore.DistinctTypeDisjointness.compose_decision_disjoint_iff
#print axioms QCore.DistinctTypeDisjointness.decide_arg_list_nil
#print axioms QCore.DistinctTypeDisjointness.decide_arg_list_cons
#print axioms QCore.DistinctTypeDisjointness.decide_arg_list_disjoint_iff
#print axioms QCore.DistinctTypeDisjointness.decide_arg_list_append
#print axioms QCore.DistinctTypeDisjointness.decision_verdict_safe_iff
#print axioms QCore.DistinctTypeDisjointness.decision_verdict_possible_alias_is_unknown

-- Exhaustive domain completeness and single-sourced decision vectors
#print axioms QCore.DistinctTypeDisjointness.all_pointee_kinds_complete
#print axioms QCore.DistinctTypeDisjointness.all_type_relations_complete
#print axioms QCore.DistinctTypeDisjointness.all_alias_decisions_complete
#print axioms QCore.DistinctTypeDisjointness.all_alias_inputs_count
#print axioms QCore.DistinctTypeDisjointness.all_alias_inputs_complete
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_distinct_unrelated_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_distinct_unrelated_vectors_count
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_same_type_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_same_type_vectors_count
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_left_embeds_right_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_left_embeds_right_vectors_count
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_right_embeds_left_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_right_embeds_left_vectors_count
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_unknown_relation_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decide_alias_unknown_relation_vectors_count
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.compose_decision_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.compose_decision_vectors_count
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decision_verdict_vectors_hold
#print axioms QCore.Vectors.DistinctTypeDisjointnessVectors.decision_verdict_vectors_count
