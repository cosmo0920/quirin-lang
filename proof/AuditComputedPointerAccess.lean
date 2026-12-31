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

import QCore.ComputedPointerAccess

/-! Audited Lean companion to card W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS. -/

#print axioms QCore.ComputedPointerAccess.base_obligation_always_present
#print axioms QCore.ComputedPointerAccess.offset_and_rhs_obligations_preserved
#print axioms QCore.ComputedPointerAccess.scalar_access_preserves_frame
#print axioms QCore.ComputedPointerAccess.checkObligations_released_is_unsafe
#print axioms QCore.ComputedPointerAccess.checkObligations_nullable_not_safe
#print axioms QCore.ComputedPointerAccess.released_base_accused
#print axioms QCore.ComputedPointerAccess.nullable_base_not_safe
#print axioms QCore.ComputedPointerAccess.released_offset_read_accused
#print axioms QCore.ComputedPointerAccess.pointer_store_refused
#print axioms QCore.ComputedPointerAccess.volatile_pointee_refused
#print axioms QCore.ComputedPointerAccess.atomic_pointee_refused
#print axioms QCore.ComputedPointerAccess.union_pointee_refused
#print axioms QCore.ComputedPointerAccess.uncontracted_call_refused
#print axioms QCore.ComputedPointerAccess.custody_bearing_call_refused
#print axioms QCore.ComputedPointerAccess.unsequenced_step_refused
#print axioms QCore.ComputedPointerAccess.over_depth_offset_refused
#print axioms QCore.ComputedPointerAccess.admitted_live_scalar_access_safe
#print axioms QCore.ComputedPointerAccess.admitted_static_call_store_safe
