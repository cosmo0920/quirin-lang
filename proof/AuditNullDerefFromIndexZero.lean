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

import QCore.NullDerefFromIndexZero

/-! Audited parity for card NULL-DEREF-FROM-INDEX-ZERO-BOUNDS. -/

#print axioms QCore.NullDerefFromIndexZero.index_zero_in_bounds_implies_positive_count
#print axioms QCore.NullDerefFromIndexZero.index_zero_const_extent_iff
#print axioms QCore.NullDerefFromIndexZero.index_zero_in_bounds_iff_caller_decision
#print axioms QCore.NullDerefFromIndexZero.index_zero_in_bounds_implies_non_null
#print axioms QCore.NullDerefFromIndexZero.promoteFromIndexZero_sound
#print axioms QCore.NullDerefFromIndexZero.promoteFromIndexZero_fail_closed
#print axioms QCore.NullDerefFromIndexZero.promoted_index_zero_discharges_null_check
#print axioms QCore.NullDerefFromIndexZero.missing_extent_index_zero_undecided
#print axioms QCore.NullDerefFromIndexZero.missing_extent_never_in_bounds
#print axioms QCore.NullDerefFromIndexZero.zero_extent_index_zero_out_of_bounds
#print axioms QCore.NullDerefFromIndexZero.null_pointer_never_discharges_index_zero
#print axioms QCore.NullDerefFromIndexZero.symbolic_extent_index_zero_undecided
#print axioms QCore.NullDerefFromIndexZero.non_null_one_past_never_discharges_index_zero
#print axioms QCore.NullDerefFromIndexZero.missing_extent_verdict_is_unknown
#print axioms QCore.NullDerefFromIndexZero.zero_extent_reachable_verdict_is_unsafe
#print axioms QCore.NullDerefFromIndexZero.fixed_array_four_index_zero_safe
