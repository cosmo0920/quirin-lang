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

import QCore.FfiLayoutAttributes

-- Card `W48-QR-FFI-LAYOUT-ATTRIBUTES`: layout-attribute admission boundary
-- and alignment-independent byte-level `memcpy` load/store soundness.

-- Fail-closed attribute and shape boundary.
#print axioms QCore.FfiLayoutAttributes.unknown_attr_refused
#print axioms QCore.FfiLayoutAttributes.unsupported_shape_refused
#print axioms QCore.FfiLayoutAttributes.packing_attrs_trigger_memcpy

-- Byte-level memcpy load/store well-definedness without alignment precondition.
#print axioms QCore.FfiLayoutAttributes.direct_access_implies_memcpy_well_defined
#print axioms QCore.FfiLayoutAttributes.memcpy_load_well_defined
#print axioms QCore.FfiLayoutAttributes.memcpy_store_well_defined
#print axioms QCore.FfiLayoutAttributes.memcpy_load_out_of_bounds_refused
#print axioms QCore.FfiLayoutAttributes.memcpy_store_out_of_bounds_refused

-- Round-trip and disjoint-field frame preservation.
#print axioms QCore.FfiLayoutAttributes.memcpy_load_after_store
#print axioms QCore.FfiLayoutAttributes.memcpy_store_preserves_before
#print axioms QCore.FfiLayoutAttributes.memcpy_store_preserves_after

-- Non-vacuity witnesses for packed, #pragma pack, and aligned structs.
#print axioms QCore.FfiLayoutAttributes.packed_member_refutes_direct_but_admits_memcpy
#print axioms QCore.FfiLayoutAttributes.pragma_pack_member_refutes_direct_but_admits_memcpy
#print axioms QCore.FfiLayoutAttributes.aligned_member_admits_both
