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

import QCore.PointerPlaceIdentity

/-! Card **CROSS-MODULE-POINTER-PLACE-IDENTITY**:
Audit all fail-closed refusal theorems, transitive layout checks
(`LINK-STANDING-INDIRECT-RECORD-IDENTITY`), and non-object-equality theorems. -/

#print axioms QCore.PointerPlaceIdentity.record_target_mismatch_refuses
#print axioms QCore.PointerPlaceIdentity.record_config_mismatch_refuses
#print axioms QCore.PointerPlaceIdentity.record_union_left_refuses
#print axioms QCore.PointerPlaceIdentity.record_tag_by_name_only_refuses
#print axioms QCore.PointerPlaceIdentity.record_ambiguous_layout_refuses
#print axioms QCore.PointerPlaceIdentity.record_cast_step_refuses
#print axioms QCore.PointerPlaceIdentity.bitfield_step_refuses
#print axioms QCore.PointerPlaceIdentity.single_layout_difference_refuses
#print axioms QCore.PointerPlaceIdentity.single_tag_by_name_only_refuses
#print axioms QCore.PointerPlaceIdentity.transitive_indirect_layout_mismatch_refuses
#print axioms QCore.PointerPlaceIdentity.transitive_indirect_tag_by_name_only_refuses
#print axioms QCore.PointerPlaceIdentity.global_static_definition_refuses
#print axioms QCore.PointerPlaceIdentity.global_dynamic_relocation_refuses
#print axioms QCore.PointerPlaceIdentity.global_duplicate_definition_refuses
#print axioms QCore.PointerPlaceIdentity.global_missing_definition_refuses
#print axioms QCore.PointerPlaceIdentity.global_home_unit_mismatch_refuses
#print axioms QCore.PointerPlaceIdentity.provesRuntimeObjectEquality_always_false
#print axioms QCore.PointerPlaceIdentity.place_identity_never_proves_object_equality
