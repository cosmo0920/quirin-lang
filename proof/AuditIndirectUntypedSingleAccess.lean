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

import QCore.IndirectUntypedSingleAccess

/-! Audited companion to `W43-INDIRECT-UNTYPED-SINGLE-ACCESS`. -/

-- Verdict lattice helpers.
#print axioms QCore.IndirectUntypedSingleAccess.joinVerdict_safe_safe
#print axioms QCore.IndirectUntypedSingleAccess.joinVerdict_unknown_left
#print axioms QCore.IndirectUntypedSingleAccess.joinVerdict_unknown_right
#print axioms QCore.IndirectUntypedSingleAccess.joinVerdict_unknown_never_safe_left
#print axioms QCore.IndirectUntypedSingleAccess.joinVerdict_unknown_never_safe_right

-- Exact admission characterization.
#print axioms QCore.IndirectUntypedSingleAccess.typedSingleAccessVerdict_safe_iff

-- Fail-closed negative controls.
#print axioms QCore.IndirectUntypedSingleAccess.incomplete_struct_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.incomplete_struct_dot_refused
#print axioms QCore.IndirectUntypedSingleAccess.union_record_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.ambiguous_record_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.void_pointer_deref_refused
#print axioms QCore.IndirectUntypedSingleAccess.tracked_void_cast_refused
#print axioms QCore.IndirectUntypedSingleAccess.aliased_void_cast_refused
#print axioms QCore.IndirectUntypedSingleAccess.qualified_void_cast_refused
#print axioms QCore.IndirectUntypedSingleAccess.lexical_void_cast_always_refused
#print axioms QCore.IndirectUntypedSingleAccess.pointer_to_pointer_refused
#print axioms QCore.IndirectUntypedSingleAccess.qualified_pointer_base_refused
#print axioms QCore.IndirectUntypedSingleAccess.unclassified_base_refused
#print axioms QCore.IndirectUntypedSingleAccess.pointer_member_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.union_member_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.record_member_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.qualified_member_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.unclassified_member_arrow_refused
#print axioms QCore.IndirectUntypedSingleAccess.casted_byte_offset_refused

-- Positive controls and custody frame preservation.
#print axioms QCore.IndirectUntypedSingleAccess.complete_struct_builtin_scalar_arrow_certifies_safe
#print axioms QCore.IndirectUntypedSingleAccess.complete_struct_enum_arrow_certifies_safe
#print axioms QCore.IndirectUntypedSingleAccess.complete_struct_scalar_dot_certifies_safe
#print axioms QCore.IndirectUntypedSingleAccess.scalar_pointer_deref_and_subscript_certify_safe
#print axioms QCore.IndirectUntypedSingleAccess.positive_scalar_read_write_sequence_certifies_safe
#print axioms QCore.IndirectUntypedSingleAccess.admitted_single_access_preserves_custody_frame
#print axioms QCore.IndirectUntypedSingleAccess.refused_single_access_poisons_function_verdict

-- Concrete conformance witness.
#print axioms QCore.IndirectUntypedSingleAccess.concrete_w43_indirect_untyped_single_access_witness
