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

import QCore.Ct21UndischargedPack

-- Card `CTP-4`: CT21 case-bound proof leg (route (b), sequential error-region
-- cleanup-pack linearity binding). Named runner:
-- `compiler/tests/ct21_proof_leg.rs::ct21_artifact_is_the_lean_proved_undischarged_pack_shape`.

#print axioms QCore.Ct21UndischargedPack.mixCt21
#print axioms QCore.Ct21UndischargedPack.evalCatchHandler
#print axioms QCore.Ct21UndischargedPack.handlerAdmitted
#print axioms QCore.Ct21UndischargedPack.opening_without_discharge_is_refused
#print axioms QCore.Ct21UndischargedPack.opening_with_one_discharge_is_admitted
#print axioms QCore.Ct21UndischargedPack.double_discharge_is_refused
#print axioms QCore.Ct21UndischargedPack.ct21_pack_digest
#print axioms QCore.Ct21UndischargedPack.ct21_cannot_catch_without_open
#print axioms QCore.Ct21UndischargedPack.ct21_undischarged_opening_is_refused
#print axioms QCore.Ct21UndischargedPack.ct21_discharged_control_is_admitted
#print axioms QCore.Ct21UndischargedPack.ct21_double_discharge_control_is_refused
