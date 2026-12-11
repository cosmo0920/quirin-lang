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

import QCore.ScalarGlobalAndMemberAddr
import QCore.Vectors.ScalarGlobalAndMemberAddrVectors

#print axioms QCore.ScalarGlobalAndMemberAddr.nonScalar_retires_fact
#print axioms QCore.ScalarGlobalAndMemberAddr.shadowed_refused
#print axioms QCore.ScalarGlobalAndMemberAddr.descriptor_refused
#print axioms QCore.ScalarGlobalAndMemberAddr.scalar_global_copy_preserves_custody
#print axioms QCore.ScalarGlobalAndMemberAddr.null_guarded_member_addr_preserves_custody
#print axioms QCore.ScalarGlobalAndMemberAddr.null_guarded_member_addr_null_safe
#print axioms QCore.ScalarGlobalAndMemberAddr.bound_base_refused
#print axioms QCore.ScalarGlobalAndMemberAddr.borrowed_pointer_offset_preserves_custody
#print axioms QCore.ScalarGlobalAndMemberAddr.bound_base_offset_refused

#print axioms QCore.Vectors.ScalarGlobalAndMemberAddrVectors.all_file_scope_scalar_vectors_hold
#print axioms QCore.Vectors.ScalarGlobalAndMemberAddrVectors.admitted_file_scope_scalar_vectors_hold
#print axioms QCore.Vectors.ScalarGlobalAndMemberAddrVectors.eval_null_guarded_member_addr_vectors_hold
