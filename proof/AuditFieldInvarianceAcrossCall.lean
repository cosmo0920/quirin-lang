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

import QCore.FieldInvarianceAcrossCall
import QCore.Vectors.FieldInvarianceAcrossCallVectors

-- Card S3 (Rule 11rb): Field-Invariance Across Calls (`resource_field_unchanged(p, field)`).

-- Single-step decision theorems
#print axioms QCore.FieldInvarianceAcrossCall.disjoint_contracted_call_preserves
#print axioms QCore.FieldInvarianceAcrossCall.disjoint_field_unchanged_call_preserves
#print axioms QCore.FieldInvarianceAcrossCall.passed_exact_contract_preserves
#print axioms QCore.FieldInvarianceAcrossCall.passed_prefix_contract_preserves
#print axioms QCore.FieldInvarianceAcrossCall.passed_without_contract_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.passed_descendant_contract_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.passed_disjoint_sibling_contract_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.uncontracted_call_always_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.possible_alias_call_always_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.direct_write_disjoint_sibling_preserves
#print axioms QCore.FieldInvarianceAcrossCall.direct_write_overlapping_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.union_aliased_always_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.base_reassign_invalidates
#print axioms QCore.FieldInvarianceAcrossCall.invalidate_never_safe

-- Concrete dotted field-path classification theorems
#print axioms QCore.FieldInvarianceAcrossCall.classify_same_path_exact
#print axioms QCore.FieldInvarianceAcrossCall.classify_union_flag_wins
#print axioms QCore.FieldInvarianceAcrossCall.nested_field_path_examples

-- Sequence composition and monotonicity theorems
#print axioms QCore.FieldInvarianceAcrossCall.decide_sequence_nil
#print axioms QCore.FieldInvarianceAcrossCall.decide_sequence_cons
#print axioms QCore.FieldInvarianceAcrossCall.decide_sequence_append
#print axioms QCore.FieldInvarianceAcrossCall.decide_sequence_preserve_iff
#print axioms QCore.FieldInvarianceAcrossCall.decide_sequence_invalidate_of_mem
#print axioms QCore.FieldInvarianceAcrossCall.monotonicity_append_preserves_invalidate
#print axioms QCore.FieldInvarianceAcrossCall.monotonicity_prepend_preserves_invalidate
#print axioms QCore.FieldInvarianceAcrossCall.monotonicity_insert_uncontracted_call

-- Semantic soundness theorems
#print axioms QCore.FieldInvarianceAcrossCall.decide_step_sound
#print axioms QCore.FieldInvarianceAcrossCall.decide_sequence_sound

-- Rule 11rd, clause 10: which objects a call can reach
#print axioms QCore.FieldInvarianceAcrossCall.store_to_fresh_keeps_entry_object
#print axioms QCore.FieldInvarianceAcrossCall.store_to_fresh_reaches_reassigned_parameter
#print axioms QCore.FieldInvarianceAcrossCall.writes_to_arguments_keep_other_object
#print axioms QCore.FieldInvarianceAcrossCall.reassigned_callee_parameter_reaches_other_object

-- Exhaustive domain enumeration and single-sourced decision vectors
#print axioms QCore.FieldInvarianceAcrossCall.all_steps_complete
#print axioms QCore.Vectors.FieldInvarianceAcrossCallVectors.step_decision_vectors_hold
#print axioms QCore.Vectors.FieldInvarianceAcrossCallVectors.step_decision_vectors_count
#print axioms QCore.Vectors.FieldInvarianceAcrossCallVectors.compose_decision_vectors_hold
#print axioms QCore.Vectors.FieldInvarianceAcrossCallVectors.compose_decision_vectors_count
#print axioms QCore.Vectors.FieldInvarianceAcrossCallVectors.verdict_vectors_hold
#print axioms QCore.Vectors.FieldInvarianceAcrossCallVectors.verdict_vectors_count
