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

import QCore.LinkStandingIndirectRecordIdentity

/-! Audited companion to card `LINK-STANDING-INDIRECT-RECORD-IDENTITY`. -/

#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_layout_agrees_iff
#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_layout_differs_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_layout_incomplete_left_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_layout_incomplete_right_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_layout_unprovable_left_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_layout_unprovable_right_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.direct_layout_differs_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.direct_layout_unprovable_left_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.direct_layout_unprovable_right_refuses
#print axioms QCore.LinkStandingIndirectRecordIdentity.checkRecord_zero
#print axioms QCore.LinkStandingIndirectRecordIdentity.checkRecord_direct_implies_agrees
#print axioms QCore.LinkStandingIndirectRecordIdentity.checkRecord_indirect_implies_agrees
#print axioms QCore.LinkStandingIndirectRecordIdentity.checkRecord_expands_edge
#print axioms QCore.LinkStandingIndirectRecordIdentity.checkRecord_sound_reach
#print axioms QCore.LinkStandingIndirectRecordIdentity.transitive_check_sound_depth
#print axioms QCore.LinkStandingIndirectRecordIdentity.transitive_check_refuses_differing_nested
#print axioms QCore.LinkStandingIndirectRecordIdentity.transitive_check_refuses_opaque_nested_left
#print axioms QCore.LinkStandingIndirectRecordIdentity.transitive_check_refuses_opaque_nested_right
#print axioms QCore.LinkStandingIndirectRecordIdentity.transitive_check_refuses_two_hop_mismatch
#print axioms QCore.LinkStandingIndirectRecordIdentity.indirect_record_mismatch_blocks_derived_admission
