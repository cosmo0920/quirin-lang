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

import QCore.W47InstanceFlowContractReview

/-! Audited companion to `W47-INSTANCE-FLOW-CONTRACT-REVIEW`. -/

-- Verdict lattice helpers.
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_safe_left
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_safe_right
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_comm
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_pending_never_safe
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_unknown_never_safe
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_unsafe_never_safe
#print axioms QCore.W47InstanceFlowContractReview.joinStatus_unsafe_absorbs

-- Bridge to ContractDeferredReview and initial contract inventory.
#print axioms QCore.W47InstanceFlowContractReview.toDeferredDeclaration_pending_eq
#print axioms QCore.W47InstanceFlowContractReview.all_four_initial_contracts_withheld
#print axioms QCore.W47InstanceFlowContractReview.total_initial_held_clauses_is_five
#print axioms QCore.W47InstanceFlowContractReview.only_flb_input_requires_rewrite_before_acceptance

-- Fail-closed review-hold and rewrite_before_acceptance soundness.
#print axioms QCore.W47InstanceFlowContractReview.withheld_contract_discharges_nothing
#print axioms QCore.W47InstanceFlowContractReview.withheld_contract_never_safe
#print axioms QCore.W47InstanceFlowContractReview.withheld_contract_with_discharged_loop_owner_is_pending
#print axioms QCore.W47InstanceFlowContractReview.unwrap_never_clears_rewrite_before_acceptance
#print axioms QCore.W47InstanceFlowContractReview.plain_unwrap_keeps_flb_input_withheld
#print axioms QCore.W47InstanceFlowContractReview.plain_unwrap_flb_input_never_safe
#print axioms QCore.W47InstanceFlowContractReview.partial_review_flb_input_still_withheld

-- Post-review discharge and loop-owner / custody controls.
#print axioms QCore.W47InstanceFlowContractReview.reviewed_contract_not_withheld
#print axioms QCore.W47InstanceFlowContractReview.reviewed_with_discharged_loop_owner_and_clean_custody_is_safe
#print axioms QCore.W47InstanceFlowContractReview.reviewed_without_discharged_loop_owner_never_safe
#print axioms QCore.W47InstanceFlowContractReview.reviewed_with_custody_violation_is_unsafe
#print axioms QCore.W47InstanceFlowContractReview.combined_safe_iff

-- Concrete conformance witness.
#print axioms QCore.W47InstanceFlowContractReview.concrete_w47_instance_flow_contract_review_witness
