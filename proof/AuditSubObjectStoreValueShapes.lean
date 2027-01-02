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

import QCore.SubObjectStoreValueShapes

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-VALUE-SHAPES**
(`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`,
`crates/qcore-c-gateway/src/legacy_classify.rs`). -/

-- Frame preservation and bounded write effect.
#print axioms QCore.SubObjectStoreValueShapes.admitted_shape_forgets_only_target
#print axioms QCore.SubObjectStoreValueShapes.admitted_shape_preserves_resource_frame
#print axioms QCore.SubObjectStoreValueShapes.admitted_shape_writes_only_target_place

-- Fail-closed refusals.
#print axioms QCore.SubObjectStoreValueShapes.tracked_member_base_refuses
#print axioms QCore.SubObjectStoreValueShapes.unresolved_member_base_refuses
#print axioms QCore.SubObjectStoreValueShapes.unknown_member_base_refuses
#print axioms QCore.SubObjectStoreValueShapes.tracked_member_place_refuses
#print axioms QCore.SubObjectStoreValueShapes.unresolved_chain_refuses
#print axioms QCore.SubObjectStoreValueShapes.tracked_local_ptr_offset_refuses
#print axioms QCore.SubObjectStoreValueShapes.unknown_local_ptr_offset_refuses
#print axioms QCore.SubObjectStoreValueShapes.formal_ptr_offset_refuses
#print axioms QCore.SubObjectStoreValueShapes.local_array_offset_refuses
#print axioms QCore.SubObjectStoreValueShapes.impure_offset_refuses
#print axioms QCore.SubObjectStoreValueShapes.unresolved_offset_base_refuses
#print axioms QCore.SubObjectStoreValueShapes.address_of_local_refuses
#print axioms QCore.SubObjectStoreValueShapes.tracked_destination_base_refuses

-- Non-vacuity witnesses.
#print axioms QCore.SubObjectStoreValueShapes.witness_pointer_member_read_admitted
#print axioms QCore.SubObjectStoreValueShapes.witness_pointer_member_offset_admitted
#print axioms QCore.SubObjectStoreValueShapes.witness_local_ptr_offset_admitted
#print axioms QCore.SubObjectStoreValueShapes.witness_tracked_ptr_offset_refused
#print axioms QCore.SubObjectStoreValueShapes.witness_freed_member_base_refused
#print axioms QCore.SubObjectStoreValueShapes.witness_formal_ptr_offset_refused
#print axioms QCore.SubObjectStoreValueShapes.witness_address_of_local_refused
