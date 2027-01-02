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

import QCore.DescriptorRefusedShapes

/-! Audited companion to `W43-DESCRIPTOR-REFUSED-SHAPES`. -/

-- Shape admissibility theorems.
#print axioms QCore.DescriptorRefusedShapes.singleOpen_admitted
#print axioms QCore.DescriptorRefusedShapes.singleClose_admitted
#print axioms QCore.DescriptorRefusedShapes.singleBorrow_admitted
#print axioms QCore.DescriptorRefusedShapes.literalPremiseUse_matching_admitted
#print axioms QCore.DescriptorRefusedShapes.literalPremiseUse_mismatch_refused
#print axioms QCore.DescriptorRefusedShapes.literalPremiseUse_nonLiteral_refused
#print axioms QCore.DescriptorRefusedShapes.arrayOutSlot_refused
#print axioms QCore.DescriptorRefusedShapes.commandDependentCreator_refused
#print axioms QCore.DescriptorRefusedShapes.statusConditionedOutList_refused
#print axioms QCore.DescriptorRefusedShapes.successOnlyTransfer_refused
#print axioms QCore.DescriptorRefusedShapes.inPlaceLifecycle_refused
#print axioms QCore.DescriptorRefusedShapes.pointerSentinel_refused
#print axioms QCore.DescriptorRefusedShapes.unreadablePrototype_refused
#print axioms QCore.DescriptorRefusedShapes.ancillaryCreation_refused
#print axioms QCore.DescriptorRefusedShapes.uncontractedWrapper_refused

-- Verdict lattice helpers.
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_safe_safe
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_safe_left
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_safe_right
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_unknown_never_safe_left
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_unknown_never_safe_right
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_unsafe_left
#print axioms QCore.DescriptorRefusedShapes.joinVerdict_unsafe_right

-- Fail-closed callee classification.
#print axioms QCore.DescriptorRefusedShapes.refused_shape_is_unknown
#print axioms QCore.DescriptorRefusedShapes.refused_shape_never_safe
#print axioms QCore.DescriptorRefusedShapes.admitted_shape_is_safe
#print axioms QCore.DescriptorRefusedShapes.arrayOutSlot_is_unknown
#print axioms QCore.DescriptorRefusedShapes.commandDependentCreator_is_unknown
#print axioms QCore.DescriptorRefusedShapes.statusConditionedOutList_is_unknown
#print axioms QCore.DescriptorRefusedShapes.successOnlyTransfer_is_unknown
#print axioms QCore.DescriptorRefusedShapes.inPlaceLifecycle_is_unknown
#print axioms QCore.DescriptorRefusedShapes.pointerSentinel_is_unknown
#print axioms QCore.DescriptorRefusedShapes.unreadablePrototype_is_unknown
#print axioms QCore.DescriptorRefusedShapes.ancillaryCreation_is_unknown
#print axioms QCore.DescriptorRefusedShapes.uncontractedWrapper_is_unknown

-- Single-descriptor lifecycle and program-level composition.
#print axioms QCore.DescriptorRefusedShapes.guarded_open_close_is_safe
#print axioms QCore.DescriptorRefusedShapes.leaked_descriptor_is_unsafe
#print axioms QCore.DescriptorRefusedShapes.unguarded_close_is_unsafe
#print axioms QCore.DescriptorRefusedShapes.program_with_refused_shape_never_safe
#print axioms QCore.DescriptorRefusedShapes.guarded_lifecycle_with_refused_shape_is_unknown
#print axioms QCore.DescriptorRefusedShapes.guarded_lifecycle_with_admitted_callee_is_safe
#print axioms QCore.DescriptorRefusedShapes.leaked_lifecycle_never_safe

-- Concrete conformance witness.
#print axioms QCore.DescriptorRefusedShapes.concrete_descriptor_refused_shapes_witness
