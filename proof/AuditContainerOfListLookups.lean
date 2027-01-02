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

import QCore.ContainerOfListLookups

/-! Audited companion to CG17-CONTAINER-OF-LIST-LOOKUPS (gateway rule 11u). -/

#print axioms QCore.ContainerOfListLookups.joinVerdict_safe_iff
#print axioms QCore.ContainerOfListLookups.joinVerdict_unknown_left
#print axioms QCore.ContainerOfListLookups.joinVerdict_unknown_right
#print axioms QCore.ContainerOfListLookups.formal_link_unestablished
#print axioms QCore.ContainerOfListLookups.list_head_next_unestablished
#print axioms QCore.ContainerOfListLookups.local_from_list_lookup_unestablished
#print axioms QCore.ContainerOfListLookups.written_or_addressed_unestablished
#print axioms QCore.ContainerOfListLookups.offset_record_mismatch_refused
#print axioms QCore.ContainerOfListLookups.unestablished_source_never_encloses
#print axioms QCore.ContainerOfListLookups.functionBoundaryVerdict_safe_iff
#print axioms QCore.ContainerOfListLookups.formal_link_container_of_stays_unknown
#print axioms QCore.ContainerOfListLookups.list_head_next_container_of_stays_unknown
#print axioms QCore.ContainerOfListLookups.local_list_lookup_container_of_stays_unknown
#print axioms QCore.ContainerOfListLookups.container_of_unestablished_then_release_stays_unknown
#print axioms QCore.ContainerOfListLookups.member_mismatch_stays_unknown
#print axioms QCore.ContainerOfListLookups.record_mismatch_stays_unknown
#print axioms QCore.ContainerOfListLookups.direct_struct_access_certifies_safe
#print axioms QCore.ContainerOfListLookups.established_member_container_of_certifies_safe
#print axioms QCore.ContainerOfListLookups.any_unestablished_in_function_prevents_safe
#print axioms QCore.ContainerOfListLookups.any_mismatch_in_function_prevents_safe
#print axioms QCore.ContainerOfListLookups.safe_function_implies_enclosing_round_trip
#print axioms QCore.ContainerOfListLookups.boundary_vectors_hold
