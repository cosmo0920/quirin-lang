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

import QCore.ParenthesisedWriteReaders
import QCore.Vectors.ParenthesisedWriteReadersVectors

/-! Audited Lean companion to card FQ-75 (follow-up
W47-PARENTHESISED-WRITE-READERS, gateway rule 10o amended).

The token-adjacency write readers of rule 10d (unrebound formals, derived
locals), rule 5l (element-only names, `written`) and P-ILI-BODY take rule
10o's parenthesised writes as writes. The model proves the old reading missed
a parenthesised write, the amended reading sees exactly the writing forms, the
amendment is a monotone refusal (it admits nothing new) and sound (an
unwritten name has no write; a derived local's one write is its only one), and
that member release P1 already refuses any written base. Faithful token
extraction and the Rust-to-Lean correspondence are review premises (standing
constraint 28); the generated vector theorem binds the form table, which the
Rust test `parenthesised_write_readers_vectors_hold` runs through the three
amended readers.
-/

#print axioms QCore.ParenthesisedWriteReaders.the_adjacency_reading_misses_a_parenthesised_write
#print axioms QCore.ParenthesisedWriteReaders.the_amended_reading_is_exact
#print axioms QCore.ParenthesisedWriteReaders.the_adjacency_reading_sees_only_writes
#print axioms QCore.ParenthesisedWriteReaders.the_amended_reading_keeps_every_old_write
#print axioms QCore.ParenthesisedWriteReaders.the_amended_reader_admits_nothing_new
#print axioms QCore.ParenthesisedWriteReaders.an_unwritten_name_has_no_write
#print axioms QCore.ParenthesisedWriteReaders.the_amended_writes_are_the_writes
#print axioms QCore.ParenthesisedWriteReaders.a_derived_local_has_one_write
#print axioms QCore.ParenthesisedWriteReaders.the_old_derived_reading_missed_a_write
#print axioms QCore.ParenthesisedWriteReaders.the_old_unwritten_answer_was_unsound
#print axioms QCore.ParenthesisedWriteReaders.a_read_only_name_stays_unwritten
#print axioms QCore.ParenthesisedWriteReaders.p1_refuses_a_written_base
#print axioms QCore.ParenthesisedWriteReaders.p1_refuses_a_parenthesised_assignment
#print axioms QCore.ParenthesisedWriteReaders.p1_admits_its_shapes
#print axioms QCore.Vectors.ParenthesisedWriteReadersVectors.write_form_vectors_hold
