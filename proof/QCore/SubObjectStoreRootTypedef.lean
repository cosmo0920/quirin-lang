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

import QCore.SubObjectStore

/-!
# Untagged struct and pointer typedef roots in sub-object stores (card W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED)

The abstract rule implemented by `crates/qcore-c-gateway/src/typed_field_access.rs`
(`TypedAccessModel::record_tag`, `TypedAccessModel::record_tag_with_const`,
`TypedAccessModel::record_pointer_typedef_tag`, `read_defining_struct_pointer_typedef`)
and `crates/qcore-c-gateway/src/legacy_sub_object_store.rs` (`RecordRoots::read`,
`parse_struct_pointer_cast`, `parse_root`, `read_destination`, `transfer`).

Extends `RecordRoots` to resolve:
1. Untagged defining `struct` typedefs (`typedef struct { ... } T;` and agreeing
   aliases to `T`) via synthetic key `@anon:<T>`.
2. Single-pointer `struct` typedefs (`typedef struct foo *foo_t;`,
   `typedef T *T_ptr;`, `typedef struct foo { ... } *foo_ptr_t;`,
   `typedef struct { ... } *T_ptr;` via synthetic key `@anon_ptr:<T_ptr>`, and
   agreeing aliases), carrying one implicit pointer level.

Unions, incomplete or multiply-defined (ambiguous) structs, disagreeing typedef
redeclarations, file-scope / undeclared roots (CTWIN-PUBLISH), `const`
double-pointer dereferences, and tracked/owned/formal pointer stores stay
strictly fail-closed (`none`).
-/

namespace QCore.SubObjectStoreRootTypedef

open QCore.IndirectScalarAccess (State resolves)
open QCore.SubObjectStore (forget tracked)

/-- Canonical record key in `TypedAccessModel::records`.
Synthetic anonymous keys (`anon`, `anonPtr`) are disjoint from C identifier tags
(`tagged`) and from each other by construction. -/
inductive RecordKey where
  | tagged (tag : Nat)
  | anon (typedefName : Nat)
  | anonPtr (typedefName : Nat)
  deriving DecidableEq, Repr

/-- Summary of a record definition in the translation unit. -/
structure RecordDef where
  complete : Bool
  nonUnion : Bool
  definitions : Nat
  deriving DecidableEq, Repr

/-- A record definition is admissible iff it is a single, complete, non-union `struct`. -/
def isCompleteStruct (d : RecordDef) : Bool :=
  d.complete && d.nonUnion && (d.definitions == 1)

/-- How a root's specifier list resolves through the unit's typedefs. -/
inductive TypedefResolution where
  | structTag (tag : Nat) (constPointee : Bool)
  | anonStruct (typedefName : Nat) (constPointee : Bool)
  | pointerToTag (tag : Nat) (constPointee : Bool)
  | pointerToAnon (typedefName : Nat) (constPointee : Bool)
  | pointerToAnonDef (typedefName : Nat) (constPointee : Bool)
  | unionOrOther
  | disagreeing
  deriving DecidableEq, Repr

/-- Storage scope of the destination root. -/
inductive RootScope where
  | localOrFormal
  | fileScopeOrUndeclared
  deriving DecidableEq, Repr

/-- Effective declarator shape after folding any implicit pointer level from a pointer typedef. -/
inductive RootKind where
  | pointer
  | doublePointer
  | object
  | array
  deriving DecidableEq, Repr

/-- Whether the destination member holds a scalar or a single pointer. -/
inductive MemberKind where
  | scalar
  | pointer
  deriving DecidableEq, Repr

/-- Destination member facts. -/
structure MemberFact where
  nonVolatile : Bool
  nonAtomic : Bool
  kind : MemberKind
  deriving DecidableEq, Repr

/-- Stored RHS value classification. -/
inductive ValueFact where
  | scalarCustodyFree
  | untrackedPointer
  | trackedPointer
  | formalPointer
  | trackedDescriptor
  deriving DecidableEq, Repr

/-- Resolve a root declaration to `(RecordKey, RootKind, constPointee)`.
File-scope / undeclared roots, unions, disagreeing typedefs, and unsupported
declarator combinations (such as a local array of pointer typedefs or triple
pointers) return `none`. -/
def resolveRoot
    (scope : RootScope)
    (res : TypedefResolution)
    (stars : Nat)
    (dims : Nat)
    (isFormal : Bool)
    (declConst : Bool) : Option (RecordKey × RootKind × Bool) :=
  match scope with
  | .fileScopeOrUndeclared => none
  | .localOrFormal =>
    match res with
    | .structTag tag cp =>
      let kind? : Option RootKind :=
        match stars, dims, isFormal with
        | 1, 0, _ => some .pointer
        | 2, 0, _ => some .doublePointer
        | 1, 1, true => some .doublePointer
        | 0, 0, _ => some .object
        | 0, 1, true => some .pointer
        | 0, 1, false => some .array
        | _, _, _ => none
      kind?.map fun k => (.tagged tag, k, declConst || cp)
    | .anonStruct name cp =>
      let kind? : Option RootKind :=
        match stars, dims, isFormal with
        | 1, 0, _ => some .pointer
        | 2, 0, _ => some .doublePointer
        | 1, 1, true => some .doublePointer
        | 0, 0, _ => some .object
        | 0, 1, true => some .pointer
        | 0, 1, false => some .array
        | _, _, _ => none
      kind?.map fun k => (.anon name, k, declConst || cp)
    | .pointerToTag tag cp =>
      let kind? : Option RootKind :=
        match stars, dims, isFormal with
        | 0, 0, _ => some .pointer
        | 1, 0, _ => some .doublePointer
        | 0, 1, true => some .doublePointer
        | _, _, _ => none
      kind?.map fun k => (.tagged tag, k, declConst || cp)
    | .pointerToAnon name cp =>
      let kind? : Option RootKind :=
        match stars, dims, isFormal with
        | 0, 0, _ => some .pointer
        | 1, 0, _ => some .doublePointer
        | 0, 1, true => some .doublePointer
        | _, _, _ => none
      kind?.map fun k => (.anon name, k, declConst || cp)
    | .pointerToAnonDef name cp =>
      let kind? : Option RootKind :=
        match stars, dims, isFormal with
        | 0, 0, _ => some .pointer
        | 1, 0, _ => some .doublePointer
        | 0, 1, true => some .doublePointer
        | _, _, _ => none
      kind?.map fun k => (.anonPtr name, k, declConst || cp)
    | .unionOrOther | .disagreeing => none

/-- One sub-object store whose root is resolved through `resolveRoot`. -/
structure TypedefStore where
  declarationsRead : Bool
  scope : RootScope
  resolution : TypedefResolution
  stars : Nat
  dims : Nat
  isFormal : Bool
  declConst : Bool
  records : RecordKey → RecordDef
  /-- Root base identifier (used when dereferencing a pointer / double-pointer root). -/
  base : Nat
  /-- Dereferenced inner slot (`*pp`), used only for `.doublePointer`. -/
  innerSlot : Nat
  /-- Target member place spelling. -/
  place : Nat
  member : MemberFact
  value : ValueFact

/-- Flow-level base resolution for a resolved root kind. -/
def rootResolves (s : State) (kind : RootKind) (ts : TypedefStore) : Bool :=
  match kind with
  | .object | .array => true
  | .pointer =>
    resolves s ts.base &&
      match ts.member.kind with
      | .scalar => true
      | .pointer => !tracked s ts.base
  | .doublePointer =>
    resolves s ts.base &&
      resolves s ts.innerSlot &&
      match ts.member.kind with
      | .scalar => true
      | .pointer => !tracked s ts.base && !tracked s ts.innerSlot

/-- Whether the stored value is custody-free for the destination member's kind. -/
def valueOk (kind : MemberKind) (v : ValueFact) : Bool :=
  match kind, v with
  | .scalar, .scalarCustodyFree => true
  | .pointer, .untrackedPointer => true
  | _, _ => false

/-- Full admission predicate for a typedef-resolved sub-object store. -/
def admits (s : State) (ts : TypedefStore) : Bool :=
  if !ts.declarationsRead then
    false
  else
    match resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst with
    | none => false
    | some (key, kind, constPointee) =>
      let constOk :=
        match kind with
        | .doublePointer => !constPointee
        | _ => true
      isCompleteStruct (ts.records key) &&
        constOk &&
        ts.member.nonVolatile &&
        ts.member.nonAtomic &&
        rootResolves s kind ts &&
        valueOk ts.member.kind ts.value

/-- Transfer effect: when admitted, forget only `ts.place` and preserve the entire
resource frame; otherwise refuse (`none`). -/
def transfer (s : State) (ts : TypedefStore) : Option State :=
  if admits s ts then
    some (forget s ts.place)
  else
    none

/-! ## Soundness: key disjointness and frame preservation -/

theorem anon_and_tagged_keys_disjoint (n m : Nat) :
    RecordKey.anon n ≠ RecordKey.tagged m := by
  intro h; cases h

theorem anon_and_anon_ptr_keys_disjoint (n m : Nat) :
    RecordKey.anon n ≠ RecordKey.anonPtr m := by
  intro h; cases h

theorem anon_ptr_and_tagged_keys_disjoint (n m : Nat) :
    RecordKey.anonPtr n ≠ RecordKey.tagged m := by
  intro h; cases h

theorem admitted_store_preserves_resource_frame
    (s s' : State) (ts : TypedefStore)
    (h : transfer s ts = some s') :
    s'.status = s.status ∧
      s'.nullable = s.nullable ∧
      s'.unresolved = s.unresolved ∧
      s'.rest = s.rest := by
  unfold transfer at h
  split at h
  · simp only [Option.some.injEq] at h
    subst h
    exact ⟨rfl, rfl, rfl, rfl⟩
  · cases h

theorem admitted_store_forgets_only_target_place
    (s s' : State) (ts : TypedefStore)
    (h : transfer s ts = some s') :
    s'.binding ts.place = none ∧
      ∀ x, x ≠ ts.place → s'.binding x = s.binding x := by
  unfold transfer at h
  split at h
  · simp only [Option.some.injEq] at h
    subst h
    constructor
    · simp [forget]
    · intro x hx
      simp [forget, hx]
  · cases h

/-! ## Fail-closed refusal theorems -/

theorem file_scope_root_refuses
    (s : State) (ts : TypedefStore)
    (hscope : ts.scope = .fileScopeOrUndeclared) :
    transfer s ts = none := by
  cases hread : ts.declarationsRead <;>
    simp [transfer, admits, resolveRoot, hscope, hread]

theorem union_typedef_refuses
    (s : State) (ts : TypedefStore)
    (hres : ts.resolution = .unionOrOther) :
    transfer s ts = none := by
  cases hread : ts.declarationsRead <;> cases hscope : ts.scope <;>
    simp [transfer, admits, resolveRoot, hres, hread, hscope]

theorem disagreeing_typedef_refuses
    (s : State) (ts : TypedefStore)
    (hres : ts.resolution = .disagreeing) :
    transfer s ts = none := by
  cases hread : ts.declarationsRead <;> cases hscope : ts.scope <;>
    simp [transfer, admits, resolveRoot, hres, hread, hscope]

theorem incomplete_record_refuses
    (s : State) (ts : TypedefStore)
    (hinc : ∀ k, (ts.records k).complete = false) :
    transfer s ts = none := by
  unfold transfer admits
  cases ts.declarationsRead
  · simp
  · cases resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst with
    | none => simp
    | some r =>
      rcases r with ⟨key, kind, cp⟩
      simp [isCompleteStruct, hinc key]

theorem union_record_refuses
    (s : State) (ts : TypedefStore)
    (hunion : ∀ k, (ts.records k).nonUnion = false) :
    transfer s ts = none := by
  unfold transfer admits
  cases ts.declarationsRead
  · simp
  · cases resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst with
    | none => simp
    | some r =>
      rcases r with ⟨key, kind, cp⟩
      simp [isCompleteStruct, hunion key]

theorem ambiguous_record_refuses
    (s : State) (ts : TypedefStore)
    (hamb : ∀ k, (ts.records k).definitions ≠ 1) :
    transfer s ts = none := by
  unfold transfer admits
  cases ts.declarationsRead
  · simp
  · cases resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst with
    | none => simp
    | some r =>
      rcases r with ⟨key, kind, cp⟩
      have hbeq : ((ts.records key).definitions == 1) = false := beq_false_of_ne (hamb key)
      simp [isCompleteStruct, hbeq]

theorem const_double_pointer_refuses
    (s : State) (ts : TypedefStore)
    (key : RecordKey)
    (hres : resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst =
      some (key, .doublePointer, true)) :
    transfer s ts = none := by
  cases hread : ts.declarationsRead <;>
    simp [transfer, admits, hres, hread]

theorem local_pointer_typedef_array_refuses
    (s : State) (ts : TypedefStore) (tag : Nat) (cp : Bool)
    (hres : ts.resolution = .pointerToTag tag cp)
    (hstars : ts.stars = 0) (hdims : ts.dims = 1) (hformal : ts.isFormal = false) :
    transfer s ts = none := by
  cases hread : ts.declarationsRead <;> cases hscope : ts.scope <;>
    simp [transfer, admits, resolveRoot, hres, hstars, hdims, hformal, hread, hscope]

theorem tracked_pointer_value_refuses
    (s : State) (ts : TypedefStore)
    (hv : ts.value = .trackedPointer) :
    transfer s ts = none := by
  unfold transfer admits
  cases ts.declarationsRead
  · simp
  · cases resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst with
    | none => simp
    | some r =>
      rcases r with ⟨key, kind, cp⟩
      cases ts.member.kind <;> simp [valueOk, hv]

theorem formal_pointer_value_refuses
    (s : State) (ts : TypedefStore)
    (hv : ts.value = .formalPointer) :
    transfer s ts = none := by
  unfold transfer admits
  cases ts.declarationsRead
  · simp
  · cases resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst with
    | none => simp
    | some r =>
      rcases r with ⟨key, kind, cp⟩
      cases ts.member.kind <;> simp [valueOk, hv]

theorem pointer_store_into_tracked_base_refuses
    (s : State) (ts : TypedefStore) (key : RecordKey) (cp : Bool)
    (hres : resolveRoot ts.scope ts.resolution ts.stars ts.dims ts.isFormal ts.declConst =
      some (key, .pointer, cp))
    (hmk : ts.member.kind = .pointer)
    (htracked : tracked s ts.base = true) :
    transfer s ts = none := by
  cases hread : ts.declarationsRead <;>
    simp [transfer, admits, rootResolves, hres, hmk, htracked, hread]

/-! ## Non-vacuity witnesses -/

def completeRecord (_ : RecordKey) : RecordDef :=
  ⟨true, true, 1⟩

def incompleteRecord (_ : RecordKey) : RecordDef :=
  ⟨false, true, 1⟩

def scalarMember : MemberFact :=
  ⟨true, true, .scalar⟩

def pointerMember : MemberFact :=
  ⟨true, true, .pointer⟩

def untrackedState : State :=
  { SubObjectStore.owner with binding := fun _ => none }

/-- Witness 1: `typedef struct { int x; char *p; } rec_t; rec_t *r; r->x = v;` -/
def anonStructPtrStore : TypedefStore :=
  { declarationsRead := true
    scope := .localOrFormal
    resolution := .anonStruct 1 false
    stars := 1
    dims := 0
    isFormal := true
    declConst := false
    records := completeRecord
    base := 1
    innerSlot := 0
    place := 11
    member := scalarMember
    value := .scalarCustodyFree }

/-- Witness 2: `typedef struct { int x; char *p; } rec_t; rec_t s; s.x = v;` -/
def anonStructObjStore : TypedefStore :=
  { anonStructPtrStore with stars := 0, isFormal := false, place := 12 }

/-- Witness 3: `typedef struct rec *rec_ptr_t; rec_ptr_t r; r->x = v;` -/
def pointerTypedefStore : TypedefStore :=
  { declarationsRead := true
    scope := .localOrFormal
    resolution := .pointerToTag 2 false
    stars := 0
    dims := 0
    isFormal := true
    declConst := false
    records := completeRecord
    base := 2
    innerSlot := 0
    place := 21
    member := scalarMember
    value := .scalarCustodyFree }

/-- Witness 4: `typedef struct { int x; char *p; } *anon_ptr_t; anon_ptr_t r; r->p = 0;` -/
def anonDefPtrTypedefStore : TypedefStore :=
  { declarationsRead := true
    scope := .localOrFormal
    resolution := .pointerToAnonDef 3 false
    stars := 0
    dims := 0
    isFormal := true
    declConst := false
    records := completeRecord
    base := 3
    innerSlot := 0
    place := 31
    member := pointerMember
    value := .untrackedPointer }

/-- Witness 5: union typedef refuses. -/
def unionTypedefStore : TypedefStore :=
  { pointerTypedefStore with resolution := .unionOrOther }

/-- Witness 6: incomplete typedef refuses. -/
def incompleteTypedefStore : TypedefStore :=
  { pointerTypedefStore with records := incompleteRecord }

/-- Witness 7: file-scope root refuses. -/
def fileScopeStore : TypedefStore :=
  { pointerTypedefStore with scope := .fileScopeOrUndeclared }

/-- Witness 8: owned/tracked value store refuses. -/
def ownedValueStore : TypedefStore :=
  { anonDefPtrTypedefStore with value := .trackedPointer }

theorem witness_anon_struct_pointer_admitted :
    ∃ s', transfer untrackedState anonStructPtrStore = some s' := ⟨_, rfl⟩

theorem witness_anon_struct_object_admitted :
    ∃ s', transfer untrackedState anonStructObjStore = some s' := ⟨_, rfl⟩

theorem witness_pointer_typedef_admitted :
    ∃ s', transfer untrackedState pointerTypedefStore = some s' := ⟨_, rfl⟩

theorem witness_anon_defining_pointer_typedef_admitted :
    ∃ s', transfer untrackedState anonDefPtrTypedefStore = some s' := ⟨_, rfl⟩

theorem witness_union_typedef_refused :
    transfer untrackedState unionTypedefStore = none := rfl

theorem witness_incomplete_typedef_refused :
    transfer untrackedState incompleteTypedefStore = none := rfl

theorem witness_file_scope_root_refused :
    transfer untrackedState fileScopeStore = none := rfl

theorem witness_owned_value_refused :
    transfer untrackedState ownedValueStore = none := rfl

end QCore.SubObjectStoreRootTypedef
