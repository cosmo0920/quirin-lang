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

import QCore.VerdictCountedUserClauseEvidence

/-!
Audit manifest for card `VERDICT-COUNTED-USER-CLAUSE-EVIDENCE` (contract
specification `§C04.7`, `§C06.4`, `§C06.5`, gateway rules `10e`, `13g`,
`13i`–`13k`, `13m`).

Verifies zero `sorry` and zero project axioms across:
1. Four-value verdict lattice join properties;
2. Non-coverage of `ClauseKind.countedUser` across all evidence tags and all
   counted-user clause forms;
3. Entry-evidence exclusion and hypothetical-analysis suppression;
4. Fail-closed standing and row-status guarantees across held, undecided, and
   refuted counted-user bodies (including `C06.4-own` failure dominance and
   caller-site hold);
5. Concrete control matrix.
-/

-- Four-value verdict lattice.
#print axioms QCore.VerdictCountedUserClauseEvidence.joinStatus_safe_left
#print axioms QCore.VerdictCountedUserClauseEvidence.joinStatus_safe_right
#print axioms QCore.VerdictCountedUserClauseEvidence.joinStatus_unknown_never_safe
#print axioms QCore.VerdictCountedUserClauseEvidence.joinStatus_unsafe_never_safe

-- Non-coverage of counted-user clauses.
#print axioms QCore.VerdictCountedUserClauseEvidence.no_evidence_covers_counted_user
#print axioms QCore.VerdictCountedUserClauseEvidence.no_evidence_covers_any_counted_user_form
#print axioms QCore.VerdictCountedUserClauseEvidence.counted_user_clause_never_covered_in_unit
#print axioms QCore.VerdictCountedUserClauseEvidence.counted_user_clause_never_everywhere
#print axioms QCore.VerdictCountedUserClauseEvidence.declaration_with_counted_user_never_validated

-- Entry exclusion and hypothetical suppression.
#print axioms QCore.VerdictCountedUserClauseEvidence.entry_evidence_excluded_for_counted_user
#print axioms QCore.VerdictCountedUserClauseEvidence.hypothetical_records_no_evidence

-- Held, undecided, and refuted fail-closed guarantees.
#print axioms QCore.VerdictCountedUserClauseEvidence.held_counted_user_with_w4_is_partly_validated
#print axioms QCore.VerdictCountedUserClauseEvidence.undecided_counted_user_never_safe
#print axioms QCore.VerdictCountedUserClauseEvidence.undecided_counted_user_never_validated
#print axioms QCore.VerdictCountedUserClauseEvidence.refuted_counted_user_fails_unit
#print axioms QCore.VerdictCountedUserClauseEvidence.refuted_counted_user_covers_nothing
#print axioms QCore.VerdictCountedUserClauseEvidence.refuted_counted_user_standing_is_declared_assumption
#print axioms QCore.VerdictCountedUserClauseEvidence.refuted_counted_user_never_safe
#print axioms QCore.VerdictCountedUserClauseEvidence.caller_of_refuted_counted_user_never_safe

-- Concrete control matrix.
#print axioms QCore.VerdictCountedUserClauseEvidence.control_counted_user_evidence_matrix
