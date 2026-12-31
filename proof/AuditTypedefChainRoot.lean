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

import QCore.TypedefChainRoot

/-! Audited companion to W44-CHAIN-TYPEDEF-ROOT. -/

#print axioms QCore.TypedefChainRoot.forward_typedef_struct_pointer_matches_direct
#print axioms QCore.TypedefChainRoot.const_forward_typedef_struct_pointer_matches_direct
#print axioms QCore.TypedefChainRoot.defining_typedef_struct_pointer_matches_direct
#print axioms QCore.TypedefChainRoot.const_defining_typedef_struct_pointer_matches_direct
#print axioms QCore.TypedefChainRoot.complete_struct_typedef_resolves_to_record_pointer
#print axioms QCore.TypedefChainRoot.forward_and_defining_typedef_agree
#print axioms QCore.TypedefChainRoot.disagreeing_typedefs_fail_closed
#print axioms QCore.TypedefChainRoot.chained_typedef_struct_pointer_resolves
#print axioms QCore.TypedefChainRoot.union_forward_typedef_fails_closed
#print axioms QCore.TypedefChainRoot.union_defining_typedef_fails_closed
#print axioms QCore.TypedefChainRoot.anon_struct_typedef_fails_closed
#print axioms QCore.TypedefChainRoot.rejecting_qualifier_fails_closed
#print axioms QCore.TypedefChainRoot.unknown_typedef_fails_closed
#print axioms QCore.TypedefChainRoot.cyclic_typedef_fails_closed
#print axioms QCore.TypedefChainRoot.incomplete_struct_root_fails_closed
#print axioms QCore.TypedefChainRoot.union_record_root_fails_closed
#print axioms QCore.TypedefChainRoot.ambiguous_struct_root_fails_closed
