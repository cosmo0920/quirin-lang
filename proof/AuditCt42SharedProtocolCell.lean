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

import QCore.Ct42SharedProtocolCell

-- Card `CTP-4`: CT42 case-bound proof leg (route (b), sequential socket
-- protocol-cell derivation binding). Named runner:
-- `compiler/tests/ct42_proof_leg.rs::ct42_artifact_is_the_lean_proved_shared_protocol_cell_shape`.

#print axioms QCore.Ct42SharedProtocolCell.mixCt42
#print axioms QCore.Ct42SharedProtocolCell.ct42_cell_digest
#print axioms QCore.Ct42SharedProtocolCell.ct42_accepted_pair_is_refused
#print axioms QCore.Ct42SharedProtocolCell.ct42_reversed_question_is_refused
#print axioms QCore.Ct42SharedProtocolCell.ct42_projection_stamps_no_declared_identity
#print axioms QCore.Ct42SharedProtocolCell.ct42_listener_control_is_admitted
#print axioms QCore.Ct42SharedProtocolCell.ct42_two_connections_control_is_admitted
#print axioms QCore.Ct42SharedProtocolCell.ct42_datagram_pair_control_is_admitted
