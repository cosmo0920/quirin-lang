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

import QCore.AliasNonnullAllocatorResults

/-! Audited companion to W47-ALIAS-NONNULL-ALLOCATOR-RESULTS. -/

-- Fail-closed negative control theorems.
#print axioms QCore.AliasNonnullAllocatorResults.tracked_allocator_result_is_never_premised
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_store_refuses
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_deref_refuses
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_unchecked_deref_is_unknown
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_unchecked_deref_never_safe
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_to_nonnull_release_refuses
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_unchecked_nonnull_release_is_unknown
#print axioms QCore.AliasNonnullAllocatorResults.nullable_allocator_leak_is_unsafe
#print axioms QCore.AliasNonnullAllocatorResults.nonnull_allocator_leak_is_unsafe

-- Positive control theorems.
#print axioms QCore.AliasNonnullAllocatorResults.null_arm_leaves_no_live_site
#print axioms QCore.AliasNonnullAllocatorResults.nonnull_arm_clears_nullability
#print axioms QCore.AliasNonnullAllocatorResults.null_checked_nullable_allocator_is_safe
#print axioms QCore.AliasNonnullAllocatorResults.nonnull_allocator_unchecked_deref_is_safe

-- Soundness witness.
#print axioms QCore.AliasNonnullAllocatorResults.concrete_null_deref_witness
