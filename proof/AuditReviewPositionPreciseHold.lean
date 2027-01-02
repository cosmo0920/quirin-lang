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

import QCore.ReviewPositionPreciseHold

/-! Audited Lean companion to card `W45-REVIEW-POSITION-PRECISE-HOLD`.

Proves fail-closed declaration-wide hold whenever any clause (or the contract
itself) carries a review marker — including when a call site does not exercise
the marked position and discharges all other obligations — alongside fail-closed
rejection of `quant variant` declarations carrying review markers, and full
admission (`Safe` certification) once review markers are cleared.
-/

#print axioms QCore.ReviewPositionPreciseHold.clause_marker_implies_has_review_marker
#print axioms QCore.ReviewPositionPreciseHold.contract_marker_implies_has_review_marker
#print axioms QCore.ReviewPositionPreciseHold.quant_variant_with_review_marker_rejected
#print axioms QCore.ReviewPositionPreciseHold.clause_marker_holds_every_call_site
#print axioms QCore.ReviewPositionPreciseHold.review_marker_never_safe
#print axioms QCore.ReviewPositionPreciseHold.clause_marker_never_safe_even_when_position_unexercised
#print axioms QCore.ReviewPositionPreciseHold.review_marker_never_provisional_unsafe
#print axioms QCore.ReviewPositionPreciseHold.non_load_bearing_scalar_clause_still_holds
#print axioms QCore.ReviewPositionPreciseHold.non_load_bearing_return_none_clause_still_holds
#print axioms QCore.ReviewPositionPreciseHold.unexercised_auxiliary_pointer_clause_still_holds
#print axioms QCore.ReviewPositionPreciseHold.multiple_call_sites_all_held
#print axioms QCore.ReviewPositionPreciseHold.no_partial_application
#print axioms QCore.ReviewPositionPreciseHold.clear_markers_has_no_review_marker
#print axioms QCore.ReviewPositionPreciseHold.clear_markers_admits_declaration
#print axioms QCore.ReviewPositionPreciseHold.clear_markers_certifies_safe
#print axioms QCore.ReviewPositionPreciseHold.clear_markers_undischarged_stays_unknown
#print axioms QCore.ReviewPositionPreciseHold.clear_markers_violation_restores_provisional_unsafe
#print axioms QCore.ReviewPositionPreciseHold.clear_markers_idempotent
