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

import QCore.PointerStepComputedOffset

/-! Card **W43-INDEX-TRAVERSAL-STEP-COMPUTED**: audit of computed-offset
pointer steps (`p += hdr->len`, `p += arr[i]`, `p += strlen(s)`,
`p = q + measure(ctx)`) and address-of-subscript formation (`end = &buf[len]`),
proving interior-derivation preservation, pre-step offset obligation
enforcement, and fail-closed refusals/accusations. -/

#print axioms QCore.PointerStepComputedOffset.computed_step_never_identity
#print axioms QCore.PointerStepComputedOffset.computed_step_preserves_interior_derivation
#print axioms QCore.PointerStepComputedOffset.address_of_subscript_matches_pointer_add
#print axioms QCore.PointerStepComputedOffset.address_of_subscript_positive_literal_is_forward
#print axioms QCore.PointerStepComputedOffset.offset_checked_before_step_update
#print axioms QCore.PointerStepComputedOffset.typed_scalar_access_released_base_unsafe
#print axioms QCore.PointerStepComputedOffset.typed_scalar_access_nullable_base_never_safe
#print axioms QCore.PointerStepComputedOffset.neutral_call_released_actual_unsafe
#print axioms QCore.PointerStepComputedOffset.neutral_call_nullable_actual_never_safe
#print axioms QCore.PointerStepComputedOffset.uncontracted_call_offset_refused
#print axioms QCore.PointerStepComputedOffset.held_or_withdrawn_call_offset_refused
#print axioms QCore.PointerStepComputedOffset.custody_transferring_call_offset_refused
#print axioms QCore.PointerStepComputedOffset.stepping_released_source_unsafe
#print axioms QCore.PointerStepComputedOffset.in_place_step_losing_only_identity_refused
#print axioms QCore.PointerStepComputedOffset.freeing_stepped_pointer_never_safe
#print axioms QCore.PointerStepComputedOffset.freeing_forward_addr_of_subscript_is_unsafe
#print axioms QCore.PointerStepComputedOffset.checked_computed_step_discharges_safe_with_interior
