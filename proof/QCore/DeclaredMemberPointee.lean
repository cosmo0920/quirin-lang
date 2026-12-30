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

import QCore.DeclaredMemberAddress

/-!
# Pointee resolution for declared members

Card **DECLARED-MEMBER-UNREAD-POINTEE** (gateway rules 10e and 38c amended).
The Rust is `aggregate_value.rs` (`pointee_reaches`, `pointee_reaches_node`,
`stored_text`, `unnamed_places`, `field_pointee_inline`) and
`declared_member_write.rs` (`PointeeKind`, `pointee_reaches_kind`).

* A pointer to a non-record (`plain`) reaches no declared member
  (`a_plain_pointee_never_reaches`).
* A pointer to a complete record defined in this unit — named with a unique
  tag (`completeNamed`), unnamed and uniquely identified by Clang's printed
  place (`completeUnnamedUnique`), or an inline unnamed pointer member resolved
  via its `FieldDecl` (`completeUnnamedField`) — reaches iff that complete
  definition transitively holds a declared member (`storeReaches`).
* **Stated fail-closed rule for opaque and ambiguous records.** A pointer to an
  opaque forward-declared record (`opaqueForwardDecl`), a typedef to one
  (`opaqueTypedef`), a doubly-defined tag (`doublyDefined`), an ambiguous
  unnamed place shared by distinct definitions (`ambiguousUnnamed`, e.g. two
  unnamed structs expanded from one macro), or any other `unread` type always
  reaches (`pointeeReaches = true`).
* **Soundness.** Whenever `pointeeReaches` admits a pointee (`false`), it is
  either non-record or a uniquely resolved complete record holding no declared
  member (`an_admitted_pointee_holds_no_declared_member`), and any completing
  definition in another unit may introduce a declared member into an opaque
  record (`an_opaque_record_may_hold_a_declared_member`), while a colliding
  printed place may hide a declared member behind a clean peer
  (`an_ambiguous_place_may_hide_a_declared_member`).
* **Vectors.** `pointee`, shared with Rust
  (`tests/vectors/declared_member_pointee.vectors.json`).

**Not modelled** (trust boundary 28): that Clang's printed `(unnamed ... at
FILE:LINE:COL)` location and `FieldDecl` ids faithfully identify the unit's
`RecordDecl` nodes.
-/

namespace QCore.DeclaredMemberPointee

open QCore.CountedUsers
open QCore.DeclaredMemberAddress

/-- Rust `declared_member_write::PointeeKind`. -/
inductive PointeeKind where
  | plain
  | completeNamed
  | completeUnnamedUnique
  | completeUnnamedField
  | ambiguousUnnamed
  | opaqueForwardDecl
  | opaqueTypedef
  | doublyDefined
  | unread
  deriving DecidableEq, Repr

/-- Whether `kind` uniquely identifies a complete record definition in this unit. -/
def isResolvedComplete : PointeeKind → Bool
  | .completeNamed => true
  | .completeUnnamedUnique => true
  | .completeUnnamedField => true
  | _ => false

/-- Rust `declared_member_write::pointee_reaches_kind`. -/
def pointeeReaches (kind : PointeeKind) (holdsDeclared : Bool) : Bool :=
  match kind with
  | .plain => false
  | .completeNamed => holdsDeclared
  | .completeUnnamedUnique => holdsDeclared
  | .completeUnnamedField => holdsDeclared
  | .ambiguousUnnamed => true
  | .opaqueForwardDecl => true
  | .opaqueTypedef => true
  | .doublyDefined => true
  | .unread => true

theorem a_plain_pointee_never_reaches (holdsDeclared : Bool) :
    pointeeReaches .plain holdsDeclared = false := rfl

theorem an_opaque_forward_decl_is_always_refused (holdsDeclared : Bool) :
    pointeeReaches .opaqueForwardDecl holdsDeclared = true := rfl

theorem an_opaque_typedef_is_always_refused (holdsDeclared : Bool) :
    pointeeReaches .opaqueTypedef holdsDeclared = true := rfl

theorem an_ambiguous_unnamed_pointee_is_always_refused (holdsDeclared : Bool) :
    pointeeReaches .ambiguousUnnamed holdsDeclared = true := rfl

theorem a_doubly_defined_pointee_is_always_refused (holdsDeclared : Bool) :
    pointeeReaches .doublyDefined holdsDeclared = true := rfl

theorem an_unread_pointee_is_always_refused (holdsDeclared : Bool) :
    pointeeReaches .unread holdsDeclared = true := rfl

theorem an_admitted_pointee_holds_no_declared_member
    (kind : PointeeKind) (holdsDeclared : Bool)
    (admitted : pointeeReaches kind holdsDeclared = false) :
    kind = .plain ∨ (isResolvedComplete kind = true ∧ holdsDeclared = false) := by
  cases kind <;> cases holdsDeclared <;> simp_all [pointeeReaches, isResolvedComplete]

/-- Resolved pointee layout: either a non-record, a single complete layout,
or an opaque/ambiguous/unread pointee whose true layout is unknown in this unit. -/
inductive PointeeLayout where
  | plain
  | resolved (layout : Ty)
  | unknown
  deriving DecidableEq, Repr

/-- Whether `layout` is a valid completion of `p` in the full program. -/
def Completes : PointeeLayout → Ty → Prop
  | .plain, .scalar => True
  | .resolved t, actual => actual = t
  | .unknown, _ => True
  | .plain, _ => False

/-- Decision over a `PointeeLayout`: `resolved` delegates to `storeReaches`,
`unknown` fails closed (`true`). -/
def layoutReaches (declared : String → Bool) : PointeeLayout → Bool
  | .plain => false
  | .resolved t => storeReaches declared t
  | .unknown => true

theorem an_admitted_layout_is_clean_for_every_completion
    (declared : String → Bool) (p : PointeeLayout) (actual : Ty)
    (admitted : layoutReaches declared p = false)
    (comp : Completes p actual)
    (name : String) (mem : name ∈ written actual) :
    declared name = false := by
  cases p with
  | plain =>
      cases actual <;> simp [Completes, written] at comp mem
  | resolved t =>
      simp only [Completes] at comp
      subst comp
      exact an_admitted_store_writes_no_declared_member declared actual admitted name mem
  | unknown =>
      simp [layoutReaches] at admitted

/-- Why an opaque record must be refused: another translation unit can complete
it with a layout that contains a declared member (`users`). -/
theorem an_opaque_record_may_hold_a_declared_member :
    ∃ actual : Ty,
      Completes .unknown actual ∧
      "users" ∈ written actual ∧
      storeReaches (· == "users") actual = true :=
  ⟨.member "users" .scalar .done, trivial, by decide, by decide⟩

/-- Resolution of an unnamed printed place over a list of candidate definitions
sharing that place: unique (`[t]`) resolves to `resolved t`; zero or two+
candidates fail closed (`unknown`). -/
def resolveUnnamedPlace : List Ty → PointeeLayout
  | [t] => .resolved t
  | _ => .unknown

theorem a_unique_unnamed_place_resolves_to_its_layout (t : Ty) :
    resolveUnnamedPlace [t] = .resolved t := rfl

theorem a_colliding_unnamed_place_fails_closed (t1 t2 : Ty) (rest : List Ty) :
    resolveUnnamedPlace (t1 :: t2 :: rest) = .unknown := rfl

/-- Why a colliding macro place must fail closed: two distinct unnamed structs
at the same printed place can pair a clean struct with one holding `users`. -/
theorem an_ambiguous_place_may_hide_a_declared_member :
    let clean := Ty.member "a" .scalar .done
    let holding := Ty.member "users" .scalar .done
    resolveUnnamedPlace [clean, holding] = .unknown ∧
      layoutReaches (· == "users") (resolveUnnamedPlace [clean, holding]) = true ∧
      storeReaches (· == "users") clean = false ∧
      storeReaches (· == "users") holding = true := by
  decide

/-- What a pass appends to every path when a pointee reaches a declared member
and escapes (e.g. via an untyped fill or kept view). -/
def unseenOnEscape (kind : PointeeKind) (holdsDeclared : Bool) : List UOp :=
  if pointeeReaches kind holdsDeclared then [.opaque] else []

theorem a_refused_pointee_is_never_held (kind : PointeeKind) (holdsDeclared : Bool)
    (refused : pointeeReaches kind holdsDeclared = true)
    (ret d : Int) (operations : List UOp) (paths : List Path) :
    clauseVerdict ret d (⟨operations ++ unseenOnEscape kind holdsDeclared, ret⟩ :: paths) ≠ .held := by
  simp only [unseenOnEscape, refused, ↓reduceIte]
  exact an_opaque_call_is_never_held ret d operations [] paths

end QCore.DeclaredMemberPointee
