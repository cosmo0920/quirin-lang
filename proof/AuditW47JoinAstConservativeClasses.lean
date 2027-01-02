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

import QCore.W47JoinAstConservativeClasses

/-! Audited companion to `W47-JOIN-AST-CONSERVATIVE-CLASSES`. -/

-- Verdict lattice helpers.
#print axioms QCore.W47JoinAstConservativeClasses.joinStatus_safe_iff
#print axioms QCore.W47JoinAstConservativeClasses.joinStatus_unknown_never_safe_left
#print axioms QCore.W47JoinAstConservativeClasses.joinStatus_unknown_never_safe_right
#print axioms QCore.W47JoinAstConservativeClasses.joinStatus_comm

-- AST closure class characterisation and bridge to TypedRootDeclarations.Bound.
#print axioms QCore.W47JoinAstConservativeClasses.conservative_classes_characterisation
#print axioms QCore.W47JoinAstConservativeClasses.every_conservative_class_is_ast_bound
#print axioms QCore.W47JoinAstConservativeClasses.every_conservative_class_is_ast_may_bind

-- Fail-closed conservativity of the typed-position join.
#print axioms QCore.W47JoinAstConservativeClasses.conservative_class_never_admitted_when_ast_answers
#print axioms QCore.W47JoinAstConservativeClasses.conservative_class_fails_closed_to_unknown
#print axioms QCore.W47JoinAstConservativeClasses.lexical_unbound_ast_conservative_never_safe
#print axioms QCore.W47JoinAstConservativeClasses.rule5l_stmt_expr_container_of_fails_closed
#print axioms QCore.W47JoinAstConservativeClasses.rule5i_sub_object_store_admitted_fails_closed
#print axioms QCore.W47JoinAstConservativeClasses.rule10n_address_of_member_fails_closed

-- Unconditional negative controls, unanswered-function fail-closed, positive control, monotonicity.
#print axioms QCore.W47JoinAstConservativeClasses.negative_controls_fail_closed_unconditionally
#print axioms QCore.W47JoinAstConservativeClasses.unanswered_function_fails_closed
#print axioms QCore.W47JoinAstConservativeClasses.untouched_automatic_certifies_safe
#print axioms QCore.W47JoinAstConservativeClasses.ast_join_never_flips_unknown_to_safe

-- P3 candidate refusal and verdict composition.
#print axioms QCore.W47JoinAstConservativeClasses.p3_candidate_refuses_conservative_class_root
#print axioms QCore.W47JoinAstConservativeClasses.composed_verdict_with_conservative_class_never_safe

-- Concrete conformance witness.
#print axioms QCore.W47JoinAstConservativeClasses.concrete_w47_join_ast_conservative_classes_witness
