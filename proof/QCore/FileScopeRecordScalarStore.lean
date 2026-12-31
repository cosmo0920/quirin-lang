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
# File-scope and static record scalar stores (card K6-FILE-SCOPE-RECORD-SCALAR-STORE)

The abstract rule implemented by
`crates/qcore-c-gateway/src/file_scope_record_scalar_store.rs` (`decide`,
`record_storage`) and its hook in `typed_access_path::Reader::path`, lifting
rule 12j's automatic-storage boundary for scalar stores under rule 11h (3)-(4).

A scalar store into a member (or scalar array-member element, e.g. `G.field = 0`
or `G.v[0] = 0`) of a file-scope or block-scope `static` record object is
admitted with no root base/chain obligation and no frame change (while keeping
every obligation carried by index and RHS expressions) when:

* the first step is `.`, every step is `.` or `[]`, and no pointer hop occurs
  (`noHopMemberPath = true`, so every `[]` is an `ArrayToPointerDecay` of an
  array member, never a pointer dereference);
* the root has static storage duration (`fileScope` or `blockStatic`);
* the access is a scalar store (`scalarStore`, never a pointer store,
  address-of, aggregate store, or read);
* neither the root nor any member step is a `union`;
* neither the root, nor any intermediate sub-object, nor the destination is
  `volatile` or `_Atomic`;
* the stored RHS value carries no tracked identity (`custodyFreeValue = true`:
  no tracked pointer, no tracked descriptor, no uncontracted call, and no cast
  hiding a pointer or place).

## What this is not

A model of the decision, the lowered access's resource-frame preservation, and
the non-escape of tracked identities. That C11 6.2.4p3 static-duration record
objects exist for the whole program without pointer indirection and the faithful
Clang extraction of declaration ids, storage classes, member steps, qualifiers,
and RHS scalar classification are premises (trust boundary 28), not proved.
-/

namespace QCore.FileScopeRecordScalarStore

/-! ## The decision -/

inductive RecordStorage where
  | fileScope
  | blockStatic
  | automatic
  | otherSpecified
  deriving DecidableEq, Repr

inductive StoreAccess where
  | scalarStore
  | scalarRead
  | other
  deriving DecidableEq, Repr

inductive Decision where
  | admit
  | shape
  | storage
  | access
  | union
  | qualifier
  | identity
  deriving DecidableEq, Repr

/-- `file_scope_record_scalar_store::decide`. -/
def decide (noHopMemberPath : Bool) (s : RecordStorage) (a : StoreAccess)
    (noUnion noVolatileOrAtomic custodyFreeValue : Bool) : Decision :=
  if !noHopMemberPath then .shape
  else if !(s == .fileScope || s == .blockStatic) then .storage
  else if a != .scalarStore then .access
  else if !noUnion then .union
  else if !noVolatileOrAtomic then .qualifier
  else if !custodyFreeValue then .identity
  else .admit

theorem admitted_iff_custody_free_static_record_scalar_store
    (m : Bool) (s : RecordStorage) (a : StoreAccess) (u q c : Bool) :
    decide m s a u q c = .admit ↔
      m = true ∧ (s = .fileScope ∨ s = .blockStatic) ∧ a = .scalarStore ∧
      u = true ∧ q = true ∧ c = true := by
  cases m <;> cases s <;> cases a <;> cases u <;> cases q <;> cases c <;> simp [decide]

/-- A pointer hop (`->`, `*`, or pointer `[]`) keeps the refusal. -/
theorem a_pointer_hop_is_refused
    (s : RecordStorage) (a : StoreAccess) (u q c : Bool) :
    decide false s a u q c = .shape := by
  simp [decide]

/-- Non-static storage (`automatic` or `otherSpecified`) is not admitted by
this rule. -/
theorem non_static_storage_is_refused
    (s : RecordStorage) (h : s = .automatic ∨ s = .otherSpecified)
    (a : StoreAccess) (u q c : Bool) :
    decide true s a u q c = .storage := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- A pointer-member store, address-of, or aggregate store is strictly refused. -/
theorem a_pointer_or_aggregate_store_is_refused
    (s : RecordStorage) (h : s = .fileScope ∨ s = .blockStatic) (u q c : Bool) :
    decide true s .other u q c = .access := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- A scalar read is not admitted by this store-only rule. -/
theorem a_scalar_read_is_refused
    (s : RecordStorage) (h : s = .fileScope ∨ s = .blockStatic) (u q c : Bool) :
    decide true s .scalarRead u q c = .access := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- A union root or union member step is strictly refused. -/
theorem a_union_member_store_is_refused
    (s : RecordStorage) (h : s = .fileScope ∨ s = .blockStatic) (q c : Bool) :
    decide true s .scalarStore false q c = .union := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- A `volatile` or `_Atomic` root, intermediate, or destination is strictly refused. -/
theorem a_volatile_or_atomic_store_is_refused
    (s : RecordStorage) (h : s = .fileScope ∨ s = .blockStatic) (c : Bool) :
    decide true s .scalarStore true false c = .qualifier := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- Storing a tracked pointer, descriptor, or other identity-bearing value into
static storage is strictly refused (rule 11h (4)). -/
theorem a_tracked_identity_or_descriptor_store_is_refused
    (s : RecordStorage) (h : s = .fileScope ∨ s = .blockStatic) :
    decide true s .scalarStore true true false = .identity := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-! ## Resource-frame preservation and non-escape of tracked identities -/

/-- A binding of a pointer or descriptor place in the custody projection. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  deriving DecidableEq, Repr

/-- Resource state: pointer/descriptor bindings and the set of identities
escaped to static storage. -/
structure ResourceFrame where
  bindings : Nat → Option Binding
  escapedStatic : List Nat

/-- An RHS value classification: either custody-free scalar data, or carrying a
tracked identity / descriptor `id`. -/
inductive RhsValue where
  | custodyFreeScalar
  | trackedIdentity (id : Nat)
  | trackedDescriptor (id : Nat)
  deriving DecidableEq, Repr

def RhsValue.isCustodyFree : RhsValue → Bool
  | .custodyFreeScalar => true
  | .trackedIdentity _ => false
  | .trackedDescriptor _ => false

/-- The lowered access of an admitted store `G.f = rhs` or `G.v[i] = rhs`:
no root base or chain obligation is added for `G`, while all obligations from
index and RHS subexpressions are preserved, and no identity escapes. -/
structure Lowered where
  subexprBases : List Nat
  subexprChains : List Nat
  rootBases : List Nat
  rootChains : List Nat
  escapes : List Nat
  deriving DecidableEq, Repr

def lower (subexprBases subexprChains : List Nat) : Lowered :=
  { subexprBases := subexprBases
  , subexprChains := subexprChains
  , rootBases := []
  , rootChains := []
  , escapes := [] }

/-- Executing an admitted custody-free scalar store into a static/file-scope
record member preserves the entire resource frame. -/
def step (m : Bool) (s : RecordStorage) (a : StoreAccess)
    (u q : Bool) (v : RhsValue) (subexprBases subexprChains : List Nat)
    (fr : ResourceFrame) : Option (Lowered × ResourceFrame) :=
  if decide m s a u q v.isCustodyFree == .admit then
    some (lower subexprBases subexprChains, fr)
  else
    none

/-- An admitted store preserves every binding and adds no escaped static
identity. -/
theorem admitted_store_preserves_resource_frame
    (m : Bool) (s : RecordStorage) (a : StoreAccess) (u q : Bool)
    (v : RhsValue) (sb sc : List Nat) (fr fr' : ResourceFrame) (l : Lowered)
    (h : step m s a u q v sb sc fr = some (l, fr')) :
    fr' = fr ∧ l.rootBases = [] ∧ l.rootChains = [] ∧ l.escapes = [] := by
  unfold step at h
  split at h
  · injection h with hpair
    cases hpair
    simp [lower]
  · cases h

/-- A tracked pointer or descriptor value can never pass `step` and therefore
never escapes into static storage through this rule. -/
theorem tracked_identity_never_escapes
    (m : Bool) (s : RecordStorage) (a : StoreAccess) (u q : Bool)
    (id : Nat) (sb sc : List Nat) (fr : ResourceFrame) :
    step m s a u q (.trackedIdentity id) sb sc fr = none ∧
    step m s a u q (.trackedDescriptor id) sb sc fr = none := by
  constructor <;> (
    unfold step
    have hd : decide m s a u q false ≠ .admit := by
      cases m <;> cases s <;> cases a <;> cases u <;> cases q <;> decide
    simp [RhsValue.isCustodyFree, hd]
  )

/-- Index and RHS subexpression obligations are preserved verbatim. -/
theorem subexpression_obligations_preserved (sb sc : List Nat) :
    (lower sb sc).subexprBases = sb ∧ (lower sb sc).subexprChains = sc := by
  simp [lower]

end QCore.FileScopeRecordScalarStore
