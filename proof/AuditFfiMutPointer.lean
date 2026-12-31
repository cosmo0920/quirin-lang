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

import QCore.FfiMutPointer

-- Card `W48-QR-FFI-MUT-POINTER`: mutable struct pointers on `source.ffi.v1`,
-- fail-closed immutable/type refusal, post-call havoc of listed fields,
-- frame preservation for unrelated bindings, and opaque/non-struct refusal.

#print axioms QCore.FfiMutPointer.non_struct_mut_ptr_refused
#print axioms QCore.FfiMutPointer.immutable_binding_refused
#print axioms QCore.FfiMutPointer.mismatched_struct_refused
#print axioms QCore.FfiMutPointer.unbound_arg_refused
#print axioms QCore.FfiMutPointer.havoc_clears_all_listed_fields
#print axioms QCore.FfiMutPointer.havoc_sound_overapprox
#print axioms QCore.FfiMutPointer.call_mut_ptr_clears_target_fields
#print axioms QCore.FfiMutPointer.call_mut_ptr_preserves_unrelated_bindings
#print axioms QCore.FfiMutPointer.opaque_field_still_unreachable
#print axioms QCore.FfiMutPointer.witness_valid_mut_call
#print axioms QCore.FfiMutPointer.witness_immutable_refused
#print axioms QCore.FfiMutPointer.witness_mismatched_struct_refused
