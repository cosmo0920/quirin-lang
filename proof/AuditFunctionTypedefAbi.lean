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

import QCore.FunctionTypedefAbi
import QCore.Vectors.FunctionTypedefAbiVectors

/-! Audited companion to gateway rule 12p (`QCore.FunctionTypedefAbi`). -/

#print axioms QCore.FunctionTypedefAbi.one_ptr_to_function_is_fnptr
#print axioms QCore.FunctionTypedefAbi.bare_function_type_is_unread
#print axioms QCore.FunctionTypedefAbi.deep_ptr_to_function_is_unread
#print axioms QCore.FunctionTypedefAbi.bare_function_pointer_is_fnptr
#print axioms QCore.FunctionTypedefAbi.ptr_to_function_pointer_is_unread
#print axioms QCore.FunctionTypedefAbi.alias_deep_ptr_refused
#print axioms QCore.FunctionTypedefAbi.alias_ptr_to_fnptr_refused
#print axioms QCore.FunctionTypedefAbi.alias_then_project_matches_direct
#print axioms QCore.FunctionTypedefAbi.function_typedef_refuses_dirty_head
#print axioms QCore.FunctionTypedefAbi.function_typedef_refuses_bad_name
#print axioms QCore.FunctionTypedefAbi.function_typedef_refuses_empty_head

#print axioms QCore.Vectors.FunctionTypedefAbiVectors.param_abi_vectors_hold
#print axioms QCore.Vectors.FunctionTypedefAbiVectors.param_abi_vectors_count
#print axioms QCore.Vectors.FunctionTypedefAbiVectors.alias_resolution_vectors_hold
#print axioms QCore.Vectors.FunctionTypedefAbiVectors.alias_resolution_vectors_count
#print axioms QCore.Vectors.FunctionTypedefAbiVectors.function_typedef_syntax_vectors_hold
#print axioms QCore.Vectors.FunctionTypedefAbiVectors.function_typedef_syntax_vectors_count
