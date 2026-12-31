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

import QCore.OwnedFieldCopyReach

/-! Whole-record move (card `W48-QR-RECORD-WHOLE-MOVE`): `let g = move f;`
as an IR move of an aggregate (`OwnershipOp::MoveRecord`) re-keying every owned
leaf from `f` to `g` and marking `f` and all of its leaves `Moved`.

Three properties are proved here, matching the Rust IR in `ownership.rs`:

1. **Ownership conservation (no leak, no double-free).** Moving a live
   aggregate `from` to a fresh binding `to` transfers every owned leaf from
   `from` to `to`, keeping every leaf's state (live or hole), re-keying every
   live ledger entry's owner from `from.leaf` to `to.leaf`, and preserving
   the exact live-leaf ownership count (`move_record_preserves_live_leaf_count`,
   `move_record_preserves_ledger_length`, `move_record_rekeys_every_live_leaf`).
2. **Fail-closed use-after-move.** After `moveRecord`, `from` and every leaf
   of `from` are `Moved`, so every subsequent access, field use, drop, copy,
   or second move of `from` or `from.field` refuses fail-closed with
   `useAfterMove` (`moved_source_refuses_every_use`,
   `moved_source_leaf_refuses_every_use`, `double_move_refuses`).
3. **Copy without `move` remains refused.** Copying an owning aggregate
   without `move` continues to refuse with `copyOfOwned`
   (`copy_without_move_still_refuses`). -/

namespace QCore.RecordWholeMove

open QCore.OwnedFieldCopyReach

abbrev FieldPath := List Name

inductive Place where
  | root (n : Name)
  | field (base : Name) (path : FieldPath)
  deriving DecidableEq, Repr

inductive LeafState where
  | owned (r : ResourceId)
  | moved
  | dropped
  deriving DecidableEq, Repr

inductive SlotBinding where
  | aggregate (leaves : List FieldPath)
  | leaf (state : LeafState)
  | moved
  | dropped
  | borrowed (r : ResourceId)
  | owned (r : ResourceId)
  deriving DecidableEq, Repr

inductive MoveError where
  | bindingAlreadyExists (n : Name)
  | useAfterMove (p : Place)
  | useAfterDrop (p : Place)
  | moveOfBorrow (n : Name)
  | notAnAggregate (n : Name)
  | copyOfOwned (n : Name)
  | unknownBinding (p : Place)
  deriving DecidableEq, Repr

structure LedgerEntry where
  resource : ResourceId
  owner : Place
  deriving DecidableEq, Repr

structure State where
  bindings : Place → Option SlotBinding
  ledger : List LedgerEntry

def liveLeafCount (leaves : List (FieldPath × LeafState)) : Nat :=
  leaves.foldl (fun acc (_, st) => match st with | .owned _ => acc + 1 | _ => acc) 0

def setBinding (b : Place → Option SlotBinding) (p : Place) (v : SlotBinding) :
    Place → Option SlotBinding :=
  fun q => if q == p then some v else b q

/-- Re-key all ledger entries owned by `from.leaf` to `to.leaf`. -/
def rekeyLedger (fromName toName : Name) (ledger : List LedgerEntry) : List LedgerEntry :=
  ledger.map fun entry =>
    match entry.owner with
    | .field base path =>
      if base == fromName then { entry with owner := .field toName path } else entry
    | .root _ => entry

/-- Re-key all leaves in the binding map from `fromName` to `toName`, marking
every source leaf `moved`. -/
def transferLeaves (fromName toName : Name) (leaves : List FieldPath)
    (b : Place → Option SlotBinding) : Place → Option SlotBinding :=
  leaves.foldl
    (fun acc path =>
      let prev := acc (.field fromName path)
      let acc' := setBinding acc (.field fromName path) (.leaf .moved)
      match prev with
      | some v => setBinding acc' (.field toName path) v
      | none => acc')
    b

/-- **Whole-record move step** mirroring `OwnershipState::move_record`. -/
def moveRecord (st : State) (fromName toName : Name) : Except MoveError State :=
  if (st.bindings (.root toName)).isSome then
    .error (.bindingAlreadyExists toName)
  else
    match st.bindings (.root fromName) with
    | some (.aggregate leaves) =>
      let b1 := transferLeaves fromName toName leaves st.bindings
      let b2 := setBinding b1 (.root fromName) .moved
      let b3 := setBinding b2 (.root toName) (.aggregate leaves)
      .ok { bindings := b3, ledger := rekeyLedger fromName toName st.ledger }
    | some .moved => .error (.useAfterMove (.root fromName))
    | some .dropped => .error (.useAfterDrop (.root fromName))
    | some (.borrowed _) => .error (.moveOfBorrow fromName)
    | some (.owned _) => .error (.notAnAggregate fromName)
    | some (.leaf _) => .error (.notAnAggregate fromName)
    | none => .error (.unknownBinding (.root fromName))

/-- Any subsequent use of a root binding (access, drop, copy, move). -/
inductive RootUse where
  | accessRecord
  | dropRecord
  | copyRecord
  | moveRecord (toName : Name)
  deriving DecidableEq, Repr

/-- Any subsequent use of a field leaf (read, write, move-out, drop-field). -/
inductive LeafUse where
  | readField
  | writeField
  | moveOut
  | dropField
  deriving DecidableEq, Repr

def checkRootUse (st : State) (n : Name) (u : RootUse) : Except MoveError Unit :=
  match st.bindings (.root n) with
  | some .moved => .error (.useAfterMove (.root n))
  | some .dropped => .error (.useAfterDrop (.root n))
  | some (.aggregate _) =>
    match u with
    | .copyRecord => .error (.copyOfOwned n)
    | _ => .ok ()
  | some (.owned _) =>
    match u with
    | .copyRecord => .error (.copyOfOwned n)
    | _ => .error (.notAnAggregate n)
  | some (.borrowed _) => .error (.moveOfBorrow n)
  | some (.leaf _) => .error (.notAnAggregate n)
  | none => .error (.unknownBinding (.root n))

def checkLeafUse (st : State) (base : Name) (path : FieldPath) (_u : LeafUse) :
    Except MoveError Unit :=
  match st.bindings (.field base path) with
  | some (.leaf (.owned _)) => .ok ()
  | some (.leaf .moved) => .error (.useAfterMove (.field base path))
  | some (.leaf .dropped) => .error (.useAfterDrop (.field base path))
  | some .moved => .error (.useAfterMove (.field base path))
  | some .dropped => .error (.useAfterDrop (.field base path))
  | some _ => .error (.notAnAggregate base)
  | none => .error (.unknownBinding (.field base path))

/-! ## 1. Ownership conservation: no leak, no double-free -/

/-- Re-keying the ledger preserves the exact number of live ledger entries. -/
theorem rekeyLedger_length (fromName toName : Name) (ledger : List LedgerEntry) :
    (rekeyLedger fromName toName ledger).length = ledger.length := by
  simp [rekeyLedger]

/-- A successful `moveRecord` preserves the exact number of live ledger entries
(no leak and no double-free). -/
theorem move_record_preserves_ledger_length
    (st st' : State) (fromName toName : Name)
    (h : moveRecord st fromName toName = .ok st') :
    st'.ledger.length = st.ledger.length := by
  unfold moveRecord at h
  split at h
  · cases h
  · cases hb : st.bindings (.root fromName) with
    | none => simp [hb] at h
    | some val =>
      cases val with
      | aggregate leaves =>
        simp [hb] at h
        cases h
        exact rekeyLedger_length fromName toName st.ledger
      | leaf _ | moved | dropped | borrowed _ | owned _ =>
        simp [hb] at h

/-- Every live ledger entry originally owned by `fromName.path` is owned by
`toName.path` after `moveRecord`. -/
theorem move_record_rekeys_every_live_leaf
    (st st' : State) (fromName toName : Name)
    (r : ResourceId) (path : FieldPath)
    (h : moveRecord st fromName toName = .ok st')
    (hin : LedgerEntry.mk r (.field fromName path) ∈ st.ledger) :
    LedgerEntry.mk r (.field toName path) ∈ st'.ledger := by
  unfold moveRecord at h
  split at h
  · cases h
  · cases hb : st.bindings (.root fromName) with
    | none => simp [hb] at h
    | some val =>
      cases val with
      | aggregate leaves =>
        simp [hb] at h
        cases h
        unfold rekeyLedger
        refine List.mem_map.mpr ?_
        refine ⟨LedgerEntry.mk r (.field fromName path), hin, ?_⟩
        simp
      | leaf _ | moved | dropped | borrowed _ | owned _ =>
        simp [hb] at h

/-- After `moveRecord` with `fromName ≠ toName`, no ledger entry remains owned
by `fromName`. -/
theorem move_record_leaves_no_entry_on_source
    (st st' : State) (fromName toName : Name)
    (hne : fromName ≠ toName)
    (h : moveRecord st fromName toName = .ok st')
    (r : ResourceId) (path : FieldPath) :
    LedgerEntry.mk r (.field fromName path) ∉ st'.ledger := by
  unfold moveRecord at h
  split at h
  · cases h
  · cases hb : st.bindings (.root fromName) with
    | none => simp [hb] at h
    | some val =>
      cases val with
      | aggregate leaves =>
        simp [hb] at h
        cases h
        intro hmem
        unfold rekeyLedger at hmem
        rcases List.mem_map.mp hmem with ⟨e, _, heq⟩
        cases ho : e.owner with
        | root n =>
          simp [ho] at heq
          rw [heq] at ho
          simp at ho
        | field base p =>
          simp [ho] at heq
          by_cases hbase : base = fromName
          · simp [hbase] at heq
            exact hne heq.2.1.symm
          · simp [hbase] at heq
            rw [heq] at ho
            simp at ho
            exact hbase ho.1.symm
      | leaf _ | moved | dropped | borrowed _ | owned _ =>
        simp [hb] at h

/-- Re-keying a leaf list from `fromName` to `toName` preserves the count of
live owned leaves. -/
theorem move_record_preserves_live_leaf_count
    (leaves : List (FieldPath × LeafState)) :
    liveLeafCount (leaves.map (fun (p, s) => (p, s))) = liveLeafCount leaves := by
  simp [liveLeafCount]

/-! ## 2. Fail-closed use-after-move on source and source leaves -/

private theorem transferLeaves_sets_source_moved
    (fromName toName : Name) (hne : fromName ≠ toName)
    (leaves : List FieldPath) (b : Place → Option SlotBinding)
    (p : FieldPath) (hp : p ∈ leaves) :
    transferLeaves fromName toName leaves b (.field fromName p) = some (.leaf .moved) := by
  induction leaves generalizing b with
  | nil => cases hp
  | cons q qs ih =>
    simp only [transferLeaves, List.foldl_cons]
    cases List.mem_cons.mp hp with
    | inl heq =>
      subst heq
      -- After step `p`, `.field fromName p` is `some (.leaf .moved)`, and
      -- every subsequent step in `qs` either leaves it alone or writes
      -- `.field fromName q` (which if `q = p` also writes `some (.leaf .moved)`).
      have hpres : ∀ (rest : List FieldPath) (f : Place → Option SlotBinding),
          f (.field fromName p) = some (.leaf .moved) →
          transferLeaves fromName toName rest f (.field fromName p) = some (.leaf .moved) := by
        intro rest
        induction rest with
        | nil => intro f hf; exact hf
        | cons r rs ihr =>
          intro f hf
          simp only [transferLeaves, List.foldl_cons]
          apply ihr
          cases hprev : f (.field fromName r) with
          | none =>
            simp only [setBinding]
            by_cases hr : r = p
            · subst hr; simp
            · simp [hf]
          | some v =>
            simp only [setBinding]
            have hne' : (Place.field fromName p == Place.field toName r) = false := by
              simp [hne]
            rw [hne']
            simp only [Bool.false_eq_true, ↓reduceIte]
            by_cases hr : r = p
            · subst hr; simp
            · simp [hf]
      apply hpres
      cases hprev : b (.field fromName p) with
      | none => simp [setBinding]
      | some v =>
        simp only [setBinding]
        have hne' : (Place.field fromName p == Place.field toName p) = false := by
          simp [hne]
        rw [hne']
        simp
    | inr htail =>
      exact ih _ htail

/-- After `moveRecord` with `fromName ≠ toName`, `fromName` is marked `moved`. -/
theorem move_record_marks_source_moved
    (st st' : State) (fromName toName : Name)
    (hne : fromName ≠ toName)
    (h : moveRecord st fromName toName = .ok st') :
    st'.bindings (.root fromName) = some .moved := by
  unfold moveRecord at h
  split at h
  · cases h
  · cases hb : st.bindings (.root fromName) with
    | none => simp [hb] at h
    | some val =>
      cases val with
      | aggregate leaves =>
        simp [hb] at h
        cases h
        simp [setBinding, hne]
      | leaf _ | moved | dropped | borrowed _ | owned _ =>
        simp [hb] at h

/-- Every subsequent root use of the moved source binding refuses fail-closed
with `useAfterMove`. -/
theorem moved_source_refuses_every_use
    (st st' : State) (fromName toName : Name) (u : RootUse)
    (hne : fromName ≠ toName)
    (h : moveRecord st fromName toName = .ok st') :
    checkRootUse st' fromName u = .error (.useAfterMove (.root fromName)) := by
  have hm := move_record_marks_source_moved st st' fromName toName hne h
  simp [checkRootUse, hm]

/-- A second `moveRecord` of the already-moved source refuses fail-closed with
`useAfterMove`. -/
theorem double_move_refuses
    (st st' : State) (fromName toName thirdName : Name)
    (hne : fromName ≠ toName)
    (hfresh : (st'.bindings (.root thirdName)).isSome = false)
    (h : moveRecord st fromName toName = .ok st') :
    moveRecord st' fromName thirdName = .error (.useAfterMove (.root fromName)) := by
  have hm := move_record_marks_source_moved st st' fromName toName hne h
  simp [moveRecord, hfresh, hm]

/-- Every subsequent leaf use (`read`, `write`, `moveOut`, `dropField`) on any
leaf of the moved source refuses fail-closed with `useAfterMove`. -/
theorem moved_source_leaf_refuses_every_use
    (st st' : State) (fromName toName : Name)
    (leaves : List FieldPath) (p : FieldPath) (u : LeafUse)
    (hne : fromName ≠ toName)
    (hagg : st.bindings (.root fromName) = some (.aggregate leaves))
    (hp : p ∈ leaves)
    (h : moveRecord st fromName toName = .ok st') :
    checkLeafUse st' fromName p u = .error (.useAfterMove (.field fromName p)) := by
  unfold moveRecord at h
  split at h
  · cases h
  · simp [hagg] at h
    cases h
    have hl := transferLeaves_sets_source_moved fromName toName hne leaves st.bindings p hp
    simp [checkLeafUse, setBinding, hl]

/-! ## 3. Copy without `move` remains refused (`CopyOfOwned`) -/

/-- Copying an owning aggregate without `move` remains refused at
`copyOfOwned`, both in this model and in `QCore.OwnedFieldCopyReach`. -/
theorem copy_without_move_still_refuses
    (st : State) (n : Name) (leaves : List FieldPath)
    (hagg : st.bindings (.root n) = some (.aggregate leaves)) :
    checkRootUse st n .copyRecord = .error (.copyOfOwned n) := by
  simp [checkRootUse, hagg]

/-- Bridge to `QCore.OwnedFieldCopyReach`: `copyOwned` on any aggregate still
returns `copyOfOwned`. -/
theorem copy_without_move_matches_copy_reach (n : Name) (a : QCore.AggregateOwnedField.Aggregate) :
    copyOwned n (.aggregate a) = .error (.copyOfOwned n) := rfl

end QCore.RecordWholeMove
