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

import QCore.NullConditional

/-! Audited companion to OTEL-PROTO-NULL-CONDITIONAL-READING (gateway rule 93). -/

#print axioms QCore.NullConditional.join_sound
#print axioms QCore.NullConditional.writeVariable_sound
#print axioms QCore.NullConditional.writeMemory_sound
#print axioms QCore.NullConditional.forgetProtocol_sound
#print axioms QCore.NullConditional.unmarked_reads_nothing
#print axioms QCore.NullConditional.element_reading_sound
#print axioms QCore.NullConditional.array_base_sound
#print axioms QCore.NullConditional.singular_reading_sound
#print axioms QCore.NullConditional.repeated_reading_sound
#print axioms QCore.NullConditional.selected_reading_sound
#print axioms QCore.NullConditional.string_reading_sound
#print axioms QCore.NullConditional.selected_string_reading_sound
#print axioms QCore.NullConditional.bytes_reading_sound
#print axioms QCore.NullConditional.selected_bytes_reading_sound
#print axioms QCore.NullConditional.bytes_data_reading_sound
#print axioms QCore.NullConditional.bytes_data_requires_positive_len
#print axioms QCore.NullConditional.discharged_sound
#print axioms QCore.NullConditional.converted_index_nonnegative
#print axioms QCore.NullConditional.formula_ncr_element_nonnull
#print axioms QCore.NullConditional.formula_ncr_array_nonnull
#print axioms QCore.NullConditional.formula_ncr_singular_marked
#print axioms QCore.NullConditional.formula_ncr_present_nonnull
#print axioms QCore.NullConditional.formula_ncr_repeated_array_marked
#print axioms QCore.NullConditional.formula_ncr_selected_nonnull
#print axioms QCore.NullConditional.formula_ncr_unmarked_reads_nothing
#print axioms QCore.NullConditional.formula_ncr_write_forgets
#print axioms QCore.NullConditional.formula_ncr_memory_write_keeps
#print axioms QCore.NullConditional.formula_ncr_protocol_write_keeps
#print axioms QCore.NullConditional.formula_ncr_head_needs_both
#print axioms QCore.NullConditional.formula_ncr_undischarged_not_relied_on
#print axioms QCore.NullConditional.formula_ncr_discharge_marks_entry
#print axioms QCore.NullConditional.the_tables_are_counted
#print axioms QCore.NullConditional.member_vectors_hold
#print axioms QCore.NullConditional.bytes_data_vectors_hold
#print axioms QCore.NullConditional.element_vectors_hold
#print axioms QCore.NullConditional.discharge_vectors_hold
