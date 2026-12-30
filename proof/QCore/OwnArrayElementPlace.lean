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
# Own block-scope record-array element places (card K7-OWN-ARRAY-ELEMENT-PLACES)

The abstract rule implemented by
`crates/qcore-c-gateway/src/own_array_element_place.rs` (`decide`,
`array_storage`, `array_is_address_taken`) and its hook in
`typed_access_path::Reader::path`.

A read-only scalar member access `arr[idx].f1...fk` on a function's own
block-scope (automatic or `static`) array of non-union records is admitted with
no base or chain obligation on `arr` (while keeping every obligation carried by
`idx`) when:

* the first step is `[]` via `ArrayToPointerDecay` (no pointer hop) and every
  subsequent step is a `.` member selection (at least one);
* the root is a block-scope `VarDecl` of this function with automatic or
  `static` storage duration and no thread-local specifier (never a parameter,
  `extern`, `register`, thread-local, or file-scope object);
* the access is a read of a non-pointer scalar member (never a store, pointer
  read, address-of, or aggregate);
* no union element or union member step appears on the path;
* neither the array nor the accessed field is `volatile` or `_Atomic`;
* the array's address is never taken or decayed outside direct subscripting and
  unevaluated `sizeof`/`_Alignof` queries.

## What this is not

A model of the decision and of the lowered access's transfer. That C11 6.3.2.1p3
array-to-pointer decay of an own block-scope array reads no pointer from memory
and the faithful Clang extraction of declaration ids, storage classes, member
steps, qualifiers, and references are premises (trust boundary 28), not proved.
-/

namespace QCore.OwnArrayElementPlace

/-! ## The decision -/

inductive ArrayStorage where
  | automatic
  | blockStatic
  | parameter
  | otherSpecified
  | outside
  deriving DecidableEq, Repr

inductive ElementAccess where
  | scalarRead
  | scalarStore
  | other
  deriving DecidableEq, Repr

inductive Decision where
  | admit
  | shape
  | storage
  | access
  | union
  | qualifier
  | addressTaken
  deriving DecidableEq, Repr

/-- `own_array_element_place::decide`. -/
def decide (noHopDotMember : Bool) (s : ArrayStorage) (a : ElementAccess)
    (noUnion noVolatileOrAtomic notAddressTaken : Bool) : Decision :=
  if !noHopDotMember then .shape
  else if !(s == .automatic || s == .blockStatic) then .storage
  else if a != .scalarRead then .access
  else if !noUnion then .union
  else if !noVolatileOrAtomic then .qualifier
  else if !notAddressTaken then .addressTaken
  else .admit

/-- The decision vectors, spelled as `own_array_element_place::DECISION_VECTORS`. -/
def decisionVectors :
    List (Bool × ArrayStorage × ElementAccess × Bool × Bool × Bool × Decision) :=
  [ (true, .automatic, .scalarRead, true, true, true, .admit)
  , (true, .blockStatic, .scalarRead, true, true, true, .admit)
  , (false, .blockStatic, .scalarRead, true, true, true, .shape)
  , (true, .parameter, .scalarRead, true, true, true, .storage)
  , (true, .otherSpecified, .scalarRead, true, true, true, .storage)
  , (true, .outside, .scalarRead, true, true, true, .storage)
  , (true, .blockStatic, .scalarStore, true, true, true, .access)
  , (true, .automatic, .scalarStore, true, true, true, .access)
  , (true, .blockStatic, .other, true, true, true, .access)
  , (true, .automatic, .other, true, true, true, .access)
  , (true, .blockStatic, .scalarRead, false, true, true, .union)
  , (true, .automatic, .scalarRead, false, true, true, .union)
  , (true, .blockStatic, .scalarRead, true, false, true, .qualifier)
  , (true, .automatic, .scalarRead, true, false, true, .qualifier)
  , (true, .blockStatic, .scalarRead, true, true, false, .addressTaken)
  , (true, .automatic, .scalarRead, true, true, false, .addressTaken) ]

theorem decision_vectors_hold :
    decisionVectors.all
      (fun (m, s, a, u, q, n, r) => decide m s a u q n == r) = true := by
  decide

theorem admitted_iff_own_block_scope_read_only_scalar_struct_unaddressed
    (m : Bool) (s : ArrayStorage) (a : ElementAccess) (u q n : Bool) :
    decide m s a u q n = .admit ↔
      m = true ∧ (s = .automatic ∨ s = .blockStatic) ∧ a = .scalarRead ∧
      u = true ∧ q = true ∧ n = true := by
  cases m <;> cases s <;> cases a <;> cases u <;> cases q <;> cases n <;> simp [decide]

/-- A pointer hop or non-`.` member shape keeps the refusal. -/
theorem a_hop_or_non_member_shape_is_refused
    (s : ArrayStorage) (a : ElementAccess) (u q n : Bool) :
    decide false s a u q n = .shape := by
  simp [decide]

/-- A parameter, `extern`/`register`/thread-local, or file-scope root is never
admitted by this rule. -/
theorem storage_outside_own_block_scope_is_refused
    (s : ArrayStorage) (h : s = .parameter ∨ s = .otherSpecified ∨ s = .outside)
    (a : ElementAccess) (u q n : Bool) :
    decide true s a u q n = .storage := by
  rcases h with h | h | h <;> subst h <;> simp [decide]

/-- Any scalar store into an own record-array element is refused by this rule. -/
theorem a_store_is_refused
    (s : ArrayStorage) (h : s = .automatic ∨ s = .blockStatic) (u q n : Bool) :
    decide true s .scalarStore u q n = .access := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- Any pointer read, pointer store, address-of, or aggregate access is refused. -/
theorem a_non_scalar_access_is_refused
    (s : ArrayStorage) (h : s = .automatic ∨ s = .blockStatic) (u q n : Bool) :
    decide true s .other u q n = .access := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- A union element or union member step is strictly refused. -/
theorem a_union_element_is_refused
    (s : ArrayStorage) (h : s = .automatic ∨ s = .blockStatic) (q n : Bool) :
    decide true s .scalarRead false q n = .union := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- A `volatile` or `_Atomic` array or field is strictly refused. -/
theorem a_volatile_or_atomic_element_is_refused
    (s : ArrayStorage) (h : s = .automatic ∨ s = .blockStatic) (n : Bool) :
    decide true s .scalarRead true false n = .qualifier := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-- An address-taken or decayed array is strictly refused. -/
theorem an_address_taken_array_is_refused
    (s : ArrayStorage) (h : s = .automatic ∨ s = .blockStatic) :
    decide true s .scalarRead true true false = .addressTaken := by
  rcases h with h | h <;> subst h <;> simp [decide]

/-! ## The lowered access and index obligations -/

/-- A binding of a pointer place in the custody projection. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  deriving DecidableEq, Repr

abbrev State := Nat → Option Binding

/-- The lowered access of an admitted read `arr[idx].field`: no base or chain
obligation is added for `arr`, while all obligations from `idx` are retained. -/
structure Lowered where
  indexBases : List Nat
  indexChains : List Nat
  rootBases : List Nat
  rootChains : List Nat
  deriving DecidableEq, Repr

def lower (indexBases indexChains : List Nat) : Lowered :=
  { indexBases := indexBases
  , indexChains := indexChains
  , rootBases := []
  , rootChains := [] }

/-- Reading an admitted scalar element changes no pointer binding. -/
def transfer (_l : Lowered) (st : State) : State := st

theorem an_admitted_read_has_no_root_obligation (ib ic : List Nat) :
    (lower ib ic).rootBases = [] ∧ (lower ib ic).rootChains = [] := by
  simp [lower]

theorem index_obligations_are_preserved (ib ic : List Nat) :
    (lower ib ic).indexBases = ib ∧ (lower ib ic).indexChains = ic := by
  simp [lower]

theorem an_admitted_read_changes_no_binding (ib ic : List Nat) (st : State) :
    transfer (lower ib ic) st = st := by
  rfl

/-- The hook intercepts only `automatic` and `blockStatic` declarations;
file-scope (`outside`), parameter (`parameter`), and `otherSpecified` routes
retain their existing result `old`. -/
def hook (s : ArrayStorage) (old : Option Bool) (m : Bool) (a : ElementAccess)
    (u q n : Bool) : Option Bool :=
  match s with
  | .automatic | .blockStatic =>
      if decide m s a u q n == .admit then some true else none
  | .parameter | .otherSpecified | .outside => old

theorem file_scope_and_parameter_routes_are_untouched
    (s : ArrayStorage) (h : s = .parameter ∨ s = .otherSpecified ∨ s = .outside)
    (old : Option Bool) (m : Bool) (a : ElementAccess) (u q n : Bool) :
    hook s old m a u q n = old := by
  rcases h with h | h | h <;> subst h <;> rfl

theorem refused_own_block_scope_array_fails_closed
    (s : ArrayStorage) (h : s = .automatic ∨ s = .blockStatic)
    (old : Option Bool) (m : Bool) (a : ElementAccess) (u q n : Bool)
    (href : decide m s a u q n ≠ .admit) :
    hook s old m a u q n = none := by
  rcases h with h | h <;> subst h <;> simp [hook, href]

end QCore.OwnArrayElementPlace
