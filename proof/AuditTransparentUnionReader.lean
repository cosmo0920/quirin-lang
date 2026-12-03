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

import QCore.TransparentUnionReader

/-! Card **W43-LIBC-ABI-READER-SHAPES** (gateway rule 12u, amended): a GNU
transparent union of record pointers at a parameter is that pointer, from
Clang's facts; a leading `__extension__` is no part of a declaration's type.

Audited directions. **Exactness**: a projection needs the union, its
attribute and members that are all record pointers of one constness, and is
that constness's pointer. **Refusal**: no attribute, not a union, no member,
a non-pointer member, mixed qualification, and every result refuse.
**Only pointers**: the widening adds the two depth-one pointer spellings and
cannot buy the other constness. **`__extension__`**: dropped only once and
only first; the step only adds. **Controls**: the vectors of the Rust tests
and the glibc `bind`/`getpeername` declarations.

What this is not: a model of Clang, of the token reader or of the calling
convention (trust boundary 28's extraction premise). -/

-- Transparent unions.
#print axioms QCore.TransparentUnionReader.memberConst_eq
#print axioms QCore.TransparentUnionReader.commonConst_spec
#print axioms QCore.TransparentUnionReader.an_admitted_union_is_one_pointer_exactly
#print axioms QCore.TransparentUnionReader.without_the_transparent_attribute_the_union_refuses
#print axioms QCore.TransparentUnionReader.a_record_that_is_not_a_union_refuses
#print axioms QCore.TransparentUnionReader.a_non_pointer_member_refuses
#print axioms QCore.TransparentUnionReader.mixed_pointee_qualification_refuses
#print axioms QCore.TransparentUnionReader.a_union_without_members_refuses
#print axioms QCore.TransparentUnionReader.a_result_never_projects
#print axioms QCore.TransparentUnionReader.a_parameter_projection_is_one_depth_one_pointer
#print axioms QCore.TransparentUnionReader.constness_cannot_be_bought
#print axioms QCore.TransparentUnionReader.the_vectors_hold
#print axioms QCore.TransparentUnionReader.the_glibc_unions_are_the_pointers_their_plain_forms_spell
#print axioms QCore.TransparentUnionReader.the_bind_declaration_agrees
#print axioms QCore.TransparentUnionReader.the_bind_declaration_refuses_a_mutable_address
#print axioms QCore.TransparentUnionReader.the_getpeername_declaration_agrees
#print axioms QCore.TransparentUnionReader.a_refused_union_keeps_the_declaration_unreadable

-- A leading `__extension__`.
#print axioms QCore.TransparentUnionReader.a_leading_extension_reads_the_rest
#print axioms QCore.TransparentUnionReader.a_prefix_without_extension_is_read_as_before
#print axioms QCore.TransparentUnionReader.the_step_only_adds
#print axioms QCore.TransparentUnionReader.an_extension_not_at_a_declaration_start_refuses
#print axioms QCore.TransparentUnionReader.a_second_extension_refuses
#print axioms QCore.TransparentUnionReader.an_interior_extension_refuses
#print axioms QCore.TransparentUnionReader.an_extension_alone_refuses
