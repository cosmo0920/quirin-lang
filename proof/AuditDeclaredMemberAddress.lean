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

import QCore.DeclaredMemberAddress
import QCore.Vectors.DeclaredMemberAddressVectors

#print axioms QCore.Vectors.DeclaredMemberAddressVectors.address_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberAddressVectors.address_vectors_count
#print axioms QCore.Vectors.DeclaredMemberAddressVectors.store_vectors_hold
#print axioms QCore.Vectors.DeclaredMemberAddressVectors.store_vectors_count
#print axioms QCore.DeclaredMemberAddress.an_unread_type_is_refused
#print axioms QCore.DeclaredMemberAddress.an_admitted_store_writes_no_declared_member
#print axioms QCore.DeclaredMemberAddress.an_admitted_address_is_read
#print axioms QCore.DeclaredMemberAddress.a_kept_address_escapes
#print axioms QCore.DeclaredMemberAddress.an_escaping_address_is_opaque
#print axioms QCore.DeclaredMemberAddress.an_escaping_address_is_never_held
#print axioms QCore.DeclaredMemberAddress.the_skipped_address_held_a_clause
