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

import QCore.GenericTokenAstMatch

/-! Audited companion to CG07-GENERIC-TOKEN-AST-MATCH (gateway rule 11g). -/

-- Verdict lattice and sticky function-level composition.
#print axioms QCore.GenericTokenAstMatch.joinVerdict_non_safe_left
#print axioms QCore.GenericTokenAstMatch.joinVerdict_non_safe_right
#print axioms QCore.GenericTokenAstMatch.joinVerdict_unsafe_left
#print axioms QCore.GenericTokenAstMatch.joinVerdict_unsafe_right
#print axioms QCore.GenericTokenAstMatch.foldl_joinVerdict_non_safe
#print axioms QCore.GenericTokenAstMatch.foldl_joinVerdict_unsafe
#print axioms QCore.GenericTokenAstMatch.functionVerdict_refuses_on_any_non_safe
#print axioms QCore.GenericTokenAstMatch.functionVerdict_unsafe_on_any_unsafe

-- Token-to-AST match boundary for exact-match readers and guarded nestedCall.
#print axioms QCore.GenericTokenAstMatch.rewritten_never_exact_matches
#print axioms QCore.GenericTokenAstMatch.exact_match_readers_decline_rewritten
#print axioms QCore.GenericTokenAstMatch.exact_match_readers_fail_closed
#print axioms QCore.GenericTokenAstMatch.nested_call_fallback_fails_closed

-- Positive and negative conformance controls.
#print axioms QCore.GenericTokenAstMatch.positive_control_is_safe
#print axioms QCore.GenericTokenAstMatch.ast_mismatch_is_unknown
#print axioms QCore.GenericTokenAstMatch.unmodeled_arm_is_unknown
#print axioms QCore.GenericTokenAstMatch.unevaluated_control_leak_is_unsafe
#print axioms QCore.GenericTokenAstMatch.selected_release_on_freed_is_unsafe
#print axioms QCore.GenericTokenAstMatch.all_negative_controls_never_safe

-- Connection to C11 §6.5.1.1 evaluation semantics.
#print axioms QCore.GenericTokenAstMatch.route1_lowering_preserves_c_semantics
#print axioms QCore.GenericTokenAstMatch.route2_control_contributes_no_event

-- Concrete non-vacuity witnesses.
#print axioms QCore.GenericTokenAstMatch.concrete_typed_store_witness_declines_fail_closed
#print axioms QCore.GenericTokenAstMatch.concrete_value_connective_witness_declines_fail_closed
