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

import QCore.CountedUsers
import QCore.DescriptorCellProtocol

/-!
# Writes of a declared member, whatever spells their base

Card **PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE** (gateway rules 10e and
38c amended). The Rust is `crates/qcore-c-gateway/src/declared_member_write.rs`
(`member_write`, `reading`, `unread`), read by the counted-user pass
(`legacy_counted_users.rs`) and by the cell-write floor
(`legacy_cell_write_floor.rs`).

* `Place` is the C expression a declared member is written through, and
  `denote` the object it designates in an environment that interprets every
  operator arbitrarily. `baseName` is the one name it resolves to.
* **A resolved base is that name's object** (`a_resolved_base_is_its_name`) and
  parentheses change neither the object nor the reading
  (`parentheses_change_no_object`, `parentheses_change_no_reading`).
* **A write is never skipped** (`a_write_is_never_neutral`): through no one
  name it leaves the count unknown (`an_unresolved_write_is_undecided`) and
  holds no clause on that path (`an_unresolved_write_is_never_held`). The
  reader before this card read a literal name only and skipped the rest, which
  held a clause the body breaks (`the_literal_reader_held_a_broken_clause`).
* **Cells.** A write of a protocol member is refused unless it is a whole
  statement with a recorded rule 38c step (`an_unrecorded_write_is_refused`,
  `a_nested_write_is_refused`). A live-looking store through a name that holds
  no known object is refused as over a record met first
  (`a_live_store_to_an_unknown_record_refuses`).
* **Vectors.** `write` and `cell`, shared with Rust
  (`tests/vectors/declared_member_write.vectors.json`).

## What this is not

A model of the decision, not a refinement theorem for the token reader. That
the reader finds the place an operator writes, and that Clang's types name the
record, are review premises (trust boundary 28), held by the vectors and by
`crates/qcore-c-gateway/tests/declared_member_write.rs`. A store of a whole
record and a write through a pointer to the member are not modeled.
-/

namespace QCore.DeclaredMemberWrite

open QCore.CountedUsers

/-- The expression a declared member is written through. -/
inductive Place where
  | name (n : String)
  | paren (inner : Place)
  | deref (inner : Place)
  | address (inner : Place)
  | element (inner : Place)
  | member (inner : Place) (field : String)
  | cast (inner : Place)
  | conditional (first second : Place)
  | call (argument : Place)
  deriving Repr

/-- An interpretation of every operator over object identities. -/
structure Env where
  name : String → Nat
  deref : Nat → Nat
  address : Nat → Nat
  element : Nat → Nat
  member : Nat → String → Nat
  cast : Nat → Nat
  conditional : Nat → Nat → Nat
  call : Nat → Nat

/-- The object a place designates. Parentheses are the identity (C11
6.5.1p5). -/
def denote (env : Env) : Place → Nat
  | .name n => env.name n
  | .paren inner => denote env inner
  | .deref inner => env.deref (denote env inner)
  | .address inner => env.address (denote env inner)
  | .element inner => env.element (denote env inner)
  | .member inner field => env.member (denote env inner) field
  | .cast inner => env.cast (denote env inner)
  | .conditional first second => env.conditional (denote env first) (denote env second)
  | .call argument => env.call (denote env argument)

/-- The one name a base resolves to. -/
def baseName : Place → Option String
  | .name n => some n
  | .paren inner => baseName inner
  | _ => none

theorem parentheses_change_no_object (env : Env) (place : Place) :
    denote env (.paren place) = denote env place := rfl

theorem a_resolved_base_is_its_name (env : Env) (place : Place) (n : String)
    (h : baseName place = some n) : denote env place = env.name n := by
  induction place with
  | name m => simp [baseName] at h; simp [denote, h]
  | paren inner ih => exact ih h
  | _ => simp [baseName] at h

/-- The operator of a write. -/
inductive Operator where
  | increment
  | decrement
  | assignment
  deriving DecidableEq, Repr

/-- Rust `declared_member_write::Reading`. -/
inductive Reading where
  | added
  | dropped
  | undecided
  deriving DecidableEq, Repr

/-- Rust `declared_member_write::reading`, for the tracked name. -/
def reading (tracked : String) (place : Place) (operator : Operator) : Reading :=
  if baseName place = some tracked then
    match operator with
    | .increment => .added
    | .decrement => .dropped
    | .assignment => .undecided
  else .undecided

/-- The operation the counted-user pass applies. -/
def operation : Reading → UOp
  | .added => .add
  | .dropped => .drop
  | .undecided => .opaque

theorem parentheses_change_no_reading (tracked : String) (place : Place) (operator : Operator) :
    reading tracked (.paren place) operator = reading tracked place operator := rfl

/-- A step is attributed only to the tracked name's own object. -/
theorem an_attributed_step_is_of_the_tracked_object (env : Env) (tracked : String)
    (place : Place) (operator : Operator)
    (h : reading tracked place operator ≠ .undecided) :
    denote env place = env.name tracked := by
  by_cases named : baseName place = some tracked
  · exact a_resolved_base_is_its_name env place tracked named
  · simp [reading, named] at h

theorem a_write_is_never_neutral (tracked : String) (place : Place) (operator : Operator) :
    operation (reading tracked place operator) ≠ .neutral := by
  cases reading tracked place operator <;> simp [operation]

theorem an_unresolved_write_is_undecided (tracked : String) (place : Place)
    (operator : Operator) (h : baseName place = none) :
    operation (reading tracked place operator) = .opaque := by
  simp [reading, h, operation]

/-- An unresolved write on a path that returns the clause's value keeps the
clause from being held, whatever stands around it. -/
theorem an_unresolved_write_is_never_held (tracked : String) (place : Place)
    (operator : Operator) (h : baseName place = none) (ret d : Int)
    (first second : List UOp) (paths : List Path) :
    clauseVerdict ret d
      (⟨first ++ operation (reading tracked place operator) :: second, ret⟩ :: paths)
        ≠ .held := by
  rw [an_unresolved_write_is_undecided tracked place operator h]
  exact an_opaque_call_is_never_held ret d first second paths

/-- An assignment sets the count to a value the pass does not know. -/
theorem an_assignment_is_never_held (tracked : String) (place : Place) (ret d : Int)
    (first second : List UOp) (paths : List Path) :
    clauseVerdict ret d
      (⟨first ++ operation (reading tracked place .assignment) :: second, ret⟩ :: paths)
        ≠ .held := by
  have h : operation (reading tracked place .assignment) = .opaque := by
    unfold reading
    split <;> rfl
  rw [h]
  exact an_opaque_call_is_never_held ret d first second paths

/-- The reader before this card: a literal name, anything else skipped. -/
def literalOperation (tracked : String) (place : Place) (operator : Operator) : UOp :=
  match place with
  | .name _ => operation (reading tracked place operator)
  | _ => .neutral

/-- `(t)->users++` on a path that must restore the count: the old reader held
the clause, the new one refutes it. -/
theorem the_literal_reader_held_a_broken_clause :
    clauseVerdict 0 0 [⟨[literalOperation "t" (.paren (.name "t")) .increment], 0⟩] = .held ∧
      clauseVerdict 0 0 [⟨[operation (reading "t" (.paren (.name "t")) .increment)], 0⟩]
        = .refuted := by
  decide

/-- The bases of the shared vectors. -/
inductive Base where
  | plain
  | groupedName
  | twiceGroupedName
  | groupedPlace
  | groupedBoth
  | cast
  | dereferenced
  | conditional
  | address
  | starDot
  | element
  | object
  | chain
  | groupedChain
  | call
  | groupedCallee
  deriving DecidableEq, Repr

/-- The place a spelling names. `s.users` and `(*t).users` reach the member
through `.`: their base is an object, never a pointer name. -/
def Base.place : Base → Place
  | .plain => .name "t"
  | .groupedName => .paren (.name "t")
  | .twiceGroupedName => .paren (.paren (.name "t"))
  | .groupedPlace => .name "t"
  | .groupedBoth => .paren (.name "t")
  | .cast => .paren (.cast (.name "t"))
  | .dereferenced => .paren (.deref (.name "pp"))
  | .conditional => .paren (.conditional (.name "a") (.name "b"))
  | .address => .paren (.address (.name "s"))
  | .starDot => .address (.paren (.deref (.name "t")))
  | .element => .address (.element (.name "t"))
  | .object => .address (.name "s")
  | .chain => .member (.name "h") "t"
  | .groupedChain => .paren (.member (.name "h") "t")
  | .call => .call (.name "t")
  | .groupedCallee => .call (.name "t")

/-- The table `write`: a write of `t`'s counter through each base. -/
def readBase (base : Base) (operator : Operator) : Reading :=
  reading "t" base.place operator

/-- Rust `declared_member_write::unread`: whether a write of a place is
refused by the cell-write floor. -/
def unread (declared statement stepRecorded : Bool) : Bool :=
  declared && !(statement && stepRecorded)

theorem an_unrecorded_write_is_refused (statement : Bool) :
    unread true statement false = true := by
  cases statement <;> rfl

theorem a_nested_write_is_refused (stepRecorded : Bool) :
    unread true false stepRecorded = true := by
  cases stepRecorded <;> rfl

/-- What the floor lets pass is no protocol member, or rule 38c's own. -/
theorem an_admitted_write_is_no_cell_or_recorded (declared statement stepRecorded : Bool)
    (h : unread declared statement stepRecorded = false) :
    declared = false ∨ (statement = true ∧ stepRecorded = true) := by
  cases declared <;> cases statement <;> cases stepRecorded <;> simp_all [unread]

/-- A store that makes the guard look live, through a name that holds no known
object, is refused for every guard, as over a record met first here. -/
theorem a_live_store_to_an_unknown_record_refuses (g : DescriptorCellProtocol.Guard) (v : Int)
    (h : DescriptorCellProtocol.saysLive g v = true) :
    DescriptorCellProtocol.store g DescriptorCellProtocol.reached DescriptorCellProtocol.empty
      0 (some v) = .error .undecided := by
  simp [DescriptorCellProtocol.store, DescriptorCellProtocol.reached,
    DescriptorCellProtocol.empty, DescriptorCellProtocol.status,
    DescriptorCellProtocol.notLive, h]

/-- So is a store of a value that is no integer literal, a step included. -/
theorem an_unread_value_refuses (g : DescriptorCellProtocol.Guard)
    (f : DescriptorCellProtocol.Fact) (t : DescriptorCells.Table) (k : DescriptorCells.Key) :
    DescriptorCellProtocol.store g f t k none = .error .undecided := rfl

end QCore.DeclaredMemberWrite
