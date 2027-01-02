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

import QCore.SubObjectStoreMemberResolved

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED**
(`crates/qcore-c-gateway/src/typed_field_access.rs`,
`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`). -/

-- Sibling isolation, enum-typedef classification, frame preservation, and bounded write effect.
#print axioms QCore.SubObjectStoreMemberResolved.unreadable_sibling_does_not_affect_clean_member
#print axioms QCore.SubObjectStoreMemberResolved.defining_enum_typedef_is_scalar
#print axioms QCore.SubObjectStoreMemberResolved.tagged_enum_is_scalar
#print axioms QCore.SubObjectStoreMemberResolved.admitted_store_preserves_resource_frame
#print axioms QCore.SubObjectStoreMemberResolved.admitted_store_forgets_only_target_place

-- Fail-closed refusals.
#print axioms QCore.SubObjectStoreMemberResolved.union_record_refuses
#print axioms QCore.SubObjectStoreMemberResolved.ambiguous_record_refuses
#print axioms QCore.SubObjectStoreMemberResolved.malformed_body_refuses
#print axioms QCore.SubObjectStoreMemberResolved.colliding_member_refuses
#print axioms QCore.SubObjectStoreMemberResolved.function_pointer_member_refuses
#print axioms QCore.SubObjectStoreMemberResolved.bitfield_member_refuses
#print axioms QCore.SubObjectStoreMemberResolved.inline_aggregate_member_refuses
#print axioms QCore.SubObjectStoreMemberResolved.disagreeing_enum_typedef_refuses
#print axioms QCore.SubObjectStoreMemberResolved.volatile_or_atomic_scalar_refuses
#print axioms QCore.SubObjectStoreMemberResolved.tracked_pointer_value_refuses
#print axioms QCore.SubObjectStoreMemberResolved.formal_pointer_value_refuses
#print axioms QCore.SubObjectStoreMemberResolved.unresolved_base_refuses
#print axioms QCore.SubObjectStoreMemberResolved.pointer_store_into_tracked_base_refuses

-- Non-vacuity witnesses.
#print axioms QCore.SubObjectStoreMemberResolved.witness_scalar_sibling_admitted
#print axioms QCore.SubObjectStoreMemberResolved.witness_pointer_sibling_admitted
#print axioms QCore.SubObjectStoreMemberResolved.witness_enum_typedef_member_admitted
#print axioms QCore.SubObjectStoreMemberResolved.witness_function_pointer_sibling_refused
#print axioms QCore.SubObjectStoreMemberResolved.witness_bitfield_sibling_refused
#print axioms QCore.SubObjectStoreMemberResolved.witness_anonymous_union_arm_refused
#print axioms QCore.SubObjectStoreMemberResolved.witness_union_record_refused
#print axioms QCore.SubObjectStoreMemberResolved.witness_owned_value_refused
