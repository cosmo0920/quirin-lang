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

import QCore.ScalarNoOpAliasRead
import QCore.Vectors.ScalarNoOpAliasReadVectors

#print axioms QCore.ScalarNoOpAliasRead.resource_projection_unchanged
#print axioms QCore.ScalarNoOpAliasRead.a_released_undischarged_peer_refuses_the_scalar_read
#print axioms QCore.ScalarNoOpAliasRead.unrelated_binding_unchanged
#print axioms QCore.ScalarNoOpAliasRead.a_refused_single_read_is_not_safe
#print axioms QCore.ScalarNoOpAliasRead.a_resolved_single_read_adds_no_diagnostic
#print axioms QCore.ScalarNoOpAliasRead.a_bound_base_is_never_admitted
#print axioms QCore.ScalarNoOpAliasRead.a_non_scalar_field_is_never_admitted
#print axioms QCore.ScalarNoOpAliasRead.a_call_statement_is_never_admitted
#print axioms QCore.ScalarNoOpAliasRead.a_direct_record_value_has_no_pointer_base
#print axioms QCore.ScalarNoOpAliasRead.a_record_pointer_access_carries_its_base
#print axioms QCore.ScalarNoOpAliasRead.every_admitted_whitelist_access_keeps_all_premises
#print axioms QCore.Vectors.ScalarNoOpAliasReadVectors.whitelist_vectors_hold
