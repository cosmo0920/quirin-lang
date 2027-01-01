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

import QCore.SubObjectStorePrefix

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-PREFIX**
(`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`,
`crates/qcore-c-gateway/src/legacy_classify.rs`). -/

-- Frame preservation and bounded write effect.
#print axioms QCore.SubObjectStorePrefix.admitted_store_preserves_resource_frame
#print axioms QCore.SubObjectStorePrefix.admitted_store_forgets_only_target_place

-- Fail-closed refusals.
#print axioms QCore.SubObjectStorePrefix.union_cast_refuses
#print axioms QCore.SubObjectStorePrefix.incomplete_cast_refuses
#print axioms QCore.SubObjectStorePrefix.mismatched_struct_cast_refuses
#print axioms QCore.SubObjectStorePrefix.const_void_cast_refuses
#print axioms QCore.SubObjectStorePrefix.const_struct_cast_refuses
#print axioms QCore.SubObjectStorePrefix.tracked_void_cast_refuses
#print axioms QCore.SubObjectStorePrefix.unresolved_deref_outer_base_refuses
#print axioms QCore.SubObjectStorePrefix.unresolved_deref_inner_slot_refuses
#print axioms QCore.SubObjectStorePrefix.incomplete_deref_pointee_refuses
#print axioms QCore.SubObjectStorePrefix.union_deref_pointee_refuses
#print axioms QCore.SubObjectStorePrefix.tracked_pointer_value_refuses
#print axioms QCore.SubObjectStorePrefix.formal_pointer_value_refuses
#print axioms QCore.SubObjectStorePrefix.tracked_descriptor_value_refuses
#print axioms QCore.SubObjectStorePrefix.pointer_store_into_tracked_base_refuses

-- Non-vacuity witnesses.
#print axioms QCore.SubObjectStorePrefix.witness_matching_struct_cast_admitted
#print axioms QCore.SubObjectStorePrefix.witness_void_cast_scalar_admitted
#print axioms QCore.SubObjectStorePrefix.witness_void_cast_null_pointer_admitted
#print axioms QCore.SubObjectStorePrefix.witness_dereference_scalar_admitted
#print axioms QCore.SubObjectStorePrefix.witness_union_cast_refused
#print axioms QCore.SubObjectStorePrefix.witness_mismatched_cast_refused
#print axioms QCore.SubObjectStorePrefix.witness_tracked_void_cast_refused
