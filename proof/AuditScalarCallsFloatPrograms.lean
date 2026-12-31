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

import QCore.ScalarCallsFloatPrograms
import QCore.Vectors.ScalarCallsFloatProgramsVectors

-- Card SCALAR-CALLS-TYPE-SOUNDNESS, fourth slice: float literals and their `hex` text,
-- the operations of the widened scalar types, and the decision that compares a NaN as a
-- NaN. The Rust checker and evaluator are bound to them by the decision vectors only.

#print axioms QCore.FloatText.takeDigits_spelled
#print axioms QCore.FloatText.readExponent_spelled
#print axioms QCore.FloatText.readLiteral_spelled
#print axioms QCore.FloatText.Literal.den_pos
#print axioms QCore.FloatText.literalBits_ok
#print axioms QCore.FloatText.literalBits_nearest
#print axioms QCore.FloatText.literalBits_overflows_iff
#print axioms QCore.FloatText.roundUnb_zero_iff
#print axioms QCore.FloatText.literalBits_underflows_iff
#print axioms QCore.FloatText.trimmed_spec
#print axioms QCore.FloatText.trimmed_last
#print axioms QCore.FloatText.number_zeros
#print axioms QCore.FloatText.hexFraction_value
#print axioms QCore.FloatText.hexText_value
#print axioms QCore.FloatText.hexText_exponent
#print axioms QCore.FloatText.hexText_congr
#print axioms QCore.FloatText.hexText_examples
#print axioms QCore.FloatText.literal_examples
#print axioms QCore.ScalarCallsFloats.kind_float
#print axioms QCore.ScalarCallsFloats.kind_exact
#print axioms QCore.ScalarCallsFloats.ownRange_some
#print axioms QCore.ScalarCallsFloats.fits_exact
#print axioms QCore.ScalarCallsFloats.fits_float
#print axioms QCore.ScalarCallsFloats.fits_pattern
#print axioms QCore.ScalarCallsFloats.round_valid
#print axioms QCore.ScalarCallsFloats.zero_rep
#print axioms QCore.ScalarCallsFloats.arith_valid
#print axioms QCore.ScalarCallsFloats.convert_valid
#print axioms QCore.ScalarCallsFloats.arith_fits
#print axioms QCore.ScalarCallsFloats.negate_fits
#print axioms QCore.ScalarCallsFloats.convert_fits
#print axioms QCore.ScalarCallsFloats.arith_fault
#print axioms QCore.ScalarCallsFloats.negate_fault
#print axioms QCore.ScalarCallsFloats.convert_fault
#print axioms QCore.ScalarCallsFloats.floats_never_fault
#print axioms QCore.ScalarCallsFloats.compare_total
#print axioms QCore.ScalarCallsFloats.render_total
#print axioms QCore.ScalarCallsFloats.render_fits
#print axioms QCore.ScalarCallsFloats.sameValue_decode
#print axioms QCore.ScalarCallsFloats.nan_is_not_observed
#print axioms QCore.ScalarCallsFloatPrograms.observeFloats_never_stuck
#print axioms QCore.ScalarCallsFloatPrograms.canonical_eq_iff
#print axioms QCore.ScalarCallsFloatPrograms.check_is_a_restriction
#print axioms QCore.ScalarCallsFloatPrograms.accepted_is_admitted
#print axioms QCore.ScalarCallsFloatPrograms.floats_run
#print axioms QCore.ScalarCallsFloatPrograms.dec_lines_are_decided
#print axioms QCore.ScalarCallsFloatPrograms.defective_floats_are_refused
#print axioms QCore.ScalarCallsFloatPrograms.a_forbidden_comparison_gets_stuck

#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.literals_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.literals_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.literals_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.literals_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.literals_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.literals_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.texts_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.texts_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.texts_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.texts_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.operations_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.comparisons_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.comparisons_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.comparisons_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.comparisons_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.comparisons_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.comparisons_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.conversions_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.effects_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.effects_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.effects_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.effects_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.named_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.named_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.named_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.named_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.named_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.named_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.random_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.edited_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.admissions_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFloatProgramsVectors.admissions_vectors_count
