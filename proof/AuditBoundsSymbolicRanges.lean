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

import QCore.BoundsSymbolicRanges

/-! Audited companion to CG16-BOUNDS-SYMBOLIC-RANGES (gateway rule 11s). -/

#print axioms QCore.BoundsSymbolicRanges.unguardedParam_unsupported_range
#print axioms QCore.BoundsSymbolicRanges.nonLinearArith_unsupported_range
#print axioms QCore.BoundsSymbolicRanges.upperOnlySigned_range_not_contained
#print axioms QCore.BoundsSymbolicRanges.lowerOnlySigned_range_not_contained
#print axioms QCore.BoundsSymbolicRanges.offByOne_range_not_contained
#print axioms QCore.BoundsSymbolicRanges.emptyRange_refused
#print axioms QCore.BoundsSymbolicRanges.symbolicGuard_against_constExtent_mismatch
#print axioms QCore.BoundsSymbolicRanges.any_undecided_prevents_safe
#print axioms QCore.BoundsSymbolicRanges.unguardedParam_never_safe
#print axioms QCore.BoundsSymbolicRanges.nonLinearArith_never_safe
#print axioms QCore.BoundsSymbolicRanges.upperOnlySigned_never_safe
#print axioms QCore.BoundsSymbolicRanges.lowerOnlySigned_never_safe
#print axioms QCore.BoundsSymbolicRanges.offByOne_never_safe
#print axioms QCore.BoundsSymbolicRanges.emptyRange_never_safe
#print axioms QCore.BoundsSymbolicRanges.symbolicGuard_against_constExtent_never_safe
#print axioms QCore.BoundsSymbolicRanges.guardedRange_inBounds_safe
#print axioms QCore.BoundsSymbolicRanges.canonicalCountedLoop_inBounds_safe
#print axioms QCore.BoundsSymbolicRanges.safe_function_implies_every_access_inBounds
#print axioms QCore.BoundsSymbolicRanges.boundary_vectors_hold
