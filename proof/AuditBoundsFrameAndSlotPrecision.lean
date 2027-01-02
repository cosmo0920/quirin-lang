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

import QCore.BoundsFrameAndSlotPrecision

/-! Audited companion to CG24-FRAME-AND-SLOT-PRECISION (gateway rule 11e). -/

#print axioms QCore.BoundsFrameAndSlotPrecision.undeclared_helper_never_inferred
#print axioms QCore.BoundsFrameAndSlotPrecision.unstated_call_withdraws_non_source
#print axioms QCore.BoundsFrameAndSlotPrecision.refuted_frame_withdraws_non_source
#print axioms QCore.BoundsFrameAndSlotPrecision.loop_with_call_withdraws_non_source
#print axioms QCore.BoundsFrameAndSlotPrecision.loop_with_call_keeps_source
#print axioms QCore.BoundsFrameAndSlotPrecision.moving_slot_frame_clears_slot_and_non_source
#print axioms QCore.BoundsFrameAndSlotPrecision.undeclared_helper_write_missing_extent
#print axioms QCore.BoundsFrameAndSlotPrecision.refuted_frame_write_missing_extent
#print axioms QCore.BoundsFrameAndSlotPrecision.loop_unmodeled_call_write_missing_extent
#print axioms QCore.BoundsFrameAndSlotPrecision.realloc_return_write_missing_extent
#print axioms QCore.BoundsFrameAndSlotPrecision.moving_slot_frame_write_missing_extent
#print axioms QCore.BoundsFrameAndSlotPrecision.any_missing_extent_prevents_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.undeclared_helper_write_never_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.refuted_frame_write_never_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.loop_unmodeled_call_write_never_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.realloc_return_write_never_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.moving_slot_frame_write_never_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.direct_fixed_array_const_write_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.direct_fixed_array_loop_write_safe
#print axioms QCore.BoundsFrameAndSlotPrecision.safe_function_implies_source_extent_and_inBounds
#print axioms QCore.BoundsFrameAndSlotPrecision.boundary_vectors_hold
