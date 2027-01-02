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

import QCore.NullClauseCoverage

/-! Audited companion to NULL-CLAUSE-COVERAGE. -/

-- Translation-unit locality and obligation visibility theorems.
#print axioms QCore.NullClauseCoverage.inferred_clause_never_leaves_unit
#print axioms QCore.NullClauseCoverage.in_unit_helper_enforces_obligation
#print axioms QCore.NullClauseCoverage.declared_clause_enforces_across_units

-- Fail-closed negative control theorems.
#print axioms QCore.NullClauseCoverage.uncontracted_external_never_safe_in_custody
#print axioms QCore.NullClauseCoverage.uncontracted_external_not_safe_even_when_checked
#print axioms QCore.NullClauseCoverage.unchecked_nullable_to_nonnull_contract_is_unknown
#print axioms QCore.NullClauseCoverage.unchecked_nullable_to_nonnull_contract_never_safe
#print axioms QCore.NullClauseCoverage.unchecked_nullable_to_declared_clause_is_candidate
#print axioms QCore.NullClauseCoverage.unchecked_nullable_to_declared_clause_not_discharged
#print axioms QCore.NullClauseCoverage.unchecked_nullable_to_in_unit_helper_is_candidate
#print axioms QCore.NullClauseCoverage.uncontracted_external_never_promotes_nullable
#print axioms QCore.NullClauseCoverage.uncontracted_external_records_candidate_for_nullable
#print axioms QCore.NullClauseCoverage.uncontracted_external_has_no_fabricated_in_unit_obligation

-- Positive control theorems.
#print axioms QCore.NullClauseCoverage.null_checked_nullable_to_nonnull_contract_is_safe
#print axioms QCore.NullClauseCoverage.null_checked_nullable_to_declared_clause_is_proved
#print axioms QCore.NullClauseCoverage.null_checked_nullable_to_declared_clause_is_discharged
#print axioms QCore.NullClauseCoverage.null_checked_nullable_to_in_unit_helper_is_proved
#print axioms QCore.NullClauseCoverage.null_checked_nullable_to_in_unit_helper_is_safe

-- Concrete soundness witness.
#print axioms QCore.NullClauseCoverage.concrete_nullable_call_witness
