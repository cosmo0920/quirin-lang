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

import QCore.AxisDeclarationCases
import QCore.AxisDeclarationCoverage
import QCore.Vectors.AxisDeclarationCasesVectors

-- Card AXIS-DECLARATION-VECTORS (row R05).
#print axioms QCore.AxisDeclarationCases.dimIndex_dimName
#print axioms QCore.AxisDeclarationCases.axisIndex_axisName
#print axioms QCore.AxisDeclarationCases.mem_map_iff_of_injectiveOn
#print axioms QCore.AxisDeclarationCases.dimensionErrors_rename
#print axioms QCore.AxisDeclarationCases.axisErrors_rename
#print axioms QCore.AxisDeclarationCases.dimensionNames_rename
#print axioms QCore.AxisDeclarationCases.collectErrors_rename
#print axioms QCore.AxisDeclarationCases.collectErrors_blank
#print axioms QCore.AxisDeclarationCases.use_length
#print axioms QCore.AxisDeclarationCases.use_nodup
#print axioms QCore.AxisDeclarationCases.use_prefix
#print axioms QCore.AxisDeclarationCases.use_getElem?
#print axioms QCore.AxisDeclarationCases.shapeOf_mem
#print axioms QCore.AxisDeclarationCases.lookup_of_prefix
#print axioms QCore.AxisDeclarationCases.useDims_prefix
#print axioms QCore.AxisDeclarationCases.useAxes_prefix
#print axioms QCore.AxisDeclarationCases.foldl_prefix
#print axioms QCore.AxisDeclarationCases.blank_eq_place
#print axioms QCore.AxisDeclarationCases.useDims_facts
#print axioms QCore.AxisDeclarationCases.useAxes_facts
#print axioms QCore.AxisDeclarationCases.shapeOf_below
#print axioms QCore.AxisDeclarationCases.lookup_injective
#print axioms QCore.AxisDeclarationCases.collectErrors_place
#print axioms QCore.AxisDeclarationCases.every_short_list_is_a_case
#print axioms QCore.AxisDeclarationCoverage.rows_are_the_cases
#print axioms QCore.AxisDeclarationCoverage.rows_count
#print axioms QCore.AxisDeclarationCoverage.rows_hold
#print axioms QCore.AxisDeclarationCoverage.every_short_list_is_a_row

#print axioms QCore.Vectors.AxisDeclarationCasesVectors.up_to_two_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.up_to_two_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.three_0_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.three_0_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.three_1_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.three_1_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.three_2_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.three_2_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_0_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_0_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_1_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_1_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_2_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_2_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_3_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_3_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_4_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_4_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_5_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_5_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_6_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_6_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_7_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_7_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_8_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_8_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_9_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_9_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_10_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_10_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_11_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_11_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_12_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_12_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_13_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_13_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_14_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_14_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_15_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_15_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_16_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_16_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_17_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_17_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_18_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_18_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_19_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_19_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_20_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_20_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_21_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_21_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_22_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_22_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_23_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_23_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_24_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_24_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_25_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_25_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_26_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_26_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_27_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_27_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_28_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_28_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_29_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_29_vectors_count
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_30_vectors_hold
#print axioms QCore.Vectors.AxisDeclarationCasesVectors.four_30_vectors_count
