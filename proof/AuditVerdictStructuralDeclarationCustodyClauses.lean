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

import QCore.VerdictStructuralDeclarationCustodyClauses

/-! Audited companion to `VERDICT-STRUCTURAL-DECLARATION-CUSTODY-CLAUSES`. -/

-- Structural checks never cover parameter or plain result clauses.
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_evidence_never_covers_parameter
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_evidence_never_covers_plain_result
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_evidence_never_covers_custody_core
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_only_unit_never_covers_parameter
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_only_unit_never_covers_plain_result

-- Fail-closed standing for structural-only declarations.
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_only_unit_leaves_parameter_declared_assumption
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_only_unit_leaves_plain_result_declared_assumption
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_only_declaration_with_parameter_never_validated
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_only_declaration_with_plain_result_never_validated

-- Retaining vs function-map borrowed result (rule 13a).
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.retaining_borrowed_result_is_plain_result_uncovered_by_13a
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.function_map_borrowed_result_is_covered_by_13a_only

-- Rule 13m does not fire without a W4 summary conflict.
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.declared_entry_check_never_promotes_without_w4_conflict

-- Concrete structural-only vs full custody evidence scenarios.
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_13c_keep_is_partly_validated
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_13a_borrowed_result_leaves_formal_declared_assumption
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_13d_returned_reference_leaves_formal_declared_assumption
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_12w_guard_leaves_custody_declared_assumption
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.custody_evidence_validates_pure_custody_declaration
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.cross_unit_structural_only_prevents_validation
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.failed_unit_overrides_evidence

-- Concrete conformance vectors.
#print axioms QCore.VerdictStructuralDeclarationCustodyClauses.structural_custody_vectors_hold
