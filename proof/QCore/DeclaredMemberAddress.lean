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

import QCore.DeclaredMemberWrite

/-!
# Declared members written without being named

Card **UNREAD-MEMBER-SPELLINGS** (gateway rules 10e and 38c amended). The Rust
is `crates/qcore-c-gateway/src/declared_member_write.rs` (`AddressUse`,
`address_escapes`) and `aggregate_value.rs` (`store_reaches`), read by
`legacy_declared_member_address.rs` for the counted-user pass and by the
cell-write floor.

* `Use` is what becomes of the address of a declared member. An address
  `escapes` when a store the pass does not see may go through it.
* **What does not escape is accounted for** (`an_admitted_address_is_read`): it
  is dereferenced where it stands, or handed to a declared position.
* **An escaping address holds no clause** (`an_escaping_address_is_never_held`),
  wherever in the body it is taken: the store may follow anywhere, so the count
  at every exit is unknown. The pass before this card skipped the address and
  held a clause the body breaks (`the_skipped_address_held_a_clause`).
* `Ty` is a type as a store of its whole value sees it, and `written` the
  members that store overwrites. **A store that is let pass overwrites no
  declared member** (`an_admitted_store_writes_no_declared_member`), at any
  depth, and an unread type is never let pass (`an_unread_type_is_refused`).
* **Vectors.** `address` and `store`, shared with Rust
  (`tests/vectors/declared_member_address.vectors.json`).

## What this is not

A model of the decision. That Clang's declarations are the record's members,
that the walk finds every address of a member in
Clang's tree, and that a callee at a declared position keeps the protocol
(UC-FRAME, P-CELL-PROTOCOL-DECLARED), are review premises (trust boundary 28).
-/

namespace QCore.DeclaredMemberAddress

open QCore.CountedUsers

/-- Rust `declared_member_write::AddressUse`. -/
inductive Use where
  | dereferenced
  | element
  | declaredActual
  | kept
  deriving DecidableEq, Repr

/-- Rust `declared_member_write::address_escapes`; `elements` says the write
reader follows a subscript, an arrow and arithmetic on the address. -/
def escapes (used : Use) (elements : Bool) : Bool :=
  match used with
  | .dereferenced => false
  | .declaredActual => false
  | .element => !elements
  | .kept => true

theorem an_admitted_address_is_read (used : Use) (elements : Bool)
    (h : escapes used elements = false) :
    used = .dereferenced ∨ used = .declaredActual ∨ (used = .element ∧ elements = true) := by
  cases used <;> cases elements <;> simp_all [escapes]

theorem a_kept_address_escapes (elements : Bool) : escapes .kept elements = true := rfl

/-- What the pass appends to every path of a body that takes these addresses. -/
def unseen (uses : List Use) (elements : Bool) : List UOp :=
  if uses.any (escapes · elements) then [.opaque] else []

theorem an_escaping_address_is_opaque (uses : List Use) (elements : Bool) (used : Use)
    (taken : used ∈ uses) (h : escapes used elements = true) :
    unseen uses elements = [.opaque] := by
  have any : uses.any (escapes · elements) = true := List.any_eq_true.mpr ⟨used, taken, h⟩
  simp [unseen, any]

/-- One escaping address keeps every clause from being held. -/
theorem an_escaping_address_is_never_held (uses : List Use) (elements : Bool) (used : Use)
    (taken : used ∈ uses) (h : escapes used elements = true) (ret d : Int)
    (operations : List UOp) (paths : List Path) :
    clauseVerdict ret d (⟨operations ++ unseen uses elements, ret⟩ :: paths) ≠ .held := by
  rw [an_escaping_address_is_opaque uses elements used taken h]
  exact an_opaque_call_is_never_held ret d operations [] paths

/-- `int *u = &t->users; *u = 5; return 0;`: with the address skipped the path
restored the count. -/
theorem the_skipped_address_held_a_clause :
    clauseVerdict 0 0 [⟨[], 0⟩] = .held ∧
      clauseVerdict 0 0 [⟨unseen [.kept] false, 0⟩] ≠ .held := by
  decide

/-- A type, as a store of a whole value of it sees it: a record is the list of
its members. A pointer is a scalar, whatever it points to. -/
inductive Ty where
  | scalar
  | unread
  | array (element : Ty)
  | done
  | member (name : String) (type rest : Ty)
  deriving DecidableEq, Repr

/-- The members a store of a whole value overwrites, embedded ones included. -/
def written : Ty → List String
  | .scalar => []
  | .unread => []
  | .array element => written element
  | .done => []
  | .member name type rest => name :: (written type ++ written rest)

/-- Whether every part of the type was read. -/
def read : Ty → Bool
  | .scalar => true
  | .unread => false
  | .array element => read element
  | .done => true
  | .member _ type rest => read type && read rest

/-- Rust `AggregateFacts::store_reaches`. -/
def storeReaches (declared : String → Bool) : Ty → Bool
  | .scalar => false
  | .unread => true
  | .array element => storeReaches declared element
  | .done => false
  | .member name type rest =>
      declared name || storeReaches declared type || storeReaches declared rest

theorem an_unread_type_is_refused (declared : String → Bool) (type : Ty)
    (h : read type = false) : storeReaches declared type = true := by
  induction type with
  | scalar => simp [read] at h
  | unread => rfl
  | array element ih => exact ih h
  | done => simp [read] at h
  | member name type rest first second =>
      simp only [read, Bool.and_eq_false_iff] at h
      rcases h with h | h
      · simp [storeReaches, first h]
      · simp [storeReaches, second h]

theorem an_admitted_store_writes_no_declared_member (declared : String → Bool) (type : Ty)
    (h : storeReaches declared type = false) (name : String) (written_ : name ∈ written type) :
    declared name = false := by
  induction type with
  | scalar => simp [written] at written_
  | unread => simp [written] at written_
  | array element ih => exact ih h written_
  | done => simp [written] at written_
  | member own type rest first second =>
      simp only [storeReaches, Bool.or_eq_false_iff] at h
      simp only [written, List.mem_cons, List.mem_append] at written_
      rcases written_ with rfl | inside | after
      · exact h.1.1
      · exact first h.1.2 inside
      · exact second h.2 after

/-- The records of the shared vectors. -/
inductive Shape where
  | scalar
  | other
  | direct
  | embedded
  | embeddedArray
  | embeddedOther
  deriving DecidableEq, Repr

def Shape.type : Shape → Ty
  | .scalar => .scalar
  | .other => .member "left" .scalar (.member "n" .scalar .done)
  | .direct => .member "n" .scalar (.member "users" .scalar .done)
  | .embedded => .member "n" .scalar (.member "t" (.member "users" .scalar .done) .done)
  | .embeddedArray => .member "t" (.array (.member "users" .scalar .done)) .done
  | .embeddedOther => .member "n" .scalar (.member "t" (.member "off" .scalar .done) .done)

/-- The table `store`: a store of a whole value, `users` the declared name. -/
def storeOf (shape : Shape) : Bool :=
  storeReaches (· == "users") shape.type

end QCore.DeclaredMemberAddress
