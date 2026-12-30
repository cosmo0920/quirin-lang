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

import QCore.ReallocCoActualTolerant

/-! Audited companion to REALLOC-CO-ACTUAL-TOLERANT-CALLEES: tolerant co-actuals on reallocating calls (gateway rule 109). -/

#print axioms QCore.ReallocCoActualTolerant.non_realloc_contract_rejects_tolerance
#print axioms QCore.ReallocCoActualTolerant.reallocated_param_cannot_be_tolerant
#print axioms QCore.ReallocCoActualTolerant.non_borrowed_param_cannot_be_tolerant
#print axioms QCore.ReallocCoActualTolerant.empty_tolerance_matches_rule_109
#print axioms QCore.ReallocCoActualTolerant.unannotated_aliased_co_actual_still_refused
#print axioms QCore.ReallocCoActualTolerant.tolerant_only_co_actual_admitted
#print axioms QCore.ReallocCoActualTolerant.tolerant_decision_never_admits_validation_refusal
#print axioms QCore.ReallocCoActualTolerant.safe_tolerant_call_has_no_unannotated_alias
#print axioms QCore.ReallocCoActualTolerant.subset_tolerance_preserves_refusal
#print axioms QCore.ReallocCoActualTolerant.tolerant_trace_vectors_hold
