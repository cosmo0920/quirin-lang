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

import QCore.W47FieldsByMemberVoidEscapes

/-! Audited companion to `W47-FIELDS-BY-MEMBER-VOID-ESCAPES`. -/

-- Four-value verdict lattice.
#print axioms QCore.W47FieldsByMemberVoidEscapes.joinStatus_safe_left
#print axioms QCore.W47FieldsByMemberVoidEscapes.joinStatus_safe_right
#print axioms QCore.W47FieldsByMemberVoidEscapes.joinStatus_unknown_never_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.joinStatus_unknown_left_never_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.joinStatus_comm

-- Record-view classification (`fields_by_member`).
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_byte_fn_always_violation
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_byte_ptr_always_violation
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_void_arg_other_is_escape
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_void_value_is_escape
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_nonpointer_value_is_escape
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_other_type_value_is_otherType
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_other_type_arg_other_is_otherType
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_other_type_never_harmless
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_void_release_is_harmless
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_void_compare_is_harmless
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyView_harmless_only_release_or_compare

-- Accumulated FieldsByMember state monotonicity.
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_preserves_viewsRead
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_violations_monotone
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_escapes_monotone
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_otherTypes_monotone
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_escape_increments
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_otherType_increments
#print axioms QCore.W47FieldsByMemberVoidEscapes.recordViewStep_violation_increments

-- Explicit cast confinement on typed dispatch paths.
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyDispatch_cast_on_path_unmatched
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyDispatch_cast_on_callee_unmatched
#print axioms QCore.W47FieldsByMemberVoidEscapes.classifyDispatch_record_requires_clean_path

-- Strict escape-discharge fail-closed theorems.
#print axioms QCore.W47FieldsByMemberVoidEscapes.strictEscapeDischarge_unread_unknown
#print axioms QCore.W47FieldsByMemberVoidEscapes.strictEscapeDischarge_violation_unknown
#print axioms QCore.W47FieldsByMemberVoidEscapes.strictEscapeDischarge_unfollowed_void_escape_unknown
#print axioms QCore.W47FieldsByMemberVoidEscapes.strictEscapeDischarge_untied_other_type_unknown
#print axioms QCore.W47FieldsByMemberVoidEscapes.strictEscapeDischarge_clean_positive_control_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.strictEscapeDischarge_safe_iff

-- Per-unit gateway pointer-escape confinement.
#print axioms QCore.W47FieldsByMemberVoidEscapes.gatewayEscapeVerdict_void_escape_never_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.gatewayEscapeVerdict_void_member_store_never_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.gatewayEscapeVerdict_cross_type_cast_never_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.gatewayEscapeVerdict_byte_view_never_safe
#print axioms QCore.W47FieldsByMemberVoidEscapes.gatewayEscapeVerdict_positive_control_safe

-- Concrete conformance witness.
#print axioms QCore.W47FieldsByMemberVoidEscapes.concrete_w47_fields_by_member_void_escapes_witness
