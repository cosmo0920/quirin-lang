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

import QCore.DeclaredAssumptionBodyCheckResiduals

/-! Audited companion to DECLARED-ASSUMPTION-BODY-CHECK-RESIDUALS: unreached,
unvalidated, failing, withdrawn, non-custody, and named-premise residual
declarations remain fail-closed and are never promoted to `validated`. -/

#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.unreached_yields_no_outcomes
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.unreached_bodies_never_validate
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.no_w4_summary_and_no_conflict_is_not_validated
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.failed_entry_check_or_withdrawal_is_failed
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.single_non_validated_unit_blocks_promotion
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.single_failed_unit_blocks_promotion
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.validated_requires_reached_and_all_units_validated
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.non_custody_clause_never_covered_by_13m_or_w4
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.counted_user_or_container_never_receives_13m
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.named_premise_never_covered_by_any_evidence
#print axioms QCore.DeclaredAssumptionBodyCheckResiduals.no_return_never_covered_by_any_evidence
