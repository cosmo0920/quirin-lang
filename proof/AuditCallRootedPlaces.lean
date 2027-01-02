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

import QCore.CallRootedPlaces

/-! Audited companion to CG05-CALL-ROOTED-PLACES. -/

#print axioms QCore.CallRootedPlaces.call_root_general_refused
#print axioms QCore.CallRootedPlaces.call_index_always_refused
#print axioms QCore.CallRootedPlaces.write_to_call_rooted_place_always_refused
#print axioms QCore.CallRootedPlaces.address_of_call_rooted_place_always_refused
#print axioms QCore.CallRootedPlaces.member_write_through_call_refused
#print axioms QCore.CallRootedPlaces.member_read_through_call_refused
#print axioms QCore.CallRootedPlaces.deref_write_through_call_refused
#print axioms QCore.CallRootedPlaces.subscript_write_with_call_index_refused
#print axioms QCore.CallRootedPlaces.ctype_table_read_admitted_iff
#print axioms QCore.CallRootedPlaces.ctype_table_store_refused
#print axioms QCore.CallRootedPlaces.local_variable_binding_admits_member_write
#print axioms QCore.CallRootedPlaces.alignment_with_ctype_store_refused
#print axioms QCore.CallRootedPlaces.alignment_with_call_in_subscript_non_scalar_return
