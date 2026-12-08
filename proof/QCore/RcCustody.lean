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

/-- Scope-exit release of `k` live handles to a control block in LIFO order.
Returns `none` if any step encounters a double-free. -/
def rcScopeExit : BlockState → Nat → Option BlockState
  | b, 0 => some b
  | b, k + 1 =>
      match rcDrop b with
      | .decremented b' => rcScopeExit b' k
      | .freed b' => rcScopeExit b' k
      | .doubleFree => none

/-- **Nested block-scope exit preserves outer handles:** dropping `k` handles
declared in a nested block when `b.strong > k` succeeds without double-free,
decrements `strong` by `k`, keeps the block allocated for outer handles, and
preserves `wellFormed`. -/
theorem rcScopeExit_preserves_outer :
    ∀ (k : Nat) (b : BlockState),
      wellFormed b → b.strong > k →
      ∃ b', rcScopeExit b k = some b' ∧
        b'.strong = b.strong - k ∧
        b'.allocated = true ∧
        wellFormed b'
  | 0, b, hwf, hgt => by
      have halloc : b.allocated = true := by
        simpa [wellFormed, hgt] using hwf
      exact ⟨b, rfl, (Nat.sub_zero b.strong).symm, halloc, hwf⟩
  | k + 1, b, hwf, hgt => by
      have hgt1 : b.strong > 1 := Nat.lt_of_le_of_lt (Nat.succ_le_succ (Nat.zero_le k)) hgt
      obtain ⟨b1, hdrop, hstrong1, _, hwf1⟩ := non_last_drop_preserves_block b hwf hgt1
      have hgt_next : b1.strong > k := by
        rw [hstrong1]
        omega
      obtain ⟨b', hexit, hstrong', halloc', hwf'⟩ := rcScopeExit_preserves_outer k b1 hwf1 hgt_next
      refine ⟨b', ?_, ?_, halloc', hwf'⟩
      · simp [rcScopeExit, hdrop, hexit]
      · rw [hstrong', hstrong1]
        omega

/-- **Function/scope exit without returning reclaims the block:** dropping all
`k = b.strong` live handles (`k > 0`) when leaving scope succeeds without
double-free, zeroes `strong`, frees the block (`allocated = false`), and
preserves `wellFormed` (no leak). -/
theorem rcScopeExit_reclaims_all :
    ∀ (k : Nat) (b : BlockState),
      wellFormed b → b.strong = k → k > 0 →
      rcScopeExit b k = some { strong := 0, allocated := false } ∧
        wellFormed { strong := 0, allocated := false }
  | 0, _, _, _, hpos => absurd hpos (Nat.lt_irrefl 0)
  | 1, b, hwf, heq, _ => by
      obtain ⟨hdrop, hwf0⟩ := last_drop_reclaims_once b hwf heq
      exact ⟨by simp [rcScopeExit, hdrop], hwf0⟩
  | k + 2, b, hwf, heq, _ => by
      have hgt1 : b.strong > 1 := by omega
      obtain ⟨b1, hdrop, hstrong1, _, hwf1⟩ := non_last_drop_preserves_block b hwf hgt1
      have heq1 : b1.strong = k + 1 := by omega
      have hpos1 : k + 1 > 0 := Nat.succ_pos k
      obtain ⟨hexit, hwf0⟩ := rcScopeExit_reclaims_all (k + 1) b1 hwf1 heq1 hpos1
      refine ⟨?_, hwf0⟩
      rw [rcScopeExit, hdrop]
      exact hexit

/-- **Cross-function return handoff:** when a function returns one `Rc<T>`
handle to its caller and unwinds `k` non-returned handles (`b.strong ≥ k + 1`),
the returned handle remains valid (`strong ≥ 1`, `allocated = true`) and
`wellFormed` is preserved across the call boundary. -/
theorem rcReturnHandoff_preserves_returned (k : Nat) (b : BlockState)
    (hwf : wellFormed b) (hge : b.strong ≥ k + 1) :
    ∃ b', rcScopeExit b k = some b' ∧
      b'.strong ≥ 1 ∧
      b'.allocated = true ∧
      wellFormed b' := by
  have hgt : b.strong > k := by omega
  obtain ⟨b', hexit, hstrong, halloc, hwf'⟩ := rcScopeExit_preserves_outer k b hwf hgt
  refine ⟨b', hexit, ?_, halloc, hwf'⟩
  omega

/-- Strict branch custody join: an outer owned binding's liveness across
`if`/`else` joins only when both branches agree; any disagreement refuses
(`none`, fail-closed). -/
def branchJoin (thenLive elseLive : Bool) : Option Bool :=
  if thenLive == elseLive then some thenLive else none

/-- **Branch custody join soundness:** `branchJoin` succeeds with `some l` iff
both branches agree on liveness `l`, and refuses (`none`) on any mismatch. -/
theorem branchJoin_iff (thenLive elseLive l : Bool) :
    branchJoin thenLive elseLive = some l ↔ (thenLive = l ∧ elseLive = l) := by
  cases thenLive <;> cases elseLive <;> cases l <;> simp [branchJoin]

end QCore.RcCustody
