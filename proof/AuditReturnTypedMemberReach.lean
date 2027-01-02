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

import QCore.ReturnTypedMemberReach

/-! Audited companion to `RETURN-POSITION-TYPED-MEMBER-REACH` (return-position
typed member reach fail-closed conformance boundary). -/

-- Negative fail-closed control theorems.
#print axioms QCore.ReturnTypedMemberReach.freed_base_return_is_not_safe
#print axioms QCore.ReturnTypedMemberReach.freed_base_scalar_field_is_unsafe
#print axioms QCore.ReturnTypedMemberReach.nullable_base_return_is_not_safe
#print axioms QCore.ReturnTypedMemberReach.tracked_pointer_field_return_is_not_safe
#print axioms QCore.ReturnTypedMemberReach.union_punned_pointer_return_always_unknown
#print axioms QCore.ReturnTypedMemberReach.incomplete_or_untyped_chain_always_unknown
#print axioms QCore.ReturnTypedMemberReach.void_cast_offset_return_always_unknown

-- Positive control theorems.
#print axioms QCore.ReturnTypedMemberReach.untracked_formal_scalar_field_is_safe
#print axioms QCore.ReturnTypedMemberReach.untracked_formal_nested_value_is_safe
#print axioms QCore.ReturnTypedMemberReach.untracked_formal_typed_chain_is_safe

-- Master fail-closed soundness and corollaries.
#print axioms QCore.ReturnTypedMemberReach.soundness_fail_closed
#print axioms QCore.ReturnTypedMemberReach.use_after_free_is_never_safe
#print axioms QCore.ReturnTypedMemberReach.null_deref_is_never_safe
#print axioms QCore.ReturnTypedMemberReach.leak_or_escape_is_never_safe
#print axioms QCore.ReturnTypedMemberReach.union_punning_is_never_safe
#print axioms QCore.ReturnTypedMemberReach.untyped_memory_access_is_never_safe

-- Bridges to `QCore.ReturnStrictMemberNull` and `QCore.IndirectChainAccess`.
#print axioms QCore.ReturnTypedMemberReach.bridge_bare_member_read_keeps_base_obligation
#print axioms QCore.ReturnTypedMemberReach.bridge_pointer_final_member_refused_by_scalar_chain
#print axioms QCore.ReturnTypedMemberReach.bridge_non_continuable_link_refused
