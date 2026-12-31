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

import QCore.OwnArrayElementPlace
import QCore.Vectors.OwnArrayElementPlaceVectors

/-! Audited companion to K7-OWN-ARRAY-ELEMENT-PLACES. -/

#print axioms QCore.Vectors.OwnArrayElementPlaceVectors.decide_vectors_hold
#print axioms QCore.OwnArrayElementPlace.admitted_iff_own_block_scope_read_only_scalar_struct_unaddressed
#print axioms QCore.OwnArrayElementPlace.a_hop_or_non_member_shape_is_refused
#print axioms QCore.OwnArrayElementPlace.storage_outside_own_block_scope_is_refused
#print axioms QCore.OwnArrayElementPlace.a_store_is_refused
#print axioms QCore.OwnArrayElementPlace.a_non_scalar_access_is_refused
#print axioms QCore.OwnArrayElementPlace.a_union_element_is_refused
#print axioms QCore.OwnArrayElementPlace.a_volatile_or_atomic_element_is_refused
#print axioms QCore.OwnArrayElementPlace.an_address_taken_array_is_refused
#print axioms QCore.OwnArrayElementPlace.an_admitted_read_has_no_root_obligation
#print axioms QCore.OwnArrayElementPlace.index_obligations_are_preserved
#print axioms QCore.OwnArrayElementPlace.an_admitted_read_changes_no_binding
#print axioms QCore.OwnArrayElementPlace.file_scope_and_parameter_routes_are_untouched
#print axioms QCore.OwnArrayElementPlace.refused_own_block_scope_array_fails_closed
