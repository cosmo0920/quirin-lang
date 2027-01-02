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

import QCore.TypedPlaceResiduals

/-! Audited companion to CG10-TYPED-PLACE-RESIDUALS. -/

#print axioms QCore.TypedPlaceResiduals.residual_boundary_soundness
#print axioms QCore.TypedPlaceResiduals.element_place_refused
#print axioms QCore.TypedPlaceResiduals.deeper_place_refused
#print axioms QCore.TypedPlaceResiduals.array_and_record_roots_refused
#print axioms QCore.TypedPlaceResiduals.non_unique_identity_refused
#print axioms QCore.TypedPlaceResiduals.union_hop_refused
#print axioms QCore.TypedPlaceResiduals.unlisted_form_or_excess_offset_refused
#print axioms QCore.TypedPlaceResiduals.pointer_element_store_non_member_refused
#print axioms QCore.TypedPlaceResiduals.freed_tracked_root_refused
#print axioms QCore.TypedPlaceResiduals.admitted_direct_and_nested_member_places
#print axioms QCore.TypedPlaceResiduals.concrete_residual_vectors_hold
