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

import QCore.LinkStandingUnnamedRecordLayout

/-! Audited companion to card `LINK-STANDING-UNNAMED-RECORD-LAYOUT`. -/

#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_record_renders_none
#print axioms QCore.LinkStandingUnnamedRecordLayout.ptr_to_untagged_record_renders_none
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_enum_renders_none
#print axioms QCore.LinkStandingUnnamedRecordLayout.ptr_to_untagged_enum_renders_none
#print axioms QCore.LinkStandingUnnamedRecordLayout.ptr_of_unrenderable_renders_none
#print axioms QCore.LinkStandingUnnamedRecordLayout.tagged_layout_complete_agrees_iff
#print axioms QCore.LinkStandingUnnamedRecordLayout.tagged_layout_differs_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.tagged_layout_unprovable_left_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.tagged_layout_unprovable_right_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.tagged_layout_agrees_sound
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_layout_agrees_iff
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_layout_incomplete_left_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_layout_incomplete_right_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_layout_unprovable_left_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_layout_unprovable_right_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_layout_differs_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_enum_agrees_iff
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_enum_opaque_left_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_enum_opaque_right_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_enum_differs_refuses
#print axioms QCore.LinkStandingUnnamedRecordLayout.all_tagged_layouts_agree_iff
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_refuses_untagged_record_caller
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_refuses_untagged_record_home
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_refuses_ptr_untagged_record_caller
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_refuses_untagged_enum_caller
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_refuses_untagged_enum_home
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_refuses_unprovable_record_layout
#print axioms QCore.LinkStandingUnnamedRecordLayout.rule40_admitted_implies_render_and_layouts_agree
#print axioms QCore.LinkStandingUnnamedRecordLayout.untagged_signature_blocks_derived_admission
#print axioms QCore.LinkStandingUnnamedRecordLayout.unprovable_layout_blocks_derived_admission
