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

import QCore.Vectors.AxisDeclarationCasesVectors

namespace QCore.AxisDeclarationCoverage

open QCore.SourceValidation QCore.AxisDeclarationCases
open QCore.Vectors.AxisDeclarationCasesVectors

/-! Card `AXIS-DECLARATION-VECTORS` (row R05): the rows of
`axis_declaration_cases.vectors.json` are the whole family `cases 4`, so the
file decides `collectErrors` on every list of at most four declarations. -/

/-- The tables of the vector file, in file order. -/
def tables : List (List (List Shape × List CodedError)) :=
  [upToTwoVectors, three0Vectors, three1Vectors, three2Vectors, four0Vectors, four1Vectors,
  four2Vectors, four3Vectors, four4Vectors, four5Vectors, four6Vectors, four7Vectors,
  four8Vectors, four9Vectors, four10Vectors, four11Vectors, four12Vectors, four13Vectors,
  four14Vectors, four15Vectors, four16Vectors, four17Vectors, four18Vectors, four19Vectors,
  four20Vectors, four21Vectors, four22Vectors, four23Vectors, four24Vectors, four25Vectors,
  four26Vectors, four27Vectors, four28Vectors, four29Vectors, four30Vectors]

def rows : List (List Shape × List CodedError) := tables.flatten

/-- The file has every case, in the order of `cases`. -/
theorem rows_are_the_cases : rows.map Prod.fst = cases 4 := by decide +kernel

theorem rows_count : rows.length = 2122 := by decide +kernel

/-- Each row's expected value is what `collectErrors` gives on its coded list. -/
theorem rows_hold : ∀ row ∈ rows, errorsOf row.1 = row.2 := by
  have all : tables.all (fun table => table.all (fun row => errorsOf row.1 == row.2)) = true := by
    simp only [tables, List.all_cons, List.all_nil, Bool.and_true, Bool.and_eq_true]
    exact ⟨up_to_two_vectors_hold, three_0_vectors_hold, three_1_vectors_hold,
      three_2_vectors_hold, four_0_vectors_hold, four_1_vectors_hold, four_2_vectors_hold,
      four_3_vectors_hold, four_4_vectors_hold, four_5_vectors_hold, four_6_vectors_hold,
      four_7_vectors_hold, four_8_vectors_hold, four_9_vectors_hold, four_10_vectors_hold,
      four_11_vectors_hold, four_12_vectors_hold, four_13_vectors_hold,
      four_14_vectors_hold, four_15_vectors_hold, four_16_vectors_hold,
      four_17_vectors_hold, four_18_vectors_hold, four_19_vectors_hold,
      four_20_vectors_hold, four_21_vectors_hold, four_22_vectors_hold,
      four_23_vectors_hold, four_24_vectors_hold, four_25_vectors_hold,
      four_26_vectors_hold, four_27_vectors_hold, four_28_vectors_hold,
      four_29_vectors_hold, four_30_vectors_hold⟩
  intro row member
  obtain ⟨table, inTables, inTable⟩ := List.mem_flatten.mp member
  exact eq_of_beq (List.all_eq_true.mp (List.all_eq_true.mp all table inTables) row inTable)

/-- The errors of every list of at most four declarations, whatever its names,
are the expected value of one row of the vector file with the names put back. -/
theorem every_short_list_is_a_row (decls : List Decl) (short : decls.length ≤ 4) :
    ∃ row ∈ rows, ∃ dims axes : List String,
      decls.map blank = row.1.map (place (lookup dims) (lookup axes)) ∧
      collectErrors decls = row.2.map (placeError (lookup dims) (lookup axes)) := by
  obtain ⟨shapes, member, dims, axes, placed, errors⟩ := every_short_list_is_a_case decls short
  rw [← rows_are_the_cases] at member
  obtain ⟨row, inRows, rfl⟩ := List.mem_map.mp member
  exact ⟨row, inRows, dims, axes, placed, by rw [errors, rows_hold row inRows]⟩

end QCore.AxisDeclarationCoverage
