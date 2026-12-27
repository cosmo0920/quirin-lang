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

import QCore.ConstructedStateReads
import QCore.Vectors.ConstructedStateReadsVectors

/-! Card **OP-STATE-FOLD-PER-ROW-READS** (gateway rule 14e, amended): the
run's fold demotes the rows that read a constructor's stated state the run's
stores do not keep, not every row naming the constructor. A row whose recorded
reads the run keeps has the verdict it would have with every other state taken
away; a missing list reads everything. The Rust boundary is pinned by
`crates/qcore-c-gateway/tests/unit/legacy_held_states.rs`,
`crates/qcore-audit/tests/unit/constructed_state_reads.rs` and the shared
vectors
`crates/qcore-audit/tests/vectors/constructed_state_reads.vectors.json`. -/

#print axioms QCore.ConstructedStateReads.a_kept_row_never_needed_an_open_state
#print axioms QCore.ConstructedStateReads.a_row_reading_no_state_is_unaffected
#print axioms QCore.ConstructedStateReads.a_helpers_read_is_its_callers
#print axioms QCore.ConstructedStateReads.a_missing_record_is_a_false_safe
#print axioms QCore.ConstructedStateReads.a_row_with_no_read_is_never_demoted
#print axioms QCore.ConstructedStateReads.an_unread_member_changes_nothing
#print axioms QCore.ConstructedStateReads.a_read_of_an_open_member_demotes
#print axioms QCore.ConstructedStateReads.a_read_of_every_member_demotes
#print axioms QCore.ConstructedStateReads.an_unrecorded_row_reads_every_state
#print axioms QCore.ConstructedStateReads.the_per_row_fold_demotes_no_new_row
#print axioms QCore.ConstructedStateReads.a_covered_decision_stands
#print axioms QCore.ConstructedStateReads.an_uncovered_rewrite_breaks_the_decision
#print axioms QCore.Vectors.ConstructedStateReadsVectors.fold_vectors_hold
#print axioms QCore.Vectors.ConstructedStateReadsVectors.fold_vectors_count
#print axioms QCore.Vectors.ConstructedStateReadsVectors.values_vectors_hold
#print axioms QCore.Vectors.ConstructedStateReadsVectors.values_vectors_count
