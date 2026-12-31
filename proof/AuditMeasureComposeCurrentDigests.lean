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

import QCore.MeasureComposeCurrentDigests

/-! Audited companion to `CONNECT-COMPOSE-CURRENT-DIGESTS`
(current-digest verification for `quirin-audit measure compose`). -/

#print axioms QCore.MeasureComposeCurrentDigests.classify_matched
#print axioms QCore.MeasureComposeCurrentDigests.classify_stale
#print axioms QCore.MeasureComposeCurrentDigests.classify_unpinned
#print axioms QCore.MeasureComposeCurrentDigests.classify_no_inventory_never_held
#print axioms QCore.MeasureComposeCurrentDigests.admitted_no_inventory
#print axioms QCore.MeasureComposeCurrentDigests.stale_never_admitted
#print axioms QCore.MeasureComposeCurrentDigests.unpinned_never_admitted
#print axioms QCore.MeasureComposeCurrentDigests.stale_standing_is_unknown
#print axioms QCore.MeasureComposeCurrentDigests.unpinned_standing_is_unknown
#print axioms QCore.MeasureComposeCurrentDigests.stale_bounds_composed
#print axioms QCore.MeasureComposeCurrentDigests.unpinned_bounds_composed
#print axioms QCore.MeasureComposeCurrentDigests.stale_never_composed_safe
#print axioms QCore.MeasureComposeCurrentDigests.unpinned_never_composed_safe
#print axioms QCore.MeasureComposeCurrentDigests.matched_preserves_composition
#print axioms QCore.MeasureComposeCurrentDigests.no_inventory_preserves_composition
#print axioms QCore.MeasureComposeCurrentDigests.composeWithCurrent_ge_host
#print axioms QCore.MeasureComposeCurrentDigests.composeWithCurrent_ge_base
#print axioms QCore.MeasureComposeCurrentDigests.stale_holds_dependents
#print axioms QCore.MeasureComposeCurrentDigests.unpinned_holds_dependents
#print axioms QCore.MeasureComposeCurrentDigests.mergeEntry_conflict_refused
#print axioms QCore.MeasureComposeCurrentDigests.mergeEntry_matching_idempotent
#print axioms QCore.MeasureComposeCurrentDigests.mergeEntry_comm
