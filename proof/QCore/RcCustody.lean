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

/-!
# Reference-counted shared ownership (`Rc<T>`, `source.rc.v1`)

Abstract custody model for single-threaded reference-counted handles:

1. **Strong-count invariant:** for every allocated control block `b`, `strong b`
   equals the exact number of live handles referencing `b`.
2. **No use-after-free:** reading or cloning any live handle always targets an
   allocated block with `strong ≥ 1`.
3. **Non-last drop preserves the block:** dropping a handle when `strong > 1`
   decrements `strong` by 1 and keeps the block allocated for remaining handles.
4. **Last drop reclaims exactly once:** dropping the last handle (`strong = 1`)
   frees the control block and leaves 0 live handles referencing it (no leak, no
   double-free).
5. **Single-threaded (`!Send`):** `Rc<T>` is never transferable across threads.
-/

namespace QCore.RcCustody

/-- Simple type classifier for transferability (`Send`). -/
inductive RcValType where
  | scalar
  | bytes
  | rc (inner : RcValType)
  deriving DecidableEq, Repr

/-- `Rc<T>` is single-threaded and strictly `!Send`. -/
def isSend : RcValType → Bool
  | .scalar => true
  | .bytes => true
  | .rc _ => false

/-- Abstract state of one control block tracked by its strong count and
allocation flag (`allocated = true` iff `strong > 0`). -/
structure BlockState where
  strong : Nat
  allocated : Bool
  deriving DecidableEq, Repr

/-- Well-formedness invariant: a block is allocated iff its strong count is
positive (matching the live handle count). -/
def wellFormed (b : BlockState) : Prop :=
  b.allocated = decide (b.strong > 0)

/-- `rc_new`: allocate a fresh control block with `strong = 1`. -/
def rcNew : BlockState :=
  { strong := 1, allocated := true }

/-- `rc_clone`: increment `strong` on an allocated block. -/
def rcClone (b : BlockState) : Option BlockState :=
  if b.allocated then
    some { strong := b.strong + 1, allocated := true }
  else
    none

/-- `rc_read`: read through a live handle (succeeds iff block is allocated). -/
def rcRead (b : BlockState) : Bool :=
  b.allocated

/-- Result of dropping one handle to a control block. -/
inductive DropOutcome where
  | decremented (next : BlockState)
  | freed (next : BlockState)
  | doubleFree
  deriving DecidableEq, Repr

/-- `drop`: decrement `strong`; free the control block iff `strong` hits `0`. -/
def rcDrop (b : BlockState) : DropOutcome :=
  if !b.allocated then
    .doubleFree
  else if b.strong ≤ 1 then
    .freed { strong := 0, allocated := false }
  else
    .decremented { strong := b.strong - 1, allocated := true }

/-- `rcNew` establishes the strong-count invariant. -/
theorem rcNew_wellFormed : wellFormed rcNew := by
  rfl

/-- `rcClone` on any well-formed live block (`strong > 0`) succeeds and
preserves the strong-count invariant. -/
theorem rcClone_preserves_wellFormed (b : BlockState)
    (hwf : wellFormed b) (hpos : b.strong > 0) :
    ∃ b', rcClone b = some b' ∧ b'.strong = b.strong + 1 ∧ wellFormed b' := by
  have halloc : b.allocated = true := by
    simpa [wellFormed, hpos] using hwf
  refine ⟨{ strong := b.strong + 1, allocated := true }, ?_, rfl, ?_⟩
  · simp [rcClone, halloc]
  · simp [wellFormed]

/-- **No use-after-free:** any well-formed block with at least one live handle
(`strong > 0`) admits `rcRead`. -/
theorem live_handle_read_safe (b : BlockState)
    (hwf : wellFormed b) (hpos : b.strong > 0) :
    rcRead b = true := by
  simpa [rcRead, wellFormed, hpos] using hwf

/-- **Non-last drop preserves the block:** dropping when `strong > 1`
decrements `strong`, keeps the block allocated, and preserves well-formedness. -/
theorem non_last_drop_preserves_block (b : BlockState)
    (hwf : wellFormed b) (hgt : b.strong > 1) :
    ∃ b', rcDrop b = .decremented b' ∧ b'.strong = b.strong - 1 ∧
      b'.allocated = true ∧ wellFormed b' := by
  have hpos : b.strong > 0 := Nat.lt_trans Nat.zero_lt_one hgt
  have halloc : b.allocated = true := by
    simpa [wellFormed, hpos] using hwf
  have hnotle : ¬ (b.strong ≤ 1) := Nat.not_le.mpr hgt
  have hsubpos : b.strong - 1 > 0 := Nat.sub_pos_of_lt hgt
  refine ⟨{ strong := b.strong - 1, allocated := true }, ?_, rfl, rfl, ?_⟩
  · simp [rcDrop, halloc, hnotle]
  · simp [wellFormed, hsubpos]

/-- **Last drop reclaims exactly once:** dropping when `strong = 1` frees the
block, zeroes `strong`, and preserves well-formedness. -/
theorem last_drop_reclaims_once (b : BlockState)
    (hwf : wellFormed b) (hone : b.strong = 1) :
    rcDrop b = .freed { strong := 0, allocated := false } ∧
      wellFormed { strong := 0, allocated := false } := by
  have halloc : b.allocated = true := by
    simpa [wellFormed, hone] using hwf
  refine ⟨?_, ?_⟩
  · simp [rcDrop, halloc, hone]
  · rfl

/-- **No double-free:** once a block is freed (`allocated = false`), any
further drop is classified as `doubleFree` and never frees again. -/
theorem freed_block_cannot_free_again :
    rcDrop { strong := 0, allocated := false } = .doubleFree := by
  rfl

/-- **Single-threaded (`!Send`):** `Rc<T>` is never `Send`. -/
theorem rc_is_not_send (t : RcValType) : isSend (.rc t) = false := by
  rfl

end QCore.RcCustody
