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

import QCore.ForClauseOriginalSpelling

/-! Audited companion to card **W45-FOR-CLAUSE-ORIGINAL-SPELLING**: `for`
header `init` and `increment` clauses keep their original grouping tokens
`(`, `)`, `[`, `]` and classify directly through the statement classifier
rather than stripping grouping tokens into flat identifier lists. -/

#print axioms QCore.ForClauseOriginalSpelling.splitOriginal_preserves_balanced_header
#print axioms QCore.ForClauseOriginalSpelling.splitOriginal_rejects_unclosed_paren
#print axioms QCore.ForClauseOriginalSpelling.splitOriginal_rejects_unmatched_rparen
#print axioms QCore.ForClauseOriginalSpelling.stripped_degrades_call_to_noop
#print axioms QCore.ForClauseOriginalSpelling.original_call_never_noop
#print axioms QCore.ForClauseOriginalSpelling.contracted_call_modeled
#print axioms QCore.ForClauseOriginalSpelling.uncontracted_call_refused
#print axioms QCore.ForClauseOriginalSpelling.subscript_clause_never_noop
#print axioms QCore.ForClauseOriginalSpelling.tailq_foreach_safe_admitted
#print axioms QCore.ForClauseOriginalSpelling.parenthesised_step_admitted
#print axioms QCore.ForClauseOriginalSpelling.decision_vectors_hold
