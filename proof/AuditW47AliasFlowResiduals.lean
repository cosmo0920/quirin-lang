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

import QCore.W47AliasFlowResiduals

/-! Audited companion to `W47-ALIAS-FLOW-RESIDUALS`. -/

-- Verdict lattice and diagnostic classification.
#print axioms QCore.W47AliasFlowResiduals.joinStatus_safe_left
#print axioms QCore.W47AliasFlowResiduals.joinStatus_safe_right
#print axioms QCore.W47AliasFlowResiduals.joinStatus_unknown_never_safe
#print axioms QCore.W47AliasFlowResiduals.joinStatus_unknown_left_never_safe
#print axioms QCore.W47AliasFlowResiduals.joinStatus_safe_unknown
#print axioms QCore.W47AliasFlowResiduals.joinStatus_comm
#print axioms QCore.W47AliasFlowResiduals.classifyDiagnostics_unknownAlias_never_safe

-- Core alias-flow fail-closed and exact-flow discharge theorems.
#print axioms QCore.W47AliasFlowResiduals.evaluateAliasLeaf_discharged_iff
#print axioms QCore.W47AliasFlowResiduals.evaluateAliasLeaf_unknownAlias_iff
#print axioms QCore.W47AliasFlowResiduals.exact_alias_flow_discharges_safe
#print axioms QCore.W47AliasFlowResiduals.unproved_flow_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.missing_binding_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.unknown_flag_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.ambiguous_targets_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.empty_targets_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.may_be_null_nonnull_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.derived_pointer_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.mixed_derivation_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.non_live_site_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.peer_released_undischarged_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.prior_refusal_poisoned_forces_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.enclosing_function_with_unproved_leaf_never_safe

-- Null-test branch refinement.
#print axioms QCore.W47AliasFlowResiduals.null_branch_unknown_or_ambiguous_or_mixed
#print axioms QCore.W47AliasFlowResiduals.null_branch_exact_identity_refines

-- Joined-provenance conditional release and join intersection.
#print axioms QCore.W47AliasFlowResiduals.conditional_release_always_retains_unknownAlias
#print axioms QCore.W47AliasFlowResiduals.conditional_release_missing_provenance_does_not_settle
#print axioms QCore.W47AliasFlowResiduals.conditional_release_failed_premise_does_not_settle
#print axioms QCore.W47AliasFlowResiduals.joinPresentNames_mem_iff
#print axioms QCore.W47AliasFlowResiduals.joinPresentNames_absent_right

-- Concrete conformance witness.
#print axioms QCore.W47AliasFlowResiduals.concrete_w47_alias_flow_residuals_witness
