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

import QCore.AggregateValue

/-!
# Pure-scalar by-value record results (card E1-S1 / `MPACK-STRUCT-RESULT-BY-VALUE`)

Models the fail-closed admission of a by-value C `struct`/`union` return type
projected to `RECORD_ABI_TYPE` (`-> record`) in:

* `crates/qcore-contract/src/contract_loader.rs`: `RECORD_ABI_TYPE` is admitted
  in `result_abi_types()`, and every return mode other than
  `resource_return_none()` is rejected.
* `crates/qcore-c-gateway/src/legacy_declared_abi.rs` and `aggregate_value.rs`:
  a by-value struct/union return type projects to `RECORD_ABI_TYPE` **only**
  when the analysed unit's Clang AST classifies the record as transitively
  scalar-only (`TypeClass::CustodyFree`). Any pointer-bearing, incomplete,
  ambiguous, or unread record refuses (`None`, fail-closed).

## Main theorems

* `scalar_record_no_custody_transfer`: any value of a transitively scalar-only
  record (`classifyRecord fs = .custodyFree`) carries zero custody identities,
  and projects to `resource_return_none()`.
* `pointer_bearing_record_refused`: any record containing a pointer field
  (directly or transitively) is refused (`none` / `unknown`, never admitted).
* `non_none_return_mode_rejected`: any return mode other than
  `resource_return_none()` on `-> record` is rejected.
-/

namespace QCore.ScalarRecordResult

open QCore.AggregateValue

/-- Declared custody return mode of a contract on a `-> record` result. -/
inductive ReturnMode where
  | none
  | owned
  | derived
  | reallocated
  | removed
  deriving DecidableEq, Repr

/-- Abstract audit verdict for the record-result gate. -/
inductive GateVerdict where
  | admittedNone
  | unknownRefused
  deriving DecidableEq, Repr

/-- Structural type of a C record member as classified by `AggregateFacts`. -/
inductive FieldType where
  | scalar
  | pointer
  | nestedRecord (fields : List FieldType)
  | unread
  deriving Repr

/-- Runtime value of a C record member, tracking any carried resource identities. -/
inductive FieldVal where
  | scalarVal
  | ptrVal (identity : Option Nat)
  | recordVal (fields : List FieldVal)
  deriving Repr

-- Custody identities carried by a value (empty for scalars and scalar-only records).
mutual
  /-- Custody identities carried by a single value. -/
  def identitiesOf : FieldVal → List Nat
    | .scalarVal => []
    | .ptrVal none => []
    | .ptrVal (some id) => [id]
    | .recordVal vs => identitiesOfList vs

  /-- Custody identities carried by a list of member values. -/
  def identitiesOfList : List FieldVal → List Nat
    | [] => []
    | v :: vs => identitiesOf v ++ identitiesOfList vs
end

/-- Join two member custody classes (`TypeClass::join` in `aggregate_value.rs`):
`unread` dominates, then any pointer (`pointer` / `pointerBearing`). -/
def joinCls (a b : Cls) : Cls :=
  match a, b with
  | .unread, _ => .unread
  | _, .unread => .unread
  | .pointer, _ => .pointerBearing
  | .pointerBearing, _ => .pointerBearing
  | _, .pointer => .pointerBearing
  | _, .pointerBearing => .pointerBearing
  | _, _ => .custodyFree

-- Classify member types and records into `Cls`.
mutual
  /-- Classify one member type. -/
  def classifyField : FieldType → Cls
    | .scalar => .scalar
    | .pointer => .pointer
    | .nestedRecord fs => classifyRecord fs
    | .unread => .unread

  /-- Classify a record's member list. -/
  def classifyRecord : List FieldType → Cls
    | [] => .custodyFree
    | f :: fs => joinCls (classifyField f) (classifyRecord fs)
end

-- Well-typedness of runtime values against member types.
mutual
  /-- A single value has a member type. -/
  inductive HasType : FieldVal → FieldType → Prop where
    | scalar : HasType .scalarVal .scalar
    | ptr (id : Option Nat) : HasType (.ptrVal id) .pointer
    | record {vs : List FieldVal} {fs : List FieldType}
        (h : HasTypes vs fs) :
        HasType (.recordVal vs) (.nestedRecord fs)

  /-- Pairwise well-typedness of a record's member values. -/
  inductive HasTypes : List FieldVal → List FieldType → Prop where
    | nil : HasTypes [] []
    | cons {v : FieldVal} {f : FieldType} {vs : List FieldVal} {fs : List FieldType}
        (hv : HasType v f) (hvs : HasTypes vs fs) :
        HasTypes (v :: vs) (f :: fs)
end

/-- Projection gate for a by-value record result (`legacy_declared_abi.rs` +
`contract_loader.rs`): admits ONLY `custodyFree` with `ReturnMode.none`. -/
def projectRecordResult (cls : Cls) (mode : ReturnMode) : Option ReturnMode :=
  match cls, mode with
  | .custodyFree, .none => some .none
  | _, _ => none

/-- Audit verdict of the record-result gate. -/
def gateVerdict (cls : Cls) (mode : ReturnMode) : GateVerdict :=
  match projectRecordResult cls mode with
  | some .none => .admittedNone
  | _ => .unknownRefused

/-! ## Helper lemmas on `joinCls` and `classifyRecord` -/

theorem joinCls_eq_custodyFree_iff (a b : Cls) :
    joinCls a b = .custodyFree ↔
      (a = .scalar ∨ a = .custodyFree) ∧ (b = .scalar ∨ b = .custodyFree) := by
  cases a <;> cases b <;> simp [joinCls]

theorem joinCls_ne_scalar (a b : Cls) : joinCls a b ≠ .scalar := by
  cases a <;> cases b <;> simp [joinCls]

theorem classifyRecord_ne_scalar (fs : List FieldType) :
    classifyRecord fs ≠ .scalar := by
  cases fs with
  | nil => simp [classifyRecord]
  | cons f rest =>
    simp only [classifyRecord]
    exact joinCls_ne_scalar (classifyField f) (classifyRecord rest)

theorem joinCls_pointer_left (b : Cls) :
    joinCls .pointer b ≠ .custodyFree := by
  cases b <;> simp [joinCls]

theorem joinCls_pointerBearing_left (b : Cls) :
    joinCls .pointerBearing b ≠ .custodyFree := by
  cases b <;> simp [joinCls]

theorem joinCls_unread_left (b : Cls) :
    joinCls .unread b = .unread := by
  cases b <;> rfl

theorem joinCls_unread_right (a : Cls) :
    joinCls a .unread = .unread := by
  cases a <;> rfl

/-! ## Core soundness theorems -/

mutual
  /-- Any well-typed value whose type classifies as `scalar` or `custodyFree`
  carries zero custody identities. -/
  theorem typed_custody_free_has_no_identities
      {v : FieldVal} {t : FieldType}
      (ht : HasType v t)
      (hcls : classifyField t = .scalar ∨ classifyField t = .custodyFree) :
      identitiesOf v = [] := by
    cases ht with
    | scalar => rfl
    | ptr _ => simp [classifyField] at hcls
    | record hvs =>
      rename_i vs fs
      simp only [identitiesOf]
      simp only [classifyField] at hcls
      cases hcls with
      | inl hsc => exact absurd hsc (classifyRecord_ne_scalar fs)
      | inr hcf => exact typed_list_custody_free_has_no_identities hvs hcf

  /-- Any well-typed list of member values of a `custodyFree` record carries
  zero custody identities. -/
  theorem typed_list_custody_free_has_no_identities
      {vs : List FieldVal} {fs : List FieldType}
      (hvs : HasTypes vs fs)
      (hcf : classifyRecord fs = .custodyFree) :
      identitiesOfList vs = [] := by
    cases hvs with
    | nil => rfl
    | cons hv hrest =>
      rename_i v f vs' fs'
      simp only [classifyRecord] at hcf
      have ⟨hf, hfs⟩ :=
        (joinCls_eq_custodyFree_iff (classifyField f) (classifyRecord fs')).mp hcf
      have hfs_cf : classifyRecord fs' = .custodyFree := by
        cases hfs with
        | inl hsc => exact absurd hsc (classifyRecord_ne_scalar fs')
        | inr h => exact h
      have h1 : identitiesOf v = [] := typed_custody_free_has_no_identities hv hf
      have h2 : identitiesOfList vs' = [] :=
        typed_list_custody_free_has_no_identities hrest hfs_cf
      simp [identitiesOfList, h1, h2]
end

/-- **Theorem 1 (`scalar_record_no_custody_transfer`)**:
A transitively pointer-free record result (`classifyRecord fs = .custodyFree`)
introduces zero custody identities (`identitiesOf (.recordVal vs) = []`) and
projects exclusively to `ReturnMode.none` (`resource_return_none()`). -/
theorem scalar_record_no_custody_transfer
    {vs : List FieldVal} {fs : List FieldType}
    (ht : HasType (.recordVal vs) (.nestedRecord fs))
    (hcf : classifyRecord fs = .custodyFree) :
    identitiesOf (.recordVal vs) = [] ∧
      projectRecordResult (classifyRecord fs) .none = some .none := by
  constructor
  · exact typed_custody_free_has_no_identities ht (Or.inr hcf)
  · simp [hcf, projectRecordResult]

/-- A record with a direct pointer field never classifies as `custodyFree`. -/
theorem record_with_pointer_not_custodyFree
    {fs : List FieldType} (hmem : .pointer ∈ fs) :
    classifyRecord fs ≠ .custodyFree := by
  induction fs with
  | nil => cases hmem
  | cons f rest ih =>
    simp only [classifyRecord]
    rcases List.mem_cons.mp hmem with rfl | hrest
    · exact joinCls_pointer_left (classifyRecord rest)
    · intro hcf
      have ⟨_, hrest_cls⟩ :=
        (joinCls_eq_custodyFree_iff (classifyField f) (classifyRecord rest)).mp hcf
      cases hrest_cls with
      | inl hsc => exact absurd hsc (classifyRecord_ne_scalar rest)
      | inr hrest_cf => exact ih hrest hrest_cf

/-- **Theorem 2 (`pointer_bearing_record_refused`)**:
Any record containing a pointer field (either directly in `fs` or classified as
`pointerBearing`) is refused (`projectRecordResult = none`,
`gateVerdict = unknownRefused`, never admitted) for every return mode. -/
theorem pointer_bearing_record_refused
    {fs : List FieldType}
    (hptr : .pointer ∈ fs ∨ classifyRecord fs = .pointerBearing)
    (mode : ReturnMode) :
    projectRecordResult (classifyRecord fs) mode = none ∧
      gateVerdict (classifyRecord fs) mode = .unknownRefused := by
  have hnot : classifyRecord fs ≠ .custodyFree := by
    cases hptr with
    | inl hmem => exact record_with_pointer_not_custodyFree hmem
    | inr hpb => simp [hpb]
  have hproj : projectRecordResult (classifyRecord fs) mode = none := by
    cases hcls : classifyRecord fs with
    | custodyFree => exact absurd hcls hnot
    | scalar => rfl
    | pointer => rfl
    | pointerBearing => rfl
    | unread => rfl
  exact ⟨hproj, by simp [gateVerdict, hproj]⟩

/-- **Theorem 3 (`non_none_return_mode_rejected`)**:
Any return mode other than `ReturnMode.none` (`resource_return_none()`) on a
`-> record` result is rejected regardless of the record's custody class. -/
theorem non_none_return_mode_rejected
    (cls : Cls) {mode : ReturnMode} (hmode : mode ≠ .none) :
    projectRecordResult cls mode = none ∧
      gateVerdict cls mode = .unknownRefused := by
  have hproj : projectRecordResult cls mode = none := by
    cases cls <;> cases mode <;> first | rfl | exact absurd rfl hmode
  exact ⟨hproj, by simp [gateVerdict, hproj]⟩

/-- **Theorem 4 (`unread_record_refused`)**:
An incomplete, ambiguous, `volatile`/`_Atomic`, or otherwise unread record is
refused fail-closed for every return mode. -/
theorem unread_record_refused (mode : ReturnMode) :
    projectRecordResult .unread mode = none ∧
      gateVerdict .unread mode = .unknownRefused := by
  cases mode <;> simp [projectRecordResult, gateVerdict]

end QCore.ScalarRecordResult
