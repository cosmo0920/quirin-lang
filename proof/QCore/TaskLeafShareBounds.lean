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

import QCore.ReadShare
import QCore.WriteLendTasks

/-!
# Per-leaf read-share and write-lease bounds

Card **W48-QR-TASK-LEAF-SHARE-BOUNDS**: lifts the two remaining global read-loan
bounds in `crates/qcore-core/src/task_execution.rs` — at most one outstanding
read loan at a time, and no mixing of outstanding read loans and write leases
across resources — to **per-resource** (per-leaf) rules, matching card
`W48-QR-TASK-RECORD-CAPTURES`' per-leaf write-lease rule.

## What is proved

* **Per-resource independence**: opening a read share or a write lease on one
  leaf leaves every distinct leaf untouched; two distinct leaves holding
  concurrent `FULL` read shares is reachable, and a read share on one leaf
  beside a write lease on another leaf is reachable in both orders.
* **Share-budget conservation per resource**: every admitted read share adds
  exactly the requested positive share, and across every reachable interleaving
  of read opens/closes and write opens/closes, every leaf's outstanding read
  shares stay within `FULL` (1024) and `MAX_READERS` (2).
* **Per-leaf write exclusivity and mutual exclusion**: every leaf's write
  leases remain a reachable `WriteLendTasks` state (so every byte of every leaf
  has at most one write authority), and no leaf ever holds both read shares and
  write leases simultaneously.
* **Fail-closed same-resource refusals**: opening a read share on a
  write-leased leaf refuses, opening a write lease on a read-loaned leaf
  refuses, exceeding a leaf's share budget refuses, a third simultaneous reader
  on the same leaf refuses, and owner-exclusive operations (write, drop, move)
  are refused while any read share or write lease on that leaf is outstanding.

## What is not

This module models the per-resource ledger state machine and its admission
rules. Source parsing, frontend lowering, C emission and native scheduling are
tested separately by the Rust suites.
-/

namespace QCore.TaskLeafShareBounds

open QCore.SlicePermissions
open QCore.WriteLendTasks

/-- Whole read authority per resource generation (mirrors `ReadShare.FULL`). -/
def FULL : Nat := QCore.ReadShare.FULL

/-- Maximum simultaneous read-share holders per resource (`ReadShare.MAX_READERS`). -/
def MAX_READERS : Nat := QCore.ReadShare.MAX_READERS

/-- The lending state of one resource (one owned leaf of a record, or one
standalone owned `Buffer`). A leaf is exclusively owned, holds active read
shares, or holds active range write leases — never both read shares and write
leases at once. -/
inductive LeafState where
  | owned
  | readLoaned (shares : List (Nat × Nat))
  | writeLeased (leases : List Lease)
  deriving DecidableEq, Repr

/-- Total read share currently lent out on one leaf. -/
def lentTotal : List (Nat × Nat) → Nat
  | [] => 0
  | (_, share) :: rest => share + lentTotal rest

/-- Whether `holder` already holds a read share in `shares`. -/
def hasHolder (shares : List (Nat × Nat)) (holder : Nat) : Bool :=
  shares.any (fun entry => entry.1 == holder)

/-- Active read shares on a leaf (empty unless `readLoaned`). -/
def leafShares : LeafState → List (Nat × Nat)
  | .readLoaned shares => shares
  | _ => []

/-- Active write leases on a leaf (empty unless `writeLeased`). -/
def leafLeases : LeafState → List Lease
  | .writeLeased leases => leases
  | _ => []

/-- Whether the owner holds exclusive authority (for whole-payload write, drop,
or move) over this leaf. -/
def ownerExclusive (st : LeafState) : Bool :=
  decide (st = .owned)

/-- Open one read share on a single leaf. Fail-closed on zero/over-full share,
budget overflow, reader-count overflow, duplicate holder, or any active write
lease on the same leaf. -/
def openRead (st : LeafState) (holder share : Nat) : Option LeafState :=
  match st with
  | .owned =>
    if 0 < share ∧ share ≤ FULL then
      some (.readLoaned [(holder, share)])
    else none
  | .readLoaned shares =>
    if 0 < share ∧ share ≤ FULL ∧ lentTotal shares + share ≤ FULL ∧
        shares.length < MAX_READERS ∧ !hasHolder shares holder then
      some (.readLoaned (shares ++ [(holder, share)]))
    else none
  | .writeLeased _ => none

/-- Close one holder's read share on a leaf, restoring `.owned` when the last
share returns. -/
def closeRead (st : LeafState) (holder : Nat) : LeafState :=
  match st with
  | .readLoaned shares =>
    let remaining := shares.filter (fun entry => !(entry.1 == holder))
    if remaining.isEmpty then .owned else .readLoaned remaining
  | other => other

/-- Open one range write lease on a single leaf. Fail-closed on empty range,
overlapping lease, writer-count overflow, or any active read share on the same
leaf. -/
def openWrite (st : LeafState) (holder : Nat) (r : Range) : Option LeafState :=
  match st with
  | .owned =>
    (openLease [] holder r).map LeafState.writeLeased
  | .writeLeased leases =>
    (openLease leases holder r).map LeafState.writeLeased
  | .readLoaned _ => none

/-- Close one holder's write lease on a leaf, restoring `.owned` when the last
lease returns. -/
def closeWrite (st : LeafState) (holder : Nat) : LeafState :=
  match st with
  | .writeLeased leases =>
    let remaining := closeLease leases holder
    if remaining.isEmpty then .owned else .writeLeased remaining
  | other => other

/-- Per-resource (per-leaf) ledger state across all leaves. -/
abbrev LeafLedger := Nat → LeafState

/-- Update one leaf in a `LeafLedger`. -/
def updateLeaf (s : LeafLedger) (leaf : Nat) (st : LeafState) : LeafLedger :=
  fun l => if l = leaf then st else s l

/-- Every ledger state reachable by an arbitrary interleaving of per-leaf read
opens, read closes, write opens, and write closes. -/
inductive Reachable : LeafLedger → Prop
  | start : Reachable (fun _ => .owned)
  | openedRead {s : LeafLedger} {leaf holder share : Nat} {t : LeafState} :
      Reachable s → openRead (s leaf) holder share = some t →
      Reachable (updateLeaf s leaf t)
  | closedRead {s : LeafLedger} (holder : Nat) :
      Reachable s → Reachable (fun l => closeRead (s l) holder)
  | openedWrite {s : LeafLedger} {leaf holder : Nat} {r : Range} {t : LeafState} :
      Reachable s → openWrite (s leaf) holder r = some t →
      Reachable (updateLeaf s leaf t)
  | closedWrite {s : LeafLedger} (holder : Nat) :
      Reachable s → Reachable (fun l => closeWrite (s l) holder)

/-! ## Helper lemmas -/

private theorem lentTotal_append (shares : List (Nat × Nat)) (holder share : Nat) :
    lentTotal (shares ++ [(holder, share)]) = lentTotal shares + share := by
  induction shares with
  | nil => simp [lentTotal]
  | cons head rest ih => simp [lentTotal, ih]; omega

private theorem lentTotal_filter_le (shares : List (Nat × Nat)) (p : Nat × Nat → Bool) :
    lentTotal (shares.filter p) ≤ lentTotal shares := by
  induction shares with
  | nil => simp [lentTotal]
  | cons head rest ih =>
    cases h : p head with
    | false =>
      simp only [List.filter_cons, h, Bool.false_eq_true, ↓reduceIte, lentTotal]
      omega
    | true =>
      simp only [List.filter_cons, h, ↓reduceIte, lentTotal]
      omega

/-! ## 1. Per-resource independence -/

/-- Updating one leaf via an admitted read open leaves every distinct leaf
completely untouched. -/
theorem open_read_leaves_other_leaves_unchanged (s : LeafLedger)
    {leaf other holder share : Nat} {t : LeafState}
    (_step : openRead (s leaf) holder share = some t)
    (distinct : other ≠ leaf) :
    updateLeaf s leaf t other = s other := by
  simp [updateLeaf, distinct]

/-- Updating one leaf via an admitted write open leaves every distinct leaf
completely untouched. -/
theorem open_write_leaves_other_leaves_unchanged (s : LeafLedger)
    {leaf other holder : Nat} {r : Range} {t : LeafState}
    (_step : openWrite (s leaf) holder r = some t)
    (distinct : other ≠ leaf) :
    updateLeaf s leaf t other = s other := by
  simp [updateLeaf, distinct]

/-- Two distinct leaves (1 and 2) may hold concurrent `FULL` read shares at the
same time: each leaf carries its own full budget independently. -/
theorem two_leaves_concurrent_read_shares_reachable :
    ∃ s : LeafLedger, Reachable s ∧
      lentTotal (leafShares (s 1)) = FULL ∧
      lentTotal (leafShares (s 2)) = FULL := by
  have step1 : openRead .owned 10 FULL = some (.readLoaned [(10, FULL)]) := by decide
  have step2 : openRead .owned 20 FULL = some (.readLoaned [(20, FULL)]) := by decide
  let s1 := updateLeaf (fun _ => .owned) 1 (.readLoaned [(10, FULL)])
  have h1 : Reachable s1 := Reachable.openedRead Reachable.start step1
  let s2 := updateLeaf s1 2 (.readLoaned [(20, FULL)])
  have h2 : Reachable s2 := Reachable.openedRead h1 (by simpa [s1, updateLeaf] using step2)
  exact ⟨s2, h2, by decide, by decide⟩

/-- A read share on leaf 1 beside a write lease on leaf 2 is reachable, and
likewise in the opposite order (write lease on leaf 2 first, then read share on
leaf 1). -/
theorem read_share_beside_write_lease_on_distinct_leaves_reachable :
    (∃ s : LeafLedger, Reachable s ∧
      lentTotal (leafShares (s 1)) = 512 ∧
      (leafLeases (s 2)).length = 1) ∧
    (∃ s : LeafLedger, Reachable s ∧
      (leafLeases (s 2)).length = 1 ∧
      lentTotal (leafShares (s 1)) = 512) := by
  let r : Range := ⟨0, 2⟩
  have rStep : openRead .owned 10 512 = some (.readLoaned [(10, 512)]) := by decide
  have wStep : openWrite .owned 20 r = some (.writeLeased [⟨20, r⟩]) := by decide
  constructor
  · let s1 := updateLeaf (fun _ => .owned) 1 (.readLoaned [(10, 512)])
    have h1 : Reachable s1 := Reachable.openedRead Reachable.start rStep
    let s2 := updateLeaf s1 2 (.writeLeased [⟨20, r⟩])
    have h2 : Reachable s2 := Reachable.openedWrite h1 (by simpa [s1, updateLeaf] using wStep)
    exact ⟨s2, h2, by decide, by decide⟩
  · let s1 := updateLeaf (fun _ => .owned) 2 (.writeLeased [⟨20, r⟩])
    have h1 : Reachable s1 := Reachable.openedWrite Reachable.start wStep
    let s2 := updateLeaf s1 1 (.readLoaned [(10, 512)])
    have h2 : Reachable s2 := Reachable.openedRead h1 (by simpa [s1, updateLeaf] using rStep)
    exact ⟨s2, h2, by decide, by decide⟩

/-! ## 2. Per-resource share budget conservation -/

/-- Every admitted `openRead` adds exactly the requested positive share to that
leaf's outstanding total. -/
theorem open_read_adds_exact_share {st after : LeafState} {holder share : Nat}
    (admitted : openRead st holder share = some after) :
    0 < share ∧ lentTotal (leafShares after) = lentTotal (leafShares st) + share := by
  cases st with
  | owned =>
    simp only [openRead] at admitted
    split at admitted
    · rename_i ok
      cases admitted
      exact ⟨ok.1, by simp [leafShares, lentTotal]⟩
    · contradiction
  | readLoaned shares =>
    simp only [openRead] at admitted
    split at admitted
    · rename_i ok
      cases admitted
      exact ⟨ok.1, by simp [leafShares, lentTotal_append]⟩
    · contradiction
  | writeLeased leases =>
    simp [openRead] at admitted

/-- Closing a holder's read share on a leaf never increases the outstanding
share total or the reader count. -/
theorem close_read_bounds (st : LeafState) (holder : Nat) :
    lentTotal (leafShares (closeRead st holder)) ≤ lentTotal (leafShares st) ∧
    (leafShares (closeRead st holder)).length ≤ (leafShares st).length := by
  cases st with
  | owned => simp [closeRead, leafShares]
  | writeLeased _ => simp [closeRead, leafShares]
  | readLoaned shares =>
    simp only [closeRead]
    split
    · simp [leafShares, lentTotal]
    · simp only [leafShares]
      exact ⟨lentTotal_filter_le shares _, List.length_filter_le _ _⟩

/-- **Share budget and reader bound are conserved per leaf** across every
reachable interleaving of read shares and write leases on any number of leaves. -/
theorem share_budget_conserved_per_leaf {s : LeafLedger} (reachable : Reachable s) (leaf : Nat) :
    lentTotal (leafShares (s leaf)) ≤ FULL ∧ (leafShares (s leaf)).length ≤ MAX_READERS := by
  induction reachable with
  | start =>
    simp [leafShares, lentTotal, FULL, MAX_READERS]
  | @openedRead s l holder share t _ step ih =>
    by_cases here : leaf = l
    · subst here
      simp only [updateLeaf, ↓reduceIte]
      cases hst : s leaf with
      | owned =>
        simp only [openRead, hst] at step
        split at step
        · rename_i ok
          cases step
          refine ⟨?_, ?_⟩
          · simpa [leafShares, lentTotal] using ok.2
          · simp [leafShares, MAX_READERS, QCore.ReadShare.MAX_READERS]
        · contradiction
      | readLoaned shares =>
        simp only [openRead, hst] at step
        split at step
        · rename_i ok
          cases step
          refine ⟨?_, ?_⟩
          · simpa [leafShares, lentTotal_append] using ok.2.2.1
          · have hlen : shares.length < MAX_READERS := ok.2.2.2.1
            simp only [leafShares, List.length_append, List.length_singleton]
            omega
        · contradiction
      | writeLeased _ =>
        simp [openRead, hst] at step
    · simpa [updateLeaf, here] using ih
  | @closedRead s holder _ ih =>
    have hclose := close_read_bounds (s leaf) holder
    exact ⟨Nat.le_trans hclose.1 ih.1, Nat.le_trans hclose.2 ih.2⟩
  | @openedWrite s l holder r t _ step ih =>
    by_cases here : leaf = l
    · subst here
      simp only [updateLeaf, ↓reduceIte]
      cases hst : s leaf with
      | owned =>
        simp only [openWrite, hst, Option.map_eq_some_iff] at step
        obtain ⟨leases, _, rfl⟩ := step
        simp [leafShares, lentTotal]
      | writeLeased leases =>
        simp only [openWrite, hst, Option.map_eq_some_iff] at step
        obtain ⟨leases', _, rfl⟩ := step
        simp [leafShares, lentTotal]
      | readLoaned _ =>
        simp [openWrite, hst] at step
    · simpa [updateLeaf, here] using ih
  | @closedWrite s holder _ ih =>
    cases hst : s leaf with
    | owned => simpa [closeWrite, hst] using ih
    | readLoaned _ => simpa [closeWrite, hst] using ih
    | writeLeased leases =>
      simp only [closeWrite, hst]
      split <;> simp [leafShares, lentTotal]

/-! ## 3. Per-leaf write exclusivity and read/write mutual exclusion -/

/-- Every leaf's active write leases form a reachable `WriteLendTasks` state. -/
theorem every_leaf_leases_reachable {s : LeafLedger} (reachable : Reachable s) (leaf : Nat) :
    WriteLendTasks.Reachable (leafLeases (s leaf)) := by
  induction reachable with
  | start => exact .start
  | @openedRead s l holder share t _ step ih =>
    by_cases here : leaf = l
    · subst here
      simp only [updateLeaf, ↓reduceIte]
      cases hst : s leaf with
      | owned =>
        simp only [openRead, hst] at step
        split at step
        · cases step; exact .start
        · contradiction
      | readLoaned _ =>
        simp only [openRead, hst] at step
        split at step
        · cases step; exact .start
        · contradiction
      | writeLeased _ =>
        simp [openRead, hst] at step
    · simpa [updateLeaf, here] using ih
  | @closedRead s holder _ ih =>
    cases hst : s leaf with
    | owned => simpa [closeRead, hst] using ih
    | writeLeased _ => simpa [closeRead, hst] using ih
    | readLoaned _ =>
      simp only [closeRead, hst]
      split <;> exact .start
  | @openedWrite s l holder r t _ step ih =>
    by_cases here : leaf = l
    · subst here
      simp only [updateLeaf, ↓reduceIte]
      cases hst : s leaf with
      | owned =>
        simp only [openWrite, hst, Option.map_eq_some_iff] at step
        obtain ⟨leases, opened, rfl⟩ := step
        exact WriteLendTasks.Reachable.opened .start opened
      | writeLeased leases =>
        simp only [openWrite, hst, Option.map_eq_some_iff] at step
        obtain ⟨leases', opened, rfl⟩ := step
        have ih' : WriteLendTasks.Reachable leases := by simpa [hst, leafLeases] using ih
        exact WriteLendTasks.Reachable.opened ih' opened
      | readLoaned _ =>
        simp [openWrite, hst] at step
    · simpa [updateLeaf, here] using ih
  | @closedWrite s holder _ ih =>
    cases hst : s leaf with
    | owned => simpa [closeWrite, hst] using ih
    | readLoaned _ => simpa [closeWrite, hst] using ih
    | writeLeased leases =>
      have ih' : WriteLendTasks.Reachable leases := by simpa [hst, leafLeases] using ih
      simp only [closeWrite, hst]
      split
      · exact .start
      · exact WriteLendTasks.Reachable.closed holder ih'

/-- **No byte has two write authorities** across any reachable per-leaf
interleaving of read shares and write leases. -/
theorem no_byte_has_two_write_authorities_per_leaf {s : LeafLedger}
    (reachable : Reachable s) (leaf byte : Nat) :
    writeAuthorities (leafLeases (s leaf)) byte ≤ 1 :=
  no_byte_has_two_write_authorities (every_leaf_leases_reachable reachable leaf) byte

/-- **Mutual exclusion per leaf**: no leaf state ever holds both read shares
and write leases simultaneously. -/
theorem no_leaf_holds_read_and_write_together (st : LeafState) :
    leafShares st = [] ∨ leafLeases st = [] := by
  cases st with
  | owned => exact Or.inl rfl
  | readLoaned _ => exact Or.inr rfl
  | writeLeased _ => exact Or.inl rfl

/-! ## 4. Fail-closed same-resource refusals -/

/-- Opening a read share on a leaf that already holds a write lease refuses
fail-closed. -/
theorem same_leaf_read_beside_write_lease_refused (leases : List Lease) (holder share : Nat) :
    openRead (.writeLeased leases) holder share = none := rfl

/-- Opening a write lease on a leaf that already holds a read share refuses
fail-closed. -/
theorem same_leaf_write_lease_beside_read_loan_refused (shares : List (Nat × Nat))
    (holder : Nat) (r : Range) :
    openWrite (.readLoaned shares) holder r = none := rfl

/-- Requesting a read share that exceeds a leaf's remaining budget refuses
fail-closed. -/
theorem over_budget_read_share_refused (shares : List (Nat × Nat)) (holder share : Nat)
    (excess : FULL < lentTotal shares + share) :
    openRead (.readLoaned shares) holder share = none := by
  simp only [openRead]
  split
  · rename_i ok; omega
  · rfl

/-- Requesting a read share on a leaf that already has `MAX_READERS` holders
refuses fail-closed. -/
theorem third_reader_on_same_leaf_refused (shares : List (Nat × Nat)) (holder share : Nat)
    (full : MAX_READERS ≤ shares.length) :
    openRead (.readLoaned shares) holder share = none := by
  simp only [openRead]
  split
  · rename_i ok; omega
  · rfl

/-- Owner-exclusive operations (whole-payload write, drop, move) are refused
while any read share or write lease is outstanding on that leaf. -/
theorem owner_exclusive_refused_while_lent_or_leased
    (shares : List (Nat × Nat)) (leases : List Lease) :
    ownerExclusive (.readLoaned shares) = false ∧
    ownerExclusive (.writeLeased leases) = false := by
  simp [ownerExclusive]

end QCore.TaskLeafShareBounds
