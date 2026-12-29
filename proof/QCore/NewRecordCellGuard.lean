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

import QCore.DescriptorCellProtocol

/-!
# New record cell guard (card NEW-RECORD-CELL-GUARD-NOT-CHECKED, gateway rule 38c)

Model of `Protocol::zero_is_dead`, `Fact::new_record`, and
`Fact::reset_after_fill` in
`crates/gateway-rules/rule-38-descriptor-cells/src/protocol.rs`.

A record with a declared cell protocol born in a body from raw (untyped) memory
(`malloc`, `calloc`, etc.) starts touched (`touched = true`), so it cannot
leave the body (by return or call) unless a dead (or live) guard is established
on every path:

* **Unzeroed raw memory never holds** (`unzeroed_new_record_never_holds`).
* **Zeroed memory (`calloc`) establishes a dead guard iff `zeroIsDead` holds**:
  `!= -1` says live at `0`, so zeroed memory never holds
  (`zeroed_notMinusOne_never_holds`); `== 1` says dead at `0`
  (`zeroed_equalOne_holds`); `> 0` holds iff `0` lies in the absent set
  (`zeroed_positive_holds_iff_zero_in_absent`).
* **An untyped fill (`memset(t, 1, sizeof(*t))`) resets the guard** even over
  zeroed memory, so leaving the body refuses (`new_record_filled_never_holds`).
* **A dead store establishes the guard** (`new_record_dead_store_holds`), while
  a live store breaks it (`new_record_live_store_breaks`).
* **Partial initialization on one path refuses at the join**
  (`new_record_partial_init_join_never_holds`).
* **A guard test on a new record never introduces phantom caller identities**
  (`new_record_test_does_not_introduce`), and a new record holds no live cell
  so freeing it inside the body is admitted (`new_record_holds_no_live_cell`).
-/

namespace QCore.NewRecordCellGuard

open QCore.DescriptorCells
open QCore.DescriptorCellProtocol

/-- Rust `Protocol::zero_is_dead`: whether all-bits-zero leaves the guard dead.
`zeroInAbsent` records whether `0 ∈ protocol.absent()` for a sentinel guard. -/
def zeroIsDead (g : Guard) (zeroInAbsent : Bool) : Bool :=
  !saysLive g 0 && (g == .equalOne || zeroInAbsent)

/-- Rust `Fact::new_record`: initial fact of a record born from raw memory. -/
def newRecord (g : Guard) (zeroInAbsent zeroed : Bool) : Fact :=
  { guard := if zeroed && zeroIsDead g zeroInAbsent then some .dead else none
    touched := true
    entry := empty }

/-- Rust `Fact::reset_after_fill`: an untyped fill leaves the guard unset. -/
def resetAfterFill (f : Fact) : Fact :=
  { f with guard := none, touched := true }

private theorem allLive_empty (f : Fact) (he : f.entry = empty) :
    allLive f empty = false := by
  simp [allLive, liveId, status, empty, he]

private theorem noneLive_empty (f : Fact) (he : f.entry = empty) :
    noneLive f empty = true := by
  simp [noneLive, cells, status, empty, notLive, he]

/-- **Unzeroed raw memory (`malloc`) never holds its protocol when leaving.** -/
theorem unzeroed_new_record_never_holds (g : Guard) (zeroInAbsent : Bool) :
    holds g (newRecord g zeroInAbsent false) empty = false := by
  rw [holds, allLive_empty _ rfl]
  simp [newRecord]

/-- **Zeroed memory (`calloc`) never holds for a `!= -1` sentinel guard**
because `0 != -1` says live over empty cells. -/
theorem zeroed_notMinusOne_never_holds (zeroInAbsent : Bool) :
    holds .notMinusOne (newRecord .notMinusOne zeroInAbsent true) empty = false := by
  rw [holds, allLive_empty _ rfl]
  simp [newRecord, zeroIsDead, saysLive]

/-- **Zeroed memory (`calloc`) holds for a `== 1` flag guard.** -/
theorem zeroed_equalOne_holds (zeroInAbsent : Bool) :
    holds .equalOne (newRecord .equalOne zeroInAbsent true) empty = true := by
  rw [holds, noneLive_empty _ rfl]
  simp [newRecord, zeroIsDead, saysLive]

/-- **Zeroed memory (`calloc`) holds for a `> 0` sentinel iff `0` is in the
absent set.** -/
theorem zeroed_positive_holds_iff_zero_in_absent (zeroInAbsent : Bool) :
    holds .positive (newRecord .positive zeroInAbsent true) empty = zeroInAbsent := by
  rw [holds, allLive_empty _ rfl, noneLive_empty _ rfl]
  cases zeroInAbsent <;> simp [newRecord, zeroIsDead, saysLive]

/-- **An untyped fill (`memset(t, 1, sizeof(*t))`) leaves the guard unset**,
even when the record was previously zeroed. -/
theorem new_record_filled_never_holds (g : Guard) (zeroInAbsent zeroed : Bool) :
    holds g (resetAfterFill (newRecord g zeroInAbsent zeroed)) empty = false := by
  rw [holds, allLive_empty _ rfl]
  simp [resetAfterFill, newRecord]

/-- **Storing a dead value into the guard discharges the obligation.** -/
theorem new_record_dead_store_holds (g : Guard) (zeroInAbsent zeroed : Bool) (v : Int)
    (hdead : saysLive g v = false) :
    ∃ f', store g (newRecord g zeroInAbsent zeroed) empty 0 (some v) = .ok f' ∧
      holds g f' empty = true := by
  refine ⟨{ newRecord g zeroInAbsent zeroed with guard := some .dead }, ?_, ?_⟩
  · simp [store, newRecord, status, empty, notLive, hdead]
  · rw [holds, noneLive_empty _ rfl]
    simp [newRecord]

/-- **Storing a live value into the guard of a new record breaks the protocol.** -/
theorem new_record_live_store_breaks (g : Guard) (zeroInAbsent zeroed : Bool) (v : Int)
    (hlive : saysLive g v = true) :
    store g (newRecord g zeroInAbsent zeroed) empty 0 (some v) = .error .undecided := by
  simp [store, newRecord, status, empty, notLive, hlive]

/-- **Partial initialization (dead on one path, unset on the other) refuses at
the join.** -/
theorem new_record_partial_init_join_never_holds (g : Guard) (zeroInAbsent : Bool) :
    holds g (join { newRecord g zeroInAbsent false with guard := some .dead }
      (newRecord g zeroInAbsent false)) empty = false := by
  have he : (join { newRecord g zeroInAbsent false with guard := some .dead }
      (newRecord g zeroInAbsent false)).entry = empty := by
    funext k
    simp [join, newRecord, empty]
  rw [holds, allLive_empty _ he]
  simp [join, newRecord]

/-- **A guard test on a brand-new record never introduces phantom caller
identities.** -/
theorem new_record_test_does_not_introduce (g : Guard) (zeroInAbsent zeroed live : Bool) (i : Nat) :
    test (some (newRecord g zeroInAbsent zeroed)) live i = some (newRecord g zeroInAbsent zeroed) :=
  rfl

/-- **A new record holds no live cell**, so freeing it inside the body without
letting it leave is admitted. -/
theorem new_record_holds_no_live_cell (g : Guard) (zeroInAbsent zeroed : Bool) :
    noneLive (newRecord g zeroInAbsent zeroed) empty = true :=
  noneLive_empty _ rfl

end QCore.NewRecordCellGuard
