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

import QCore.DeclaredMemberWrite
import QCore.GroupedPlace
import QCore.Vectors.DeclaredMemberWriteVectors
import QCore.Vectors.GroupedPlaceVectors

#print axioms QCore.Vectors.DeclaredMemberWriteVectors.write_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberWriteVectors.cell_vectors_hold
#print axioms QCore.Vectors.GroupedPlaceVectors.grouping_vectors_hold
#print axioms QCore.DeclaredMemberWrite.parentheses_change_no_object
#print axioms QCore.DeclaredMemberWrite.a_resolved_base_is_its_name
#print axioms QCore.DeclaredMemberWrite.parentheses_change_no_reading
#print axioms QCore.DeclaredMemberWrite.an_attributed_step_is_of_the_tracked_object
#print axioms QCore.DeclaredMemberWrite.a_write_is_never_neutral
#print axioms QCore.DeclaredMemberWrite.an_unresolved_write_is_undecided
#print axioms QCore.DeclaredMemberWrite.an_unresolved_write_is_never_held
#print axioms QCore.DeclaredMemberWrite.an_assignment_is_never_held
#print axioms QCore.DeclaredMemberWrite.the_literal_reader_held_a_broken_clause
#print axioms QCore.DeclaredMemberWrite.an_unrecorded_write_is_refused
#print axioms QCore.DeclaredMemberWrite.a_nested_write_is_refused
#print axioms QCore.DeclaredMemberWrite.an_admitted_write_is_no_cell_or_recorded
#print axioms QCore.DeclaredMemberWrite.a_live_store_to_an_unknown_record_refuses
#print axioms QCore.DeclaredMemberWrite.an_unread_value_refuses
#print axioms QCore.GroupedPlace.a_statement_or_call_keeps_its_parentheses
#print axioms QCore.GroupedPlace.a_dropped_pair_holds_a_place
#print axioms QCore.GroupedPlace.a_dereferenced_selection_is_the_arrow
#print axioms QCore.GroupedPlace.an_address_selection_is_the_dot
#print axioms QCore.Vectors.DeclaredMemberWriteVectors.write_vectors_count
#print axioms QCore.Vectors.DeclaredMemberWriteVectors.cell_vectors_count
#print axioms QCore.Vectors.GroupedPlaceVectors.grouping_vectors_count
