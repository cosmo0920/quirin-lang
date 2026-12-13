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

import QCore.PremiseFlowConsumer
import QCore.Vectors.PremiseFlowConsumerVectors
#print axioms QCore.PremiseFlowConsumer.zero_epoch_refuses
#print axioms QCore.PremiseFlowConsumer.out_of_scope_refuses
#print axioms QCore.PremiseFlowConsumer.stale_identity_refuses
#print axioms QCore.PremiseFlowConsumer.erased_legacy_refuses
#print axioms QCore.PremiseFlowConsumer.incomplete_context_refuses
#print axioms QCore.PremiseFlowConsumer.foreign_context_refuses
#print axioms QCore.PremiseFlowConsumer.inadmissible_guarded_refuses
#print axioms QCore.PremiseFlowConsumer.non_observed_atom_warrant_refuses
#print axioms QCore.PremiseFlowConsumer.non_observed_guarded_warrant_refuses
#print axioms QCore.PremiseFlowConsumer.foreign_atom_context_refuses
#print axioms QCore.PremiseFlowConsumer.classify_refuted_wins
#print axioms QCore.PremiseFlowConsumer.classifyFlags_discharged_all
#print axioms QCore.PremiseFlowConsumer.classifyFlags_discharged_flow
#print axioms QCore.PremiseFlowConsumer.discharged_implies_flow_supported
#print axioms QCore.PremiseFlowConsumer.verdict_contribution_never_unsafe
#print axioms QCore.PremiseFlowConsumer.open_or_refuted_contributes_unknown
#print axioms QCore.PremiseFlowConsumer.uncorresponded_contributes_unknown
#print axioms QCore.PremiseFlowConsumer.revoked_or_stale_epoch_contributes_unknown
#print axioms QCore.PremiseFlowConsumer.safe_contribution_requires_all
#print axioms QCore.PremiseFlowConsumer.discharged_cannot_rescue_non_safe
#print axioms QCore.PremiseFlowConsumer.invalidation_foreign_context_refuses
#print axioms QCore.PremiseFlowConsumer.invalidation_non_advancing_epoch_refuses
#print axioms QCore.PremiseFlowConsumer.invalidation_returns_open_not_refuted
#print axioms QCore.PremiseFlowConsumer.invalidation_retains_downstream_recheck
#print axioms QCore.Vectors.PremiseFlowConsumerVectors.safe_admission_vectors_hold
#print axioms QCore.Vectors.PremiseFlowConsumerVectors.safe_admission_vectors_count
#print axioms QCore.Vectors.PremiseFlowConsumerVectors.classify_vectors_hold
#print axioms QCore.Vectors.PremiseFlowConsumerVectors.classify_vectors_count
