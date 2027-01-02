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

import QCore.CallbackSuppliedOutputObligation

/-! Audited companion to `CALLBACK-SUPPLIED-OUTPUT-OBLIGATION`. -/

-- Verdict lattice helpers.
#print axioms QCore.CallbackSuppliedOutputObligation.joinStatus_safe_left
#print axioms QCore.CallbackSuppliedOutputObligation.joinStatus_unknown_never_safe

-- Core fail-closed refusal theorems for uncomposed callback output obligations.
#print axioms QCore.CallbackSuppliedOutputObligation.any_out_mode_is_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.outNonnull_at_supplied_is_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.outNullable_at_supplied_is_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.owned_return_is_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.side_clause_is_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.output_obligation_always_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.decide_refuses_effectful
#print axioms QCore.CallbackSuppliedOutputObligation.decide_refuses_output_obligation_candidate
#print axioms QCore.CallbackSuppliedOutputObligation.output_obligation_candidate_never_safe

-- Soundness of Identity admission.
#print axioms QCore.CallbackSuppliedOutputObligation.identity_candidate_has_no_output_obligation
#print axioms QCore.CallbackSuppliedOutputObligation.identity_candidate_has_no_out_param

-- Positive controls: pure borrowed callback invocation and direct discharged out.
#print axioms QCore.CallbackSuppliedOutputObligation.pure_borrowed_is_identity
#print axioms QCore.CallbackSuppliedOutputObligation.pure_borrowed_closed_set_decides_identity
#print axioms QCore.CallbackSuppliedOutputObligation.direct_out_discharged_is_safe
#print axioms QCore.CallbackSuppliedOutputObligation.direct_out_undischarged_is_unsafe

-- Concrete conformance witness.
#print axioms QCore.CallbackSuppliedOutputObligation.concrete_callback_supplied_output_obligation_witness
