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

import QCore.CtLegacyCProofLegs

-- Card CTP-5: audit of the legacy-C gateway proof legs (CT40, CT43, CT45).
#print axioms QCore.CtLegacyCProofLegs.mixNats
#print axioms QCore.CtLegacyCProofLegs.ct40GatewayModel
#print axioms QCore.CtLegacyCProofLegs.ct43GatewayModel
#print axioms QCore.CtLegacyCProofLegs.ct45GatewayModel

-- CT40
#print axioms QCore.CtLegacyCProofLegs.ct40_publication_is_refused
#print axioms QCore.CtLegacyCProofLegs.ct40_refusal_withdraws_certificate
#print axioms QCore.CtLegacyCProofLegs.ct40_both_release_directions_unresolved
#print axioms QCore.CtLegacyCProofLegs.ct40_no_publication_control_is_safe
#print axioms QCore.CtLegacyCProofLegs.ct40_verdict_digest

-- CT43
#print axioms QCore.CtLegacyCProofLegs.ct43_uncontracted_registration_is_indeterminate
#print axioms QCore.CtLegacyCProofLegs.ct43_registration_never_certifies
#print axioms QCore.CtLegacyCProofLegs.ct43_direct_call_control_is_safe
#print axioms QCore.CtLegacyCProofLegs.ct43_verdict_digest

-- CT45
#print axioms QCore.CtLegacyCProofLegs.ct45_uncontracted_destructor_is_indeterminate
#print axioms QCore.CtLegacyCProofLegs.ct45_uncontracted_destructor_never_certifies
#print axioms QCore.CtLegacyCProofLegs.ct45_contracted_destructor_control_is_safe
#print axioms QCore.CtLegacyCProofLegs.ct45_verdict_digest
