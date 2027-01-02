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

import QCore.RevisionHoldReporting

/-! Audited Lean companion to card `W45-REVISION-HOLD-REPORTING`.

Proves fail-closed revision-mismatch hold reporting (every pin mismatch emits
an `unsupported` diagnostic and publishes under `Unknown`, never `Safe`;
human-resolvable mismatches record `contract-pin-mismatch` refusals bounded by
textual call sites; non-human mismatches, unevaluated pins, and escaped
reserved spellings stay strictly `Unknown`), alongside matching-revision and
flexible-contract admission to `Safe`.
-/

#print axioms QCore.RevisionHoldReporting.default_revision_mode_is_pinned
#print axioms QCore.RevisionHoldReporting.pinned_clause_pins_whole_contract
#print axioms QCore.RevisionHoldReporting.effective_flexible_iff
#print axioms QCore.RevisionHoldReporting.pin_mismatch_always_fail_closed
#print axioms QCore.RevisionHoldReporting.human_resolvable_pin_mismatch_reports_held_unsupported
#print axioms QCore.RevisionHoldReporting.non_human_pin_mismatch_strictly_unknown
#print axioms QCore.RevisionHoldReporting.unevaluated_pin_strictly_unknown
#print axioms QCore.RevisionHoldReporting.escaped_reserved_spelling_cannot_forge_pin_hold
#print axioms QCore.RevisionHoldReporting.matching_revision_admitted_and_safe
#print axioms QCore.RevisionHoldReporting.flexible_contract_admitted_and_safe
#print axioms QCore.RevisionHoldReporting.matching_revision_undischarged_stays_unknown
#print axioms QCore.RevisionHoldReporting.pending_join_never_safe
#print axioms QCore.RevisionHoldReporting.pending_join_unknown_is_unknown
#print axioms QCore.RevisionHoldReporting.pending_join_unsafe_is_unsafe
#print axioms QCore.RevisionHoldReporting.recorded_pin_held_le_call_sites
#print axioms QCore.RevisionHoldReporting.unit_reason_is_contract_pin_mismatch
#print axioms QCore.RevisionHoldReporting.unit_with_pin_mismatch_never_safe
