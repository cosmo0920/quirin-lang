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

import QCore.Ct41VolatilePublication

-- Card `CTP-4`: CT41 case-bound proof leg (route (b), atomic-publication C
-- artifact binding, discharging `CT41-PROOF-NOT-BOUND-TO-THE-CASE-ARTIFACT`).
-- Named runner:
-- `compiler/tests/ct41_proof_leg.rs::ct41_artifact_is_the_lean_proved_volatile_publication_shape`.

#print axioms QCore.Ct41VolatilePublication.mixCt41
#print axioms QCore.Ct41VolatilePublication.ct41_program_digest
#print axioms QCore.Ct41VolatilePublication.ct41_has_no_synchronizes_with_edge
#print axioms QCore.Ct41VolatilePublication.ct41_has_no_payload_happens_before_path
#print axioms QCore.Ct41VolatilePublication.ct41_plain_control_has_no_payload_path
#print axioms QCore.Ct41VolatilePublication.ct41_release_acquire_control_orders_payload
#print axioms QCore.Ct41VolatilePublication.ct41_relaxed_store_control_has_no_payload_path
#print axioms QCore.Ct41VolatilePublication.ct41_relaxed_load_control_has_no_payload_path
