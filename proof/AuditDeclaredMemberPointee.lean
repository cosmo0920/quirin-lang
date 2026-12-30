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

import QCore.DeclaredMemberPointee
import QCore.Vectors.DeclaredMemberPointeeVectors

#print axioms QCore.Vectors.DeclaredMemberPointeeVectors.pointee_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberPointeeVectors.pointee_vectors_count
#print axioms QCore.DeclaredMemberPointee.a_plain_pointee_never_reaches
#print axioms QCore.DeclaredMemberPointee.an_opaque_forward_decl_is_always_refused
#print axioms QCore.DeclaredMemberPointee.an_opaque_typedef_is_always_refused
#print axioms QCore.DeclaredMemberPointee.an_ambiguous_unnamed_pointee_is_always_refused
#print axioms QCore.DeclaredMemberPointee.a_doubly_defined_pointee_is_always_refused
#print axioms QCore.DeclaredMemberPointee.an_unread_pointee_is_always_refused
#print axioms QCore.DeclaredMemberPointee.an_admitted_pointee_holds_no_declared_member
#print axioms QCore.DeclaredMemberPointee.an_admitted_layout_is_clean_for_every_completion
#print axioms QCore.DeclaredMemberPointee.an_opaque_record_may_hold_a_declared_member
#print axioms QCore.DeclaredMemberPointee.a_unique_unnamed_place_resolves_to_its_layout
#print axioms QCore.DeclaredMemberPointee.a_colliding_unnamed_place_fails_closed
#print axioms QCore.DeclaredMemberPointee.an_ambiguous_place_may_hide_a_declared_member
#print axioms QCore.DeclaredMemberPointee.a_refused_pointee_is_never_held
