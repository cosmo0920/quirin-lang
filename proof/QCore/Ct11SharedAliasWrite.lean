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

import QCore.SlicePermissions

/-! CT11 case-bound proof leg (card `CTP-4`, route (b) — sequential whole-extent
shared-alias exclusion binding).

CT11's scenario is "Full permission reconstructed while local shared aliases
survive", expected "Reject". In `CT11/case.qr`:
- `let store = bytes(2);` (index 0), writes at 1..2;
- `let view = borrow_utf8(store);` (index 3, whole extent `[0, 2)`, last used
  at index 5);
- `store[0] = 106;` (index 4) — asks for exclusive write authority over byte 0
  while the local shared alias `view` is live, and is refused by both
  `QCore.SlicePermissions.excludedStore` and `QCore.StringConcat.excluded`. -/
namespace QCore.Ct11SharedAliasWrite

open QCore.SlicePermissions

def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003
def digestMod : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * digestMul + x + 1) % digestMod) digestSeed

def mixStr (s : String) : Nat :=
  mixNats (s.toList.map Char.toNat)

def encodeLoan (loan : Loan) : Nat :=
  mixNats [mixStr loan.buffer, mixStr loan.view, loan.from_, loan.through,
    loan.range.low, loan.range.high]

def mixCt11 (loans : List Loan) (buffer : String) (writeAt byte : Nat) : Nat :=
  mixNats (loans.map encodeLoan ++ [mixStr buffer, writeAt, byte])

def ct11Loan : Loan :=
  { buffer := "store", view := "view", from_ := 3, through := 5, range := wholeRange 2 }

def ct11WriteAt : Nat := 4
def ct11WriteByte : Nat := 0

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct11_alias_write_digest : mixCt11 [ct11Loan] "store" ct11WriteAt ct11WriteByte = 4479618397913269662 := by decide

/-- Writing byte 0 at index 4 while `view` borrows `[0, 2)` across `[3, 5]` is
refused, via `QCore.SlicePermissions.a_write_inside_a_live_loan_is_refused`. -/
theorem ct11_write_while_shared_alias_lives_is_refused :
    excludedStore [ct11Loan] "store" ct11WriteAt ct11WriteByte = true := by
  exact a_write_inside_a_live_loan_is_refused ct11Loan ct11WriteAt ct11WriteByte
    (by decide) (by decide) (by decide)

/-- The range-wise decision on CT11's whole-extent loan agrees with the shipped
whole-buffer rule `QCore.StringConcat.excluded`. -/
theorem ct11_agrees_with_shipped_whole_extent_rule :
    excludedStore [ct11Loan] "store" ct11WriteAt ct11WriteByte
      = QCore.StringConcat.excluded [ct11Loan.toBorrow] "store" ct11WriteAt := by
  exact the_whole_extent_decision_is_the_shipped_one "store" "view" 3 5 2 ct11WriteAt
    ct11WriteByte (by decide)

/-- Control (`write_before_alias.qr`): placing the identical write before `view`
exists (index 2) is admitted. -/
theorem ct11_write_before_alias_is_admitted :
    excludedStore [ct11Loan] "store" 2 ct11WriteByte = false := by
  decide

/-- Control (`write_after_alias.qr`): placing the identical write after `view`'s
last read (index 6) is admitted, via `a_write_after_the_window_is_admitted`. -/
theorem ct11_write_after_alias_is_admitted :
    excludedStore [ct11Loan] "store" 6 ct11WriteByte = false := by
  exact a_write_after_the_window_is_admitted ct11Loan 6 ct11WriteByte (by decide)

/-- Unrelated-buffer control: the alias constrains only `"store"`. -/
theorem ct11_write_other_buffer_is_admitted :
    excludedStore [ct11Loan] "other" ct11WriteAt ct11WriteByte = false := by
  exact a_loan_constrains_only_its_own_buffer ct11Loan "other" ct11WriteAt ct11WriteByte
    (by decide)

end QCore.Ct11SharedAliasWrite
