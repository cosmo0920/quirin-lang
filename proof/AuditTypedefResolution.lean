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

import QCore.TypedefResolution

/-! Audited companion to card `W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS`. -/

#print axioms QCore.TypedefResolution.anon_and_named_keys_disjoint
#print axioms QCore.TypedefResolution.classifySpec_zero_opaque
#print axioms QCore.TypedefResolution.resolvePtrAlias_zero_opaque
#print axioms QCore.TypedefResolution.resolveDecl_zero_opaque
#print axioms QCore.TypedefResolution.classifySpec_cycle_opaque
#print axioms QCore.TypedefResolution.resolvePtrAlias_cycle_opaque
#print axioms QCore.TypedefResolution.resolveDecl_cycle_opaque
#print axioms QCore.TypedefResolution.rejecting_outer_qual_opaque
#print axioms QCore.TypedefResolution.rejecting_specBase_opaque
#print axioms QCore.TypedefResolution.rejecting_aliasTo_opaque
#print axioms QCore.TypedefResolution.rejecting_ptrToBase_pointee_opaque
#print axioms QCore.TypedefResolution.rejecting_ptrToAlias_pointee_opaque
#print axioms QCore.TypedefResolution.union_typedef_opaque
#print axioms QCore.TypedefResolution.union_pointer_typedef_opaque
#print axioms QCore.TypedefResolution.array_declarator_opaque
#print axioms QCore.TypedefResolution.array_typedef_opaque
#print axioms QCore.TypedefResolution.fn_ptr_typedef_opaque
#print axioms QCore.TypedefResolution.void_pointer_typedef_opaque
#print axioms QCore.TypedefResolution.scalar_typedef_never_record_or_record_ptr
#print axioms QCore.TypedefResolution.pointer_typedef_starred_is_opaque
#print axioms QCore.TypedefResolution.anon_struct_typedef_resolves
#print axioms QCore.TypedefResolution.chained_record_pointer_typedef_resolves
#print axioms QCore.TypedefResolution.pointer_to_anon_struct_typedef_resolves
#print axioms QCore.TypedefResolution.pointer_member_typedef_resolves
#print axioms QCore.TypedefResolution.incomplete_record_refused
#print axioms QCore.TypedefResolution.non_record_never_admitted_as_complete_record
