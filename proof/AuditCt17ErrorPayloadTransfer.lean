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

import QCore.Ct17ErrorPayloadTransfer

-- Card `CTP-1`: CT17 owned error-payload transfer proof leg.
#print axioms QCore.Ct17ErrorPayloadTransfer.ct17_reference_run_is_an_admitted_causal_order
#print axioms QCore.Ct17ErrorPayloadTransfer.ct17_trace_digest
#print axioms QCore.Ct17ErrorPayloadTransfer.ct17_reference_run_discharges_error_payload_transfer
#print axioms QCore.Ct17ErrorPayloadTransfer.discharged_worker_cleans_local_and_carries_payload
#print axioms QCore.Ct17ErrorPayloadTransfer.discharged_parent_receives_reads_and_releases_payload_after_join
#print axioms QCore.Ct17ErrorPayloadTransfer.discharged_payload_buffer_is_released_once_by_parent
#print axioms QCore.Ct17ErrorPayloadTransfer.discharged_worker_local_buffer_is_released_once_by_worker
#print axioms QCore.Ct17ErrorPayloadTransfer.every_admitted_rendering_discharges_error_payload_transfer
#print axioms QCore.Ct17ErrorPayloadTransfer.an_undelivered_payload_is_refused
#print axioms QCore.Ct17ErrorPayloadTransfer.an_unreleased_payload_is_refused
#print axioms QCore.Ct17ErrorPayloadTransfer.a_leaked_worker_local_is_refused
#print axioms QCore.Ct17ErrorPayloadTransfer.a_wrong_payload_generation_is_refused
#print axioms QCore.Ct17ErrorPayloadTransfer.a_parent_drop_before_join_is_refused
