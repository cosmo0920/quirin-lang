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

/-! Whole owning sub-record move-out (card `W48-QR-NESTED-OWNED-SUBRECORD-MOVE`):
`let j = o.inner;` lowered to `OwnershipOp::MoveOutRecord { from: o.inner, to: j }`.

Four properties are proved here, matching `OwnershipState::move_out_record` and
`OwnershipState::drop_through` in `crates/qcore-core/src/ownership.rs`:

1. **Custody conservation (no leak, no double-free, siblings untouched).**
   `moveOutRecord` re-keys every live ledger entry owned by
   `parentBase.(subPath ++ suffix)` to `dest.suffix`, leaves every sibling and
   unrelated ledger entry untouched, and preserves the exact live ledger entry
   count (`rekeyMoveOutLedger_length`, `move_out_record_preserves_ledger_length`,
   `move_out_record_rekeys_every_subrecord_leaf`,
   `move_out_record_leaves_no_entry_under_subpath`,
   `move_out_record_preserves_sibling_entries`).
2. **Hole tolerance and no double-drop on whole-record drop.**
   `moveOutRecord` marks every leaf under `parentBase.subPath` as `moved` (a
   hole) while keeping `parentBase` live as an aggregate. Dropping `parentBase`
   afterwards tolerates every hole, frees only remaining live sibling leaves of
   `parentBase`, and leaves every moved-out entry owned by `dest` untouched in
   the ledger (`move_out_record_leaves_holes_in_parent`,
   `move_out_record_keeps_parent_live`,
   `drop_parent_after_move_out_preserves_dest_entries`,
   `drop_parent_tolerates_moved_holes`).
3. **Fail-closed preconditions.**
   Moving out of a moved/dropped parent, into an already-bound destination, or
   when any leaf under `subPath` is already `moved`, `dropped`, or borrowed
   refuses fail-closed (`move_out_from_already_moved_leaf_refuses`,
   `move_out_from_dropped_leaf_refuses`, `move_out_from_borrowed_leaf_refuses`,
   `move_out_from_moved_or_dropped_parent_refuses`,
   `move_out_into_existing_binding_refuses`).
4. **Fail-closed use-after-move and double-move.**
   After `moveOutRecord`, every subsequent read, write, move-out, or drop of a
   leaf under `parentBase.subPath` refuses with `useAfterMove`, and a second
   `moveOutRecord` of the same sub-record refuses with `useAfterMove`
   (`moved_out_subrecord_leaf_refuses_every_use`,
   `double_move_out_same_subrecord_refuses`). -/

namespace QCore.NestedOwnedSubrecordMove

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

inductive MoveOutError where
  | bindingAlreadyExists (n : Name)
  | useAfterMove (p : Place)
  | useAfterDrop (p : Place)
  | moveWhileBorrowed (p : Place)
  | moveOfBorrow (n : Name)
  | notAnAggregate (n : Name)
  | dropWhileBorrowed (p : Place)
  | unknownBinding (p : Place)
  deriving DecidableEq, Repr

structure LedgerEntry where
  resource : ResourceId
  owner : Place
  deriving DecidableEq, Repr

structure State where
  bindings : Place → Option SlotBinding
  ledger : List LedgerEntry
  borrowedResources : ResourceId → Bool

def setBinding (b : Place → Option SlotBinding) (p : Place) (v : SlotBinding) :
    Place → Option SlotBinding :=
  fun q => if q == p then some v else b q

/-- Strip `pre` from `p` when `p` strictly extends `pre`. -/
def stripStrictPrefix : FieldPath → FieldPath → Option FieldPath
  | [], [] => none
  | [], rest => some rest
  | _ :: _, [] => none
  | a :: as, b :: bs => if a == b then stripStrictPrefix as bs else none

theorem stripStrictPrefix_append (pre suf : FieldPath) (hne : suf ≠ []) :
    stripStrictPrefix pre (pre ++ suf) = some suf := by
  induction pre with
  | nil =>
    cases suf with
    | nil => exact absurd rfl hne
    | cons x xs => rfl
  | cons a as ih =>
    simp [stripStrictPrefix, ih]

/-- All suffixes strictly under `subPath` from `parentLeaves`. -/
def subrecordSuffixes (subPath : FieldPath) (parentLeaves : List FieldPath) : List FieldPath :=
  parentLeaves.filterMap (stripStrictPrefix subPath)

/-- Check that every leaf `parentBase.(subPath ++ suffix)` is live (`owned`)
and unborrowed. -/
def checkSubrecordLeaves (st : State) (parentBase : Name) (subPath : FieldPath) :
    List FieldPath → Except MoveOutError Unit
  | [] => .ok ()
  | suffix :: rest =>
    let p := Place.field parentBase (subPath ++ suffix)
    match st.bindings p with
    | some (.leaf (.owned r)) =>
      if st.borrowedResources r then
        .error (.moveWhileBorrowed p)
      else
        checkSubrecordLeaves st parentBase subPath rest
    | some (.leaf .moved) => .error (.useAfterMove p)
    | some (.leaf .dropped) => .error (.useAfterDrop p)
    | _ => .error (.unknownBinding p)

/-- Re-key all ledger entries owned by `parentBase.(subPath ++ suffix)` to
`dest.suffix`. -/
def rekeyMoveOutLedger (parentBase dest : Name) (subPath : FieldPath)
    (ledger : List LedgerEntry) : List LedgerEntry :=
  ledger.map fun entry =>
    match entry.owner with
    | .field base path =>
      if base == parentBase then
        match stripStrictPrefix subPath path with
        | some suffix => { entry with owner := .field dest suffix }
        | none => entry
      else
        entry
    | .root _ => entry

/-- Transfer every leaf `parentBase.(subPath ++ suffix)` to `dest.suffix` and
leave `parentBase.(subPath ++ suffix)` as a `moved` hole. -/
def transferMoveOutLeaves (parentBase dest : Name) (subPath : FieldPath)
    (suffixes : List FieldPath) (b : Place → Option SlotBinding) :
    Place → Option SlotBinding :=
  suffixes.foldl
    (fun acc suffix =>
      let src := Place.field parentBase (subPath ++ suffix)
      let dst := Place.field dest suffix
      let prev := acc src
      let acc' := setBinding acc src (.leaf .moved)
      match prev with
      | some v => setBinding acc' dst v
      | none => acc')
    b

/-- **Sub-record partial-move step** mirroring `OwnershipState::move_out_record`. -/
def moveOutRecord (st : State) (parentBase : Name) (subPath : FieldPath)
    (dest : Name) : Except MoveOutError State :=
  match st.bindings (.root dest) with
  | some _ => .error (.bindingAlreadyExists dest)
  | none =>
    match st.bindings (.root parentBase) with
    | some (.aggregate parentLeaves) =>
      let suffixes := subrecordSuffixes subPath parentLeaves
      if suffixes.isEmpty then
        .error (.unknownBinding (.field parentBase subPath))
      else
        match checkSubrecordLeaves st parentBase subPath suffixes with
        | .error e => .error e
        | .ok () =>
          let b1 := transferMoveOutLeaves parentBase dest subPath suffixes st.bindings
          let b2 := setBinding b1 (.root dest) (.aggregate suffixes)
          .ok {
            bindings := b2
            ledger := rekeyMoveOutLedger parentBase dest subPath st.ledger
            borrowedResources := st.borrowedResources
          }
    | some .moved => .error (.useAfterMove (.root parentBase))
    | some .dropped => .error (.useAfterDrop (.root parentBase))
    | some (.borrowed _) => .error (.moveOfBorrow parentBase)
    | some (.owned _) => .error (.notAnAggregate parentBase)
    | _ => .error (.unknownBinding (.root parentBase))

/-- Check that no live leaf of `base` is currently borrowed; holes (`moved` /
`dropped`) are tolerated. Mirrors the first loop of `OwnershipState::drop_through`. -/
def checkDropThrough (st : State) (base : Name) :
    List FieldPath → Except MoveOutError Unit
  | [] => .ok ()
  | leaf :: rest =>
    let p := Place.field base leaf
    match st.bindings p with
    | some (.leaf (.owned r)) =>
      if st.borrowedResources r then
        .error (.dropWhileBorrowed p)
      else
        checkDropThrough st base rest
    | some (.leaf .moved) | some (.leaf .dropped) => checkDropThrough st base rest
    | _ => .error (.unknownBinding p)

/-- Drop-through an aggregate, releasing every live leaf of `base` from the
ledger and tolerating holes. Mirrors `OwnershipState::drop_through`. -/
def dropAggregate (st : State) (base : Name) : Except MoveOutError State :=
  match st.bindings (.root base) with
  | some (.aggregate leaves) =>
    match checkDropThrough st base leaves with
    | .error e => .error e
    | .ok () =>
      let b1 := leaves.foldl
        (fun acc leaf =>
          let p := Place.field base leaf
          match acc p with
          | some (.leaf (.owned _)) => setBinding acc p (.leaf .dropped)
          | _ => acc)
        st.bindings
      let b2 := setBinding b1 (.root base) .dropped
      let ledger' := st.ledger.filter fun entry =>
        match entry.owner with
        | .field b _ => !(b == base)
        | .root _ => true
      .ok {
        bindings := b2
        ledger := ledger'
        borrowedResources := st.borrowedResources
      }
  | some .moved => .error (.useAfterMove (.root base))
  | some .dropped => .error (.useAfterDrop (.root base))
  | _ => .error (.unknownBinding (.root base))

/-- Any leaf operation (read, write, move-out, or field drop) on a moved-out
parent leaf refuses fail-closed with `useAfterMove`. -/
inductive LeafAccess where
  | read
  | write
  | moveOut
  | dropField
  deriving DecidableEq, Repr

def checkLeafAccess (st : State) (p : Place) (_op : LeafAccess) :
    Except MoveOutError Unit :=
  match st.bindings p with
  | some (.leaf (.owned _)) => .ok ()
  | some (.leaf .moved) => .error (.useAfterMove p)
  | some (.leaf .dropped) => .error (.useAfterDrop p)
  | _ => .error (.unknownBinding p)

/-- Unpack a successful `moveOutRecord` into its exact output state and witnesses. -/
private theorem moveOutRecord_ok_spec
    {st st' : State} {parentBase dest : Name} {subPath : FieldPath}
    (hok : moveOutRecord st parentBase subPath dest = .ok st') :
    ∃ parentLeaves,
      st.bindings (.root dest) = none ∧
      st.bindings (.root parentBase) = some (.aggregate parentLeaves) ∧
      (subrecordSuffixes subPath parentLeaves).isEmpty = false ∧
      checkSubrecordLeaves st parentBase subPath (subrecordSuffixes subPath parentLeaves) = .ok () ∧
      st' = {
        bindings := setBinding
          (transferMoveOutLeaves parentBase dest subPath
            (subrecordSuffixes subPath parentLeaves) st.bindings)
          (.root dest) (.aggregate (subrecordSuffixes subPath parentLeaves))
        ledger := rekeyMoveOutLedger parentBase dest subPath st.ledger
        borrowedResources := st.borrowedResources
      } := by
  unfold moveOutRecord at hok
  cases hdest : st.bindings (.root dest) with
  | some _ => simp [hdest] at hok
  | none =>
    simp only [hdest] at hok
    cases hpar : st.bindings (.root parentBase) with
    | none => simp [hpar] at hok
    | some sb =>
      cases sb with
      | aggregate parentLeaves =>
        simp only [hpar] at hok
        cases hemp : (subrecordSuffixes subPath parentLeaves).isEmpty with
        | true => simp [hemp] at hok
        | false =>
          simp only [hemp, Bool.false_eq_true, ↓reduceIte] at hok
          cases hchk : checkSubrecordLeaves st parentBase subPath
              (subrecordSuffixes subPath parentLeaves) with
          | error e => simp [hchk] at hok
          | ok u =>
            cases u
            simp only [hchk, Except.ok.injEq] at hok
            exact ⟨parentLeaves, rfl, rfl, hemp, hchk, hok.symm⟩
      | leaf _ => simp [hpar] at hok
      | moved => simp [hpar] at hok
      | dropped => simp [hpar] at hok
      | borrowed _ => simp [hpar] at hok
      | owned _ => simp [hpar] at hok

/-! ### 1. Custody conservation (no leak, no double-free, siblings untouched) -/

theorem rekeyMoveOutLedger_length (parentBase dest : Name) (subPath : FieldPath)
    (ledger : List LedgerEntry) :
    (rekeyMoveOutLedger parentBase dest subPath ledger).length = ledger.length := by
  simp [rekeyMoveOutLedger]

theorem move_out_record_preserves_ledger_length
    (st st' : State) (parentBase dest : Name) (subPath : FieldPath)
    (hok : moveOutRecord st parentBase subPath dest = .ok st') :
    st'.ledger.length = st.ledger.length := by
  obtain ⟨_, _, _, _, _, rfl⟩ := moveOutRecord_ok_spec hok
  exact rekeyMoveOutLedger_length parentBase dest subPath st.ledger

theorem move_out_record_rekeys_every_subrecord_leaf
    (st st' : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (r : ResourceId)
    (hne : suffix ≠ [])
    (hok : moveOutRecord st parentBase subPath dest = .ok st')
    (hmem : ⟨r, .field parentBase (subPath ++ suffix)⟩ ∈ st.ledger) :
    ⟨r, .field dest suffix⟩ ∈ st'.ledger := by
  obtain ⟨_, _, _, _, _, rfl⟩ := moveOutRecord_ok_spec hok
  simp only [rekeyMoveOutLedger, List.mem_map]
  refine ⟨⟨r, .field parentBase (subPath ++ suffix)⟩, hmem, ?_⟩
  simp [stripStrictPrefix_append subPath suffix hne]

theorem move_out_record_leaves_no_entry_under_subpath
    (st st' : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (r : ResourceId)
    (hne_dest : dest ≠ parentBase)
    (hne_suf : suffix ≠ [])
    (hok : moveOutRecord st parentBase subPath dest = .ok st') :
    ⟨r, .field parentBase (subPath ++ suffix)⟩ ∉ st'.ledger := by
  obtain ⟨_, _, _, _, _, rfl⟩ := moveOutRecord_ok_spec hok
  simp only [rekeyMoveOutLedger, List.mem_map, not_exists, not_and]
  intro entry _ heq
  cases hown : entry.owner with
  | root _ =>
    have ho := congrArg LedgerEntry.owner heq
    simp [hown] at ho
  | field b p =>
    simp only [hown] at heq
    by_cases hb : b = parentBase
    · subst hb
      simp only [beq_self_eq_true, ↓reduceIte] at heq
      cases hs : stripStrictPrefix subPath p with
      | none =>
        simp only [hs] at heq
        have ho := congrArg LedgerEntry.owner heq
        rw [hown] at ho
        injection ho with _ hp
        subst hp
        rw [stripStrictPrefix_append subPath suffix hne_suf] at hs
        cases hs
      | some suf' =>
        simp only [hs] at heq
        injection heq with _ howner
        injection howner with hbase _
        exact hne_dest hbase
    · have hbf : (b == parentBase) = false := beq_false_of_ne hb
      simp only [hbf, Bool.false_eq_true, ↓reduceIte] at heq
      have ho := congrArg LedgerEntry.owner heq
      rw [hown] at ho
      injection ho with hbase _
      exact hb hbase

theorem move_out_record_preserves_sibling_entries
    (st st' : State) (parentBase dest : Name) (subPath : FieldPath)
    (entry : LedgerEntry)
    (hsib : ∀ p, entry.owner = .field parentBase p → stripStrictPrefix subPath p = none)
    (hok : moveOutRecord st parentBase subPath dest = .ok st')
    (hmem : entry ∈ st.ledger) :
    entry ∈ st'.ledger := by
  obtain ⟨_, _, _, _, _, rfl⟩ := moveOutRecord_ok_spec hok
  simp only [rekeyMoveOutLedger, List.mem_map]
  refine ⟨entry, hmem, ?_⟩
  cases hown : entry.owner with
  | root _ => rfl
  | field b p =>
    by_cases hb : b = parentBase
    · subst hb
      have hnone := hsib p hown
      simp [hnone]
    · have hbf : (b == parentBase) = false := beq_false_of_ne hb
      simp [hbf]

/-! ### 2. Hole tolerance and no double-drop on whole-record drop -/

private theorem transferMoveOutLeaves_marks_source_moved
    (parentBase dest : Name) (subPath : FieldPath)
    (hne_dest : dest ≠ parentBase)
    (suffixes : List FieldPath) (b : Place → Option SlotBinding)
    (suffix : FieldPath) (hmem : suffix ∈ suffixes) :
    transferMoveOutLeaves parentBase dest subPath suffixes b
      (.field parentBase (subPath ++ suffix)) = some (.leaf .moved) := by
  induction suffixes generalizing b with
  | nil => simp at hmem
  | cons s rest ih =>
    simp only [transferMoveOutLeaves, List.foldl_cons]
    rcases List.mem_cons.mp hmem with hEq | hrest
    · subst hEq
      have hstep :
          (match b (.field parentBase (subPath ++ suffix)) with
           | some v =>
             setBinding
               (setBinding b (.field parentBase (subPath ++ suffix)) (.leaf .moved))
               (.field dest suffix) v
           | none => setBinding b (.field parentBase (subPath ++ suffix)) (.leaf .moved))
          (.field parentBase (subPath ++ suffix)) = some (.leaf .moved) := by
        cases b (.field parentBase (subPath ++ suffix)) with
        | none => simp [setBinding]
        | some v =>
          have hne_place :
              (Place.field parentBase (subPath ++ suffix) == Place.field dest suffix) = false := by
            apply beq_false_of_ne
            intro h
            injection h with hb _
            exact hne_dest hb.symm
          simp [setBinding, hne_place]
      suffices hpres : ∀ (ls : List FieldPath) (acc : Place → Option SlotBinding),
          acc (.field parentBase (subPath ++ suffix)) = some (.leaf .moved) →
          transferMoveOutLeaves parentBase dest subPath ls acc
            (.field parentBase (subPath ++ suffix)) = some (.leaf .moved) by
        exact hpres rest _ hstep
      intro ls
      induction ls with
      | nil => intro acc hacc; exact hacc
      | cons t ts ihts =>
        intro acc hacc
        simp only [transferMoveOutLeaves, List.foldl_cons]
        apply ihts
        have hne_place :
            (Place.field parentBase (subPath ++ suffix) == Place.field dest t) = false := by
          apply beq_false_of_ne
          intro h
          injection h with hb _
          exact hne_dest hb.symm
        cases acc (.field parentBase (subPath ++ t)) with
        | none =>
          simp only [setBinding]
          split
          · rfl
          · exact hacc
        | some v =>
          simp only [setBinding, hne_place, Bool.false_eq_true, ↓reduceIte]
          split
          · rfl
          · exact hacc
    · exact ih _ hrest

private theorem transferMoveOutLeaves_preserves_root
    (parentBase dest : Name) (subPath : FieldPath)
    (suffixes : List FieldPath) (b : Place → Option SlotBinding) (n : Name) :
    transferMoveOutLeaves parentBase dest subPath suffixes b (.root n) = b (.root n) := by
  induction suffixes generalizing b with
  | nil => rfl
  | cons s rest ih =>
    unfold transferMoveOutLeaves
    simp only [List.foldl_cons]
    refine (ih _).trans ?_
    cases b (.field parentBase (subPath ++ s)) with
    | none => simp [setBinding]
    | some v => simp [setBinding]

theorem move_out_record_leaves_holes_in_parent
    (st st' : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (parentLeaves : List FieldPath)
    (hne_dest : dest ≠ parentBase)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hsuf : suffix ∈ subrecordSuffixes subPath parentLeaves)
    (hok : moveOutRecord st parentBase subPath dest = .ok st') :
    st'.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf .moved) := by
  obtain ⟨pl, _, hpar, _, _, rfl⟩ := moveOutRecord_ok_spec hok
  rw [hparent] at hpar
  injection hpar with hagg
  injection hagg with hpl
  subst hpl
  simp only [setBinding]
  exact transferMoveOutLeaves_marks_source_moved parentBase dest subPath hne_dest
    (subrecordSuffixes subPath parentLeaves) st.bindings suffix hsuf

theorem move_out_record_keeps_parent_live
    (st st' : State) (parentBase dest : Name) (subPath : FieldPath)
    (parentLeaves : List FieldPath)
    (hne_dest : dest ≠ parentBase)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hok : moveOutRecord st parentBase subPath dest = .ok st') :
    st'.bindings (.root parentBase) = some (.aggregate parentLeaves) := by
  obtain ⟨_, _, _, _, _, rfl⟩ := moveOutRecord_ok_spec hok
  have hne : (Place.root parentBase == Place.root dest) = false := by
    apply beq_false_of_ne
    intro h; injection h with hb; exact hne_dest hb.symm
  simp only [setBinding, hne, Bool.false_eq_true, ↓reduceIte]
  rw [transferMoveOutLeaves_preserves_root, hparent]

/-- Dropping `parentBase` skips every moved-out leaf hole and leaves every
entry owned by `dest` untouched in the ledger (zero double-drop). -/
theorem drop_parent_after_move_out_preserves_dest_entries
    (st st' : State) (parentBase dest : Name) (suffix : FieldPath) (r : ResourceId)
    (hne_dest : dest ≠ parentBase)
    (hdrop : dropAggregate st parentBase = .ok st')
    (hmem : ⟨r, .field dest suffix⟩ ∈ st.ledger) :
    ⟨r, .field dest suffix⟩ ∈ st'.ledger := by
  unfold dropAggregate at hdrop
  cases hpar : st.bindings (.root parentBase) with
  | none => simp [hpar] at hdrop
  | some sb =>
    cases sb with
    | aggregate leaves =>
      simp only [hpar] at hdrop
      cases hchk : checkDropThrough st parentBase leaves with
      | error e => simp [hchk] at hdrop
      | ok u =>
        cases u
        simp only [hchk, Except.ok.injEq] at hdrop
        subst hdrop
        simp only [List.mem_filter]
        refine ⟨hmem, ?_⟩
        have hbf : (dest == parentBase) = false := beq_false_of_ne hne_dest
        simp [hbf]
    | leaf _ => simp [hpar] at hdrop
    | moved => simp [hpar] at hdrop
    | dropped => simp [hpar] at hdrop
    | borrowed _ => simp [hpar] at hdrop
    | owned _ => simp [hpar] at hdrop

/-- `checkDropThrough` tolerates `moved` holes directly. -/
theorem drop_parent_tolerates_moved_holes
    (st : State) (base : Name) (leaf : FieldPath) (rest : List FieldPath)
    (hhole : st.bindings (.field base leaf) = some (.leaf .moved))
    (hrest : checkDropThrough st base rest = .ok ()) :
    checkDropThrough st base (leaf :: rest) = .ok () := by
  simp [checkDropThrough, hhole, hrest]

/-! ### 3. Fail-closed preconditions -/

private theorem checkSubrecordLeaves_error_of_mem_moved
    (st : State) (parentBase : Name) (subPath : FieldPath)
    (suffixes : List FieldPath) (suffix : FieldPath)
    (hmem : suffix ∈ suffixes)
    (hmoved : st.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf .moved)) :
    ∃ e, checkSubrecordLeaves st parentBase subPath suffixes = .error e := by
  induction suffixes with
  | nil => simp at hmem
  | cons s rest ih =>
    simp only [checkSubrecordLeaves]
    rcases List.mem_cons.mp hmem with rfl | hrest
    · simp [hmoved]
    · split
      · split
        · exact ⟨_, rfl⟩
        · exact ih hrest
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩

private theorem checkSubrecordLeaves_error_of_mem_dropped
    (st : State) (parentBase : Name) (subPath : FieldPath)
    (suffixes : List FieldPath) (suffix : FieldPath)
    (hmem : suffix ∈ suffixes)
    (hdropped : st.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf .dropped)) :
    ∃ e, checkSubrecordLeaves st parentBase subPath suffixes = .error e := by
  induction suffixes with
  | nil => simp at hmem
  | cons s rest ih =>
    simp only [checkSubrecordLeaves]
    rcases List.mem_cons.mp hmem with rfl | hrest
    · simp [hdropped]
    · split
      · split
        · exact ⟨_, rfl⟩
        · exact ih hrest
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩

private theorem checkSubrecordLeaves_error_of_mem_borrowed
    (st : State) (parentBase : Name) (subPath : FieldPath)
    (suffixes : List FieldPath) (suffix : FieldPath) (r : ResourceId)
    (hmem : suffix ∈ suffixes)
    (howned : st.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf (.owned r)))
    (hbor : st.borrowedResources r = true) :
    ∃ e, checkSubrecordLeaves st parentBase subPath suffixes = .error e := by
  induction suffixes with
  | nil => simp at hmem
  | cons s rest ih =>
    simp only [checkSubrecordLeaves]
    rcases List.mem_cons.mp hmem with rfl | hrest
    · simp [howned, hbor]
    · split
      · split
        · exact ⟨_, rfl⟩
        · exact ih hrest
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩
      · exact ⟨_, rfl⟩

theorem move_out_from_already_moved_leaf_refuses
    (st : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (parentLeaves : List FieldPath)
    (hfresh : st.bindings (.root dest) = none)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hsuf : suffix ∈ subrecordSuffixes subPath parentLeaves)
    (hmoved : st.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf .moved)) :
    ∃ e, moveOutRecord st parentBase subPath dest = .error e := by
  have hnonempty : (subrecordSuffixes subPath parentLeaves).isEmpty = false := by
    cases h : subrecordSuffixes subPath parentLeaves with
    | nil => simp [h] at hsuf
    | cons _ _ => rfl
  obtain ⟨e, herr⟩ :=
    checkSubrecordLeaves_error_of_mem_moved st parentBase subPath
      (subrecordSuffixes subPath parentLeaves) suffix hsuf hmoved
  refine ⟨e, ?_⟩
  simp [moveOutRecord, hfresh, hparent, hnonempty, herr]

theorem move_out_from_dropped_leaf_refuses
    (st : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (parentLeaves : List FieldPath)
    (hfresh : st.bindings (.root dest) = none)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hsuf : suffix ∈ subrecordSuffixes subPath parentLeaves)
    (hdropped : st.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf .dropped)) :
    ∃ e, moveOutRecord st parentBase subPath dest = .error e := by
  have hnonempty : (subrecordSuffixes subPath parentLeaves).isEmpty = false := by
    cases h : subrecordSuffixes subPath parentLeaves with
    | nil => simp [h] at hsuf
    | cons _ _ => rfl
  obtain ⟨e, herr⟩ :=
    checkSubrecordLeaves_error_of_mem_dropped st parentBase subPath
      (subrecordSuffixes subPath parentLeaves) suffix hsuf hdropped
  refine ⟨e, ?_⟩
  simp [moveOutRecord, hfresh, hparent, hnonempty, herr]

theorem move_out_from_borrowed_leaf_refuses
    (st : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (parentLeaves : List FieldPath) (r : ResourceId)
    (hfresh : st.bindings (.root dest) = none)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hsuf : suffix ∈ subrecordSuffixes subPath parentLeaves)
    (howned : st.bindings (.field parentBase (subPath ++ suffix)) = some (.leaf (.owned r)))
    (hbor : st.borrowedResources r = true) :
    ∃ e, moveOutRecord st parentBase subPath dest = .error e := by
  have hnonempty : (subrecordSuffixes subPath parentLeaves).isEmpty = false := by
    cases h : subrecordSuffixes subPath parentLeaves with
    | nil => simp [h] at hsuf
    | cons _ _ => rfl
  obtain ⟨e, herr⟩ :=
    checkSubrecordLeaves_error_of_mem_borrowed st parentBase subPath
      (subrecordSuffixes subPath parentLeaves) suffix r hsuf howned hbor
  refine ⟨e, ?_⟩
  simp [moveOutRecord, hfresh, hparent, hnonempty, herr]

theorem move_out_from_moved_or_dropped_parent_refuses
    (st : State) (parentBase dest : Name) (subPath : FieldPath)
    (hfresh : st.bindings (.root dest) = none)
    (hdead : st.bindings (.root parentBase) = some .moved ∨
             st.bindings (.root parentBase) = some .dropped) :
    ∃ e, moveOutRecord st parentBase subPath dest = .error e := by
  rcases hdead with hm | hd
  · exact ⟨.useAfterMove (.root parentBase), by simp [moveOutRecord, hfresh, hm]⟩
  · exact ⟨.useAfterDrop (.root parentBase), by simp [moveOutRecord, hfresh, hd]⟩

theorem move_out_into_existing_binding_refuses
    (st : State) (parentBase dest : Name) (subPath : FieldPath) (v : SlotBinding)
    (hexists : st.bindings (.root dest) = some v) :
    moveOutRecord st parentBase subPath dest = .error (.bindingAlreadyExists dest) := by
  simp [moveOutRecord, hexists]

/-! ### 4. Fail-closed use-after-move and double-move -/

theorem moved_out_subrecord_leaf_refuses_every_use
    (st st' : State) (parentBase dest : Name) (subPath suffix : FieldPath)
    (parentLeaves : List FieldPath) (op : LeafAccess)
    (hne_dest : dest ≠ parentBase)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hsuf : suffix ∈ subrecordSuffixes subPath parentLeaves)
    (hok : moveOutRecord st parentBase subPath dest = .ok st') :
    checkLeafAccess st' (.field parentBase (subPath ++ suffix)) op =
      .error (.useAfterMove (.field parentBase (subPath ++ suffix))) := by
  have hhole :=
    move_out_record_leaves_holes_in_parent st st' parentBase dest subPath suffix
      parentLeaves hne_dest hparent hsuf hok
  simp [checkLeafAccess, hhole]

theorem double_move_out_same_subrecord_refuses
    (st st' : State) (parentBase dest1 dest2 : Name) (subPath suffix : FieldPath)
    (parentLeaves : List FieldPath)
    (hne_dest1 : dest1 ≠ parentBase)
    (hfresh2 : st'.bindings (.root dest2) = none)
    (hparent : st.bindings (.root parentBase) = some (.aggregate parentLeaves))
    (hsuf : suffix ∈ subrecordSuffixes subPath parentLeaves)
    (hok : moveOutRecord st parentBase subPath dest1 = .ok st') :
    ∃ e, moveOutRecord st' parentBase subPath dest2 = .error e := by
  have hlive :=
    move_out_record_keeps_parent_live st st' parentBase dest1 subPath parentLeaves
      hne_dest1 hparent hok
  have hhole :=
    move_out_record_leaves_holes_in_parent st st' parentBase dest1 subPath suffix
      parentLeaves hne_dest1 hparent hsuf hok
  exact move_out_from_already_moved_leaf_refuses st' parentBase dest2 subPath suffix
    parentLeaves hfresh2 hlive hsuf hhole

end QCore.NestedOwnedSubrecordMove
