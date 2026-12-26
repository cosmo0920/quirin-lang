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

import QCore.DescriptorOutBinding
import QCore.Vectors.DescriptorOutBindingVectors

/-! Card ADDRINFO-RESOURCE-KIND: recorded `getaddrinfo`/`freeaddrinfo`
executions bound to their contracts. The kind table never merges two declared
kinds, only `addrinfo` binds an address list, a nonnull out slot receives one
identity of its kind, a relational declaration is read at the class of the
recorded result, and a failed lookup owns nothing. The decision vectors are
single-source (`descriptor_out_binding.vectors.json`). -/

#print axioms QCore.DescriptorOutBinding.observed_kind_is_injective
#print axioms QCore.DescriptorOutBinding.only_addrinfo_binds_an_address_list
#print axioms QCore.DescriptorOutBinding.a_bound_out_slot_received_one_identity
#print axioms QCore.DescriptorOutBinding.an_out_slot_of_another_kind_is_not_bound
#print axioms QCore.DescriptorOutBinding.the_recorded_result_selects_its_class
#print axioms QCore.DescriptorOutBinding.a_failed_lookup_owns_nothing
#print axioms QCore.DescriptorOutBinding.a_successful_lookup_delivers_one_list
#print axioms QCore.DescriptorOutBinding.a_delivered_list_is_released_only_as_an_address_list
#print axioms QCore.Vectors.DescriptorOutBindingVectors.observed_kind_vectors_hold
#print axioms QCore.Vectors.DescriptorOutBindingVectors.out_slot_vectors_hold
