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

import QCore.ScalarCallsPrinting
import QCore.Vectors.ScalarCallsPrintingVectors

-- Card SCALAR-CALLS-TYPE-SOUNDNESS, third slice: the text of a value, and the
-- decision that compares an outcome and its output. The Rust checker and
-- evaluator are bound to them by the decision vectors only.

#print axioms QCore.ScalarCallsOutput.number_append
#print axioms QCore.ScalarCallsOutput.decimal_number
#print axioms QCore.ScalarCallsOutput.decimal_digits
#print axioms QCore.ScalarCallsOutput.hexadecimal_number
#print axioms QCore.ScalarCallsOutput.hexadecimal_length
#print axioms QCore.ScalarCallsOutput.hexDigits_total
#print axioms QCore.ScalarCallsOutput.render_total
#print axioms QCore.ScalarCallsOutput.render_fits
#print axioms QCore.ScalarCallsOutput.range_small
#print axioms QCore.ScalarCallsOutput.render_dec_value
#print axioms QCore.ScalarCallsOutput.pattern_spec
#print axioms QCore.ScalarCallsOutput.render_hex_value
#print axioms QCore.ScalarCallsOutput.render_examples
#print axioms QCore.ScalarCallsPrinting.observe_never_stuck
#print axioms QCore.ScalarCallsPrinting.written_quiet
#print axioms QCore.ScalarCallsPrinting.observe_silent
#print axioms QCore.ScalarCallsPrinting.output_is_ordered_and_kept
#print axioms QCore.ScalarCallsPrinting.a_fault_loses_the_output
#print axioms QCore.ScalarCallsPrinting.a_forbidden_print_gets_stuck
#print axioms QCore.ScalarCallsPrinting.an_unprintable_value_gets_stuck
#print axioms QCore.ScalarCallsPrinting.defective_prints_are_refused

#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.texts_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.rows_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.rows_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.rows_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.rows_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.rows_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.rows_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.numbers_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.numbers_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.named_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.named_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.named_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.named_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.random_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsPrintingVectors.edited_5_vectors_count
