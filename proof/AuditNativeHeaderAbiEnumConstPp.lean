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

import QCore.NativeHeaderAbiEnumConstPp

/-! Audited companion to `NATIVE-HEADER-ABI-ENUM-CONST-PP`. -/

-- Fail-closed refusals without Clang.
#print axioms QCore.NativeHeaderAbiEnumConstPp.enumValue_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.enumValue_never_safe
#print axioms QCore.NativeHeaderAbiEnumConstPp.const_pp_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.const_pp_never_safe
#print axioms QCore.NativeHeaderAbiEnumConstPp.qualified_slot_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.qualified_slot_never_safe
#print axioms QCore.NativeHeaderAbiEnumConstPp.triple_pointer_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.transparentUnion_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.transparentUnion_never_safe
#print axioms QCore.NativeHeaderAbiEnumConstPp.leadingExtension_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.leadingExtension_never_safe

-- Multi-hop typedef const preservation and qualified-slot refusal.
#print axioms QCore.NativeHeaderAbiEnumConstPp.typedef_inner_const_preserved
#print axioms QCore.NativeHeaderAbiEnumConstPp.typedef_const_pp_refused
#print axioms QCore.NativeHeaderAbiEnumConstPp.typedef_qualified_slot_refused

-- Strict narrowing relative to the C gateway and soundness.
#print axioms QCore.NativeHeaderAbiEnumConstPp.header_pointer_strictly_narrower_than_gateway
#print axioms QCore.NativeHeaderAbiEnumConstPp.safe_implies_readable_and_matching
#print axioms QCore.NativeHeaderAbiEnumConstPp.positive_controls
#print axioms QCore.NativeHeaderAbiEnumConstPp.joinVerdict_unknown_never_safe
