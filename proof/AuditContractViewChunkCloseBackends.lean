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

import QCore.ContractViewChunkCloseBackends

-- Card `CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE`: per-backend coverage
-- soundness for `cio_chunk_close` across memory, filesystem, and unsupported
-- backends.

-- 1. Exhaustive and disjoint backend partition.
#print axioms QCore.ContractViewChunkCloseBackends.classifyBackend_memory
#print axioms QCore.ContractViewChunkCloseBackends.classifyBackend_filesystem
#print axioms QCore.ContractViewChunkCloseBackends.classifyBackend_unsupported
#print axioms QCore.ContractViewChunkCloseBackends.backend_classification_is_exhaustive

-- 2. Per-backend discharge and counterexamples.
#print axioms QCore.ContractViewChunkCloseBackends.memory_backend_discharged_by_memory_close
#print axioms QCore.ContractViewChunkCloseBackends.memory_close_does_not_cover_filesystem_backend
#print axioms QCore.ContractViewChunkCloseBackends.memory_close_does_not_cover_unsupported_backend
#print axioms QCore.ContractViewChunkCloseBackends.filesystem_backend_discharged_by_filesystem_contract
#print axioms QCore.ContractViewChunkCloseBackends.filesystem_unresolved_os_obligations_block_full_discharge
#print axioms QCore.ContractViewChunkCloseBackends.unsupported_backend_withholds_nested_custody
#print axioms QCore.ContractViewChunkCloseBackends.all_backends_release_chunk_when_all_three_contracts_hold
#print axioms QCore.ContractViewChunkCloseBackends.dropping_any_backend_contract_leaves_an_uncovered_arm

-- 3. Fail-closed per-backend verdict and coverage-premise accounting.
#print axioms QCore.ContractViewChunkCloseBackends.memory_contract_alone_fails_closed_on_non_memory_backends
#print axioms QCore.ContractViewChunkCloseBackends.unsupported_backend_is_always_unknown
#print axioms QCore.ContractViewChunkCloseBackends.filesystem_unresolved_is_always_unknown
#print axioms QCore.ContractViewChunkCloseBackends.memory_close_has_backend_coverage_gap
#print axioms QCore.ContractViewChunkCloseBackends.memory_close_without_coverage_premise_is_refused
#print axioms QCore.ContractViewChunkCloseBackends.memory_close_without_finding_is_refused
#print axioms QCore.ContractViewChunkCloseBackends.memory_close_with_coverage_premise_and_finding_is_accepted
