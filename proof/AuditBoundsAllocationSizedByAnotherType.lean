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

import QCore.BoundsAllocationSizedByAnotherType

/-! Audited companion to card `BOUNDS-ALLOCATION-SIZED-BY-ANOTHER-TYPE`. -/

-- Fail-closed refusal laws for uncontracted heap allocations and type-changing BitCasts.
#print axioms QCore.BoundsAllocationSizedByAnotherType.uncontracted_heap_alloc_refuses_missing_extent
#print axioms QCore.BoundsAllocationSizedByAnotherType.uncontracted_heap_alloc_never_in_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.type_changing_bitcast_refuses_missing_extent
#print axioms QCore.BoundsAllocationSizedByAnotherType.type_changing_bitcast_never_in_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.mismatched_fixed_array_refuses_missing_extent
#print axioms QCore.BoundsAllocationSizedByAnotherType.mismatched_address_of_refuses_missing_extent
#print axioms QCore.BoundsAllocationSizedByAnotherType.mismatched_contract_return_refuses_missing_extent

-- Matching-type positive controls and soundness.
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_fixed_array_in_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_fixed_array_oob_is_out_of_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_address_of_in_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_contract_return_in_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.obligation_in_bounds_sound

-- Function-level verdict laws.
#print axioms QCore.BoundsAllocationSizedByAnotherType.any_missing_extent_blocks_safe
#print axioms QCore.BoundsAllocationSizedByAnotherType.uncontracted_heap_alloc_verdict_unknown
#print axioms QCore.BoundsAllocationSizedByAnotherType.flb_processor_sized_by_filter_stays_unknown
#print axioms QCore.BoundsAllocationSizedByAnotherType.flb_processor_sized_by_smaller_type_stays_unknown
#print axioms QCore.BoundsAllocationSizedByAnotherType.type_changing_bitcast_verdict_unknown
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_fixed_array_verdict_safe
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_address_of_verdict_safe
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_contract_return_verdict_safe
#print axioms QCore.BoundsAllocationSizedByAnotherType.matching_fixed_array_oob_verdict_unsafe

-- Byte-size discharge boundary (`offset + width <= establishedBytes`).
#print axioms QCore.BoundsAllocationSizedByAnotherType.typed_access_unestablished_refuses
#print axioms QCore.BoundsAllocationSizedByAnotherType.typed_access_smaller_alloc_is_out_of_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.typed_access_sufficient_alloc_is_in_bounds
#print axioms QCore.BoundsAllocationSizedByAnotherType.typed_access_in_bounds_implies_no_overrun
#print axioms QCore.BoundsAllocationSizedByAnotherType.flb_processor_config_fits_in_filter_216
#print axioms QCore.BoundsAllocationSizedByAnotherType.flb_processor_config_overruns_small_16
