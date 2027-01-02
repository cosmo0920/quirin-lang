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

import QCore.ReturnSyntheticPlaceBoundary

/-! Audited companion to `RETURN-CALL-SYNTHETIC-PLACE-PRESENTED` (reserved
synthetic return-call place namespace isolation and fail-closed conformance
boundary). -/

-- Negative fail-closed control theorems.
#print axioms QCore.ReturnSyntheticPlaceBoundary.synthetic_place_collision_never_safe
#print axioms QCore.ReturnSyntheticPlaceBoundary.synthetic_place_collision_borrow_formal_is_unknown
#print axioms QCore.ReturnSyntheticPlaceBoundary.synthetic_place_collision_owned_alloc_is_unknown
#print axioms QCore.ReturnSyntheticPlaceBoundary.uncontracted_return_call_stays_unknown
#print axioms QCore.ReturnSyntheticPlaceBoundary.leaking_return_call_is_unsafe
#print axioms QCore.ReturnSyntheticPlaceBoundary.reallocated_return_call_never_safe

-- Positive control theorems.
#print axioms QCore.ReturnSyntheticPlaceBoundary.clean_borrow_return_is_safe
#print axioms QCore.ReturnSyntheticPlaceBoundary.clean_owned_return_is_safe

-- Master fail-closed soundness and bridge to `QCore.ReturnCallCustody`.
#print axioms QCore.ReturnSyntheticPlaceBoundary.soundness_fail_closed
#print axioms QCore.ReturnSyntheticPlaceBoundary.namespace_collision_is_never_safe
#print axioms QCore.ReturnSyntheticPlaceBoundary.leak_is_never_safe
#print axioms QCore.ReturnSyntheticPlaceBoundary.use_after_release_is_never_safe
#print axioms QCore.ReturnSyntheticPlaceBoundary.bridge_admitted_modes_discharge_nothing_prior
#print axioms QCore.ReturnSyntheticPlaceBoundary.bridge_reallocated_refusal_non_vacuous
