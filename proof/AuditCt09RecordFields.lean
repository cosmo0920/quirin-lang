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

import QCore.Ct09RecordFields

-- Card `CTP-4`: CT09 case-bound proof leg (route (b), sequential record
-- access-proof binding; layout stays sanitized observation per
-- `AGGREGATE-CT09-LAYOUT`). Named runner:
-- `compiler/tests/ct09_proof_leg.rs::ct09_artifact_is_the_lean_proved_record_access_shape`.

#print axioms QCore.Ct09RecordFields.mixCt09
#print axioms QCore.Ct09RecordFields.ct09_record_digest
#print axioms QCore.Ct09RecordFields.ct09_type_is_admitted
#print axioms QCore.Ct09RecordFields.ct09_p_distinct_fields_read_their_own_values
#print axioms QCore.Ct09RecordFields.ct09_q_reordered_fields_read_their_own_values
#print axioms QCore.Ct09RecordFields.ct09_undeclared_field_projection_is_none
#print axioms QCore.Ct09RecordFields.ct09_duplicate_field_type_is_refused
#print axioms QCore.Ct09RecordFields.ct09_incomplete_construction_is_refused
