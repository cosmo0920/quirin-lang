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

import QCore.Ct09RecordLayout

-- Card `PR-NATIVE`: CT09 C struct layout and designated-initializer separation
-- proof leg, discharging `CT09-PROOF-LAYOUT-UNPROVED`. Bound to Clang's
-- `-fdump-record-layouts-complete` output on CT09's emitted C in
-- `compiler/tests/ctp4_proof_legs.rs::ct09_artifact_is_the_lean_proved_record_access_shape`
-- under `tool_gate: ["clang"]`.

#print axioms QCore.Ct09RecordLayout.layoutValid
#print axioms QCore.Ct09RecordLayout.designatedInit
#print axioms QCore.Ct09RecordLayout.layoutFingerprint
#print axioms QCore.Ct09RecordLayout.write_preserves_other_fields
#print axioms QCore.Ct09RecordLayout.designatedInit_preserves_unlisted
#print axioms QCore.Ct09RecordLayout.designatedInit_writes_each_field_to_its_own_range
#print axioms QCore.Ct09RecordLayout.designatedInit_distinct_fields_read_their_own_values
#print axioms QCore.Ct09RecordLayout.designatedInit_only_writes_within_record
#print axioms QCore.Ct09RecordLayout.ct09_layout_fingerprint
#print axioms QCore.Ct09RecordLayout.ct09_layout_is_valid
#print axioms QCore.Ct09RecordLayout.ct09_layout_fields_pairwise_disjoint
#print axioms QCore.Ct09RecordLayout.ct09_layout_matches_declared_fields
#print axioms QCore.Ct09RecordLayout.ct09_p_designated_init_reads_own_values
#print axioms QCore.Ct09RecordLayout.ct09_q_designated_init_reads_own_values
#print axioms QCore.Ct09RecordLayout.ct09_layout_only_writes_within_twelve_bytes
#print axioms QCore.Ct09RecordLayout.overlapping_layout_is_refused
#print axioms QCore.Ct09RecordLayout.out_of_bounds_layout_is_refused
#print axioms QCore.Ct09RecordLayout.zero_size_field_is_refused
#print axioms QCore.Ct09RecordLayout.duplicate_member_layout_is_refused
