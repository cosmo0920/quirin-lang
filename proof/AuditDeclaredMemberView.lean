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

import QCore.DeclaredMemberView
import QCore.Vectors.DeclaredMemberViewVectors

#print axioms QCore.Vectors.DeclaredMemberViewVectors.view_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberViewVectors.view_vectors_count
#print axioms QCore.Vectors.DeclaredMemberViewVectors.shared_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberViewVectors.shared_vectors_count
#print axioms QCore.DeclaredMemberView.an_admitted_view_is_accounted_for
#print axioms QCore.DeclaredMemberView.an_escaping_view_is_never_held
#print axioms QCore.DeclaredMemberView.the_skipped_view_held_a_clause
#print axioms QCore.DeclaredMemberView.an_unreached_type_holds_nothing
#print axioms QCore.DeclaredMemberView.a_declared_member_lies_in_its_record
#print axioms QCore.DeclaredMemberView.a_place_lies_in_its_record
#print axioms QCore.DeclaredMemberView.an_admitted_store_is_disjoint_from_every_declared_member
#print axioms QCore.DeclaredMemberView.the_named_reading_missed_a_union_member
