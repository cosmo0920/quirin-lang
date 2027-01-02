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

import QCore.RegistryOutsideFrame

/-! Audited companion to CG22-REGISTRY-OUTSIDE-THE-FRAME (gateway rules 11p, 13w). -/

-- Outside-the-frame fail-closed theorems.
#print axioms QCore.RegistryOutsideFrame.outside_frame_ignores_tu_registration
#print axioms QCore.RegistryOutsideFrame.outside_frame_has_open_reason
#print axioms QCore.RegistryOutsideFrame.formal_member_is_unknown
#print axioms QCore.RegistryOutsideFrame.formal_table_element_is_unknown
#print axioms QCore.RegistryOutsideFrame.formal_by_value_member_is_unknown
#print axioms QCore.RegistryOutsideFrame.mutable_file_scope_static_is_unknown
#print axioms QCore.RegistryOutsideFrame.outside_frame_never_safe
#print axioms QCore.RegistryOutsideFrame.outside_frame_never_rewritten

-- Declarator constness (`const_pointer_place` soundness fix).
#print axioms QCore.RegistryOutsideFrame.const_return_or_param_does_not_make_pointer_const
#print axioms QCore.RegistryOutsideFrame.true_const_fnptr_is_const

-- Positive control theorems.
#print axioms QCore.RegistryOutsideFrame.in_frame_local_contracted_is_safe
#print axioms QCore.RegistryOutsideFrame.direct_contracted_is_safe
#print axioms QCore.RegistryOutsideFrame.in_frame_local_unknown_callee_stays_unknown

-- Soundness witness.
#print axioms QCore.RegistryOutsideFrame.caller_can_supply_unsafe_callee_despite_tu_helper
