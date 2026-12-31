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

/-! Whole sub-record field write (card `W48-QR-RECORD-FIELD-WHOLE-WRITE`):
`o.inner = k;` for a scalar sub-record (by the copy rule) and
`o.inner = move k;` for an owning sub-record (by the sub-record refill rule,
`OwnershipOp::RefillRecord`).

Six properties are proved here, matching the Rust IR in `ownership.rs`:

1. **Ownership conservation (no leak, no double-free).** Refilling a sub-record
   path `targetBase.subPath` from a live aggregate `source` re-keys every live
   ledger entry owned by `source.<leaf>` to `targetBase.(subPath ++ <leaf>)`,
   leaves every sibling entry untouched, and preserves the exact live ledger
   entry count (`rekeySubrecordLedger_length`,
   `refill_record_preserves_ledger_length`,
   `refill_record_rekeys_every_source_leaf`,
   `refill_record_leaves_no_entry_on_source`,
   `refill_record_preserves_sibling_entries`).
2. **No leak of overwritten live leaf.** If any owned leaf under
   `targetBase.subPath` is still live (`owned`), `refillRecord` refuses
   fail-closed with `overwriteOfLiveField` (`refill_over_live_leaf_refuses`).
3. **Fail-closed source preconditions.** If `source` is already moved/dropped,
   or if any leaf of `source` is a hole (`moved`/`dropped`) or currently
   borrowed, `refillRecord` refuses fail-closed
   (`refill_from_moved_or_dropped_source_refuses`,
   `refill_from_hole_leaf_refuses`, `refill_from_borrowed_leaf_refuses`).
4. **Fail-closed use-after-move on `source`.** After `refillRecord`, `source`
   and every leaf of `source` are `moved`, so every subsequent use of `source`
   or `source.<leaf>` refuses with `useAfterMove`
   (`refill_record_marks_source_moved`, `refilled_source_refuses_every_use`,
   `refilled_source_leaf_refuses_every_use`).
5. **Copy without `move` on an owning sub-record refuses.** Writing an owning
   sub-record without `move` routes through `copyOfOwned` and refuses
   (`copy_owning_subrecord_without_move_refuses`).
6. **Scalar sub-record copy preserves ownership.** Copying a scalar sub-record
   into `o.inner` checks only that `o` is live (if `o` is an owning aggregate)
   and leaves the ledger and all owned bindings completely unchanged
   (`scalar_subrecord_copy_preserves_ownership`). -/

namespace QCore.RecordFieldWholeWrite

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

inductive RefillError where
  | overwriteOfLiveField (p : Place)
  | useAfterMove (p : Place)
  | useAfterDrop (p : Place)
  | moveWhileBorrowed (p : Place)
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
  borrowedResources : ResourceId → Bool

def setBinding (b : Place → Option SlotBinding) (p : Place) (v : SlotBinding) :
    Place → Option SlotBinding :=
  fun q => if q == p then some v else b q

/-- Check that every target leaf under `targetBase.subPath` is currently a hole
(`moved` or `dropped`). Refuses fail-closed on the first still-live leaf. -/
def checkTargetHoles (b : Place → Option SlotBinding) (targetBase : Name)
    (subPath : FieldPath) : List FieldPath → Except RefillError Unit
  | [] => .ok ()
  | leaf :: rest =>
    let p := Place.field targetBase (subPath ++ leaf)
    match b p with
    | some (.leaf .moved) | some (.leaf .dropped) => checkTargetHoles b targetBase subPath rest
    | some (.leaf (.owned _)) => .error (.overwriteOfLiveField p)
    | _ => .error (.unknownBinding p)

/-- Check that every leaf of `source` is currently live (`owned`) and unborrowed. -/
def checkSourceLeaves (st : State) (source : Name) :
    List FieldPath → Except RefillError Unit
  | [] => .ok ()
  | leaf :: rest =>
    let p := Place.field source leaf
    match st.bindings p with
    | some (.leaf (.owned r)) =>
      if st.borrowedResources r then
        .error (.moveWhileBorrowed p)
      else
        checkSourceLeaves st source rest
    | some (.leaf .moved) => .error (.useAfterMove p)
    | some (.leaf .dropped) => .error (.useAfterDrop p)
    | _ => .error (.unknownBinding p)

/-- Re-key all ledger entries owned by `source.<leaf>` to
`targetBase.(subPath ++ <leaf>)`. -/
def rekeySubrecordLedger (source targetBase : Name) (subPath : FieldPath)
    (ledger : List LedgerEntry) : List LedgerEntry :=
  ledger.map fun entry =>
    match entry.owner with
    | .field base leaf =>
      if base == source then
        { entry with owner := .field targetBase (subPath ++ leaf) }
      else
        entry
    | .root _ => entry

/-- Transfer every leaf of `source` into `targetBase.(subPath ++ leaf)` and
mark every source leaf `moved`. -/
def transferSubrecordLeaves (source targetBase : Name) (subPath : FieldPath)
    (leaves : List FieldPath) (b : Place → Option SlotBinding) :
    Place → Option SlotBinding :=
  leaves.foldl
    (fun acc leaf =>
      let prev := acc (.field source leaf)
      let acc' := setBinding acc (.field source leaf) (.leaf .moved)
      match prev with
      | some v => setBinding acc' (.field targetBase (subPath ++ leaf)) v
      | none => acc')
    b

/-- **Owning sub-record refill step** mirroring `OwnershipState::refill_record`. -/
def refillRecord (st : State) (source targetBase : Name) (subPath : FieldPath) :
    Except RefillError State :=
  match st.bindings (.root targetBase) with
  | some (.aggregate _) =>
    match st.bindings (.root source) with
    | some (.aggregate srcLeaves) =>
      match checkTargetHoles st.bindings targetBase subPath srcLeaves with
      | .error e => .error e
      | .ok () =>
        match checkSourceLeaves st source srcLeaves with
        | .error e => .error e
        | .ok () =>
          let b1 := transferSubrecordLeaves source targetBase subPath srcLeaves st.bindings
          let b2 := setBinding b1 (.root source) .moved
          .ok {
            bindings := b2
            ledger := rekeySubrecordLedger source targetBase subPath st.ledger
            borrowedResources := st.borrowedResources
          }
    | some .moved => .error (.useAfterMove (.root source))
    | some .dropped => .error (.useAfterDrop (.root source))
    | some (.borrowed _) => .error (.moveOfBorrow source)
    | some (.owned _) => .error (.notAnAggregate source)
    | some (.leaf _) => .error (.notAnAggregate source)
    | none => .error (.unknownBinding (.root source))
  | some .moved => .error (.useAfterMove (.root targetBase))
  | some .dropped => .error (.useAfterDrop (.root targetBase))
  | some _ => .error (.notAnAggregate targetBase)
  | none => .error (.unknownBinding (.root targetBase))

/-- **Scalar sub-record copy step** (`o.inner = k;` where `inner` owns nothing):
checks that `targetBase` is live if it is an owning aggregate, and leaves
ownership state unchanged. -/
def copyScalarSubrecord (st : State) (targetBase : Name) (targetIsOwning : Bool) :
    Except RefillError State :=
  if !targetIsOwning then
    .ok st
  else
    match st.bindings (.root targetBase) with
    | some (.aggregate _) => .ok st
    | some .moved => .error (.useAfterMove (.root targetBase))
    | some .dropped => .error (.useAfterDrop (.root targetBase))
    | some _ => .error (.notAnAggregate targetBase)
    | none => .error (.unknownBinding (.root targetBase))

/-- Any subsequent use of a root binding (access, drop, copy, refill). -/
inductive RootUse where
  | accessRecord
  | dropRecord
  | copyRecord
  | refillInto (targetBase : Name) (subPath : FieldPath)
  deriving DecidableEq, Repr

/-- Any subsequent use of a field leaf (read, write, move-out, drop-field). -/
inductive LeafUse where
  | readField
  | writeField
  | moveOut
  | dropField
  deriving DecidableEq, Repr

def checkRootUse (st : State) (n : Name) (u : RootUse) : Except RefillError Unit :=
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
    Except RefillError Unit :=
  match st.bindings (.field base path) with
  | some (.leaf (.owned _)) => .ok ()
  | some (.leaf .moved) => .error (.useAfterMove (.field base path))
  | some (.leaf .dropped) => .error (.useAfterDrop (.field base path))
  | some .moved => .error (.useAfterMove (.field base path))
  | some .dropped => .error (.useAfterDrop (.field base path))
  | some _ => .error (.notAnAggregate base)
  | none => .error (.unknownBinding (.field base path))

/-! ## 1. Ownership conservation: no leak, no double-free -/

theorem rekeySubrecordLedger_length (source targetBase : Name) (subPath : FieldPath)
    (ledger : List LedgerEntry) :
    (rekeySubrecordLedger source targetBase subPath ledger).length = ledger.length := by
  simp [rekeySubrecordLedger]

theorem refill_record_preserves_ledger_length
    (st st' : State) (source targetBase : Name) (subPath : FieldPath)
    (h : refillRecord st source targetBase subPath = .ok st') :
    st'.ledger.length = st.ledger.length := by
  unfold refillRecord at h
  cases ht : st.bindings (.root targetBase) with
  | none => simp [ht] at h
  | some tv =>
    cases tv with
    | aggregate _ =>
      simp [ht] at h
      cases hs : st.bindings (.root source) with
      | none => simp [hs] at h
      | some sv =>
        cases sv with
        | aggregate srcLeaves =>
          simp [hs] at h
          cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
          | error e => simp [hh] at h
          | ok _ =>
            simp [hh] at h
            cases hl : checkSourceLeaves st source srcLeaves with
            | error e => simp [hl] at h
            | ok _ =>
              simp [hl] at h
              cases h
              exact rekeySubrecordLedger_length source targetBase subPath st.ledger
        | leaf _ | moved | dropped | borrowed _ | owned _ => simp [hs] at h
    | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

theorem refill_record_rekeys_every_source_leaf
    (st st' : State) (source targetBase : Name) (subPath leaf : FieldPath)
    (r : ResourceId)
    (h : refillRecord st source targetBase subPath = .ok st')
    (hin : LedgerEntry.mk r (.field source leaf) ∈ st.ledger) :
    LedgerEntry.mk r (.field targetBase (subPath ++ leaf)) ∈ st'.ledger := by
  unfold refillRecord at h
  cases ht : st.bindings (.root targetBase) with
  | none => simp [ht] at h
  | some tv =>
    cases tv with
    | aggregate _ =>
      simp [ht] at h
      cases hs : st.bindings (.root source) with
      | none => simp [hs] at h
      | some sv =>
        cases sv with
        | aggregate srcLeaves =>
          simp [hs] at h
          cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
          | error e => simp [hh] at h
          | ok _ =>
            simp [hh] at h
            cases hl : checkSourceLeaves st source srcLeaves with
            | error e => simp [hl] at h
            | ok _ =>
              simp [hl] at h
              cases h
              unfold rekeySubrecordLedger
              refine List.mem_map.mpr ?_
              refine ⟨LedgerEntry.mk r (.field source leaf), hin, ?_⟩
              simp
        | leaf _ | moved | dropped | borrowed _ | owned _ => simp [hs] at h
    | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

theorem refill_record_leaves_no_entry_on_source
    (st st' : State) (source targetBase : Name) (subPath : FieldPath)
    (hne : source ≠ targetBase)
    (h : refillRecord st source targetBase subPath = .ok st')
    (r : ResourceId) (leaf : FieldPath) :
    LedgerEntry.mk r (.field source leaf) ∉ st'.ledger := by
  unfold refillRecord at h
  cases ht : st.bindings (.root targetBase) with
  | none => simp [ht] at h
  | some tv =>
    cases tv with
    | aggregate _ =>
      simp [ht] at h
      cases hs : st.bindings (.root source) with
      | none => simp [hs] at h
      | some sv =>
        cases sv with
        | aggregate srcLeaves =>
          simp [hs] at h
          cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
          | error e => simp [hh] at h
          | ok _ =>
            simp [hh] at h
            cases hl : checkSourceLeaves st source srcLeaves with
            | error e => simp [hl] at h
            | ok _ =>
              simp [hl] at h
              cases h
              intro hmem
              unfold rekeySubrecordLedger at hmem
              rcases List.mem_map.mp hmem with ⟨e, _, heq⟩
              cases ho : e.owner with
              | root n =>
                simp [ho] at heq
                rw [heq] at ho
                simp at ho
              | field base p =>
                simp [ho] at heq
                by_cases hbase : base = source
                · simp [hbase] at heq
                  exact hne heq.2.1.symm
                · simp [hbase] at heq
                  rw [heq] at ho
                  simp at ho
                  exact hbase ho.1.symm
        | leaf _ | moved | dropped | borrowed _ | owned _ => simp [hs] at h
    | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

theorem refill_record_preserves_sibling_entries
    (st st' : State) (source targetBase : Name) (subPath : FieldPath)
    (e : LedgerEntry)
    (h : refillRecord st source targetBase subPath = .ok st')
    (hin : e ∈ st.ledger)
    (hnotSrc : ∀ p, e.owner ≠ .field source p) :
    e ∈ st'.ledger := by
  unfold refillRecord at h
  cases ht : st.bindings (.root targetBase) with
  | none => simp [ht] at h
  | some tv =>
    cases tv with
    | aggregate _ =>
      simp [ht] at h
      cases hs : st.bindings (.root source) with
      | none => simp [hs] at h
      | some sv =>
        cases sv with
        | aggregate srcLeaves =>
          simp [hs] at h
          cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
          | error err => simp [hh] at h
          | ok _ =>
            simp [hh] at h
            cases hl : checkSourceLeaves st source srcLeaves with
            | error err => simp [hl] at h
            | ok _ =>
              simp [hl] at h
              cases h
              unfold rekeySubrecordLedger
              refine List.mem_map.mpr ⟨e, hin, ?_⟩
              cases ho : e.owner with
              | root n => rfl
              | field base p =>
                have hne : base ≠ source := by
                  intro heq
                  subst heq
                  exact hnotSrc p ho
                simp [hne]
        | leaf _ | moved | dropped | borrowed _ | owned _ => simp [hs] at h
    | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

/-! ## 2. No leak of overwritten live leaf -/

theorem checkTargetHoles_refuses_live_leaf
    (b : Place → Option SlotBinding) (targetBase : Name) (subPath : FieldPath)
    (leaves : List FieldPath) (leaf : FieldPath) (r : ResourceId)
    (hmem : leaf ∈ leaves)
    (hlive : b (.field targetBase (subPath ++ leaf)) = some (.leaf (.owned r))) :
    ∃ err, checkTargetHoles b targetBase subPath leaves = .error err := by
  induction leaves with
  | nil => cases hmem
  | cons hd tl ih =>
    unfold checkTargetHoles
    rcases List.mem_cons.mp hmem with rfl | htl
    · simp [hlive]
    · cases hhd : b (.field targetBase (subPath ++ hd)) with
      | none => simp [hhd]
      | some val =>
        cases val with
        | leaf ls =>
          cases ls with
          | owned _ => simp [hhd]
          | moved =>
            simp only [hhd]
            exact ih htl
          | dropped =>
            simp only [hhd]
            exact ih htl
        | aggregate _ | moved | dropped | borrowed _ | owned _ => simp [hhd]

/-- If any owned leaf under `targetBase.subPath` is still live (`owned`),
`refillRecord` refuses fail-closed (never overwriting/leaking a live buffer). -/
theorem refill_over_live_leaf_refuses
    (st : State) (source targetBase : Name) (subPath : FieldPath)
    (tLeaves srcLeaves : List FieldPath) (leaf : FieldPath) (r : ResourceId)
    (ht : st.bindings (.root targetBase) = some (.aggregate tLeaves))
    (hs : st.bindings (.root source) = some (.aggregate srcLeaves))
    (hmem : leaf ∈ srcLeaves)
    (hlive : st.bindings (.field targetBase (subPath ++ leaf)) = some (.leaf (.owned r))) :
    ∃ err, refillRecord st source targetBase subPath = .error err := by
  unfold refillRecord
  rw [ht, hs]
  rcases checkTargetHoles_refuses_live_leaf st.bindings targetBase subPath srcLeaves leaf r
    hmem hlive with ⟨err, herr⟩
  exact ⟨err, by simp [herr]⟩

/-! ## 3. Fail-closed source preconditions -/

theorem checkSourceLeaves_refuses_hole
    (st : State) (source : Name) (leaves : List FieldPath) (leaf : FieldPath)
    (hmem : leaf ∈ leaves)
    (hhole : st.bindings (.field source leaf) = some (.leaf .moved) ∨
             st.bindings (.field source leaf) = some (.leaf .dropped)) :
    ∃ err, checkSourceLeaves st source leaves = .error err := by
  induction leaves with
  | nil => cases hmem
  | cons hd tl ih =>
    unfold checkSourceLeaves
    rcases List.mem_cons.mp hmem with rfl | htl
    · rcases hhole with hm | hd'
      · simp [hm]
      · simp [hd']
    · cases hhd : st.bindings (.field source hd) with
      | none => simp [hhd]
      | some val =>
        cases val with
        | leaf ls =>
          cases ls with
          | owned r =>
            cases hb : st.borrowedResources r with
            | true => simp [hhd, hb]
            | false =>
              simp only [hhd, hb, Bool.false_eq_true, ↓reduceIte]
              exact ih htl
          | moved | dropped => simp [hhd]
        | aggregate _ | moved | dropped | borrowed _ | owned _ => simp [hhd]

theorem checkSourceLeaves_refuses_borrowed
    (st : State) (source : Name) (leaves : List FieldPath) (leaf : FieldPath) (r : ResourceId)
    (hmem : leaf ∈ leaves)
    (hlive : st.bindings (.field source leaf) = some (.leaf (.owned r)))
    (hbor : st.borrowedResources r = true) :
    ∃ err, checkSourceLeaves st source leaves = .error err := by
  induction leaves with
  | nil => cases hmem
  | cons hd tl ih =>
    unfold checkSourceLeaves
    rcases List.mem_cons.mp hmem with rfl | htl
    · simp [hlive, hbor]
    · cases hhd : st.bindings (.field source hd) with
      | none => simp [hhd]
      | some val =>
        cases val with
        | leaf ls =>
          cases ls with
          | owned r' =>
            cases hb : st.borrowedResources r' with
            | true => simp [hhd, hb]
            | false =>
              simp only [hhd, hb, Bool.false_eq_true, ↓reduceIte]
              exact ih htl
          | moved | dropped => simp [hhd]
        | aggregate _ | moved | dropped | borrowed _ | owned _ => simp [hhd]

theorem refill_from_hole_leaf_refuses
    (st : State) (source targetBase : Name) (subPath : FieldPath)
    (tLeaves srcLeaves : List FieldPath) (leaf : FieldPath)
    (ht : st.bindings (.root targetBase) = some (.aggregate tLeaves))
    (hs : st.bindings (.root source) = some (.aggregate srcLeaves))
    (hmem : leaf ∈ srcLeaves)
    (hhole : st.bindings (.field source leaf) = some (.leaf .moved) ∨
             st.bindings (.field source leaf) = some (.leaf .dropped)) :
    ∃ err, refillRecord st source targetBase subPath = .error err := by
  unfold refillRecord
  rw [ht, hs]
  cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
  | error e => exact ⟨e, by simp [hh]⟩
  | ok _ =>
    rcases checkSourceLeaves_refuses_hole st source srcLeaves leaf hmem hhole with ⟨err, herr⟩
    exact ⟨err, by simp [hh, herr]⟩

theorem refill_from_borrowed_leaf_refuses
    (st : State) (source targetBase : Name) (subPath : FieldPath)
    (tLeaves srcLeaves : List FieldPath) (leaf : FieldPath) (r : ResourceId)
    (ht : st.bindings (.root targetBase) = some (.aggregate tLeaves))
    (hs : st.bindings (.root source) = some (.aggregate srcLeaves))
    (hmem : leaf ∈ srcLeaves)
    (hlive : st.bindings (.field source leaf) = some (.leaf (.owned r)))
    (hbor : st.borrowedResources r = true) :
    ∃ err, refillRecord st source targetBase subPath = .error err := by
  unfold refillRecord
  rw [ht, hs]
  cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
  | error e => exact ⟨e, by simp [hh]⟩
  | ok _ =>
    rcases checkSourceLeaves_refuses_borrowed st source srcLeaves leaf r hmem hlive hbor with
      ⟨err, herr⟩
    exact ⟨err, by simp [hh, herr]⟩

theorem refill_from_moved_or_dropped_source_refuses
    (st : State) (source targetBase : Name) (subPath : FieldPath)
    (tLeaves : List FieldPath)
    (ht : st.bindings (.root targetBase) = some (.aggregate tLeaves))
    (hs : st.bindings (.root source) = some .moved ∨ st.bindings (.root source) = some .dropped) :
    ∃ err, refillRecord st source targetBase subPath = .error err := by
  unfold refillRecord
  rw [ht]
  rcases hs with hm | hd
  · exact ⟨.useAfterMove (.root source), by simp [hm]⟩
  · exact ⟨.useAfterDrop (.root source), by simp [hd]⟩

/-! ## 4. Fail-closed use-after-move on `source` and its leaves -/

theorem refill_record_marks_source_moved
    (st st' : State) (source targetBase : Name) (subPath : FieldPath)
    (h : refillRecord st source targetBase subPath = .ok st') :
    st'.bindings (.root source) = some .moved := by
  unfold refillRecord at h
  cases ht : st.bindings (.root targetBase) with
  | none => simp [ht] at h
  | some tv =>
    cases tv with
    | aggregate _ =>
      simp [ht] at h
      cases hs : st.bindings (.root source) with
      | none => simp [hs] at h
      | some sv =>
        cases sv with
        | aggregate srcLeaves =>
          simp [hs] at h
          cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
          | error e => simp [hh] at h
          | ok _ =>
            simp [hh] at h
            cases hl : checkSourceLeaves st source srcLeaves with
            | error e => simp [hl] at h
            | ok _ =>
              simp [hl] at h
              cases h
              simp [setBinding]
        | leaf _ | moved | dropped | borrowed _ | owned _ => simp [hs] at h
    | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

theorem refilled_source_refuses_every_use
    (st st' : State) (source targetBase : Name) (subPath : FieldPath)
    (h : refillRecord st source targetBase subPath = .ok st')
    (u : RootUse) :
    checkRootUse st' source u = .error (.useAfterMove (.root source)) := by
  have hm := refill_record_marks_source_moved st st' source targetBase subPath h
  simp [checkRootUse, hm]

private theorem transferSubrecordLeaves_sets_source_leaf_moved
    (source targetBase : Name) (subPath : FieldPath)
    (hne : source ≠ targetBase)
    (leaves : List FieldPath) (b : Place → Option SlotBinding) (leaf : FieldPath)
    (hmem : leaf ∈ leaves) :
    transferSubrecordLeaves source targetBase subPath leaves b (.field source leaf) =
      some (.leaf .moved) := by
  unfold transferSubrecordLeaves
  induction leaves generalizing b with
  | nil => cases hmem
  | cons hd tl ih =>
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp hmem with rfl | htl
    · have hbase :
          (match b (.field source leaf) with
           | some v =>
             setBinding (setBinding b (.field source leaf) (.leaf .moved))
               (.field targetBase (subPath ++ leaf)) v
           | none => setBinding b (.field source leaf) (.leaf .moved))
          (.field source leaf) = some (.leaf .moved) := by
        cases hb : b (.field source leaf) with
        | none => simp [setBinding]
        | some v => simp [setBinding, hne]
      have hpres :
          ∀ (rest : List FieldPath) (acc : Place → Option SlotBinding),
            acc (.field source leaf) = some (.leaf .moved) →
            (rest.foldl
              (fun acc p =>
                let prev := acc (.field source p)
                let acc' := setBinding acc (.field source p) (.leaf .moved)
                match prev with
                | some v => setBinding acc' (.field targetBase (subPath ++ p)) v
                | none => acc')
              acc) (.field source leaf) = some (.leaf .moved) := by
        intro rest
        induction rest with
        | nil => intro acc hacc; exact hacc
        | cons rhd rtl rih =>
          intro acc hacc
          simp only [List.foldl_cons]
          apply rih
          cases hprev : acc (.field source rhd) with
          | none =>
            by_cases hpeq : leaf = rhd
            · subst hpeq; simp [setBinding]
            · simp [setBinding, hpeq, hacc]
          | some v =>
            by_cases hpeq : leaf = rhd
            · subst hpeq; simp [setBinding, hne]
            · simp [setBinding, hne, hpeq, hacc]
      exact hpres tl _ hbase
    · exact ih _ htl

theorem refilled_source_leaf_refuses_every_use
    (st st' : State) (source targetBase : Name) (subPath : FieldPath)
    (srcLeaves : List FieldPath) (leaf : FieldPath)
    (hne : source ≠ targetBase)
    (hs : st.bindings (.root source) = some (.aggregate srcLeaves))
    (hmem : leaf ∈ srcLeaves)
    (h : refillRecord st source targetBase subPath = .ok st')
    (u : LeafUse) :
    checkLeafUse st' source leaf u = .error (.useAfterMove (.field source leaf)) := by
  unfold refillRecord at h
  cases ht : st.bindings (.root targetBase) with
  | none => simp [ht] at h
  | some tv =>
    cases tv with
    | aggregate _ =>
      simp [ht, hs] at h
      cases hh : checkTargetHoles st.bindings targetBase subPath srcLeaves with
      | error e => simp [hh] at h
      | ok _ =>
        simp [hh] at h
        cases hl : checkSourceLeaves st source srcLeaves with
        | error e => simp [hl] at h
        | ok _ =>
          simp [hl] at h
          cases h
          have hleaf :
              (setBinding
                (transferSubrecordLeaves source targetBase subPath srcLeaves st.bindings)
                (.root source) .moved) (.field source leaf) = some (.leaf .moved) := by
            simp only [setBinding, beq_iff_eq, reduceCtorEq, ↓reduceIte]
            exact transferSubrecordLeaves_sets_source_leaf_moved
              source targetBase subPath hne srcLeaves st.bindings leaf hmem
          simp [checkLeafUse, hleaf]
    | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

/-! ## 5. Copy without `move` on an owning sub-record refuses -/

theorem copy_owning_subrecord_without_move_refuses
    (st : State) (source : Name) (leaves : List FieldPath)
    (hs : st.bindings (.root source) = some (.aggregate leaves)) :
    checkRootUse st source .copyRecord = .error (.copyOfOwned source) := by
  simp [checkRootUse, hs]

/-! ## 6. Scalar sub-record copy preserves ownership -/

theorem scalar_subrecord_copy_preserves_ownership
    (st st' : State) (targetBase : Name) (targetIsOwning : Bool)
    (h : copyScalarSubrecord st targetBase targetIsOwning = .ok st') :
    st' = st := by
  unfold copyScalarSubrecord at h
  cases targetIsOwning with
  | false =>
    simp at h
    exact h.symm
  | true =>
    simp at h
    cases ht : st.bindings (.root targetBase) with
    | none => simp [ht] at h
    | some tv =>
      cases tv with
      | aggregate _ =>
        simp [ht] at h
        exact h.symm
      | leaf _ | moved | dropped | borrowed _ | owned _ => simp [ht] at h

end QCore.RecordFieldWholeWrite
