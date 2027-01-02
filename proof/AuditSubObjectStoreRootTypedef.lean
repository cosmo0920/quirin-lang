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

import QCore.SubObjectStoreRootTypedef

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED**
(`crates/qcore-c-gateway/src/typed_field_access.rs`,
`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`). -/

-- Key disjointness, frame preservation, and bounded write effect.
#print axioms QCore.SubObjectStoreRootTypedef.anon_and_tagged_keys_disjoint
#print axioms QCore.SubObjectStoreRootTypedef.anon_and_anon_ptr_keys_disjoint
#print axioms QCore.SubObjectStoreRootTypedef.anon_ptr_and_tagged_keys_disjoint
#print axioms QCore.SubObjectStoreRootTypedef.admitted_store_preserves_resource_frame
#print axioms QCore.SubObjectStoreRootTypedef.admitted_store_forgets_only_target_place

-- Fail-closed refusals.
#print axioms QCore.SubObjectStoreRootTypedef.file_scope_root_refuses
#print axioms QCore.SubObjectStoreRootTypedef.union_typedef_refuses
#print axioms QCore.SubObjectStoreRootTypedef.disagreeing_typedef_refuses
#print axioms QCore.SubObjectStoreRootTypedef.incomplete_record_refuses
#print axioms QCore.SubObjectStoreRootTypedef.union_record_refuses
#print axioms QCore.SubObjectStoreRootTypedef.ambiguous_record_refuses
#print axioms QCore.SubObjectStoreRootTypedef.const_double_pointer_refuses
#print axioms QCore.SubObjectStoreRootTypedef.local_pointer_typedef_array_refuses
#print axioms QCore.SubObjectStoreRootTypedef.tracked_pointer_value_refuses
#print axioms QCore.SubObjectStoreRootTypedef.formal_pointer_value_refuses
#print axioms QCore.SubObjectStoreRootTypedef.pointer_store_into_tracked_base_refuses

-- Non-vacuity witnesses.
#print axioms QCore.SubObjectStoreRootTypedef.witness_anon_struct_pointer_admitted
#print axioms QCore.SubObjectStoreRootTypedef.witness_anon_struct_object_admitted
#print axioms QCore.SubObjectStoreRootTypedef.witness_pointer_typedef_admitted
#print axioms QCore.SubObjectStoreRootTypedef.witness_anon_defining_pointer_typedef_admitted
#print axioms QCore.SubObjectStoreRootTypedef.witness_union_typedef_refused
#print axioms QCore.SubObjectStoreRootTypedef.witness_incomplete_typedef_refused
#print axioms QCore.SubObjectStoreRootTypedef.witness_file_scope_root_refused
#print axioms QCore.SubObjectStoreRootTypedef.witness_owned_value_refused
