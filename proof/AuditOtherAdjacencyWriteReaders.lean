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

import QCore.OtherAdjacencyWriteReaders
import QCore.Vectors.OtherAdjacencyWriteReadersVectors

/-! Audited Lean companion to card FQ75-OTHER-ADJACENCY-WRITE-READERS (gateway
rules 10o, 13y and 72 amended): rule 13y's rebinding check, rule 72's caller
roots, the loop-owner census's one member store and the group reader see every
write of the model, each amendment refuses only more, and a body that writes a
callback formal validates no invocation clause. Faithful token extraction and
the Rust-to-Lean correspondence are review premises (standing constraint 28);
the generated vector theorems bind the form tables.
-/

#print axioms QCore.OtherAdjacencyWriteReaders.the_old_check_missed_writes
#print axioms QCore.OtherAdjacencyWriteReaders.the_amended_check_is_exact
#print axioms QCore.OtherAdjacencyWriteReaders.the_amended_check_sees_every_write
#print axioms QCore.OtherAdjacencyWriteReaders.the_amended_check_does_not_misread_comparison
#print axioms QCore.OtherAdjacencyWriteReaders.an_unrebound_formal_has_no_write
#print axioms QCore.OtherAdjacencyWriteReaders.a_written_callback_validates_nothing
#print axioms QCore.OtherAdjacencyWriteReaders.the_old_root_hid_a_write
#print axioms QCore.OtherAdjacencyWriteReaders.the_amended_root_admits_nothing_new
#print axioms QCore.OtherAdjacencyWriteReaders.a_derived_root_is_written_from_roots_only
#print axioms QCore.OtherAdjacencyWriteReaders.the_group_reading_is_exact
#print axioms QCore.OtherAdjacencyWriteReaders.the_group_reading_does_not_misread_reads
#print axioms QCore.OtherAdjacencyWriteReaders.every_group_write_is_seen
#print axioms QCore.OtherAdjacencyWriteReaders.the_old_group_reading_missed_a_statement
#print axioms QCore.OtherAdjacencyWriteReaders.the_member_reading_is_exact
#print axioms QCore.OtherAdjacencyWriteReaders.the_old_line_hid_a_write
#print axioms QCore.OtherAdjacencyWriteReaders.the_amended_line_admits_nothing_new
#print axioms QCore.OtherAdjacencyWriteReaders.an_admitted_line_has_one_write
#print axioms QCore.OtherAdjacencyWriteReaders.a_store_beside_reads_is_admitted
#print axioms QCore.Vectors.OtherAdjacencyWriteReadersVectors.rebound_form_vectors_hold
#print axioms QCore.Vectors.OtherAdjacencyWriteReadersVectors.group_operand_vectors_hold
#print axioms QCore.Vectors.OtherAdjacencyWriteReadersVectors.strict_group_operand_vectors_hold
#print axioms QCore.Vectors.OtherAdjacencyWriteReadersVectors.member_form_vectors_hold
