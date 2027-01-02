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
# Extended pointer-member RHS value shapes in sub-object stores (card W45-SUB-OBJECT-STORE-VALUE-SHAPES)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_sub_object_store.rs`
(`read_pointer_value_shape`, `StoredValue::PointerExpr`, `bases_resolve`,
`stores_no_identity`, `transfer`) and `Parser::sub_object_store_statement` in
`crates/qcore-c-gateway/src/legacy_classify.rs`.

Card W45-SUB-OBJECT-STORES (`QCore.SubObjectStore`) admits pointer-member
stores whose RHS is null, a string literal, a non-formal untracked name, or a
`None`-result borrowed call. This card extends pointer-member RHS admission to
soundly cover:

1. **Non-owning pointer-member reads** (`x->f = y->g`, `x->f = s.g`,
   `x->f = y->a->g`) where every dereferenced base `y` satisfies W43's
   `resolves`, `y` and the member place `y->g` satisfy `storesNoIdentity`
   (no tracked target, not unknown), and any intermediate chain links resolve.
2. **Pointer + scalar offset arithmetic** (`w->op_limit = w->op + len`,
   `w->end = buf + len`) where the base pointer is either a non-owning
   pointer-member read (case 1) or a non-formal, non-array local pointer whose
   binding satisfies `storesNoIdentity`, and the offset is a pure scalar
   expression whose dereferenced bases satisfy W43's `resolves`.

Tracked/owned pointer bases, freed/null bases, formal pointers stored into
caller records, unknown bindings, local stack arrays, non-scalar offsets, and
address-of-local escapes stay strictly fail-closed (`Outcome.refused`).
-/

namespace QCore.SubObjectStoreValueShapes

open QCore.IndirectScalarAccess (State Binding Flags resolves)
open QCore.SubObjectStore (Destination Outcome baseOk storesNoIdentity forget tracked)

/-- Syntactic shape of a pointer-member RHS value. -/
inductive PointerRhsShape where
  /-- Non-owning pointer-member read `y->g` (or `s.g` with `rhsBase = none`). -/
  | memberRead
      (rhsBase : Option Nat)
      (memberPlace : Nat)
      (chainsResolve : Bool)
      (offsetBases : List Nat)
      (offsetPureScalar : Bool)
  /-- Non-formal, non-array local pointer + pure scalar offset `buf + len`. -/
  | localPtrOffset
      (ptrName : Nat)
      (isFormal : Bool)
      (isLocalArray : Bool)
      (offsetBases : List Nat)
      (offsetPureScalar : Bool)
  /-- Address-of local `&local` or local stack array escape: always refused. -/
  | addressOfLocal
  /-- Any other unsupported shape (call arithmetic, non-scalar offset, etc.). -/
  | unsupported
  deriving DecidableEq, Repr

/-- Whether all bases in `bs` satisfy W43's `resolves`. -/
def allBasesResolve (s : State) (bs : List Nat) : Bool :=
  bs.all (resolves s)

/-- The transfer rule for a pointer-member sub-object store with an extended
value shape (`StoredValue::PointerExpr`). -/
def transferValueShape (s : State) (d : Destination) (rhs : PointerRhsShape) : Outcome :=
  if !d.pointerMember || !baseOk s d then
    .refused
  else
    match rhs with
    | .memberRead rhsBase memberPlace chainsResolve offsetBases offsetPureScalar =>
        let baseValid := match rhsBase with
          | none => true
          | some y => resolves s y && storesNoIdentity s y
        if baseValid && storesNoIdentity s memberPlace && chainsResolve &&
           offsetPureScalar && allBasesResolve s offsetBases then
          .admitted (forget s d.place)
        else
          .refused
    | .localPtrOffset ptrName isFormal isLocalArray offsetBases offsetPureScalar =>
        if !isFormal && !isLocalArray && storesNoIdentity s ptrName &&
           offsetPureScalar && allBasesResolve s offsetBases then
          .admitted (forget s d.place)
        else
          .refused
    | .addressOfLocal | .unsupported => .refused

/-! ## Frame preservation and bounded write effect -/

theorem admitted_shape_forgets_only_target (s s' : State) (d : Destination)
    (rhs : PointerRhsShape) (h : transferValueShape s d rhs = .admitted s') :
    d.pointerMember = true ∧ baseOk s d = true ∧ s' = forget s d.place := by
  unfold transferValueShape at h
  by_cases hp : d.pointerMember = true
  · by_cases hb : baseOk s d = true
    · refine ⟨hp, hb, ?_⟩
      simp only [hp, hb, Bool.not_true, Bool.or_self, Bool.false_eq_true, ite_false] at h
      cases rhs with
      | memberRead rhsBase memberPlace chainsResolve offsetBases offsetPureScalar =>
          dsimp only at h
          split at h <;> split at h
          · simp only [Outcome.admitted.injEq] at h; exact h.symm
          · simp at h
          · simp only [Outcome.admitted.injEq] at h; exact h.symm
          · simp at h
      | localPtrOffset ptrName isFormal isLocalArray offsetBases offsetPureScalar =>
          dsimp only at h
          split at h
          · simp only [Outcome.admitted.injEq] at h; exact h.symm
          · simp at h
      | addressOfLocal => simp at h
      | unsupported => simp at h
    · simp [hb] at h
  · simp [hp] at h

/-- Custody neutrality: an admitted value-shape store changes no resource
status, no unresolved-effect marker, no nullability marker, and no rest map. -/
theorem admitted_shape_preserves_resource_frame (s s' : State) (d : Destination)
    (rhs : PointerRhsShape) (h : transferValueShape s d rhs = .admitted s') :
    s'.status = s.status ∧ s'.unresolved = s.unresolved ∧
    s'.nullable = s.nullable ∧ s'.rest = s.rest := by
  rcases admitted_shape_forgets_only_target s s' d rhs h with ⟨_, _, rfl⟩
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- Constraint 5i: an admitted store forgets the target place and leaves every
other place binding untouched. -/
theorem admitted_shape_writes_only_target_place (s s' : State) (d : Destination)
    (rhs : PointerRhsShape) (x : Nat) (h : transferValueShape s d rhs = .admitted s') :
    s'.binding d.place = none ∧ (x ≠ d.place → s'.binding x = s.binding x) := by
  rcases admitted_shape_forgets_only_target s s' d rhs h with ⟨_, _, rfl⟩
  exact ⟨by simp [forget], fun hx => by simp [forget, hx]⟩

/-! ## Fail-closed refusals -/

/-- A tracked/owned base `y` in `x->f = y->g` or `w->limit = y->base + len`
refuses fail-closed. -/
theorem tracked_member_base_refuses (s : State) (d : Destination) (y place site : Nat)
    (b : Binding) (chains : Bool) (ob : List Nat) (pure : Bool)
    (hb : s.binding y = some b) (hmem : site ∈ b.targets) :
    transferValueShape s d (.memberRead (some y) place chains ob pure) = .refused := by
  have hne : b.targets.isEmpty = false := by
    cases ht : b.targets with
    | nil => simp [ht] at hmem
    | cons _ _ => rfl
  simp [transferValueShape, storesNoIdentity, hb, hne]

/-- An unresolved (e.g. freed or null) base `y` in `x->f = y->g` refuses
fail-closed. -/
theorem unresolved_member_base_refuses (s : State) (d : Destination) (y place : Nat)
    (chains : Bool) (ob : List Nat) (pure : Bool)
    (hr : resolves s y = false) :
    transferValueShape s d (.memberRead (some y) place chains ob pure) = .refused := by
  simp [transferValueShape, hr]

/-- An unknown (poisoned) base `y` in `x->f = y->g` refuses fail-closed. -/
theorem unknown_member_base_refuses (s : State) (d : Destination) (y place : Nat)
    (b : Binding) (chains : Bool) (ob : List Nat) (pure : Bool)
    (hb : s.binding y = some b) (hu : b.unknown = true) :
    transferValueShape s d (.memberRead (some y) place chains ob pure) = .refused := by
  simp [transferValueShape, storesNoIdentity, hb, hu]

/-- A tracked/owned member place `y->g` or `s.g` refuses fail-closed. -/
theorem tracked_member_place_refuses (s : State) (d : Destination) (y : Option Nat)
    (place site : Nat) (b : Binding) (chains : Bool) (ob : List Nat) (pure : Bool)
    (hb : s.binding place = some b) (hmem : site ∈ b.targets) :
    transferValueShape s d (.memberRead y place chains ob pure) = .refused := by
  have hne : b.targets.isEmpty = false := by
    cases ht : b.targets with
    | nil => simp [ht] at hmem
    | cons _ _ => rfl
  simp [transferValueShape, storesNoIdentity, hb, hne]

/-- A failing W44 intermediate link chain refuses fail-closed. -/
theorem unresolved_chain_refuses (s : State) (d : Destination) (y : Option Nat)
    (place : Nat) (ob : List Nat) (pure : Bool) :
    transferValueShape s d (.memberRead y place false ob pure) = .refused := by
  simp [transferValueShape]

/-- A tracked/owned local pointer base in `w->end = buf + n` refuses
fail-closed. -/
theorem tracked_local_ptr_offset_refuses (s : State) (d : Destination)
    (buf site : Nat) (b : Binding) (isFormal isLocalArray pure : Bool) (ob : List Nat)
    (hb : s.binding buf = some b) (hmem : site ∈ b.targets) :
    transferValueShape s d (.localPtrOffset buf isFormal isLocalArray ob pure) = .refused := by
  have hne : b.targets.isEmpty = false := by
    cases ht : b.targets with
    | nil => simp [ht] at hmem
    | cons _ _ => rfl
  simp [transferValueShape, storesNoIdentity, hb, hne]

/-- An unknown local pointer base in `w->end = buf + n` refuses fail-closed. -/
theorem unknown_local_ptr_offset_refuses (s : State) (d : Destination)
    (buf : Nat) (b : Binding) (isFormal isLocalArray pure : Bool) (ob : List Nat)
    (hb : s.binding buf = some b) (hu : b.unknown = true) :
    transferValueShape s d (.localPtrOffset buf isFormal isLocalArray ob pure) = .refused := by
  simp [transferValueShape, storesNoIdentity, hb, hu]

/-- A formal pointer base in `w->end = buf + n` refuses fail-closed. -/
theorem formal_ptr_offset_refuses (s : State) (d : Destination)
    (buf : Nat) (isLocalArray pure : Bool) (ob : List Nat) :
    transferValueShape s d (.localPtrOffset buf true isLocalArray ob pure) = .refused := by
  simp [transferValueShape]

/-- A local stack array base in `w->end = local_buf + n` refuses fail-closed. -/
theorem local_array_offset_refuses (s : State) (d : Destination)
    (buf : Nat) (isFormal pure : Bool) (ob : List Nat) :
    transferValueShape s d (.localPtrOffset buf isFormal true ob pure) = .refused := by
  simp [transferValueShape]

/-- A non-pure scalar offset refuses fail-closed. -/
theorem impure_offset_refuses (s : State) (d : Destination)
    (buf : Nat) (isFormal isLocalArray : Bool) (ob : List Nat) :
    transferValueShape s d (.localPtrOffset buf isFormal isLocalArray ob false) = .refused := by
  simp [transferValueShape]

/-- An unresolved base in the scalar offset (e.g. freed `z` in `w->base + z->len`)
refuses fail-closed. -/
theorem unresolved_offset_base_refuses (s : State) (d : Destination)
    (y : Option Nat) (place z : Nat) (chains pure : Bool) (ob : List Nat)
    (hmem : z ∈ ob) (hr : resolves s z = false) :
    transferValueShape s d (.memberRead y place chains ob pure) = .refused := by
  have hall : allBasesResolve s ob = false := by
    unfold allBasesResolve
    rw [List.all_eq_false]
    exact ⟨z, hmem, by simp [hr]⟩
  simp [transferValueShape, hall]

/-- Address-of local `&local` refuses fail-closed. -/
theorem address_of_local_refuses (s : State) (d : Destination) :
    transferValueShape s d .addressOfLocal = .refused := by
  simp [transferValueShape]

/-- A tracked destination base refuses fail-closed. -/
theorem tracked_destination_base_refuses (s : State) (d : Destination)
    (rhs : PointerRhsShape) (b : Nat) (hb : d.base = some b)
    (ht : tracked s b = true) :
    transferValueShape s d rhs = .refused := by
  by_cases hp : d.pointerMember = true
  · simp [transferValueShape, baseOk, hb, hp, ht]
  · simp [transferValueShape, hp]

/-! ## Non-vacuity witnesses -/

/-- State where name 10 holds live owned site 7, name 11 holds released site 8,
and all other names (formals `x=1`, `y=2`, untracked local `buf=4`) are unbound. -/
private def sampleState : State :=
  { binding := fun n =>
      if n = 10 then some ⟨[7], false, false, .identity⟩
      else if n = 11 then some ⟨[8], false, false, .identity⟩
      else none
    status := fun site =>
      if site = 7 then some ⟨true, false, false⟩
      else if site = 8 then some ⟨false, true, false⟩
      else none
    nullable := fun _ => false
    unresolved := fun _ => false
    rest := ⟨0, 0, 0⟩ }

private def destX : Destination := ⟨some 1, 100, true⟩

theorem witness_pointer_member_read_admitted :
    transferValueShape sampleState destX (.memberRead (some 2) 200 true [] true) =
      .admitted (forget sampleState 100) := rfl

theorem witness_pointer_member_offset_admitted :
    transferValueShape sampleState destX (.memberRead (some 1) 101 true [1] true) =
      .admitted (forget sampleState 100) := rfl

theorem witness_local_ptr_offset_admitted :
    transferValueShape sampleState destX (.localPtrOffset 4 false false [] true) =
      .admitted (forget sampleState 100) := rfl

theorem witness_tracked_ptr_offset_refused :
    transferValueShape sampleState destX (.localPtrOffset 10 false false [] true) = .refused := rfl

theorem witness_freed_member_base_refused :
    transferValueShape sampleState destX (.memberRead (some 11) 200 true [] true) = .refused := rfl

theorem witness_formal_ptr_offset_refused :
    transferValueShape sampleState destX (.localPtrOffset 4 true false [] true) = .refused := rfl

theorem witness_address_of_local_refused :
    transferValueShape sampleState destX .addressOfLocal = .refused := rfl

end QCore.SubObjectStoreValueShapes
