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

import QCore.FfiNestedAndArrayFields

-- Card `W48-QR-FFI-NESTED-AND-ARRAY-FIELDS`: recursive layout soundness for
-- nested imported structs and fixed-length scalar arrays, and fail-closed Q063
-- refusal on mismatched tag/size/element-type/length, zero-length arrays,
-- pointers/unions/flexible arrays, out-of-bounds/out-of-order offsets, and
-- cyclic struct nesting.

#print axioms QCore.FfiNestedAndArrayFields.nested_struct_field_sound
#print axioms QCore.FfiNestedAndArrayFields.scalar_array_field_sound
#print axioms QCore.FfiNestedAndArrayFields.checked_fields_agree
#print axioms QCore.FfiNestedAndArrayFields.zero_length_array_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.c_zero_length_array_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.array_length_mismatch_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.array_element_mismatch_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.nested_tag_mismatch_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.nested_size_mismatch_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.unknown_nested_struct_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.pointer_field_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.union_field_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.flexible_array_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.nested_out_of_bounds_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.array_out_of_bounds_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.nested_offset_order_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.direct_self_cycle_refused_q063
#print axioms QCore.FfiNestedAndArrayFields.witness_valid_nested_and_array
#print axioms QCore.FfiNestedAndArrayFields.witness_mutual_cycle_refused_q063
