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

import QCore.ScopedTasks
import QCore.WriteLendTasks
import QCore.TaskRecordCaptures

/-!
# Task record byte access and error payloads through a record field

Card **W48-QR-TASK-RECORD-BYTE-ACCESS** (follow-on to
`W48-QR-TASK-RECORD-CAPTURES`): models leaf-slot resolution for the two
remaining owner-side argument positions on the scoped-task route:

* `qcore_buffer_read(RECORD.PATH, INDEX)` — the owner's byte read through a
  record field path (`crates/qcore-frontend/src/source_tasks.rs`,
  `field_buffer_access`);
* `raise E::V(RECORD.PATH);` — moving an owned `own<Buffer>` leaf out of a
  record into a typed error payload (`StatementKind::Raise`).

## What is proved

* **Leaf-path resolution is fail-closed**: a moved or unsettled record, a
  missing field path, or a sub-record prefix refuses (`resolveLeaf_refuses_*`).
* **Owner's byte read through a record field is sound and fail-closed**:
  admission implies a live record, an owned-buffer leaf whose slot holds an
  initialized resource, no active write lease on that leaf, and `index < extent`
  (`fieldByteRead_admitted_implies_valid_owner_read`); moved/unsettled records,
  holes/dropped leaves, non-buffer fields, lent leaves, and out-of-range
  indices all refuse (`fieldByteRead_refuses_*`).
* **Error payload raise through a record field conserves custody and is
  fail-closed**: admission transfers custody of the exact resolved `own<Buffer>`
  leaf from `.task worker` to `.capsule worker`, leaves every other resource
  untouched, requires no sibling owned leaf to remain unconsumed, and
  round-trips custody back to the parent on `join`
  (`fieldRaisePayload_transfers_exact_leaf`,
  `fieldRaisePayload_roundtrip_conserves_custody`); moved/unsettled records,
  holes/dropped leaves, non-buffer fields, typed-buffer mismatches, active
  leases/shares, and unconsumed sibling leaves all refuse
  (`fieldRaisePayload_refuses_*`).

## What is not

These definitions transcribe the Rust lowering and core checker rules, bound
to the implementation by the integration suite in
`compiler/tests/task_record_byte_access.rs`. They do not claim extraction or
native C memory-model refinement.
-/

namespace QCore.TaskRecordByteAccess

open QCore.ScopedTasks
open QCore.WriteLendTasks

/-! ## Record bindings and leaf-path resolution -/

/-- Whether a record binding is live, moved whole, or unsettled across match
arms (`source_tasks/records.rs`: `RecordState`). -/
inductive RecordState where
  | live
  | moved
  | unsettled
  deriving DecidableEq, Repr

/-- The kind of a record leaf relevant to byte reads and error payloads. -/
inductive LeafKind where
  | scalar
  | ownedI32
  | ownedTyped (extent : Nat)
  deriving DecidableEq, Repr

/-- Byte extent of an owned-buffer leaf; `none` for a scalar leaf. -/
def LeafKind.bufferExtent : LeafKind → Option Nat
  | .scalar => none
  | .ownedI32 => some 4
  | .ownedTyped n => some n

/-- One flattened leaf of a record binding: its dotted path, slot id, and kind. -/
structure LeafEntry where
  path : List String
  slot : Nat
  kind : LeafKind
  deriving DecidableEq, Repr

/-- A record binding in the task lowering environment. -/
structure RecordBinding where
  state : RecordState
  leaves : List LeafEntry
  deriving DecidableEq, Repr

/-- Runtime/abstract state of a single leaf slot: either holding an initialized
owned resource identity, or consumed/hole (dropped or moved out). -/
abbrev SlotState := Nat → Option Nat

/-- Active read-share count per resource. -/
abbrev ReadShares := Nat → Nat

/-- Resolve a non-empty field path on a record binding to its exact leaf.
Refuses moved/unsettled records, empty paths, missing paths, and sub-record
prefixes (any path that does not match a leaf's exact path). -/
def resolveLeaf (binding : RecordBinding) (path : List String) : Option LeafEntry :=
  match binding.state, path with
  | .live, _ :: _ => binding.leaves.find? (fun leaf => leaf.path == path)
  | _, _ => none

theorem resolveLeaf_refuses_moved (leaves : List LeafEntry) (path : List String) :
    resolveLeaf ⟨.moved, leaves⟩ path = none := by
  simp [resolveLeaf]

theorem resolveLeaf_refuses_unsettled (leaves : List LeafEntry) (path : List String) :
    resolveLeaf ⟨.unsettled, leaves⟩ path = none := by
  simp [resolveLeaf]

theorem resolveLeaf_refuses_empty_path (binding : RecordBinding) :
    resolveLeaf binding [] = none := by
  cases binding with
  | mk state leaves => cases state <;> simp [resolveLeaf]

theorem resolveLeaf_refuses_missing_or_subrecord (binding : RecordBinding) (path : List String)
    (noneMatch : ∀ leaf ∈ binding.leaves, leaf.path ≠ path) :
    resolveLeaf binding path = none := by
  cases binding with
  | mk state leaves =>
    cases state <;> cases path <;> simp [resolveLeaf]
    case live.cons head tail =>
      exact noneMatch

theorem resolveLeaf_some_implies_live_and_mem {binding : RecordBinding} {path : List String}
    {leaf : LeafEntry} (h : resolveLeaf binding path = some leaf) :
    binding.state = .live ∧ leaf ∈ binding.leaves ∧ leaf.path = path := by
  cases binding with
  | mk state leaves =>
    cases state <;> cases path <;> simp [resolveLeaf] at h
    case live.cons head tail =>
      have hmem := List.mem_of_find?_eq_some h
      have hpred := List.find?_some h
      simp at hpred
      exact ⟨rfl, hmem, hpred⟩

/-! ## Owner's byte read through a record field -/

/-- Check `qcore_buffer_read(RECORD.PATH, INDEX)`: resolves the field path to
an owned-buffer leaf, verifies the leaf slot is initialized (not a hole or
dropped), verifies no active write lease stands on that resource, and checks
`index < extent`. Returns the `(resource, index)` pair when admitted. -/
def fieldByteRead (binding : RecordBinding) (path : List String) (index : Nat)
    (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases) :
    Option (Nat × Nat) := do
  let leaf ← resolveLeaf binding path
  let extent ← leaf.kind.bufferExtent
  let resource ← slots leaf.slot
  if (leases resource).isEmpty && index < extent then
    some (resource, index)
  else
    none

/-- **Soundness of owner byte read through a record field.** Any admitted
`fieldByteRead` resolves to a live record's owned-buffer leaf whose slot holds
`resource`, has no active write lease, and accesses a byte strictly within the
leaf payload's extent. -/
theorem fieldByteRead_admitted_implies_valid_owner_read
    {binding : RecordBinding} {path : List String} {index resource outIndex : Nat}
    {slots : SlotState} {leases : QCore.TaskRecordCaptures.LeafLeases}
    (h : fieldByteRead binding path index slots leases = some (resource, outIndex)) :
    ∃ leaf extent,
      binding.state = .live ∧
      leaf ∈ binding.leaves ∧
      leaf.path = path ∧
      leaf.kind.bufferExtent = some extent ∧
      slots leaf.slot = some resource ∧
      leases resource = [] ∧
      index < extent ∧
      outIndex = index := by
  unfold fieldByteRead at h
  simp only [Option.bind_eq_bind, Option.bind_eq_some_iff] at h
  obtain ⟨leaf, hres, extent, hext, r, hslot, hcond⟩ := h
  have ⟨hlive, hmem, hpath⟩ := resolveLeaf_some_implies_live_and_mem hres
  split at hcond
  · rename_i hok
    simp only [Option.some.injEq, Prod.mk.injEq] at hcond
    obtain ⟨rfl, rfl⟩ := hcond
    simp only [Bool.and_eq_true, List.isEmpty_iff, decide_eq_true_eq] at hok
    exact ⟨leaf, extent, hlive, hmem, hpath, hext, hslot, hok.1, hok.2, rfl⟩
  · contradiction

theorem fieldByteRead_refuses_moved_record (leaves : List LeafEntry) (path : List String)
    (index : Nat) (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases) :
    fieldByteRead ⟨.moved, leaves⟩ path index slots leases = none := by
  simp [fieldByteRead, resolveLeaf]

theorem fieldByteRead_refuses_hole_or_dropped_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry}
    (hres : resolveLeaf binding path = some leaf)
    (hhole : slots leaf.slot = none)
    (index : Nat) (leases : QCore.TaskRecordCaptures.LeafLeases) :
    fieldByteRead binding path index slots leases = none := by
  unfold fieldByteRead
  rw [hres]
  cases leaf.kind.bufferExtent <;> simp [hhole]

theorem fieldByteRead_refuses_non_buffer_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry}
    (hres : resolveLeaf binding path = some leaf)
    (hscalar : leaf.kind = .scalar)
    (index : Nat) (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases) :
    fieldByteRead binding path index slots leases = none := by
  unfold fieldByteRead
  rw [hres]
  simp [hscalar, LeafKind.bufferExtent]

theorem fieldByteRead_refuses_lent_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry} {resource : Nat}
    (hres : resolveLeaf binding path = some leaf)
    (hslot : slots leaf.slot = some resource)
    (hlent : leases resource ≠ [])
    (index : Nat) :
    fieldByteRead binding path index slots leases = none := by
  unfold fieldByteRead
  rw [hres]
  cases hext : leaf.kind.bufferExtent with
  | none => simp [hext]
  | some extent =>
    simp [hext, hslot, hlent]

theorem fieldByteRead_refuses_out_of_range_index
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry} {extent : Nat}
    (hres : resolveLeaf binding path = some leaf)
    (hext : leaf.kind.bufferExtent = some extent)
    (hoob : extent ≤ index)
    (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases) :
    fieldByteRead binding path index slots leases = none := by
  unfold fieldByteRead
  rw [hres]
  simp only [Option.bind_eq_bind, Option.bind_some, hext]
  cases hslot : slots leaf.slot with
  | none => simp
  | some resource =>
    have hlt : ¬ index < extent := Nat.not_lt.mpr hoob
    simp [hlt]

/-! ## Error payload raise through a record field -/

/-- Whether every owned leaf of `binding` other than `raisedSlot` has already
been consumed (dropped or moved out), so raising `raisedSlot` leaks no sibling
owned field. -/
def noSiblingOwnedLeaked (binding : RecordBinding) (raisedSlot : Nat) (slots : SlotState) : Bool :=
  binding.leaves.all (fun leaf =>
    match leaf.kind with
    | .scalar => true
    | .ownedI32 | .ownedTyped _ =>
      leaf.slot == raisedSlot || (slots leaf.slot).isNone)

/-- Check `raise E::V(RECORD.PATH);`: resolves the field path to an
`own<Buffer>` (`ownedI32`) leaf, verifies the leaf slot is initialized, no
active lease or read share stands on it, no sibling owned leaf is leaked, and
transfers custody of the leaf resource from `.task worker` to
`.capsule worker`. -/
def fieldRaisePayload (binding : RecordBinding) (path : List String) (worker : Nat)
    (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases)
    (shares : ReadShares) (custody : Custody) :
    Option (Nat × Custody) := do
  let leaf ← resolveLeaf binding path
  match leaf.kind with
  | .ownedI32 =>
    let resource ← slots leaf.slot
    if (leases resource).isEmpty && shares resource == 0 &&
        noSiblingOwnedLeaked binding leaf.slot slots then
      let after ← transfer custody [resource] (.task worker) (.capsule worker)
      some (resource, after)
    else
      none
  | .scalar | .ownedTyped _ => none

/-- **Soundness of error payload raise through a record field**: an admitted
`fieldRaisePayload` moves custody of the exact resolved `own<Buffer>` leaf from
`.task worker` to `.capsule worker`, leaves every other resource's custody
untouched, and guarantees no sibling owned leaf was leaked. -/
theorem fieldRaisePayload_transfers_exact_leaf
    {binding : RecordBinding} {path : List String} {worker resource : Nat}
    {slots : SlotState} {leases : QCore.TaskRecordCaptures.LeafLeases}
    {shares : ReadShares} {before after : Custody}
    (h : fieldRaisePayload binding path worker slots leases shares before = some (resource, after)) :
    (∃ leaf,
      binding.state = .live ∧
      leaf ∈ binding.leaves ∧
      leaf.path = path ∧
      leaf.kind = .ownedI32 ∧
      slots leaf.slot = some resource ∧
      leases resource = [] ∧
      shares resource = 0 ∧
      noSiblingOwnedLeaked binding leaf.slot slots = true) ∧
    after resource = some (.capsule worker) ∧
    (∀ other, other ≠ resource → after other = before other) := by
  unfold fieldRaisePayload at h
  simp only [Option.bind_eq_bind, Option.bind_eq_some_iff] at h
  obtain ⟨leaf, hres, hrest⟩ := h
  have ⟨hlive, hmem, hpath⟩ := resolveLeaf_some_implies_live_and_mem hres
  cases hkind : leaf.kind with
  | scalar => simp [hkind] at hrest
  | ownedTyped n => simp [hkind] at hrest
  | ownedI32 =>
    simp only [hkind, Option.bind_eq_some_iff] at hrest
    obtain ⟨r, hslot, hcond⟩ := hrest
    split at hcond
    · rename_i hok
      simp only [Option.bind_eq_some_iff, Option.some.injEq, Prod.mk.injEq] at hcond
      obtain ⟨c, htr, rfl, rfl⟩ := hcond
      simp only [Bool.and_eq_true, List.isEmpty_iff, beq_iff_eq] at hok
      refine ⟨⟨leaf, hlive, hmem, hpath, hkind, hslot, hok.1.1, hok.1.2, hok.2⟩, ?_, ?_⟩
      · have hplace := checked_transfer_places_exact_resources htr r
        simp at hplace
        exact hplace
      · intro other hne
        exact transfer_preserves_unselected_resource htr other (by simp [hne])
    · contradiction

/-- **Custody round-trip across raise and join**: when a worker receives a
record leaf by move and raises it through `fieldRaisePayload`, joining the
error payload back into the parent restores exact custody for every resource. -/
theorem fieldRaisePayload_roundtrip_conserves_custody
    {binding : RecordBinding} {path : List String} {parent reservation worker resource : Nat}
    {slots : SlotState} {leases : QCore.TaskRecordCaptures.LeafLeases}
    {shares : ReadShares} {before reserved running raised after : Custody}
    (hreserve : transfer before [resource] (.task parent) (.reservation reservation) = some reserved)
    (hcommit : transfer reserved [resource] (.reservation reservation) (.task worker) = some running)
    (hraise : fieldRaisePayload binding path worker slots leases shares running = some (resource, raised))
    (hjoin : transfer raised [resource] (.capsule worker) (.task parent) = some after) :
    after = before := by
  have htr : transfer running [resource] (.task worker) (.capsule worker) = some raised := by
    unfold fieldRaisePayload at hraise
    simp only [Option.bind_eq_bind, Option.bind_eq_some_iff] at hraise
    obtain ⟨leaf, _, hrest⟩ := hraise
    cases hkind : leaf.kind with
    | scalar => simp [hkind] at hrest
    | ownedTyped _ => simp [hkind] at hrest
    | ownedI32 =>
      simp only [hkind, Option.bind_eq_some_iff] at hrest
      obtain ⟨r, _, hcond⟩ := hrest
      split at hcond
      · simp only [Option.bind_eq_some_iff, Option.some.injEq, Prod.mk.injEq] at hcond
        obtain ⟨c, htr', rfl, rfl⟩ := hcond
        exact htr'
      · contradiction
  have h1 := QCore.TaskRecordCaptures.transfer_then_transfer hreserve hcommit
  have h2 := QCore.TaskRecordCaptures.transfer_then_transfer h1 htr
  have h3 := QCore.TaskRecordCaptures.transfer_then_transfer h2 hjoin
  have had := checked_transfer_had_original_custody hreserve
  funext res
  rw [checked_transfer_places_exact_resources h3 res]
  by_cases hm : res ∈ ([resource] : List Nat)
  · simp [hm, had.2 res hm]
  · simp [hm]

theorem fieldRaisePayload_refuses_moved_record (leaves : List LeafEntry) (path : List String)
    (worker : Nat) (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases)
    (shares : ReadShares) (custody : Custody) :
    fieldRaisePayload ⟨.moved, leaves⟩ path worker slots leases shares custody = none := by
  simp [fieldRaisePayload, resolveLeaf]

theorem fieldRaisePayload_refuses_hole_or_dropped_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry}
    (hres : resolveLeaf binding path = some leaf)
    (hhole : slots leaf.slot = none)
    (worker : Nat) (leases : QCore.TaskRecordCaptures.LeafLeases)
    (shares : ReadShares) (custody : Custody) :
    fieldRaisePayload binding path worker slots leases shares custody = none := by
  unfold fieldRaisePayload
  rw [hres]
  cases hkind : leaf.kind <;> simp [hkind, hhole]

theorem fieldRaisePayload_refuses_non_buffer_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry}
    (hres : resolveLeaf binding path = some leaf)
    (hscalar : leaf.kind = .scalar)
    (worker : Nat) (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases)
    (shares : ReadShares) (custody : Custody) :
    fieldRaisePayload binding path worker slots leases shares custody = none := by
  unfold fieldRaisePayload
  rw [hres]
  simp [hscalar]

theorem fieldRaisePayload_refuses_typed_buffer_mismatch
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry} {n : Nat}
    (hres : resolveLeaf binding path = some leaf)
    (htyped : leaf.kind = .ownedTyped n)
    (worker : Nat) (slots : SlotState) (leases : QCore.TaskRecordCaptures.LeafLeases)
    (shares : ReadShares) (custody : Custody) :
    fieldRaisePayload binding path worker slots leases shares custody = none := by
  unfold fieldRaisePayload
  rw [hres]
  simp [htyped]

theorem fieldRaisePayload_refuses_lent_or_shared_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry} {resource : Nat}
    (hres : resolveLeaf binding path = some leaf)
    (hslot : slots leaf.slot = some resource)
    (hbusy : leases resource ≠ [] ∨ shares resource ≠ 0)
    (worker : Nat) (custody : Custody) :
    fieldRaisePayload binding path worker slots leases shares custody = none := by
  unfold fieldRaisePayload
  rw [hres]
  cases hkind : leaf.kind with
  | scalar => simp [hkind]
  | ownedTyped _ => simp [hkind]
  | ownedI32 =>
    simp only [Option.bind_eq_bind, Option.bind_some, hkind, hslot]
    cases hbusy with
    | inl hlent => simp [hlent]
    | inr hshared => simp [hshared]

theorem fieldRaisePayload_refuses_leaked_sibling_leaf
    {binding : RecordBinding} {path : List String} {leaf : LeafEntry}
    (hres : resolveLeaf binding path = some leaf)
    (hleaked : noSiblingOwnedLeaked binding leaf.slot slots = false)
    (worker : Nat) (leases : QCore.TaskRecordCaptures.LeafLeases)
    (shares : ReadShares) (custody : Custody) :
    fieldRaisePayload binding path worker slots leases shares custody = none := by
  unfold fieldRaisePayload
  rw [hres]
  cases hkind : leaf.kind with
  | scalar => simp [hkind]
  | ownedTyped _ => simp [hkind]
  | ownedI32 =>
    simp only [Option.bind_eq_bind, Option.bind_some, hkind]
    cases hslot : slots leaf.slot with
    | none => simp
    | some resource => simp [hleaked]

/-! ## Non-vacuity witnesses -/

/-- Concrete nested record `Outer { id: i32, inner: Inner { buf: own<Buffer> } }`:
byte read at index 2 succeeds, byte read at index 4 refuses, and raising
`o.inner.buf` transfers resource 7 to `.capsule 1`. -/
theorem nested_record_byte_read_and_raise_non_vacuous :
    let binding : RecordBinding :=
      ⟨.live, [⟨["id"], 0, .scalar⟩, ⟨["inner", "buf"], 1, .ownedI32⟩]⟩
    let slots : SlotState := fun s => if s = 1 then some 7 else none
    let leases : QCore.TaskRecordCaptures.LeafLeases := fun _ => []
    let shares : ReadShares := fun _ => 0
    let custody : Custody := fun _ => some (.task 1)
    fieldByteRead binding ["inner", "buf"] 2 slots leases = some (7, 2) ∧
    fieldByteRead binding ["inner", "buf"] 4 slots leases = none ∧
    fieldByteRead binding ["inner"] 0 slots leases = none ∧
    (fieldRaisePayload binding ["inner", "buf"] 1 slots leases shares custody).isSome = true := by
  decide

end QCore.TaskRecordByteAccess
