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

import QCore.AlignmentUndecidedBoundary

/-! Audited companion to CG17-ALIGNMENT-UNDECIDED (gateway rule 11u). -/

#print axioms QCore.AlignmentUndecidedBoundary.joinVerdict_safe_iff
#print axioms QCore.AlignmentUndecidedBoundary.joinVerdict_unknown_left
#print axioms QCore.AlignmentUndecidedBoundary.joinVerdict_unknown_right
#print axioms QCore.AlignmentUndecidedBoundary.decideCast_missing_required_undecided
#print axioms QCore.AlignmentUndecidedBoundary.decideCast_missing_base_undecided
#print axioms QCore.AlignmentUndecidedBoundary.decideCast_zero_required_undecided
#print axioms QCore.AlignmentUndecidedBoundary.char_base_stricter_target_undecided
#print axioms QCore.AlignmentUndecidedBoundary.underaligned_base_undecided
#print axioms QCore.AlignmentUndecidedBoundary.non_multiple_stride_undecided
#print axioms QCore.AlignmentUndecidedBoundary.unknown_offset_undecided
#print axioms QCore.AlignmentUndecidedBoundary.undecided_obligation_prevents_safe
#print axioms QCore.AlignmentUndecidedBoundary.functionBoundaryVerdict_safe_iff
#print axioms QCore.AlignmentUndecidedBoundary.byte_target_cast_admitted
#print axioms QCore.AlignmentUndecidedBoundary.integer_to_pointer_stays_unknown
#print axioms QCore.AlignmentUndecidedBoundary.char_base_stricter_cast_stays_unknown
#print axioms QCore.AlignmentUndecidedBoundary.const_misaligned_stays_unknown
#print axioms QCore.AlignmentUndecidedBoundary.aligned_const_cast_certifies_safe
#print axioms QCore.AlignmentUndecidedBoundary.aligned_scaled_cast_certifies_safe
#print axioms QCore.AlignmentUndecidedBoundary.any_undecided_in_function_prevents_safe
#print axioms QCore.AlignmentUndecidedBoundary.any_misaligned_in_function_prevents_safe
#print axioms QCore.AlignmentUndecidedBoundary.any_refused_in_function_prevents_safe
#print axioms QCore.AlignmentUndecidedBoundary.safe_function_implies_derived_address_aligned
#print axioms QCore.AlignmentUndecidedBoundary.boundary_vectors_hold
