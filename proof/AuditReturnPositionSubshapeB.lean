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

import QCore.ReturnPositionSubshapeB

/-! Audited companion to `RETURN-POSITION-SUBSHAPE-B` (return-position
effectful call fail-closed conformance boundary). -/

-- Negative fail-closed control theorems.
#print axioms QCore.ReturnPositionSubshapeB.uncontracted_return_call_always_unknown
#print axioms QCore.ReturnPositionSubshapeB.custody_bearing_return_in_scalar_context_is_not_safe
#print axioms QCore.ReturnPositionSubshapeB.release_place_actual_in_return_is_not_safe
#print axioms QCore.ReturnPositionSubshapeB.release_already_freed_in_return_is_unsafe
#print axioms QCore.ReturnPositionSubshapeB.borrow_live_local_in_return_is_unsafe
#print axioms QCore.ReturnPositionSubshapeB.reallocated_return_call_always_unknown

-- Positive control theorems.
#print axioms QCore.ReturnPositionSubshapeB.borrow_formal_in_return_is_safe
#print axioms QCore.ReturnPositionSubshapeB.owned_alloc_in_return_is_safe

-- Master fail-closed soundness and bridge to `QCore.ReturnCallCustody`.
#print axioms QCore.ReturnPositionSubshapeB.soundness_fail_closed
#print axioms QCore.ReturnPositionSubshapeB.leak_is_never_safe
#print axioms QCore.ReturnPositionSubshapeB.double_release_is_never_safe
#print axioms QCore.ReturnPositionSubshapeB.use_after_release_is_never_safe
#print axioms QCore.ReturnPositionSubshapeB.bridge_admitted_modes_discharge_nothing_prior
#print axioms QCore.ReturnPositionSubshapeB.bridge_reallocated_refusal_non_vacuous
