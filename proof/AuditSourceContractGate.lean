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

import QCore.SourceContractGate
import QCore.Vectors.SourceContractGateVectors

/-! Audited companion to card CONF-Q020-Q021-SPLIT: an inline `contract { … }`
block on a source function, the empty block included, refuses at `Q021` on
every route, before the route lowers the module. The gate's decision vectors
are single-source (`source_contract_gate.vectors.json`). -/

#print axioms QCore.SourceContractGate.admits_iff_absent
#print axioms QCore.SourceContractGate.empty_block_refuses
#print axioms QCore.SourceContractGate.clauses_refuse
#print axioms QCore.SourceContractGate.gateRefuses_iff
#print axioms QCore.SourceContractGate.refuses_at_unenforced_code
#print axioms QCore.SourceContractGate.empty_block_refuses_on_every_route
#print axioms QCore.SourceContractGate.refusal_is_route_independent
#print axioms QCore.SourceContractGate.identical_rejection_coverage
#print axioms QCore.SourceContractGate.admitted_module_has_no_block
#print axioms QCore.SourceContractGate.gate_admits_nothing_new
#print axioms QCore.SourceContractGate.no_block_reaches_the_route
#print axioms QCore.Vectors.SourceContractGateVectors.admission_vectors_hold
