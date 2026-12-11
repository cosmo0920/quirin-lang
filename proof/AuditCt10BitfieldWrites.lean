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

import QCore.Ct10BitfieldWrites

-- Card `CTP-4`: CT10 case-bound proof leg (route (b), bit-field concurrency
-- footprint binding under explicit `SuccessfulTaskWindow` premise). Named runner:
-- `compiler/tests/ct10_proof_leg.rs::ct10_artifact_is_the_lean_proved_bitfield_conflict_shape`.

#print axioms QCore.Ct10BitfieldWrites.mixCt10
#print axioms QCore.Ct10BitfieldWrites.ct10_bitfield_digest
#print axioms QCore.Ct10BitfieldWrites.ct10_adjacent_bitfields_are_refused
#print axioms QCore.Ct10BitfieldWrites.ct10_rust_refuses_under_successful_window
#print axioms QCore.Ct10BitfieldWrites.ct10_distinct_units_control_is_admitted
#print axioms QCore.Ct10BitfieldWrites.ct10_addressable_fields_control_is_admitted
#print axioms QCore.Ct10BitfieldWrites.ct10_sequentialized_control_answers_none
