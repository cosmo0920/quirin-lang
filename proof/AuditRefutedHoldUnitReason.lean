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

import QCore.RefutedHoldUnitReason

/-! Card **W45-REFUTED-HOLD-UNIT-REASON**: unit projection summaries count
refuted-contract and mode-withdrawn holds apart from source `unsupported`
operations and classify them as `stale-evidence` ahead of source categories
(`unsupported-syntax`, `residual-custody`), while keeping non-refuted units
unchanged and never certifying `Safe` (or `Pending`) when a hold is nonzero.

Every theorem below is checked axiom-free (`propext` / `Quot.sound` /
`Classical.choice` only, no `sorry`, no project axioms). -/

#print axioms QCore.RefutedHoldUnitReason.UnitSummary.classifySummary_total
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.refuted_hold_classifies_staleEvidence
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.refuted_hold_beats_unsupported_syntax
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.refuted_hold_only_not_unsupported_syntax
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.refuted_hold_is_unknown_never_pending_or_safe
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.any_hold_never_safe
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.non_refuted_agrees_with_base
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.human_resolvable_iff_pending
#print axioms QCore.RefutedHoldUnitReason.UnitSummary.no_holds_no_standing_unchanged
