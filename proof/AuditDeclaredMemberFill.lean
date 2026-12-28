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

import QCore.DeclaredMemberFill
import QCore.Vectors.DeclaredMemberFillVectors

#print axioms QCore.Vectors.DeclaredMemberFillVectors.fill_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberFillVectors.fill_vectors_count
#print axioms QCore.Vectors.DeclaredMemberFillVectors.birth_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberFillVectors.birth_vectors_count
#print axioms QCore.DeclaredMemberFill.an_admitted_fill_is_accounted_for
#print axioms QCore.DeclaredMemberFill.an_untyped_fill_escapes
#print axioms QCore.DeclaredMemberFill.a_stated_store_escapes
#print axioms QCore.DeclaredMemberFill.an_escaping_fill_is_never_held
#print axioms QCore.DeclaredMemberFill.the_skipped_fill_held_a_clause
#print axioms QCore.DeclaredMemberFill.objects_are_never_reused
#print axioms QCore.DeclaredMemberFill.a_newborn_object_is_fresh_and_unshared
#print axioms QCore.DeclaredMemberFill.filling_a_newborn_object_keeps_every_older_count
#print axioms QCore.DeclaredMemberFill.a_used_name_may_be_an_older_object
