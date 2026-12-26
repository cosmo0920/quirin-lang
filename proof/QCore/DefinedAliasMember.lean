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
# A member declared through an alias that defines its aggregate
(card W44-CALL-RESULT-INDIRECT-DESTINATION, gateway rule 68b)

The abstract rule implemented by `crates/qcore-c-gateway/src/defined_alias_member.rs`
and read by `aggregate_store.rs::admitted_field`.

The aggregate store (O04-B08) links a stored identity to `(owner, member)`.
Its premise on the member is that the member holds exactly one pointer value,
so that a store replaces exactly one identity. The first half decides that
from the member's declaration: C11 6.7.8p3 makes a typedef name a synonym for
its type, so `A * m` has the pointer levels of `A` plus one, and is one
pointer exactly when `A` names an object type with no pointer level. What the
object holds plays no part.

The second half is the owned call result's store over a small custody state:
who owns each identity (this body, a member of a live record, or nobody). It
states why the store may not be admitted in the controls: an uncontracted
callee, an owner that the callee released before the store, an untracked
owner, and a member that already holds an owned identity.

## What this is not

A model of the lexical reader, of Clang or of the gateway's transfer function.
The Rust decision (`single_pointer_member`) is bound to the
`decision-vectors/1` rows of `tests/vectors/defined_alias_member.vectors.json`
(`QCore.Vectors.DefinedAliasMemberVectors`). The store half is a fixture-level
model: the flow premises are O04-B08's, unchanged, and are exercised by
`tests/call_result_indirect_destination.rs`. Faithful tokenisation is trust
boundary 28.
-/

namespace QCore.DefinedAliasMember

/-- What an alias's typedef declarations say it names. -/
inductive Alias where
  /-- An object type with no pointer level (struct, union, enum, scalar). -/
  | object
  /-- A type with that many pointer levels, at least one. -/
  | pointer (levels : Nat)
  /-- A function or an array type. -/
  | other
  /-- Undeclared, or declarations that disagree. -/
  | unread
  deriving DecidableEq, Repr

/-- A member declarator over the alias. -/
structure Member where
  stars : Nat
  array : Bool
  qualified : Bool
  deriving DecidableEq, Repr

/-- The number of pointer values the member holds along one selection, when
the declaration decides it: its pointer depth. -/
def pointerDepth (a : Alias) (m : Member) : Option Nat :=
  if m.array || m.qualified then none
  else match a with
    | .object => some m.stars
    | .pointer levels => some (levels + 1 + m.stars)
    | .other | .unread => none

/-- Rule 68b's decision on the Rust's terms (`single_pointer_member`). -/
def admits (objectAlias oneStar plain : Bool) : Bool :=
  objectAlias && oneStar && plain

/-- The decision on an alias and a member. -/
def reads (a : Alias) (m : Member) : Bool :=
  admits (a == .object) (m.stars == 1) (!m.array && !m.qualified)

/-- An admitted member is a pointer of depth exactly one. -/
theorem an_admitted_member_is_one_pointer (a : Alias) (m : Member)
    (h : reads a m = true) : pointerDepth a m = some 1 := by
  obtain ⟨stars, array, qualified⟩ := m
  cases a <;> cases array <;> cases qualified <;>
    simp_all [reads, admits, pointerDepth]

/-- The decision fails closed: every premise is needed. -/
theorem the_decision_fails_closed (o s p : Bool) (h : admits o s p = true) :
    o = true ∧ s = true ∧ p = true := by
  cases o <;> cases s <;> cases p <;> simp [admits] at h ⊢

/-- An alias that is unread, or names a pointer, a function or an array,
reads nothing. -/
theorem a_non_object_alias_reads_nothing (a : Alias) (m : Member)
    (h : a ≠ .object) : reads a m = false := by
  cases a <;> simp_all [reads, admits]

/-- `A ** m` and `A m` read nothing. -/
theorem another_star_count_reads_nothing (a : Alias) (m : Member)
    (h : m.stars ≠ 1) : reads a m = false := by
  simp [reads, admits, h]

/-! ## The owned call result's store -/

/-- Who answers for an identity. -/
inductive Owner where
  /-- This body still owes its release. -/
  | body
  /-- The record's member holds it: a later release can find it. -/
  | member
  /-- Released. -/
  | released
  deriving DecidableEq, Repr

/-- The record this body allocated, the identity its member holds and the
identity the call returned. `record = none` is an owner this body does not
track. -/
structure State where
  record : Option Owner
  old : Option Owner
  deriving DecidableEq, Repr

/-- The callee's contract: none, or whether it releases the record. -/
inductive Callee where
  | uncontracted
  | contracted (releasesRecord : Bool)
  deriving DecidableEq, Repr

inductive Verdict where
  | linked (old : Option Owner)
  | refused
  deriving DecidableEq, Repr

/-- The record after the call. -/
def afterCall (s : State) : Bool → Option Owner
  | true => s.record.map fun _ => .released
  | false => s.record

/-- The store `r->m = g(..)`: C leaves the evaluation of `r` and the call
unsequenced (C11 6.5.16p3), so the record must be this body's before the call
and after it. -/
def store (s : State) : Callee → Verdict
  | .uncontracted => .refused
  | .contracted releases =>
      if s.record = some .body ∧ afterCall s releases = some .body
      then .linked s.old else .refused

/-- An uncontracted callee is refused in every state. -/
theorem an_uncontracted_callee_is_refused (s : State) :
    store s .uncontracted = .refused := rfl

/-- A callee that releases the record is refused in every state, whichever
side of the call the base is read on. -/
theorem a_callee_releasing_the_record_is_refused (s : State) :
    store s (.contracted true) = .refused := by
  obtain ⟨record, old⟩ := s
  cases record <;> simp [store, afterCall]

/-- An owner this body does not track, or one already released, is refused:
no field link could hold the result. -/
theorem an_unowned_record_is_refused (s : State) (c : Callee)
    (h : s.record ≠ some .body) : store s c = .refused := by
  cases c <;> simp [store, h]

/-- A linking store never discharges the identity the member held: what the
body owed for it before the store, it owes after. -/
theorem an_overwritten_identity_stays_owed (s : State) (c : Callee)
    (old : Option Owner) (h : store s c = .linked old) : old = s.old := by
  cases c with
  | uncontracted => simp [store] at h
  | contracted releases =>
      simp only [store] at h
      split at h
      · exact (Verdict.linked.inj h).symm
      · cases h

/-- Non-vacuity: a borrowing callee over an owned record links its result. -/
theorem a_borrowing_callee_links :
    store ⟨some .body, none⟩ (.contracted false) = .linked none := by
  decide

end QCore.DefinedAliasMember
