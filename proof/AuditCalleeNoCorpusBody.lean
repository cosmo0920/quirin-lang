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

import QCore.CalleeNoCorpusBody

/-! Audited companion to `W44-CALLEE-NO-CORPUS-BODY`. -/

-- Verdict lattice helpers.
#print axioms QCore.CalleeNoCorpusBody.joinStatus_safe_left
#print axioms QCore.CalleeNoCorpusBody.joinStatus_safe_right
#print axioms QCore.CalleeNoCorpusBody.joinStatus_unknown_never_safe
#print axioms QCore.CalleeNoCorpusBody.joinStatus_safe_unknown

-- Summary derivation and effective contract resolution.
#print axioms QCore.CalleeNoCorpusBody.noCorpusBody_never_derives_summary
#print axioms QCore.CalleeNoCorpusBody.effectiveContract_noCorpusBody_eq_declared
#print axioms QCore.CalleeNoCorpusBody.effectiveContract_noCorpusBody_undeclared_none
#print axioms QCore.CalleeNoCorpusBody.effectiveContract_declared_precedence

-- Core fail-closed soundness theorems.
#print axioms QCore.CalleeNoCorpusBody.noCorpusBody_undeclared_refused
#print axioms QCore.CalleeNoCorpusBody.noCorpusBody_undeclared_never_admitted
#print axioms QCore.CalleeNoCorpusBody.noCorpusBody_undeclared_status_unknown
#print axioms QCore.CalleeNoCorpusBody.noCorpusBody_undeclared_function_never_safe
#print axioms QCore.CalleeNoCorpusBody.clean_function_noCorpusBody_undeclared_is_unknown

-- Position-specific and return-kind-specific negative controls.
#print axioms QCore.CalleeNoCorpusBody.statement_void_noCorpusBody_never_safe
#print axioms QCore.CalleeNoCorpusBody.statement_scalar_noCorpusBody_never_safe
#print axioms QCore.CalleeNoCorpusBody.statement_pointer_noCorpusBody_never_safe
#print axioms QCore.CalleeNoCorpusBody.condition_scalar_noCorpusBody_never_safe
#print axioms QCore.CalleeNoCorpusBody.condition_pointer_noCorpusBody_never_safe
#print axioms QCore.CalleeNoCorpusBody.return_scalar_noCorpusBody_never_safe
#print axioms QCore.CalleeNoCorpusBody.return_pointer_noCorpusBody_never_safe

-- Explicit `.qv` declaration admission (positive controls) and return-mode discipline.
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_admits_statement
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_statement_certifies_safe
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_admits_condition
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_condition_certifies_safe
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_admits_return_none
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_return_none_certifies_safe
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_admits_return_owned
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_return_owned_certifies_safe
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_derived_return_stays_unknown
#print axioms QCore.CalleeNoCorpusBody.declared_qv_contract_reallocated_return_stays_unknown

-- Concrete conformance witness.
#print axioms QCore.CalleeNoCorpusBody.concrete_callee_no_corpus_body_witness
