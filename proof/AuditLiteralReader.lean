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

import QCore.LiteralReader
import QCore.LiteralRendering
import QCore.Vectors.LiteralReaderVectors
import QCore.Vectors.LiteralRenderingVectors

-- Cards LITERAL-READER-THEOREM and INTEGER-LITERAL-EXTREMA (row R07): decimal integer literals as text, at
-- every fixed-width integer type and at isize/usize for recorded widths 32 and
-- 64, and the C constants they are rendered to. Theorems about Lean definitions;
-- Rust is compared with them on the two vector files, not proved equal.

#print axioms QCore.LiteralReader.fold_is_place_value
#print axioms QCore.LiteralReader.fold_grows
#print axioms QCore.LiteralReader.accumulate_iff
#print axioms QCore.LiteralReader.magnitude_iff
#print axioms QCore.LiteralReader.minus_is_no_digit
#print axioms QCore.LiteralReader.carrier_read_iff
#print axioms QCore.LiteralReader.read_iff
#print axioms QCore.LiteralReader.covered_read_iff
#print axioms QCore.LiteralReader.covered_refusal_iff
#print axioms QCore.LiteralReader.covering_carriers_agree
#print axioms QCore.LiteralReader.denotes_unique
#print axioms QCore.LiteralReader.digit_char_value
#print axioms QCore.LiteralReader.digit_values_append
#print axioms QCore.LiteralReader.fold_append
#print axioms QCore.LiteralReader.place_value_append
#print axioms QCore.LiteralReader.spell_digits_value
#print axioms QCore.LiteralReader.spell_denotes
#print axioms QCore.LiteralReader.spelled_number_is_read_iff
#print axioms QCore.LiteralReader.spelled_number_is_refused_iff
#print axioms QCore.LiteralReader.extrema_are_read_and_one_past_refused
#print axioms QCore.LiteralReader.wide_covers_every_type
#print axioms QCore.LiteralReader.every_reader_covers_i32
#print axioms QCore.LiteralReader.wide_reader_is_the_range_rule
#print axioms QCore.LiteralReader.i32_readers_are_the_range_rule
#print axioms QCore.LiteralReader.wide_reader_extrema
#print axioms QCore.LiteralReader.extern_argument_is_the_range_rule
#print axioms QCore.LiteralReader.extern_argument_is_the_wide_reader
#print axioms QCore.LiteralReader.extern_argument_extrema
#print axioms QCore.LiteralReader.extern_argument_without_target
#print axioms QCore.LiteralReader.extern_argument_without_target_is_every_target
#print axioms QCore.LiteralReader.extern_argument_without_target_is_the_32_bit_rule
#print axioms QCore.LiteralReader.no_target_no_literal

#print axioms QCore.LiteralRendering.typed_of_fits
#print axioms QCore.LiteralRendering.constant_of_spelling
#print axioms QCore.LiteralRendering.fixed_range_bounds
#print axioms QCore.LiteralRendering.scalar_literal_denotes
#print axioms QCore.LiteralRendering.bool_literal_denotes
#print axioms QCore.LiteralRendering.small_constant
#print axioms QCore.LiteralRendering.negated_constant
#print axioms QCore.LiteralRendering.i32_bounds
#print axioms QCore.LiteralRendering.source_i32_denotes
#print axioms QCore.LiteralRendering.task_i32_denotes
#print axioms QCore.LiteralRendering.plain_i32_denotes
#print axioms QCore.LiteralRendering.plain_i32_minimum_has_no_reading
#print axioms QCore.LiteralRendering.shared_i32_denotes
#print axioms QCore.LiteralRendering.shared_i32_keeps_its_text
#print axioms QCore.LiteralRendering.calls_i32_denotes
#print axioms QCore.LiteralRendering.constant_past_type
#print axioms QCore.LiteralRendering.decimal_reading
#print axioms QCore.LiteralRendering.bare_denotes
#print axioms QCore.LiteralRendering.bare_i64_minimum_has_no_reading
#print axioms QCore.LiteralRendering.extern_argument_denotes
#print axioms QCore.LiteralRendering.extern_argument_at_its_parameter
#print axioms QCore.LiteralRendering.extern_argument_keeps_its_text
#print axioms QCore.LiteralRendering.read_extern_argument_is_rendered
#print axioms QCore.LiteralRendering.read_literal_is_rendered

#print axioms QCore.Vectors.LiteralReaderVectors.i8_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i8_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i8_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i8_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i16_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i16_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i16_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i16_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i32_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i32_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i32_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i32_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i64_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i64_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.i64_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.i64_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.isize_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.isize_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.isize_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.isize_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u8_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u8_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u8_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u8_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u16_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u16_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u16_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u16_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u32_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u32_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u32_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u32_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u64_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u64_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.u64_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.u64_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.usize_w32_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.usize_w32_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.usize_w64_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.usize_w64_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.extern_argument_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.extern_argument_vectors_count
#print axioms QCore.Vectors.LiteralReaderVectors.malformed_vectors_hold
#print axioms QCore.Vectors.LiteralReaderVectors.malformed_vectors_count

#print axioms QCore.Vectors.LiteralRenderingVectors.text_scalar_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_scalar_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.text_sourceI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_sourceI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.text_taskI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_taskI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.text_callsI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_callsI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.text_sharedI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_sharedI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.text_bare_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_bare_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_scalar_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_scalar_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_sourceI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_sourceI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_taskI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_taskI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_callsI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_callsI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_sharedI32_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_sharedI32_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_bare_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_bare_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.text_externArgument_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.text_externArgument_vectors_count
#print axioms QCore.Vectors.LiteralRenderingVectors.value_externArgument_vectors_hold
#print axioms QCore.Vectors.LiteralRenderingVectors.value_externArgument_vectors_count
