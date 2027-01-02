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
# Indexed collection accusing arms (card W43-COLLECTION-ACCUSING-UNEXERCISED-IN-CORPUS)

Exact Lean parity model for `report_collection_violations` and
`report_collection_exit` in `crates/qcore-c-gateway/src/legacy_transfer.rs`
together with the slot-level accusing outcomes of `Ranges::store`,
`Ranges::release`, and `Ranges::test_null` in
`crates/qcore-c-gateway/src/indexed_collection.rs`.

Proves soundness, completeness, and fail-closed non-accusation across all three
collection accusing arms plus kind-mismatch and exit obligations:
* **Element `Leak`**:
  - overwriting a provably non-null live element slot (`StoreOutcome::Overwrote`);
  - exiting with live elements in a freed heap array, an unfreed heap array, or
    an automatic array (`report_collection_exit`).
* **Element `DoubleRelease`**:
  - releasing a provably released element slot (`ReleaseOutcome::Again`).
* **Element `KindMismatchedRelease`**:
  - releasing a live element slot with a mismatched resource kind
    (`ReleaseOutcome::KindMismatch`).
* **Element `UseAfterRelease`**:
  - null/validity testing a provably released element slot
    (`TestOutcome::Released`);
  - performing any element operation (`ElementStore`, `ElementRelease`,
    `BranchOnElementNull`) through a heap array settled on a single identity
    that carries `RELEASED` on a reaching path (including branch-joined
    `live = true ∧ released = true`).
* **Safe / refused controls**:
  - cleanly escaped or out-slot-exempt heap arrays carry their elements and
    discharge at exit;
  - collections with no live segments discharge at exit;
  - overwriting a possibly-null live element refuses rather than falsely
    accusing a leak;
  - unfilled elements, unknown collections, partial escapes, and unresolved
    heap arrays refuse (`Unknown`) or stay silent rather than certifying `Safe`
    or falsely accusing `Unsafe`.
-/

namespace QCore.CollectionAccusingArms

/-- Resource status bitset (`LIVE`, `RELEASED`, `ESCAPED`). -/
structure Flags where
  live : Bool
  released : Bool
  escaped : Bool
  deriving DecidableEq, Repr

/-- Lattice join of resource status bitsets across CFG branches and loops. -/
def joinFlags (a b : Flags) : Flags :=
  { live := a.live || b.live
    released := a.released || b.released
    escaped := a.escaped || b.escaped }

/-- Resource kind carried by a collection or element slot. -/
inductive ResourceKind where
  | heap
  | stream
  | directory
  | descriptor
  deriving DecidableEq, Repr

/-- What owns a collection (`CollectionOwner` in `indexed_collection.rs`). -/
inductive CollectionOwner where
  | heapSite (site : Nat)
  | automaticArray (name : Nat)
  deriving DecidableEq, Repr

/-- Abstract pointer binding for a base variable. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  deriving DecidableEq, Repr

/-- Element slot state at an index (`Slot` in `indexed_collection.rs`). -/
inductive Slot where
  | unfilled
  | nullSlot
  | live (kind : ResourceKind) (mayBeNull : Bool) (site : Nat)
  | released (kind : ResourceKind) (site : Nat)
  deriving DecidableEq, Repr

/-- Abstract collection state (`Collection` in `indexed_collection.rs`). -/
inductive Collection where
  | unknown
  | known (slotAt : Nat → Slot) (liveSite : Option Nat)

/-- Outcome of `Ranges::store` at a resolved element index. -/
inductive StoreOutcome where
  | stored
  | overwrote (site : Nat)
  | refused
  deriving DecidableEq, Repr

/-- Outcome of `Ranges::release` at a resolved element index. -/
inductive ReleaseOutcome where
  | released (mayBeNull : Bool)
  | nullRelease
  | again (site : Nat)
  | kindMismatch (acquired released : ResourceKind) (site : Nat)
  | refused
  deriving DecidableEq, Repr

/-- Outcome of `Ranges::test_null` at a resolved element index. -/
inductive TestOutcome where
  | refined
  | infeasible
  | released (site : Nat)
  | refused
  deriving DecidableEq, Repr

/-- Exact slot-level transfer of `Ranges::store`. -/
def storeSlot : Slot → StoreOutcome
  | .live _ true _ => .refused
  | .live _ false site => .overwrote site
  | .nullSlot => .stored
  | .released _ _ => .stored
  | .unfilled => .stored

/-- Exact slot-level transfer of `Ranges::release`. -/
def releaseSlot (slot : Slot) (expectedKind : ResourceKind) : ReleaseOutcome :=
  match slot with
  | .live k mbn site =>
      if k != expectedKind then
        .kindMismatch k expectedKind site
      else
        .released mbn
  | .nullSlot => .nullRelease
  | .released _ site => .again site
  | .unfilled => .refused

/-- Exact slot-level transfer of `Ranges::test_null`. -/
def testNullSlot (slot : Slot) (assumeNull : Bool) : TestOutcome :=
  match slot with
  | .live _ true _ => .refined
  | .live _ false _ => if assumeNull then .infeasible else .refined
  | .nullSlot => if assumeNull then .refined else .infeasible
  | .released _ site => .released site
  | .unfilled => .refused

/-- Settled abstract state at a CFG node or exit. -/
structure State where
  vacuous : Bool
  unmodeled : Bool
  pointers : Nat → Option Binding
  resources : Nat → Option Flags
  unresolved : Nat → Bool
  callerSite : Nat → Bool
  siteKind : Nat → ResourceKind
  automaticArray : Nat → Bool
  collections : CollectionOwner → Option Collection

/-- CFG instruction shapes inspected by `report_collection_violations`. -/
inductive CollectionInstr where
  | elementStore (base index : Nat)
  | elementRelease (base index : Nat) (kind : ResourceKind)
  | branchOnElementNull (base index : Nat)
  | other
  deriving DecidableEq, Repr

/-- Diagnostics emitted by `report_collection_violations` and
`report_collection_exit`. -/
inductive Diag where
  | leak (site : Nat)
  | doubleRelease (site : Nat)
  | useAfterRelease (site : Nat)
  | kindMismatchedRelease (acquired released : ResourceKind) (site : Nat)
  | unsupportedUndecided
  deriving DecidableEq, Repr

/-- Four-valued verdict slice for collection diagnostics (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | vSafe
  | vUnknown
  | vUnsafe
  deriving DecidableEq, Repr

def classifyDiag : Diag → Verdict
  | .leak _ => .vUnsafe
  | .doubleRelease _ => .vUnsafe
  | .useAfterRelease _ => .vUnsafe
  | .kindMismatchedRelease _ _ _ => .vUnsafe
  | .unsupportedUndecided => .vUnknown

def hasReleased (s : State) (site : Nat) : Bool :=
  match s.resources site with
  | some flags => flags.released
  | none => false

def isExactLive (flags : Flags) : Bool :=
  flags.live && !flags.released && !flags.escaped

def isExactEscaped (flags : Flags) : Bool :=
  !flags.live && !flags.released && flags.escaped

/-- Mirrors `CollectionOwners::owner` in `legacy_transfer.rs`. -/
def collectionOwner (s : State) (base : Nat) : Option CollectionOwner :=
  if s.automaticArray base then
    some (.automaticArray base)
  else
    match s.pointers base with
    | some b =>
        if b.unknown || b.mayBeNull then
          none
        else
          match b.targets with
          | [site] =>
              if !s.callerSite site
                  && !s.unresolved site
                  && s.siteKind site == .heap
                  && match s.resources site with
                     | some flags => isExactLive flags
                     | none => false then
                some (.heapSite site)
              else
                none
          | _ => none
    | none => none

/-- Exact mirror of `report_collection_violations` for one CFG node. -/
def reportCollectionViolation (s : State) (instr : CollectionInstr) : Option Diag :=
  if s.vacuous then
    none
  else
    let baseAndIndex? : Option (Nat × Nat) :=
      match instr with
      | .elementStore base index => some (base, index)
      | .elementRelease base index _ => some (base, index)
      | .branchOnElementNull base index => some (base, index)
      | .other => none
    match baseAndIndex? with
    | none => none
    | some (base, index) =>
        match s.pointers base with
        | some b =>
            if !b.unknown then
              match b.targets with
              | [site] =>
                  if !s.unresolved site && hasReleased s site then
                    some (.useAfterRelease site)
                  else
                    match collectionOwner s base with
                    | none => none
                    | some owner =>
                        match s.collections owner with
                        | some (.known slotAt _) =>
                            match instr with
                            | .elementRelease _ _ kind =>
                                match releaseSlot (slotAt index) kind with
                                | .again elSite => some (.doubleRelease elSite)
                                | .kindMismatch acq rel elSite =>
                                    some (.kindMismatchedRelease acq rel elSite)
                                | _ => none
                            | .branchOnElementNull _ _ =>
                                match testNullSlot (slotAt index) true with
                                | .released elSite => some (.useAfterRelease elSite)
                                | _ => none
                            | .elementStore _ _ =>
                                match storeSlot (slotAt index) with
                                | .overwrote elSite => some (.leak elSite)
                                | _ => none
                            | .other => none
                        | _ => none
              | _ =>
                  match collectionOwner s base with
                  | none => none
                  | some owner =>
                      match s.collections owner with
                      | some (.known slotAt _) =>
                          match instr with
                          | .elementRelease _ _ kind =>
                              match releaseSlot (slotAt index) kind with
                              | .again elSite => some (.doubleRelease elSite)
                              | .kindMismatch acq rel elSite =>
                                  some (.kindMismatchedRelease acq rel elSite)
                              | _ => none
                          | .branchOnElementNull _ _ =>
                              match testNullSlot (slotAt index) true with
                              | .released elSite => some (.useAfterRelease elSite)
                              | _ => none
                          | .elementStore _ _ =>
                              match storeSlot (slotAt index) with
                              | .overwrote elSite => some (.leak elSite)
                              | _ => none
                          | .other => none
                      | _ => none
            else
              match collectionOwner s base with
              | none => none
              | some owner =>
                  match s.collections owner with
                  | some (.known slotAt _) =>
                      match instr with
                      | .elementRelease _ _ kind =>
                          match releaseSlot (slotAt index) kind with
                          | .again elSite => some (.doubleRelease elSite)
                          | .kindMismatch acq rel elSite =>
                              some (.kindMismatchedRelease acq rel elSite)
                          | _ => none
                      | .branchOnElementNull _ _ =>
                          match testNullSlot (slotAt index) true with
                          | .released elSite => some (.useAfterRelease elSite)
                          | _ => none
                      | .elementStore _ _ =>
                          match storeSlot (slotAt index) with
                          | .overwrote elSite => some (.leak elSite)
                          | _ => none
                      | .other => none
                  | _ => none
        | none =>
            match collectionOwner s base with
            | none => none
            | some owner =>
                match s.collections owner with
                | some (.known slotAt _) =>
                    match instr with
                    | .elementRelease _ _ kind =>
                        match releaseSlot (slotAt index) kind with
                        | .again elSite => some (.doubleRelease elSite)
                        | .kindMismatch acq rel elSite =>
                            some (.kindMismatchedRelease acq rel elSite)
                        | _ => none
                    | .branchOnElementNull _ _ =>
                        match testNullSlot (slotAt index) true with
                        | .released elSite => some (.useAfterRelease elSite)
                        | _ => none
                    | .elementStore _ _ =>
                        match storeSlot (slotAt index) with
                        | .overwrote elSite => some (.leak elSite)
                        | _ => none
                    | .other => none
                | _ => none

/-- Exact mirror of `report_collection_exit` for one `(owner, collection)` entry. -/
def reportCollectionExitOwner
    (s : State) (exempt : Nat → Bool) (owner : CollectionOwner) (col : Collection) : Option Diag :=
  if s.vacuous then
    none
  else
    let (status, escaped, unresolved) : Flags × Bool × Bool :=
      match owner with
      | .heapSite site =>
          let raw := (s.resources site).getD { live := false, released := false, escaped := false }
          let effective :=
            if exempt site && isExactLive raw then
              { live := false, released := false, escaped := true }
            else
              raw
          (effective, effective.escaped, s.unresolved site)
      | .automaticArray _ =>
          ({ live := false, released := false, escaped := false }, false, false)
    match col with
    | .unknown =>
        if !s.unmodeled then some .unsupportedUndecided else none
    | .known _ liveSite =>
        match liveSite with
        | none => none
        | some site =>
            if escaped && isExactEscaped status then
              none
            else if escaped || unresolved then
              if !s.unmodeled then some .unsupportedUndecided else none
            else
              some (.leak site)

/-! ## Core soundness and completeness theorems -/

theorem vacuous_violation_reports_nothing (s : State) (instr : CollectionInstr)
    (h : s.vacuous = true) :
    reportCollectionViolation s instr = none := by
  simp [reportCollectionViolation, h]

theorem other_instruction_reports_nothing (s : State) :
    reportCollectionViolation s .other = none := by
  unfold reportCollectionViolation
  split <;> rfl

theorem released_array_elementStore_accuses_useAfterRelease
    (s : State) (base index site : Nat) (b : Binding) (flags : Flags)
    (hvac : s.vacuous = false)
    (hptr : s.pointers base = some b)
    (hknown : b.unknown = false)
    (htargets : b.targets = [site])
    (hres : s.unresolved site = false)
    (hflags : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportCollectionViolation s (.elementStore base index) = some (.useAfterRelease site) := by
  simp [reportCollectionViolation, hvac, hptr, hknown, htargets, hres, hasReleased, hflags, hrel]

theorem released_array_elementRelease_accuses_useAfterRelease
    (s : State) (base index site : Nat) (kind : ResourceKind) (b : Binding) (flags : Flags)
    (hvac : s.vacuous = false)
    (hptr : s.pointers base = some b)
    (hknown : b.unknown = false)
    (htargets : b.targets = [site])
    (hres : s.unresolved site = false)
    (hflags : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportCollectionViolation s (.elementRelease base index kind) =
      some (.useAfterRelease site) := by
  simp [reportCollectionViolation, hvac, hptr, hknown, htargets, hres, hasReleased, hflags, hrel]

theorem released_array_branchNull_accuses_useAfterRelease
    (s : State) (base index site : Nat) (b : Binding) (flags : Flags)
    (hvac : s.vacuous = false)
    (hptr : s.pointers base = some b)
    (hknown : b.unknown = false)
    (htargets : b.targets = [site])
    (hres : s.unresolved site = false)
    (hflags : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportCollectionViolation s (.branchOnElementNull base index) =
      some (.useAfterRelease site) := by
  simp [reportCollectionViolation, hvac, hptr, hknown, htargets, hres, hasReleased, hflags, hrel]

theorem branch_joined_released_array_accuses_useAfterRelease
    (s : State) (base index site : Nat) (b : Binding) (liveBranch relBranch : Flags)
    (hvac : s.vacuous = false)
    (hptr : s.pointers base = some b)
    (hknown : b.unknown = false)
    (htargets : b.targets = [site])
    (hres : s.unresolved site = false)
    (hflags : s.resources site = some (joinFlags liveBranch relBranch))
    (hrel : relBranch.released = true) :
    reportCollectionViolation s (.branchOnElementNull base index) =
      some (.useAfterRelease site) := by
  have hj : (joinFlags liveBranch relBranch).released = true := by
    simp [joinFlags, hrel]
  exact released_array_branchNull_accuses_useAfterRelease
    s base index site b (joinFlags liveBranch relBranch)
    hvac hptr hknown htargets hres hflags hj

theorem released_element_release_accuses_doubleRelease
    (s : State) (base index elSite : Nat) (slotKind relKind : ResourceKind)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .released slotKind elSite) :
    reportCollectionViolation s (.elementRelease base index relKind) =
      some (.doubleRelease elSite) := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, releaseSlot]

theorem kind_mismatch_release_accuses
    (s : State) (base index elSite : Nat) (acqKind relKind : ResourceKind) (mbn : Bool)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .live acqKind mbn elSite)
    (hne : acqKind ≠ relKind) :
    reportCollectionViolation s (.elementRelease base index relKind) =
      some (.kindMismatchedRelease acqKind relKind elSite) := by
  have hneBool : (acqKind != relKind) = true := bne_iff_ne.mpr hne
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, releaseSlot, hneBool]

theorem released_element_null_test_accuses_useAfterRelease
    (s : State) (base index elSite : Nat) (slotKind : ResourceKind)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .released slotKind elSite) :
    reportCollectionViolation s (.branchOnElementNull base index) =
      some (.useAfterRelease elSite) := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, testNullSlot]

theorem nonnull_live_element_overwrite_accuses_leak
    (s : State) (base index elSite : Nat) (slotKind : ResourceKind)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .live slotKind false elSite) :
    reportCollectionViolation s (.elementStore base index) = some (.leak elSite) := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, storeSlot]

/-! ## Non-accusing and fail-closed controls at element nodes -/

theorem nullable_live_element_overwrite_never_accuses
    (s : State) (base index elSite : Nat) (slotKind : ResourceKind)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .live slotKind true elSite) :
    reportCollectionViolation s (.elementStore base index) = none := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, storeSlot]

theorem live_element_matching_release_never_accuses
    (s : State) (base index elSite : Nat) (kind : ResourceKind) (mbn : Bool)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .live kind mbn elSite) :
    reportCollectionViolation s (.elementRelease base index kind) = none := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, releaseSlot]

theorem live_element_null_test_never_accuses
    (s : State) (base index elSite : Nat) (kind : ResourceKind) (mbn : Bool)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .live kind mbn elSite) :
    reportCollectionViolation s (.branchOnElementNull base index) = none := by
  cases mbn <;> simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot, testNullSlot]

theorem unfilled_element_never_accuses
    (s : State) (base index : Nat) (kind : ResourceKind)
    (owner : CollectionOwner) (slotAt : Nat → Slot) (liveSite : Option Nat)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some (.known slotAt liveSite))
    (hslot : slotAt index = .unfilled) :
    reportCollectionViolation s (.elementStore base index) = none ∧
    reportCollectionViolation s (.elementRelease base index kind) = none ∧
    reportCollectionViolation s (.branchOnElementNull base index) = none := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol, hslot,
        storeSlot, releaseSlot, testNullSlot]

theorem unknown_collection_never_accuses_at_node
    (s : State) (base index : Nat) (kind : ResourceKind) (owner : CollectionOwner)
    (hvac : s.vacuous = false)
    (hnoPtr : s.pointers base = none)
    (howner : collectionOwner s base = some owner)
    (hcol : s.collections owner = some .unknown) :
    reportCollectionViolation s (.elementStore base index) = none ∧
    reportCollectionViolation s (.elementRelease base index kind) = none ∧
    reportCollectionViolation s (.branchOnElementNull base index) = none := by
  simp [reportCollectionViolation, hvac, hnoPtr, howner, hcol]

/-! ## Exit obligation theorems (`report_collection_exit`) -/

theorem vacuous_exit_reports_nothing
    (s : State) (exempt : Nat → Bool) (owner : CollectionOwner) (col : Collection)
    (h : s.vacuous = true) :
    reportCollectionExitOwner s exempt owner col = none := by
  simp [reportCollectionExitOwner, h]

theorem exit_live_elements_freed_array_accuses_leak
    (s : State) (exempt : Nat → Bool) (arraySite elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false)
    (hflags : s.resources arraySite = some { live := false, released := true, escaped := false })
    (hres : s.unresolved arraySite = false) :
    reportCollectionExitOwner s exempt (.heapSite arraySite) (.known slotAt (some elSite)) =
      some (.leak elSite) := by
  simp [reportCollectionExitOwner, hvac, hflags, isExactLive, hres]

theorem exit_live_elements_unfreed_array_accuses_leak
    (s : State) (exempt : Nat → Bool) (arraySite elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false)
    (hex : exempt arraySite = false)
    (hflags : s.resources arraySite = some { live := true, released := false, escaped := false })
    (hres : s.unresolved arraySite = false) :
    reportCollectionExitOwner s exempt (.heapSite arraySite) (.known slotAt (some elSite)) =
      some (.leak elSite) := by
  simp [reportCollectionExitOwner, hvac, hex, hflags, hres]

theorem exit_live_elements_automatic_array_accuses_leak
    (s : State) (exempt : Nat → Bool) (name elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false) :
    reportCollectionExitOwner s exempt (.automaticArray name) (.known slotAt (some elSite)) =
      some (.leak elSite) := by
  simp [reportCollectionExitOwner, hvac]

theorem exit_cleanly_escaped_array_discharges
    (s : State) (exempt : Nat → Bool) (arraySite elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false)
    (hflags : s.resources arraySite = some { live := false, released := false, escaped := true }) :
    reportCollectionExitOwner s exempt (.heapSite arraySite) (.known slotAt (some elSite)) =
      none := by
  simp [reportCollectionExitOwner, hvac, hflags, isExactLive, isExactEscaped]

theorem exit_exempt_out_slot_array_discharges
    (s : State) (exempt : Nat → Bool) (arraySite elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false)
    (hex : exempt arraySite = true)
    (hflags : s.resources arraySite = some { live := true, released := false, escaped := false }) :
    reportCollectionExitOwner s exempt (.heapSite arraySite) (.known slotAt (some elSite)) =
      none := by
  simp [reportCollectionExitOwner, hvac, hex, hflags, isExactLive, isExactEscaped]

theorem exit_partial_escape_refuses_never_accuses
    (s : State) (exempt : Nat → Bool) (arraySite elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false)
    (hunm : s.unmodeled = false)
    (hflags : s.resources arraySite = some { live := true, released := false, escaped := true }) :
    reportCollectionExitOwner s exempt (.heapSite arraySite) (.known slotAt (some elSite)) =
      some .unsupportedUndecided := by
  simp [reportCollectionExitOwner, hvac, hunm, hflags, isExactLive, isExactEscaped]

theorem exit_unresolved_array_refuses_never_accuses
    (s : State) (exempt : Nat → Bool) (arraySite elSite : Nat) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false)
    (hunm : s.unmodeled = false)
    (hex : exempt arraySite = false)
    (hflags : s.resources arraySite = some { live := true, released := false, escaped := false })
    (hres : s.unresolved arraySite = true) :
    reportCollectionExitOwner s exempt (.heapSite arraySite) (.known slotAt (some elSite)) =
      some .unsupportedUndecided := by
  simp [reportCollectionExitOwner, hvac, hunm, hex, hflags, hres]

theorem exit_unknown_collection_refuses_never_accuses
    (s : State) (exempt : Nat → Bool) (owner : CollectionOwner)
    (hvac : s.vacuous = false)
    (hunm : s.unmodeled = false) :
    reportCollectionExitOwner s exempt owner .unknown = some .unsupportedUndecided := by
  cases owner <;> simp [reportCollectionExitOwner, hvac, hunm]

theorem exit_no_live_elements_discharges
    (s : State) (exempt : Nat → Bool) (owner : CollectionOwner) (slotAt : Nat → Slot)
    (hvac : s.vacuous = false) :
    reportCollectionExitOwner s exempt owner (.known slotAt none) = none := by
  cases owner <;> simp [reportCollectionExitOwner, hvac]

/-! ## Verdict safety -/

theorem accusing_diag_is_unsafe_never_safe (d : Diag)
    (h : d ≠ .unsupportedUndecided) :
    classifyDiag d = .vUnsafe ∧ classifyDiag d ≠ .vSafe := by
  cases d with
  | leak _ => exact ⟨rfl, by simp [classifyDiag]⟩
  | doubleRelease _ => exact ⟨rfl, by simp [classifyDiag]⟩
  | useAfterRelease _ => exact ⟨rfl, by simp [classifyDiag]⟩
  | kindMismatchedRelease _ _ _ => exact ⟨rfl, by simp [classifyDiag]⟩
  | unsupportedUndecided => exact False.elim (h rfl)

theorem undecided_diag_is_unknown_never_safe :
    classifyDiag .unsupportedUndecided = .vUnknown ∧
    classifyDiag .unsupportedUndecided ≠ .vSafe :=
  ⟨rfl, by decide⟩

/-! ## Concrete witnesses covering every accusing arm and control -/

private def emptyState : State :=
  { vacuous := false
    unmodeled := false
    pointers := fun _ => none
    resources := fun _ => none
    unresolved := fun _ => false
    callerSite := fun _ => false
    siteKind := fun _ => .heap
    automaticArray := fun _ => false
    collections := fun _ => none }

private def autoCollectionState (slot0 : Slot) (liveSite : Option Nat) : State :=
  { emptyState with
    automaticArray := fun name => name == 1
    collections := fun owner =>
      if owner == .automaticArray 1 then
        some (.known (fun idx => if idx == 0 then slot0 else .unfilled) liveSite)
      else
        none }

private def heapArrayState (flags : Flags) (slot0 : Slot) (liveSite : Option Nat) : State :=
  { emptyState with
    pointers := fun base =>
      if base == 1 then some { targets := [10], unknown := false, mayBeNull := false } else none
    resources := fun site => if site == 10 then some flags else none
    collections := fun owner =>
      if owner == .heapSite 10 then
        some (.known (fun idx => if idx == 0 then slot0 else .unfilled) liveSite)
      else
        none }

theorem witness_element_leak_freed_array :
    reportCollectionExitOwner
      (heapArrayState { live := false, released := true, escaped := false }
        (.live .heap false 20) (some 20))
      (fun _ => false)
      (.heapSite 10)
      (.known (fun _ => .live .heap false 20) (some 20))
    = some (.leak 20) := rfl

theorem witness_element_leak_unfreed_array :
    reportCollectionExitOwner
      (heapArrayState { live := true, released := false, escaped := false }
        (.live .heap false 21) (some 21))
      (fun _ => false)
      (.heapSite 10)
      (.known (fun _ => .live .heap false 21) (some 21))
    = some (.leak 21) := rfl

theorem witness_element_leak_automatic_array :
    reportCollectionExitOwner
      (autoCollectionState (.live .heap false 22) (some 22))
      (fun _ => false)
      (.automaticArray 1)
      (.known (fun _ => .live .heap false 22) (some 22))
    = some (.leak 22) := rfl

theorem witness_element_leak_overwrite :
    reportCollectionViolation
      (autoCollectionState (.live .heap false 23) (some 23))
      (.elementStore 1 0)
    = some (.leak 23) := rfl

theorem witness_element_double_release :
    reportCollectionViolation
      (autoCollectionState (.released .heap 24) none)
      (.elementRelease 1 0 .heap)
    = some (.doubleRelease 24) := rfl

theorem witness_element_kind_mismatch :
    reportCollectionViolation
      (autoCollectionState (.live .heap false 25) (some 25))
      (.elementRelease 1 0 .stream)
    = some (.kindMismatchedRelease .heap .stream 25) := rfl

theorem witness_element_use_after_release_null_test :
    reportCollectionViolation
      (autoCollectionState (.released .heap 26) none)
      (.branchOnElementNull 1 0)
    = some (.useAfterRelease 26) := rfl

theorem witness_element_use_after_release_freed_array :
    reportCollectionViolation
      (heapArrayState { live := false, released := true, escaped := false }
        (.live .heap false 27) (some 27))
      (.elementRelease 1 0 .heap)
    = some (.useAfterRelease 10) := rfl

theorem witness_element_use_after_release_branch_joined_array :
    reportCollectionViolation
      (heapArrayState
        (joinFlags
          { live := true, released := false, escaped := false }
          { live := false, released := true, escaped := false })
        (.live .heap false 28) (some 28))
      (.branchOnElementNull 1 0)
    = some (.useAfterRelease 10) := rfl

theorem witness_safe_discharged_exit :
    reportCollectionExitOwner
      (heapArrayState { live := false, released := true, escaped := false }
        (.released .heap 29) none)
      (fun _ => false)
      (.heapSite 10)
      (.known (fun _ => .released .heap 29) none)
    = none := rfl

theorem witness_safe_escaped_exit :
    reportCollectionExitOwner
      (heapArrayState { live := false, released := false, escaped := true }
        (.live .heap false 30) (some 30))
      (fun _ => false)
      (.heapSite 10)
      (.known (fun _ => .live .heap false 30) (some 30))
    = none := rfl

theorem witness_refused_nullable_overwrite :
    reportCollectionViolation
      (autoCollectionState (.live .heap true 31) (some 31))
      (.elementStore 1 0)
    = none := rfl

theorem witness_refused_unknown_exit :
    reportCollectionExitOwner
      emptyState
      (fun _ => false)
      (.heapSite 10)
      .unknown
    = some .unsupportedUndecided := rfl

end QCore.CollectionAccusingArms
