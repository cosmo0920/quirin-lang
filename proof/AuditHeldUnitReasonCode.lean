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

import QCore.HeldUnitReasonCode

/-! Card **W45-HELD-UNIT-REASON-CODE-NAMES-HOLD-FIRST**: unit projection
summaries count standing reasons (`review_standing::is_standing_reason`) apart,
and `ReasonCategory::classify` names a human-resolvable category
(`awaiting-human-review`, `contract-pin-mismatch`, `retention-undecided`) ONLY
for a `Pending` unit.

Every theorem below is checked axiom-free (`propext` / `Quot.sound` /
`Classical.choice` only, no `sorry`, no project axioms). -/

#print axioms QCore.HeldUnitReasonCode.UnitSummary.classifySummary_total
#print axioms QCore.HeldUnitReasonCode.UnitSummary.pending_review_classifies_awaitingHumanReview
#print axioms QCore.HeldUnitReasonCode.UnitSummary.pending_pin_classifies_contractPinMismatch
#print axioms QCore.HeldUnitReasonCode.UnitSummary.pending_retention_classifies_retentionUndecided
#print axioms QCore.HeldUnitReasonCode.UnitSummary.pending_unit_is_human_resolvable
#print axioms QCore.HeldUnitReasonCode.UnitSummary.unknown_unit_never_human_resolvable
#print axioms QCore.HeldUnitReasonCode.UnitSummary.human_resolvable_iff_pending
#print axioms QCore.HeldUnitReasonCode.UnitSummary.standing_reason_never_human_resolvable
#print axioms QCore.HeldUnitReasonCode.UnitSummary.unknown_unit_describes_analysed_source
#print axioms QCore.HeldUnitReasonCode.UnitSummary.no_holds_no_standing_unchanged
