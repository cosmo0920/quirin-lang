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

import QCore.UncontractedInnerCallees

/-! Audited companion to CG05-UNCONTRACTED-INNER-CALLEES (gateway rule 10y). -/

#print axioms QCore.UncontractedInnerCallees.checkTree_admit_iff_all_contracted
#print axioms QCore.UncontractedInnerCallees.uncontracted_callee_refused
#print axioms QCore.UncontractedInnerCallees.uncontracted_callee_verdict_unknown
#print axioms QCore.UncontractedInnerCallees.unmodeled_effect_verdict_unknown
#print axioms QCore.UncontractedInnerCallees.outer_contract_insufficient
#print axioms QCore.UncontractedInnerCallees.uncontracted_inner_statement_refused
#print axioms QCore.UncontractedInnerCallees.uncontracted_inner_return_refused
#print axioms QCore.UncontractedInnerCallees.deeply_nested_innermost_uncontracted_refused
#print axioms QCore.UncontractedInnerCallees.sibling_uncontracted_refused
#print axioms QCore.UncontractedInnerCallees.contracted_nested_call_admitted
#print axioms QCore.UncontractedInnerCallees.withdrawing_contract_never_admits
#print axioms QCore.UncontractedInnerCallees.form_uncontracted_never_admitted
