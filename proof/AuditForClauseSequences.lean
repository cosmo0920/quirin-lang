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

import QCore.ForClauseSequences

/-! Audited companion to CG02-FOR-CLAUSE-SEQUENCES. -/
#print axioms QCore.ForClauseSequences.decl_specifiers_preserved_on_tail
#print axioms QCore.ForClauseSequences.attachSpecifiers_length
#print axioms QCore.ForClauseSequences.boundary_cleanup_always_refuses
#print axioms QCore.ForClauseSequences.boundary_opaque_always_refuses
#print axioms QCore.ForClauseSequences.refused_decl_head_always_refuses
#print axioms QCore.ForClauseSequences.lowerSubClauses_refuses_if_any_refused
#print axioms QCore.ForClauseSequences.lowerSubClauses_admitted_all_ok
#print axioms QCore.ForClauseSequences.lowerSubClauses_preserves_length
#print axioms QCore.ForClauseSequences.any_refused_subclause_refuses_clause
#print axioms QCore.ForClauseSequences.stepEffect_refused_sticky
#print axioms QCore.ForClauseSequences.runEffects_refused_sticky
#print axioms QCore.ForClauseSequences.runEffects_append
#print axioms QCore.ForClauseSequences.applyClause_error_never_safe
#print axioms QCore.ForClauseSequences.soleAllocationStep_never_safe
#print axioms QCore.ForClauseSequences.expr_comma_init_and_inc_safe
#print axioms QCore.ForClauseSequences.decl_comma_init_and_compound_inc_safe
#print axioms QCore.ForClauseSequences.pointer_copy_comma_inc_safe
#print axioms QCore.ForClauseSequences.uncontracted_call_subclause_refuses
#print axioms QCore.ForClauseSequences.descriptor_increment_subclause_refuses
#print axioms QCore.ForClauseSequences.volatile_counter_subclause_refuses
#print axioms QCore.ForClauseSequences.sole_allocation_step_comma_inc_never_safe
