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

import QCore.PointerPlaceSummary

/-! Card **CROSS-MODULE-POINTER-USE-SUMMARY**:
Audit all fail-closed open-cause, replay-verification, and export/merge
monotonicity theorems. -/

#print axioms QCore.PointerPlaceSummary.addCause_keeps_open
#print axioms QCore.PointerPlaceSummary.addCause_preserves_existing_causes
#print axioms QCore.PointerPlaceSummary.merge_standing_open_left_stays_open
#print axioms QCore.PointerPlaceSummary.merge_standing_open_right_stays_open
#print axioms QCore.PointerPlaceSummary.merge_standing_preserves_cause_left
#print axioms QCore.PointerPlaceSummary.merge_standing_preserves_cause_right
#print axioms QCore.PointerPlaceSummary.any_open_cause_keeps_unit_open
#print axioms QCore.PointerPlaceSummary.recordOpenCause_keeps_unit_open
#print axioms QCore.PointerPlaceSummary.recordUse_never_closes_open_unit
#print axioms QCore.PointerPlaceSummary.replay_mismatch_refuses
#print axioms QCore.PointerPlaceSummary.replay_mismatch_marks_unit_open
#print axioms QCore.PointerPlaceSummary.export_preserves_all_uses
#print axioms QCore.PointerPlaceSummary.export_preserves_all_open_causes
#print axioms QCore.PointerPlaceSummary.export_keeps_open
#print axioms QCore.PointerPlaceSummary.merge_never_drops_use_left
#print axioms QCore.PointerPlaceSummary.merge_never_drops_use_right
#print axioms QCore.PointerPlaceSummary.merge_never_hides_open_cause_left
#print axioms QCore.PointerPlaceSummary.merge_never_hides_open_cause_right
#print axioms QCore.PointerPlaceSummary.merge_unit_open_left_stays_open
#print axioms QCore.PointerPlaceSummary.merge_unit_open_right_stays_open
#print axioms QCore.PointerPlaceSummary.merge_target_or_config_mismatch_opens
