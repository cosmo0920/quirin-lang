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

import QCore.BoundsPointerExtents

/-! Audited companion to CG16-BOUNDS-POINTER-EXTENTS (gateway rule 11s). -/

#print axioms QCore.BoundsPointerExtents.formalParam_write_missing_extent
#print axioms QCore.BoundsPointerExtents.structField_write_missing_extent
#print axioms QCore.BoundsPointerExtents.uncontractedCallReturn_write_missing_extent
#print axioms QCore.BoundsPointerExtents.afterUnmodeledStep_write_missing_extent
#print axioms QCore.BoundsPointerExtents.uncontractedCallActual_missing_extent
#print axioms QCore.BoundsPointerExtents.missing_extent_outcome_not_clear
#print axioms QCore.BoundsPointerExtents.any_missing_extent_prevents_safe
#print axioms QCore.BoundsPointerExtents.formalParam_write_never_safe
#print axioms QCore.BoundsPointerExtents.structField_write_never_safe
#print axioms QCore.BoundsPointerExtents.uncontractedCallReturn_write_never_safe
#print axioms QCore.BoundsPointerExtents.afterUnmodeledStep_write_never_safe
#print axioms QCore.BoundsPointerExtents.uncontractedCallActual_never_safe
#print axioms QCore.BoundsPointerExtents.oob_fixedArray_write_never_safe
#print axioms QCore.BoundsPointerExtents.oob_reachable_fixedArray_write_is_unsafe
#print axioms QCore.BoundsPointerExtents.fixedArray_const_inBounds_safe
#print axioms QCore.BoundsPointerExtents.fixedArray_loop_inBounds_safe
#print axioms QCore.BoundsPointerExtents.safe_function_implies_every_write_has_extent_and_inBounds
#print axioms QCore.BoundsPointerExtents.boundary_vectors_hold
