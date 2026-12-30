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

import QCore.PointerPlaceLink

/-! Card **CROSS-MODULE-POINTER-LINK**:
Audit monotonicity under unit addition, never-unsafe, fail-closed refusal
theorems, and the first-slice discharge witness. -/

#print axioms QCore.PointerPlaceLink.never_produces_unsafe
#print axioms QCore.PointerPlaceLink.adding_unit_never_promotes_unknown_to_safe
#print axioms QCore.PointerPlaceLink.opt_in_disabled_stays_unknown
#print axioms QCore.PointerPlaceLink.runtime_plugin_stays_unknown
#print axioms QCore.PointerPlaceLink.missing_unit_stays_unknown
#print axioms QCore.PointerPlaceLink.non_record_field_stays_unknown
#print axioms QCore.PointerPlaceLink.general_purpose_record_stays_unknown
#print axioms QCore.PointerPlaceLink.open_owner_stays_unknown
#print axioms QCore.PointerPlaceLink.open_other_unit_stays_unknown
#print axioms QCore.PointerPlaceLink.digest_mismatch_owner_stays_unknown
#print axioms QCore.PointerPlaceLink.digest_mismatch_other_unit_stays_unknown
#print axioms QCore.PointerPlaceLink.escape_owner_stays_unknown
#print axioms QCore.PointerPlaceLink.escape_other_unit_stays_unknown
#print axioms QCore.PointerPlaceLink.cross_unit_release_stays_unknown
#print axioms QCore.PointerPlaceLink.cross_unit_store_stays_unknown
#print axioms QCore.PointerPlaceLink.unsynchronized_access_stays_unknown
#print axioms QCore.PointerPlaceLink.single_owner_with_readers_discharges_safe
