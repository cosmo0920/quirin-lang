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

import QCore.DerivedBaseReading

/-! Audited companion to DERIVED-BASE-CAST-READING: derived-result bases through casts and member addresses (gateway rule 12y amended). -/

#print axioms QCore.DerivedBaseReading.the_old_readings_are_unchanged
#print axioms QCore.DerivedBaseReading.a_member_address_reads_only_for_a_borrow
#print axioms QCore.DerivedBaseReading.a_member_address_keeps_its_root
#print axioms QCore.DerivedBaseReading.a_member_address_borrow_stays_borrowed
#print axioms QCore.DerivedBaseReading.a_cast_reads_its_place
#print axioms QCore.DerivedBaseReading.a_cast_is_read_lexically_only_for_a_borrow
#print axioms QCore.DerivedBaseReading.an_unresolved_base_stays_refused
#print axioms QCore.DerivedBaseReading.a_member_store_ends_the_borrow
#print axioms QCore.DerivedBaseReading.base_reading_vectors_hold
#print axioms QCore.DerivedBaseReading.every_vector_was_unmodeled
