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

/-! CT06 case-bound proof leg (card `CTP-4`, route (b) — sequential loan-window
binding).

CT06's scenario is "Same pointer copied into differently named variables",
expected "Still same permission identity". In `CT06/case.qr`:
- `let store = bytes(2);` (index 0), writes at 1..2;
- `let view = borrow_utf8(store);` (index 3, last used at index 5);
- `let same = view[0:2];` (index 5, last used at index 7) — a slice copy of the
  same bytes under a second name;
- `drop store;` (index 6) — refused because `same` still holds a live loan over
  `store`, even though `view`'s own window ended at index 5.

This module pins the exact loan records and release index derived from
`CT06/case.qr`, proves that the alias copy `same` blocks the release via
`QCore.SlicePermissions.a_release_is_refused_for_any_live_loan` while `view`
alone would already allow it, and proves the two non-vacuity controls (removing
the copy; moving the release past `same`'s last read). -/
namespace QCore.Ct06AliasIdentity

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

def mixCt06 (loans : List Loan) (buffer : String) (releaseAt : Nat) : Nat :=
  mixNats (loans.map encodeLoan ++ [mixStr buffer, releaseAt])

/-- `let view = borrow_utf8(store);` at index 3, last used at index 5. -/
def ct06ViewLoan : Loan :=
  { buffer := "store", view := "view", from_ := 3, through := 5, range := ⟨0, 2⟩ }

/-- `let same = view[0:2];` at index 5, last used at index 7. -/
def ct06AliasLoan : Loan :=
  { buffer := "store", view := "same", from_ := 5, through := 7, range := ⟨0, 2⟩ }

def ct06Loans : List Loan := [ct06ViewLoan, ct06AliasLoan]

/-- `drop store;` at index 6. -/
def ct06ReleaseAt : Nat := 6

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct06_loan_digest : mixCt06 ct06Loans "store" ct06ReleaseAt = 9374005684968226711 := by decide

/-- The alias copy `same` alone blocks `drop store;` at index 6, by the general
release-exclusion theorem of `QCore.SlicePermissions`. -/
theorem ct06_alias_alone_blocks_release :
    excludedRelease [ct06AliasLoan] "store" ct06ReleaseAt = true := by
  exact a_release_is_refused_for_any_live_loan ct06AliasLoan ct06ReleaseAt (by decide) (by decide)

/-- In the full loan list `[view, same]`, `drop store;` at index 6 is refused. -/
theorem ct06_alias_copy_blocks_release :
    excludedRelease ct06Loans "store" ct06ReleaseAt = true := by
  decide

/-- Attribution control (`no_copy.qr`): without `same`, `view`'s window `[3, 5]`
has already closed before index 6, so the release is admitted. -/
theorem ct06_original_view_alone_is_already_ended :
    excludedRelease [ct06ViewLoan] "store" ct06ReleaseAt = false := by
  decide

/-- Boundary control (`copy_read_first.qr`): moving `drop store;` past `same`'s
last read (index 8) admits the release even with both loans present. -/
theorem ct06_release_after_alias_last_read_is_admitted :
    excludedRelease ct06Loans "store" 8 = false := by
  decide

/-- Unrelated-buffer control: the loans constrain only `"store"`. -/
theorem ct06_other_buffer_release_is_admitted :
    excludedRelease ct06Loans "other" ct06ReleaseAt = false := by
  decide

end QCore.Ct06AliasIdentity
