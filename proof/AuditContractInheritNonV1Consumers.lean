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

import QCore.ContractInheritNonV1Consumers

/-! Audited companion to card `CONTRACT-INHERIT-NON-V1-CONSUMERS`. -/

#print axioms QCore.ContractInheritNonV1Consumers.non_v1_unelaborated_refused
#print axioms QCore.ContractInheritNonV1Consumers.non_v1_never_accepts_empty_placeholder
#print axioms QCore.ContractInheritNonV1Consumers.failClosedRefuse_rejects_inheritance
#print axioms QCore.ContractInheritNonV1Consumers.elaborateSite_preserves_obligations
#print axioms QCore.ContractInheritNonV1Consumers.elaborateSites_preserves_all
#print axioms QCore.ContractInheritNonV1Consumers.transitive_gated_preservation
#print axioms QCore.ContractInheritNonV1Consumers.consumer_soundness_dichotomy
#print axioms QCore.ContractInheritNonV1Consumers.ungated_structural_consumer_can_diverge
#print axioms QCore.ContractInheritNonV1Consumers.gated_consumer_refuses_structural_divergence
#print axioms QCore.ContractInheritNonV1Consumers.observation_refuses_inherited
#print axioms QCore.ContractInheritNonV1Consumers.lifecycle_refuses_inherited
#print axioms QCore.ContractInheritNonV1Consumers.chunk_source_bound_refuses_inherited
#print axioms QCore.ContractInheritNonV1Consumers.other_source_bound_refuses_inherited
#print axioms QCore.ContractInheritNonV1Consumers.gated_structural_accepts_agreeing_inherited
