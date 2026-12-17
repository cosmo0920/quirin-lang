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


import QCore.PublicationNestedStoreReader
import QCore.Vectors.PublicationNestedStoreReaderVectors

/-! Audited Lean companion to card FQ-78 (follow-up
W47-PUBLICATION-NESTED-STORE-READER, gateway rule 10 amended).

The continued-access publication reader (`publication::indirect_publications`)
keeps its statement reading and reads every continued-access store of the body
through rule 10o's token reader (`lexical_nested_assignment::member_stores`),
refusing (not admitting) a base it cannot model when its spelling names a
destination. The model proves the amended reading keeps every statement
record, the statement reading missed a nested or parenthesised store, a modeled
base is read exactly when it outlives the call, an unmodeled base naming a
destination is refused, and every record still never certifies while it
withdraws a published identity's leak claim. Faithful token extraction and the
Rust-to-Lean correspondence are review premises (standing constraint 28); the
generated vector theorem binds the shape table, which the Rust test
`publication_nested_store_reader_vectors_hold` drives through
`indirect_publications`.
-/

#print axioms QCore.PublicationNestedStoreReader.the_amended_reading_keeps_every_statement_record
#print axioms QCore.PublicationNestedStoreReader.the_nested_reading_covers_the_statement_reading
#print axioms QCore.PublicationNestedStoreReader.the_statement_reading_misses_a_nested_store
#print axioms QCore.PublicationNestedStoreReader.the_statement_reading_misses_a_parenthesised_base
#print axioms QCore.PublicationNestedStoreReader.a_modeled_base_is_read_exactly_when_it_outlives
#print axioms QCore.PublicationNestedStoreReader.an_unmodeled_base_naming_a_destination_is_refused
#print axioms QCore.PublicationNestedStoreReader.the_place_read_outlives_the_call
#print axioms QCore.PublicationNestedStoreReader.an_unmodeled_base_naming_no_destination_is_not_read
#print axioms QCore.PublicationNestedStoreReader.the_nested_record_never_certifies
#print axioms QCore.PublicationNestedStoreReader.a_read_store_withdraws_a_published_leak
#print axioms QCore.PublicationNestedStoreReader.merged_records_keep_every_source
#print axioms QCore.PublicationNestedStoreReader.the_amended_reader_both_reads_and_declines
#print axioms QCore.Vectors.PublicationNestedStoreReaderVectors.nested_store_read_vectors_hold
#print axioms QCore.Vectors.PublicationNestedStoreReaderVectors.nested_store_read_vectors_count
