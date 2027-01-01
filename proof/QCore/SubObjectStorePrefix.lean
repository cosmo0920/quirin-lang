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
# Checked cast and dereference prefix roots in sub-object stores (card W45-SUB-OBJECT-STORE-PREFIX)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_sub_object_store.rs`
(`RecordRoots`, `parse_struct_pointer_cast`, `parse_root`, `read_destination`,
`bases_resolve`, `transfer`) and `Parser::sub_object_store_statement` in
`crates/qcore-c-gateway/src/legacy_classify.rs`.

Card W45-SUB-OBJECT-STORES (`QCore.SubObjectStore`) admits roots `N`, `(N)`,
and `(&N)`. This card extends sub-object store prefix roots to admit:

1. **Matching struct cast root** `((T *)p)->f = v`: `p` is declared as a
   non-`const` `struct T *` whose struct tag matches the complete, non-union
   cast target `T *`.
2. **Checked `void *` cast root** `((T *)p)->f = v`: `p` is declared as an
   unqualified non-`const` `void *`, cast to a complete, non-union `struct T *`,
   and `p` is untracked (never bound / carries no tracked target, preserving
   rule 11j).
3. **Dereference root** `(*pp)->f = v`: `pp` is declared as a non-`const`
   `struct T **` whose pointee struct `T` is complete and non-union, with both
   `pp` and its dereferenced slot `*pp` resolving as valid bases.

Union casts, mismatched struct casts, `const` cast-aways, tracked `void *`
bases, tracked/owned/formal pointer values, tracked descriptors, incomplete or
ambiguous records, and unresolved bases stay strictly fail-closed (`none`).
-/

namespace QCore.SubObjectStorePrefix

open QCore.IndirectScalarAccess (State Binding Flags resolves)
open QCore.SubObjectStore (forget tracked)

/-- Whether the stored member holds a scalar or a single pointer. -/
inductive MemberKind where
  | scalar
  | pointer
  deriving DecidableEq, Repr

/-- How the destination prefix obtains the record pointer. -/
inductive PrefixKind where
  /-- Standard direct root (`N`, `(N)`, `(&N)`). -/
  | direct
  /-- Checked cast `((T *)p)` where `p` is declared `T *`. -/
  | matchingStructCast
  /-- Checked cast `((T *)p)` where `p` is declared `void *`. -/
  | voidCast
  /-- Dereference root `(*pp)` where `pp` is declared `T **`. -/
  | dereference
  deriving DecidableEq, Repr

/-- Declared root type fact read from the function's declarators. -/
inductive DeclaredRoot where
  | recordPtr (tag : Nat) (constPointee : Bool)
  | recordDoublePtr (tag : Nat) (constPointee : Bool)
  | voidPtr (constPointee : Bool)
  | other
  deriving DecidableEq, Repr

/-- Parsed cast target `(T *)` facts. -/
structure CastTarget where
  tag : Nat
  completeStruct : Bool
  nonUnion : Bool
  nonConstPointee : Bool
  nonVolatile : Bool
  nonAtomic : Bool
  deriving DecidableEq, Repr

/-- Destination member facts. -/
structure MemberFact where
  completeStruct : Bool
  nonUnion : Bool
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
  | uncontractedCall
  deriving DecidableEq, Repr

/-- One sub-object store with an extended prefix root. -/
structure PrefixStore where
  declarationsRead : Bool
  prefixKind : PrefixKind
  declaredRoot : DeclaredRoot
  castTarget : Option CastTarget
  /-- Outer pointer base identifier (`p` or `pp`). -/
  base : Nat
  /-- Dereferenced inner slot identifier (`*pp`), used only for `.dereference`. -/
  innerSlot : Nat
  /-- Whether the pointee record of `(*pp)` is complete and non-union. -/
  pointeeComplete : Bool
  pointeeNonUnion : Bool
  /-- Target member place spelling. -/
  place : Nat
  member : MemberFact
  value : ValueFact
  deriving DecidableEq, Repr

/-- Whether `base` carries a tracked target in `s`. -/
def isTracked (s : State) (name : Nat) : Bool :=
  tracked s name

/-- Whether a cast target `(T *)` is a valid complete, non-union, mutable struct pointer. -/
def castTargetOk (ct : CastTarget) : Bool :=
  ct.completeStruct && ct.nonUnion && ct.nonConstPointee && ct.nonVolatile && ct.nonAtomic

/-- Syntactic validity of the prefix root against the declared root and cast target. -/
def prefixOk (ps : PrefixStore) : Bool :=
  match ps.prefixKind with
  | .direct =>
    match ps.declaredRoot with
    | .recordPtr _ false => ps.pointeeComplete && ps.pointeeNonUnion
    | _ => false
  | .matchingStructCast =>
    match ps.declaredRoot, ps.castTarget with
    | .recordPtr rtag false, some ct => castTargetOk ct && (rtag == ct.tag)
    | _, _ => false
  | .voidCast =>
    match ps.declaredRoot, ps.castTarget with
    | .voidPtr false, some ct => castTargetOk ct
    | _, _ => false
  | .dereference =>
    match ps.declaredRoot with
    | .recordDoublePtr _ false => ps.pointeeComplete && ps.pointeeNonUnion
    | _ => false

/-- Flow-level base resolution for the prefix root. -/
def rootResolves (s : State) (ps : PrefixStore) : Bool :=
  let outerOk := resolves s ps.base
  let pointerBaseOk :=
    match ps.member.kind with
    | .scalar => true
    | .pointer => !isTracked s ps.base
  let prefixFlowOk :=
    match ps.prefixKind with
    | .direct | .matchingStructCast => true
    | .voidCast => !isTracked s ps.base
    | .dereference =>
      resolves s ps.innerSlot &&
        match ps.member.kind with
        | .scalar => true
        | .pointer => !isTracked s ps.innerSlot
  outerOk && pointerBaseOk && prefixFlowOk

/-- Whether the destination member is an admissible non-union, non-volatile, non-atomic leaf. -/
def memberOk (m : MemberFact) : Bool :=
  m.completeStruct && m.nonUnion && m.nonVolatile && m.nonAtomic

/-- Whether the stored value is custody-free for the destination member's kind. -/
def valueOk (kind : MemberKind) (v : ValueFact) : Bool :=
  match kind, v with
  | .scalar, .scalarCustodyFree => true
  | .pointer, .untrackedPointer => true
  | _, _ => false

/-- Full admission predicate for a prefix-root sub-object store. -/
def admits (s : State) (ps : PrefixStore) : Bool :=
  ps.declarationsRead &&
    prefixOk ps &&
    rootResolves s ps &&
    memberOk ps.member &&
    valueOk ps.member.kind ps.value

/-- Transfer effect: when admitted, forget only `ps.place` and preserve the entire
resource frame; otherwise refuse (`none`). -/
def transfer (s : State) (ps : PrefixStore) : Option State :=
  if admits s ps then
    some (forget s ps.place)
  else
    none

/-! ## Soundness: frame preservation -/

theorem admitted_store_preserves_resource_frame
    (s s' : State) (ps : PrefixStore)
    (h : transfer s ps = some s') :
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
    (s s' : State) (ps : PrefixStore)
    (h : transfer s ps = some s') :
    s'.binding ps.place = none ∧
      ∀ x, x ≠ ps.place → s'.binding x = s.binding x := by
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

theorem union_cast_refuses
    (s : State) (ps : PrefixStore) (ct : CastTarget)
    (hkind : ps.prefixKind = .matchingStructCast ∨ ps.prefixKind = .voidCast)
    (hct : ps.castTarget = some ct) (hunion : ct.nonUnion = false) :
    transfer s ps = none := by
  rcases hkind with hk | hk
  · cases hroot : ps.declaredRoot with
    | recordPtr rtag cp =>
      cases cp <;> simp [transfer, admits, prefixOk, castTargetOk, hk, hct, hunion, hroot]
    | recordDoublePtr _ _ | voidPtr _ | other =>
      simp [transfer, admits, prefixOk, hk, hct, hroot]
  · cases hroot : ps.declaredRoot with
    | voidPtr cp =>
      cases cp <;> simp [transfer, admits, prefixOk, castTargetOk, hk, hct, hunion, hroot]
    | recordPtr _ _ | recordDoublePtr _ _ | other =>
      simp [transfer, admits, prefixOk, hk, hct, hroot]

theorem incomplete_cast_refuses
    (s : State) (ps : PrefixStore) (ct : CastTarget)
    (hkind : ps.prefixKind = .matchingStructCast ∨ ps.prefixKind = .voidCast)
    (hct : ps.castTarget = some ct) (hinc : ct.completeStruct = false) :
    transfer s ps = none := by
  rcases hkind with hk | hk
  · cases hroot : ps.declaredRoot with
    | recordPtr rtag cp =>
      cases cp <;> simp [transfer, admits, prefixOk, castTargetOk, hk, hct, hinc, hroot]
    | recordDoublePtr _ _ | voidPtr _ | other =>
      simp [transfer, admits, prefixOk, hk, hct, hroot]
  · cases hroot : ps.declaredRoot with
    | voidPtr cp =>
      cases cp <;> simp [transfer, admits, prefixOk, castTargetOk, hk, hct, hinc, hroot]
    | recordPtr _ _ | recordDoublePtr _ _ | other =>
      simp [transfer, admits, prefixOk, hk, hct, hroot]

theorem mismatched_struct_cast_refuses
    (s : State) (ps : PrefixStore) (rtag : Nat) (ct : CastTarget)
    (hk : ps.prefixKind = .matchingStructCast)
    (hroot : ps.declaredRoot = .recordPtr rtag false)
    (hct : ps.castTarget = some ct)
    (hne : rtag ≠ ct.tag) :
    transfer s ps = none := by
  have hbeq : (rtag == ct.tag) = false := beq_false_of_ne hne
  simp [transfer, admits, prefixOk, hk, hroot, hct, hbeq]

theorem const_void_cast_refuses
    (s : State) (ps : PrefixStore)
    (hk : ps.prefixKind = .voidCast)
    (hroot : ps.declaredRoot = .voidPtr true) :
    transfer s ps = none := by
  simp [transfer, admits, prefixOk, hk, hroot]

theorem const_struct_cast_refuses
    (s : State) (ps : PrefixStore) (rtag : Nat)
    (hk : ps.prefixKind = .matchingStructCast)
    (hroot : ps.declaredRoot = .recordPtr rtag true) :
    transfer s ps = none := by
  simp [transfer, admits, prefixOk, hk, hroot]

theorem tracked_void_cast_refuses
    (s : State) (ps : PrefixStore)
    (hk : ps.prefixKind = .voidCast)
    (htracked : isTracked s ps.base = true) :
    transfer s ps = none := by
  simp [transfer, admits, rootResolves, hk, htracked]

theorem unresolved_deref_outer_base_refuses
    (s : State) (ps : PrefixStore)
    (hk : ps.prefixKind = .dereference)
    (hbad : resolves s ps.base = false) :
    transfer s ps = none := by
  simp [transfer, admits, rootResolves, hk, hbad]

theorem unresolved_deref_inner_slot_refuses
    (s : State) (ps : PrefixStore)
    (hk : ps.prefixKind = .dereference)
    (hbad : resolves s ps.innerSlot = false) :
    transfer s ps = none := by
  simp [transfer, admits, rootResolves, hk, hbad]

theorem incomplete_deref_pointee_refuses
    (s : State) (ps : PrefixStore)
    (hk : ps.prefixKind = .dereference)
    (hinc : ps.pointeeComplete = false) :
    transfer s ps = none := by
  cases hroot : ps.declaredRoot with
  | recordDoublePtr _ cp =>
    cases cp <;> simp [transfer, admits, prefixOk, hk, hinc, hroot]
  | recordPtr _ _ | voidPtr _ | other =>
    simp [transfer, admits, prefixOk, hk, hroot]

theorem union_deref_pointee_refuses
    (s : State) (ps : PrefixStore)
    (hk : ps.prefixKind = .dereference)
    (hunion : ps.pointeeNonUnion = false) :
    transfer s ps = none := by
  cases hroot : ps.declaredRoot with
  | recordDoublePtr _ cp =>
    cases cp <;> simp [transfer, admits, prefixOk, hk, hunion, hroot]
  | recordPtr _ _ | voidPtr _ | other =>
    simp [transfer, admits, prefixOk, hk, hroot]

theorem tracked_pointer_value_refuses
    (s : State) (ps : PrefixStore)
    (hv : ps.value = .trackedPointer) :
    transfer s ps = none := by
  cases hmk : ps.member.kind <;> simp [transfer, admits, valueOk, hv, hmk]

theorem formal_pointer_value_refuses
    (s : State) (ps : PrefixStore)
    (hv : ps.value = .formalPointer) :
    transfer s ps = none := by
  cases hmk : ps.member.kind <;> simp [transfer, admits, valueOk, hv, hmk]

theorem tracked_descriptor_value_refuses
    (s : State) (ps : PrefixStore)
    (hv : ps.value = .trackedDescriptor) :
    transfer s ps = none := by
  cases hmk : ps.member.kind <;> simp [transfer, admits, valueOk, hv, hmk]

theorem pointer_store_into_tracked_base_refuses
    (s : State) (ps : PrefixStore)
    (hmk : ps.member.kind = .pointer)
    (htracked : isTracked s ps.base = true) :
    transfer s ps = none := by
  simp [transfer, admits, rootResolves, hmk, htracked]

/-! ## Non-vacuity witnesses -/

def goodCast (tag : Nat) : CastTarget :=
  ⟨tag, true, true, true, true, true⟩

def scalarMember : MemberFact :=
  ⟨true, true, true, true, .scalar⟩

def pointerMember : MemberFact :=
  ⟨true, true, true, true, .pointer⟩

/-- Untracked formal state (no pointer bindings). -/
def untrackedState : State :=
  { SubObjectStore.owner with binding := fun _ => none }

/-- Witness 1: matching struct cast `((struct T *)p)->f = v` on a live tracked `p` (name 0). -/
def matchingCastStore : PrefixStore :=
  { declarationsRead := true
    prefixKind := .matchingStructCast
    declaredRoot := .recordPtr 1 false
    castTarget := some (goodCast 1)
    base := 0
    innerSlot := 0
    pointeeComplete := true
    pointeeNonUnion := true
    place := 11
    member := scalarMember
    value := .scalarCustodyFree }

/-- Witness 2: `void *` cast `((struct T *)p)->f = v` on an untracked `void *p`. -/
def voidCastScalarStore : PrefixStore :=
  { declarationsRead := true
    prefixKind := .voidCast
    declaredRoot := .voidPtr false
    castTarget := some (goodCast 1)
    base := 3
    innerSlot := 0
    pointeeComplete := true
    pointeeNonUnion := true
    place := 31
    member := scalarMember
    value := .scalarCustodyFree }

/-- Witness 3: `void *` cast `((struct T *)p)->name = 0` on an untracked `void *p`. -/
def voidCastNullStore : PrefixStore :=
  { declarationsRead := true
    prefixKind := .voidCast
    declaredRoot := .voidPtr false
    castTarget := some (goodCast 1)
    base := 3
    innerSlot := 0
    pointeeComplete := true
    pointeeNonUnion := true
    place := 32
    member := pointerMember
    value := .untrackedPointer }

/-- Witness 4: dereference root `(*pp)->f = v` on an untracked `struct T **pp`. -/
def derefScalarStore : PrefixStore :=
  { declarationsRead := true
    prefixKind := .dereference
    declaredRoot := .recordDoublePtr 1 false
    castTarget := none
    base := 4
    innerSlot := 40
    pointeeComplete := true
    pointeeNonUnion := true
    place := 41
    member := scalarMember
    value := .scalarCustodyFree }

/-- Witness 5: union cast `((union U *)p)->f = v` refuses. -/
def unionCastStore : PrefixStore :=
  { voidCastScalarStore with
    castTarget := some ⟨2, true, false, true, true, true⟩ }

/-- Witness 6: mismatched struct cast `((struct U *)p)->f = v` refuses. -/
def mismatchedCastStore : PrefixStore :=
  { matchingCastStore with
    castTarget := some (goodCast 2) }

/-- Witness 7: tracked `void *` cast root refuses (name 0 is tracked in `SubObjectStore.owner`). -/
def trackedVoidCastStore : PrefixStore :=
  { voidCastScalarStore with base := 0 }

theorem witness_matching_struct_cast_admitted :
    ∃ s', transfer SubObjectStore.owner matchingCastStore = some s' := ⟨_, rfl⟩

theorem witness_void_cast_scalar_admitted :
    ∃ s', transfer untrackedState voidCastScalarStore = some s' := ⟨_, rfl⟩

theorem witness_void_cast_null_pointer_admitted :
    ∃ s', transfer untrackedState voidCastNullStore = some s' := ⟨_, rfl⟩

theorem witness_dereference_scalar_admitted :
    ∃ s', transfer untrackedState derefScalarStore = some s' := ⟨_, rfl⟩

theorem witness_union_cast_refused :
    transfer untrackedState unionCastStore = none := rfl

theorem witness_mismatched_cast_refused :
    transfer SubObjectStore.owner mismatchedCastStore = none := rfl

theorem witness_tracked_void_cast_refused :
    transfer SubObjectStore.owner trackedVoidCastStore = none := rfl

end QCore.SubObjectStorePrefix
