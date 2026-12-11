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

/-! CT08 case-bound proof leg (card `CTP-4`, route (b) — sequential range-wise
loan-overlap binding).

CT08's scenario is overlapping array ranges, expected "Reject or analyzer
potential/unknown" (Reject arm). In `CT08/case.qr`:
- `let store = bytes(6);` (index 0), writes at 1..6;
- `let head = borrow_utf8(store, 0, 2);` (index 7, last used at index 10);
- `let tail = borrow_utf8(store, 4, 6);` (index 8, last used at index 11);
- `store[1] = 88;` (index 9) — byte 1 lies inside `head`'s `[0, 2)` and outside
  `tail`'s `[4, 6)`, so `QCore.SlicePermissions.excludedStore` refuses it. -/
namespace QCore.Ct08OverlapWrite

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

def mixCt08 (loans : List Loan) (buffer : String) (writeAt byte : Nat) : Nat :=
  mixNats (loans.map encodeLoan ++ [mixStr buffer, writeAt, byte])

def ct08HeadLoan : Loan :=
  { buffer := "store", view := "head", from_ := 7, through := 10, range := ⟨0, 2⟩ }

def ct08TailLoan : Loan :=
  { buffer := "store", view := "tail", from_ := 8, through := 11, range := ⟨4, 6⟩ }

def ct08Loans : List Loan := [ct08HeadLoan, ct08TailLoan]

def ct08WriteAt : Nat := 9
def ct08WriteByte : Nat := 1

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct08_overlap_digest : mixCt08 ct08Loans "store" ct08WriteAt ct08WriteByte = 16591810545396600341 := by decide

/-- `head` and `tail` are disjoint ranges, and byte 1 is inside `head` and
outside `tail`: `disjoint_loans_partition_their_writes` decides both halves. -/
theorem ct08_loans_partition_byte_one :
    excludedStore [ct08HeadLoan] "store" ct08WriteAt ct08WriteByte = true ∧
      excludedStore [ct08TailLoan] "store" ct08WriteAt ct08WriteByte = false := by
  exact disjoint_loans_partition_their_writes ct08HeadLoan ct08TailLoan ct08WriteAt ct08WriteByte
    rfl (by decide) (by decide) (by decide) (by decide)

/-- In the combined loan list `[head, tail]`, writing byte 1 at index 9 is
refused. -/
theorem ct08_overlapping_write_is_refused :
    excludedStore ct08Loans "store" ct08WriteAt ct08WriteByte = true := by
  decide

/-- Boundary control (`disjoint.qr`): writing byte 2 (outside both `[0, 2)` and
`[4, 6)`) at index 9 is admitted, via `a_write_outside_both_loans_is_admitted`. -/
theorem ct08_disjoint_middle_write_is_admitted :
    excludedStore ct08Loans "store" ct08WriteAt 2 = false := by
  exact a_write_outside_both_loans_is_admitted ct08HeadLoan ct08TailLoan "store" ct08WriteAt 2
    (by decide) (by decide)

/-- Attribution control (`no_loan.qr`): writing byte 1 after both loans end
(index 12) is admitted. -/
theorem ct08_write_after_loans_is_admitted :
    excludedStore ct08Loans "store" 12 ct08WriteByte = false := by
  decide

end QCore.Ct08OverlapWrite
