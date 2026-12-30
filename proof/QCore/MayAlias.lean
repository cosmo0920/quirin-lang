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
# The bounded may-alias refinement (card C02-P-ALIAS)

`QCore.BorrowedActual` models the closure that decides which bases a body never
binds to a resource identity, and `QCore.ExitResiduals` the whitelist that reads
through one. Both are *name-based*: neither relates two **distinct declared
names** that may denote the same object. Card C02-P recorded exactly that as its
open boundary, with the measured shape

```c
void w(struct b_handle *a, struct b_handle *b) { b_release(a); b_probe(b); }
```

answering `Safe`, and pinned the field-read form to answer identically so that a
later increment would move both together.

This module models the decision that increment makes,
`crates/qcore-c-gateway/src/may_alias.rs` together with
`legacy_c::require_unaliased_reads`, `legacy_c::distinct_by_provenance` and the
`BranchOnDistinct` edge refinement:

* **the class relation** — two names are peers when they are distinct and their
  declared types may point to one record, read through typedefs (card
  MAY-ALIAS-TYPEDEF-RECORD; before it, exactly `struct TAG *`). Card ALIAS-LOCALS lifted v1's further
  requirement that at least one of them be a formal parameter, so two **locals**
  are related exactly like any other pair; that bound was a blast-radius choice,
  never a soundness argument, and it was launderable by two assignments;
* **the refusal** — a modeled read of `y` is refused when some peer `x` was
  released on the path and neither discharge applies;
* **the two discharges** — provenance (`y` is bound to one live identity this
  body acquired) and a pointer-inequality guard (a branch proved `x ≠ y` on this
  edge, dropped when either name is rebound);
* **the definite-alias relation kind** (ALIAS-LOCALS) — the projection has bound
  `x` and `y` to the *same* single non-null identity. Not a discharge: a
  strengthening. It defeats the guard, because a source-level comparison may not
  overrule the projection's own identity model, and refusing on that
  contradiction is strictly the more refusing of the two answers;
* **the join** — releases are unioned and guards intersected, which is the
  direction each fact must move to stay sound and is also why the work list
  terminates.

The `released`/`distinct` half of the `State` below is what `legacy_c`'s
`alias_facts` computes, in a **separate** forward fixed point over the same
CFG, before the custody analysis runs; the `bound` half is read from the custody
state at the use. That separation is measured, not stylistic: carrying the two
sets inside the custody state reordered its work list, and leak diagnostics are
reported from intermediate iterates of an exit node
(`C02-P-ALIAS-LEAK-ORDER`).

Everything here is a model of the *decision*. That the Rust reader extracts the
declared types and the release events faithfully from C source is a premise, not
a theorem, exactly as in `QCore.BorrowedActual`; nothing here is a claim about
arbitrary C memory safety, and nothing here decides aliasing — the rule only
*refuses to decide* where the projection previously answered by silence.
-/

namespace QCore.MayAlias

/-- A declared name of one function body. -/
abbrev Name := Nat

/-- A record tag. -/
abbrev Tag := Nat

/-- An abstract acquisition identity. -/
abbrev Site := Nat

/-- `==` on names and tags is symmetric. Stated once, used by the class
    relation's symmetry below. -/
private theorem beq_symm (a b : Nat) : (a == b) = (b == a) := by
  cases h : a == b with
  | true =>
    have : a = b := by simpa using h
    simp [this]
  | false =>
    cases h' : b == a with
    | true =>
      have : b = a := by simpa using h'
      simp [this] at h
    | false => rfl

/-- What a declared type points to (`record_pointer_class::PointedRecord`). A
    type that is read and points to no object class (`void *`, a multi-star) has
    no value here. -/
inductive Pointed where
  /-- One pointer to the record of this key. -/
  | record (key : Tag)
  /-- Card **MAY-ALIAS-SCALAR-POINTEE**: one pointer to a non-character scalar
      of this canonical C11 6.5p7 aliasing class. -/
  | scalar (key : Tag)
  /-- Card **MAY-ALIAS-SCALAR-POINTEE**: one pointer to a C11 6.5p7 character
      type (`char`, `signed char`, `unsigned char`), which may alias any object
      type. -/
  | character
  /-- Possibly a pointer to an object, and the reader cannot say to which. -/
  | unread
  deriving DecidableEq, Repr

/-- Whether two declared types may point to one object under C11 6.5p7.
    Character types and unread types relate to every object class; distinct
    non-character scalar and record classes stay disjoint. -/
def related : Pointed → Pointed → Bool
  | .character, _ => true
  | .unread, _ => true
  | _, .character => true
  | _, .unread => true
  | .record t, .record u => t == u
  | .scalar t, .scalar u => t == u
  | .record _, .scalar _ => false
  | .scalar _, .record _ => false

/-- The declared record-pointer classes of one function body, as
    `MayAliasClasses` reads them.

    `pointed n = []` covers every name whose type is read and is no record
    pointer (a scalar, a `void *`, a multi-star), and *every* name at all when
    the declaration reader refused the function (`C02-P-ALIAS-UNTYPED`). A name
    declared in two scopes has the classes of both.

    Whether a name is a formal parameter is deliberately **not** recorded.
    v1 carried a `formal : Name → Bool` field and required at least one formal
    in every related pair; card ALIAS-LOCALS lifted that bound, and the
    caller-held half of the question is answered where it belongs — by the
    provenance discharge's `bodyMade`. -/
structure Classes where
  pointed : Name → List Pointed

/-- Whether the declared types of two names may point to one record. -/
def sameTag (c : Classes) (x y : Name) : Bool :=
  (c.pointed x).any (fun a => (c.pointed y).any (fun b => related a b))

/-- Whether releasing `other` can compromise a read of `used`. -/
def peer (c : Classes) (used other : Name) : Bool :=
  !(other == used) && sameTag c used other

/-- What the projection knows about the identity a name denotes at one program
    point. -/
structure Binding where
  /-- The single **non-null** identity the projection committed to, or `none`.
      `none` covers every way it can decline to commit: an unbound name, an
      unknown pointer, an ambiguous target set and a possibly-null binding —
      exactly `may_alias::Denotation::settled` in the Rust. -/
  site : Option Site
  /-- The identity was acquired by **this** body, not handed in by the caller.
      A caller-held entry site is deliberately not provenance: two formals
      carrying declared entry custody are the pair this card exists for. -/
  bodyMade : Bool
  /-- The identity is live here and carries no unresolved effect. -/
  live : Bool

/-- Order a pair of names, so a guard fact cannot depend on spelling order. -/
def normalize (a b : Name) : Name × Name := if a ≤ b then (a, b) else (b, a)

/-- One path's may-alias facts. -/
structure State where
  /-- Names through which a release took effect on this path. A *may* fact. -/
  released : List Name
  /-- Name pairs a pointer-inequality guard proved distinct. A *must* fact. -/
  distinct : List (Name × Name)
  /-- What the projection has bound to each name here. -/
  bound : Name → Option Binding

/-- The empty state: nothing released, nothing proved, nothing bound. -/
def State.initial : State :=
  { released := [], distinct := [], bound := fun _ => none }

/-! ## The two discharges -/

/-- Provenance: `y` denotes exactly one live identity this body acquired. -/
def dischargedByProvenance (s : State) (y : Name) : Bool :=
  match s.bound y with
  | some b => b.site.isSome && b.bodyMade && b.live
  | none => false

/-- A pointer-inequality guard proved this pair distinct on this path.

    This is the raw `BranchOnDistinct` fact `alias_facts` carries. Whether it
    *discharges* is [`guardDischarges`] below, which subtracts the definite
    aliases. -/
def dischargedByGuard (s : State) (y x : Name) : Bool :=
  decide (normalize y x ∈ s.distinct)

/-! ## The third relation kind (ALIAS-LOCALS) -/

/-- The single non-null identity the projection has bound to `n` here. -/
def denotes (s : State) (n : Name) : Option Site :=
  (s.bound n).bind (fun b => b.site)

/-- ALIAS-LOCALS: the projection's own bindings show `x` and `y` denote **one**
    object here — they do not merely *may* alias, they *do*.

    This is not a discharge, and it never relates a pair the declared types do
    not already relate: it refines the peer relation, it never widens it. -/
def definitelyAliased (s : State) (y x : Name) : Bool :=
  match denotes s y, denotes s x with
  | some a, some b => a == b
  | _, _ => false

/-- ALIAS-LOCALS: the guard discharge, with the definite-alias exception.

    A branch asserting `y ≠ x` cannot discharge a pair the projection has bound
    to one identity. Refusing on that contradiction is strictly the more
    refusing answer, and it is the only one that does not let a source-level
    comparison overrule the projection's own bindings. -/
def guardDischarges (s : State) (y x : Name) : Bool :=
  dischargedByGuard s y x && !definitelyAliased s y x

/-! ## The refusal -/

/-- Whether a modeled read of `y` is refused here. -/
def refuses (c : Classes) (s : State) (y : Name) : Bool :=
  !dischargedByProvenance s y
    && s.released.any (fun x => peer c y x && !guardDischarges s y x)

/-! ## The state operations -/

/-- Record a release through `x`. -/
def recordRelease (s : State) (x : Name) : State :=
  { s with released := x :: s.released }

/-- Rebind `n`.

    Only the *guard* facts mentioning `n` are dropped: an inequality proved of
    the old value says nothing about the new one. `released` is deliberately
    untouched — rebinding the name that released an object does not resurrect
    the object. -/
def rebind (s : State) (n : Name) : State :=
  { s with distinct := s.distinct.filter (fun p => !(p.1 == n) && !(p.2 == n)) }

/-- The edge of a `BranchOnDistinct` on which the two names are distinct. -/
def assumeDistinct (s : State) (a b : Name) : State :=
  { s with distinct := normalize a b :: s.distinct }

/-- The join: releases are unioned, guards intersected. -/
def join (s t : State) : State :=
  { released := s.released ++ t.released,
    distinct := s.distinct.filter (fun p => decide (p ∈ t.distinct)),
    bound := s.bound }

/-! ## The verdict this rule can move -/

/-- What one path answers about a read. -/
inductive Answer where
  | safe
  | unresolved
  deriving DecidableEq, Repr

/-- The rule composes with whatever the projection already answered: a refusal
    forces `unresolved`, and nothing else changes. -/
def answer (refused : Bool) (before : Answer) : Answer :=
  if refused then Answer.unresolved else before

/-! ## The class relation -/

theorem related_is_symmetric (a b : Pointed) : related a b = related b a := by
  cases a <;> cases b <;> simp [related, beq_symm]

theorem sameTag_is_symmetric (c : Classes) (x y : Name) : sameTag c x y = sameTag c y x := by
  have flip : ∀ x y, sameTag c x y = true → sameTag c y x = true := by
    intro x y h
    simp only [sameTag, List.any_eq_true] at h ⊢
    obtain ⟨a, ha, b, hb, hab⟩ := h
    exact ⟨b, hb, a, ha, by rw [related_is_symmetric]; exact hab⟩
  cases h : sameTag c x y with
  | true => exact (flip x y h).symm
  | false =>
    cases h' : sameTag c y x with
    | true => simp [flip y x h'] at h
    | false => rfl

theorem peer_is_symmetric (c : Classes) (x y : Name) : peer c x y = peer c y x := by
  unfold peer
  rw [sameTag_is_symmetric, beq_symm]

/-- A name is never its own peer, so a release through it is judged by the
    existing double-release model rather than by this rule. -/
theorem a_name_is_never_its_own_peer (c : Classes) (x : Name) : peer c x x = false := by
  simp [peer]

/-- Different declared record tags are never peers. -/
theorem a_different_tag_is_never_a_peer {c : Classes} {x y : Name} {t u : Tag}
    (hx : c.pointed x = [.record t]) (hy : c.pointed y = [.record u]) (h : t ≠ u) :
    peer c x y = false := by
  simp [peer, sameTag, related, hx, hy, h]

/-- `C02-P-ALIAS-UNTYPED`: a name with no class relates to nothing.
    A function whose declarations were refused has `pointed = fun _ => []`, so no
    pair in it is related and its pre-existing answer stands. -/
theorem an_untyped_name_is_never_a_peer {c : Classes} {x y : Name}
    (hx : c.pointed x = []) : peer c x y = false := by
  simp [peer, sameTag, hx]

/-- The relation is non-vacuous, and after ALIAS-LOCALS this one statement is
    the whole positive direction: two distinct same-tagged names are peers,
    whatever their storage.

    It replaces v1's `two_same_tagged_formals_are_peers` and
    `a_formal_and_a_local_are_peers`, which are its instances, and it is the
    exact inverse of v1's `two_locals_are_never_peers`. All three are retired by
    name in `docs/reports/remaining-alias-locals/README.md` §5. -/
theorem two_same_tagged_names_are_peers {c : Classes} {x y : Name} {t : Tag}
    (hne : x ≠ y) (hx : .record t ∈ c.pointed x) (hy : .record t ∈ c.pointed y) :
    peer c x y = true := by
  have h : ¬ (y = x) := fun h => hne h.symm
  have hs : sameTag c x y = true := by
    simp only [sameTag, List.any_eq_true]
    exact ⟨_, hx, _, hy, by simp [related]⟩
  simp [peer, hs, h]

/-- `C02-P-ALIAS-LOCALS` lifted: a pair of locals is not special. The model
    carries no notion of "formal" at all any more, so this is the statement that
    the *declared class* is the whole premise — two distinct names of one tag are
    peers, and the previous bound cannot be recovered from anything here. -/
theorem two_locals_of_one_class_are_peers {c : Classes} {one two : Name} {t : Tag}
    (hne : one ≠ two) (h1 : .record t ∈ c.pointed one) (h2 : .record t ∈ c.pointed two) :
    peer c one two = true ∧ peer c two one = true :=
  ⟨two_same_tagged_names_are_peers hne h1 h2,
   two_same_tagged_names_are_peers (fun h => hne h.symm) h2 h1⟩

/-! ## Types spelled through typedefs

Card **MAY-ALIAS-TYPEDEF-RECORD**. C11 6.7.8p3 makes a typedef name a synonym
for its type. Rust `record_pointer_class`, shared vectors
`tests/vectors/record_access_obligation.vectors.json`. That the tokens of a
declaration give its derivations is a review premise (trust boundary 28). -/

/-- What a declaration names below its derivations. -/
inductive Base where
  | record (key : Tag)
  | scalar (key : Tag)
  | character
  | plain
  | unread
  deriving DecidableEq, Repr

/-- One derivation of a declarator. -/
inductive Level where
  | pointer
  | array
  | function
  deriving DecidableEq, Repr

/-- A declared type: its derivations, the outermost first, over its base. -/
structure Shape where
  levels : List Level
  base : Base
  deriving DecidableEq, Repr

/-- The classes of a declared type. An unread name may itself be the pointer. -/
def Shape.pointed : Shape → List Pointed
  | ⟨[.pointer], .record t⟩ => [.record t]
  | ⟨[.pointer], .scalar t⟩ => [.scalar t]
  | ⟨[.pointer], .character⟩ => [.character]
  | ⟨[], .unread⟩ => [.unread]
  | ⟨[.pointer], .unread⟩ => [.unread]
  | _ => []

/-! The shared vectors' names for the derivations, bases and classes. -/

inductive Outer where
  | object | pointer | pointers | array | function | arrayPointer
  deriving DecidableEq, Repr

def Outer.levels : Outer → List Level
  | .object => []
  | .pointer => [.pointer]
  | .pointers => [.pointer, .pointer]
  | .array => [.array]
  | .function => [.function]
  | .arrayPointer => [.pointer, .array]

inductive VectorBase where
  | one | scalar | character | plain | unread
  deriving DecidableEq, Repr

def VectorBase.base : VectorBase → Base
  | .one => .record 1
  | .scalar => .scalar 1
  | .character => .character
  | .plain => .plain
  | .unread => .unread

inductive VectorClass where
  | record | scalar | character | unread | none
  deriving DecidableEq, Repr

def vectorClass (outer : Outer) (base : VectorBase) : VectorClass :=
  match (Shape.mk outer.levels base.base).pointed with
  | [.record _] => .record
  | [.scalar _] => .scalar
  | [.character] => .character
  | [.unread] => .unread
  | _ => .none

inductive VectorPointed where
  | recordOne | recordTwo | scalarOne | scalarTwo | character | unread
  deriving DecidableEq, Repr

def VectorPointed.pointed : VectorPointed → Pointed
  | .recordOne => .record 1
  | .recordTwo => .record 2
  | .scalarOne => .scalar 1
  | .scalarTwo => .scalar 2
  | .character => .character
  | .unread => .unread

def vectorRelated (one other : VectorPointed) : Bool :=
  related one.pointed other.pointed

/-- What a unit's typedefs say a name is; an undeclared name is not read. -/
abbrev Typedefs := Name → Option Shape

/-- The shape of a declaration by a typedef name under some derivations. -/
def viaTypedef (types : Typedefs) (levels : List Level) (name : Name) : Shape :=
  match types name with
  | some s => ⟨levels ++ s.levels, s.base⟩
  | none => ⟨levels, .unread⟩

/-- A second typedef declaration that says something else leaves the name
    unread. -/
def note (types : Typedefs) (name : Name) (shape : Shape) : Typedefs :=
  fun n =>
    if n = name then
      match types n with
      | some known => some (if known = shape then known else ⟨[], .unread⟩)
      | none => some shape
    else types n

/-- A name declared `S *` has the class of `struct TAG *` when `S` names that
    record. -/
theorem a_typedef_of_a_record_is_the_record {types : Typedefs} {s : Name} {t : Tag}
    (h : types s = some ⟨[], .record t⟩) :
    (viaTypedef types [.pointer] s).pointed = [.record t] := by
  simp [viaTypedef, h, Shape.pointed]

/-- And so has one declared by a typedef of the pointer. -/
theorem a_pointer_typedef_is_the_pointer {types : Typedefs} {p : Name} {t : Tag}
    (h : types p = some ⟨[.pointer], .record t⟩) :
    (viaTypedef types [] p).pointed = [.record t] := by
  simp [viaTypedef, h, Shape.pointed]

/-- Two names spelled through two typedefs of one record are peers. -/
theorem two_typedefs_of_one_record_are_peers {c : Classes} {types : Typedefs}
    {x y s r : Name} {t : Tag} (hne : x ≠ y)
    (hs : types s = some ⟨[], .record t⟩) (hr : types r = some ⟨[], .record t⟩)
    (hx : c.pointed x = (viaTypedef types [.pointer] s).pointed)
    (hy : c.pointed y = (viaTypedef types [.pointer] r).pointed) : peer c x y = true :=
  two_same_tagged_names_are_peers (t := t) hne
    (by simp [hx, a_typedef_of_a_record_is_the_record hs])
    (by simp [hy, a_typedef_of_a_record_is_the_record hr])

/-- A pointer to a pointer, and a pointer to a type that is no record, have no
    class through a typedef either. -/
theorem a_pointer_to_a_pointer_typedef_has_no_class {types : Typedefs} {p : Name} {t : Tag}
    (h : types p = some ⟨[.pointer], .record t⟩) :
    (viaTypedef types [.pointer] p).pointed = [] := by
  simp [viaTypedef, h, Shape.pointed]

/-- A typedef declared twice with two meanings is unread, whichever is first. -/
theorem disagreeing_typedefs_are_unread {types : Typedefs} {n : Name} {a b : Shape}
    (h : types n = some a) (hne : a ≠ b) : note types n b n = some ⟨[], .unread⟩ := by
  simp [note, h, hne]

/-- Declaring it again with the same meaning changes nothing. -/
theorem an_agreeing_typedef_keeps_its_meaning {types : Typedefs} {n : Name} {a : Shape}
    (h : types n = some a) : note types n a n = some a := by
  simp [note, h]

/-- **Fail-closed**: a name whose type is not read is a peer of every name that
    has a class at all. -/
theorem an_unread_type_relates_to_every_class {c : Classes} {x y : Name}
    (hne : x ≠ y) (hx : .unread ∈ c.pointed x) (hy : c.pointed y ≠ []) :
    peer c x y = true := by
  have h : ¬ (y = x) := fun h => hne h.symm
  obtain ⟨b, hb⟩ := List.exists_mem_of_ne_nil _ hy
  have hs : sameTag c x y = true := by
    simp only [sameTag, List.any_eq_true]
    exact ⟨_, hx, b, hb, by simp [related]⟩
  simp [peer, hs, h]

/-- An unread typedef leaves both `S x` and `S *x` unread. -/
theorem an_undeclared_typedef_is_unread {types : Typedefs} {s : Name}
    (h : types s = none) :
    (viaTypedef types [] s).pointed = [.unread]
      ∧ (viaTypedef types [.pointer] s).pointed = [.unread] := by
  simp [viaTypedef, h, Shape.pointed]

/-! ## The refusal fires exactly on a released, undischarged peer -/

/-- The headline: the measured shape. `x` was released, `y` is its peer, `y` is
    not discharged, so the read of `y` is refused. -/
theorem a_released_peer_refuses_the_read {c : Classes} {s : State} {x y : Name}
    (hx : x ∈ s.released)
    (hpeer : peer c y x = true)
    (hguard : guardDischarges s y x = false)
    (hprov : dischargedByProvenance s y = false) :
    refuses c s y = true := by
  simp only [refuses, hprov, Bool.not_false, Bool.true_and, List.any_eq_true]
  exact ⟨x, hx, by simp [hpeer, hguard]⟩

/-- The converse, and the statement that the rule invents nothing: a refusal
    always names a released peer that no discharge covered. -/
theorem a_refusal_names_a_released_undischarged_peer {c : Classes} {s : State} {y : Name}
    (h : refuses c s y = true) :
    dischargedByProvenance s y = false
      ∧ ∃ x, x ∈ s.released ∧ peer c y x = true ∧ guardDischarges s y x = false := by
  have hprov : dischargedByProvenance s y = false := by
    cases hp : dischargedByProvenance s y with
    | false => rfl
    | true => simp [refuses, hp] at h
  refine ⟨hprov, ?_⟩
  simp only [refuses, hprov, Bool.not_false, Bool.true_and, List.any_eq_true] at h
  obtain ⟨x, hx, hxs⟩ := h
  simp only [Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true] at hxs
  exact ⟨x, hx, hxs.1, hxs.2⟩

/-- Nothing released, nothing refused. The rule is triggered by a release, never
    by a declaration. -/
theorem no_release_refuses_nothing (c : Classes) (s : State) (y : Name)
    (h : s.released = []) : refuses c s y = false := by
  simp [refuses, h]

/-- Releasing a name never refuses a read of *that* name through this rule. -/
theorem releasing_a_name_does_not_refuse_itself (c : Classes) (y : Name) :
    refuses c (recordRelease State.initial y) y = false := by
  simp [refuses, recordRelease, State.initial, a_name_is_never_its_own_peer]

/-- Releasing a non-peer refuses nothing. -/
theorem releasing_a_non_peer_refuses_nothing {c : Classes} {s : State} {x y : Name}
    (hs : s.released = []) (hpeer : peer c y x = false) :
    refuses c (recordRelease s x) y = false := by
  simp [refuses, recordRelease, hs, hpeer]

/-! ## The provenance discharge -/

/-- A live identity this body acquired discharges every peer at once. -/
theorem a_live_body_made_binding_discharges (c : Classes) (s : State) (y : Name) {b : Binding}
    (hb : s.bound y = some b) (hs : b.site.isSome = true) (hm : b.bodyMade = true)
    (hl : b.live = true) : refuses c s y = false := by
  simp [refuses, dischargedByProvenance, hb, hs, hm, hl]

/-- An unbound name is never discharged by provenance: silence about a name is
    exactly what this card refuses to read as safety. -/
theorem an_unbound_name_is_never_discharged (s : State) (y : Name)
    (h : s.bound y = none) : dischargedByProvenance s y = false := by
  simp [dischargedByProvenance, h]

/-- Provenance requires the identity to be **live**: a place this body acquired
    and then released does not discharge. -/
theorem a_dead_binding_never_discharges (s : State) (y : Name) {b : Binding}
    (hb : s.bound y = some b) (hl : b.live = false) :
    dischargedByProvenance s y = false := by
  simp [dischargedByProvenance, hb, hl]

/-- Provenance requires the identity to be **this body's**: a caller-held entry
    site never discharges. -/
theorem a_caller_held_binding_never_discharges (s : State) (y : Name) {b : Binding}
    (hb : s.bound y = some b) (hm : b.bodyMade = false) :
    dischargedByProvenance s y = false := by
  simp [dischargedByProvenance, hb, hm]

/-- And provenance requires a *single* resolved identity. -/
theorem an_ambiguous_binding_never_discharges (s : State) (y : Name) {b : Binding}
    (hb : s.bound y = some b) (hs : b.site = none) :
    dischargedByProvenance s y = false := by
  simp [dischargedByProvenance, hb, hs]

/-! ## The guard discharge -/

/-- The guard discharges exactly the pair it proved. -/
theorem the_guard_discharges_its_pair (s : State) (a b : Name) :
    dischargedByGuard (assumeDistinct s a b) a b = true := by
  simp [dischargedByGuard, assumeDistinct]

/-- The guard is symmetric in its two names, as the normalized pair makes it. -/
theorem the_guard_is_symmetric (s : State) (a b : Name) :
    dischargedByGuard s a b = dischargedByGuard s b a := by
  unfold dischargedByGuard normalize
  by_cases h : a ≤ b
  · by_cases h' : b ≤ a
    · have hab : a = b := Nat.le_antisymm h h'
      subst hab
      rfl
    · simp [h, h']
  · have h' : b ≤ a := Nat.le_of_lt (Nat.lt_of_not_le h)
    simp [h, h']

/-- A guard on one pair discharges no *other* peer. This is why a three-name
    class needs a guard per pair. -/
theorem a_guard_discharges_no_other_peer {s : State} {a b z : Name}
    (h : dischargedByGuard s a z = false) (hne : normalize a z ≠ normalize a b) :
    dischargedByGuard (assumeDistinct s a z) a b = false →
      dischargedByGuard (assumeDistinct s a b) a z = false := by
  intro _
  simp only [dischargedByGuard, assumeDistinct, List.mem_cons, decide_eq_false_iff_not,
    not_or] at h ⊢
  exact ⟨hne, by simpa using h⟩

/-- Rebinding either name drops the guard: the inequality was about the old
    value. -/
theorem rebinding_drops_the_guard (s : State) (a b : Name) :
    dischargedByGuard (rebind (assumeDistinct s a b) a) a b = false := by
  simp only [dischargedByGuard, rebind, assumeDistinct, decide_eq_false_iff_not, List.mem_filter]
  intro hm
  have := hm.2
  unfold normalize at this
  split at this <;> simp at this

theorem rebinding_the_other_name_drops_the_guard (s : State) (a b : Name) :
    dischargedByGuard (rebind (assumeDistinct s a b) b) a b = false := by
  simp only [dischargedByGuard, rebind, assumeDistinct, decide_eq_false_iff_not, List.mem_filter]
  intro hm
  have := hm.2
  unfold normalize at this
  split at this <;> simp at this

/-- Rebinding a *third* name leaves the guard intact, so the invalidation is
    exactly as wide as it must be. -/
theorem rebinding_an_unrelated_name_keeps_the_guard {s : State} {a b n : Name}
    (ha : ¬ (a = n)) (hb : ¬ (b = n)) :
    dischargedByGuard (rebind (assumeDistinct s a b) n) a b = true := by
  simp only [dischargedByGuard, rebind, assumeDistinct, decide_eq_true_eq, List.filter_cons]
  unfold normalize
  split <;> simp [ha, hb]

/-! ## Rebinding never discharges a release -/

/-- Rebinding only ever *drops* guard facts, never adds one. -/
theorem rebinding_only_drops_guards {s : State} {n y z : Name}
    (h : dischargedByGuard s y z = false) :
    dischargedByGuard (rebind s n) y z = false := by
  simp only [dischargedByGuard, rebind, decide_eq_false_iff_not, List.mem_filter] at h ⊢
  exact fun hm => h hm.1

/-- And so the *discharge* only ever shrinks under a rebinding: `rebind` leaves
    the bindings alone, so a definite alias stays definite while the raw guard
    fact can only be dropped. -/
theorem rebinding_only_drops_the_guard_discharge {s : State} {n y z : Name}
    (h : guardDischarges s y z = false) : guardDischarges (rebind s n) y z = false := by
  simp only [guardDischarges, Bool.and_eq_false_iff, Bool.not_eq_false'] at h ⊢
  cases h with
  | inl h => exact Or.inl (rebinding_only_drops_guards h)
  | inr h => exact Or.inr (by simpa [definitelyAliased, denotes, rebind] using h)

/-- Releases only accumulate: `rebind` leaves the release list exactly as it
    was. -/
theorem rebinding_preserves_every_release (s : State) (n : Name) :
    (rebind s n).released = s.released := rfl

/-- The bindings a rebinding of one name leaves are the caller's business; the
    fail-closed direction that matters is this one. Rebinding the *releasing*
    name does not resurrect the object it released, so a refusal that no guard
    covered survives. -/
theorem rebinding_the_releasing_name_keeps_the_refusal {c : Classes} {s : State} {n y : Name}
    (h : refuses c s y = true)
    (hb : dischargedByProvenance (rebind s n) y = false) :
    refuses c (rebind s n) y = true := by
  obtain ⟨_, x, hx, hpeer, hguard⟩ := a_refusal_names_a_released_undischarged_peer h
  exact a_released_peer_refuses_the_read (x := x)
    (by simpa [rebind] using hx) hpeer (rebinding_only_drops_the_guard_discharge hguard) hb

/-! ## Monotonicity, and what the join must do -/

/-- Recording one more release can only refuse more. -/
theorem adding_a_release_only_refuses_more {c : Classes} {s : State} {x y : Name}
    (h : refuses c s y = true) : refuses c (recordRelease s x) y = true := by
  obtain ⟨hprov, x', hx', hpeer, hguard⟩ := a_refusal_names_a_released_undischarged_peer h
  exact a_released_peer_refuses_the_read (x := x')
    (by simpa [recordRelease] using List.mem_cons_of_mem x hx') hpeer hguard hprov

/-- The join really is a union on releases. -/
theorem the_join_unions_the_releases (s t : State) (x : Name)
    (h : x ∈ s.released ∨ x ∈ t.released) : x ∈ (join s t).released := by
  simp only [join]
  cases h with
  | inl h => exact List.mem_append_left _ h
  | inr h => exact List.mem_append_right _ h

/-- A guard the join dropped was not proved on both paths. -/
theorem the_join_only_keeps_shared_guards {s t : State} {p : Name × Name}
    (h : p ∈ (join s t).distinct) : p ∈ s.distinct ∧ p ∈ t.distinct := by
  simp only [join, List.mem_filter, decide_eq_true_eq] at h
  exact h

/-- A refusal on either incoming path survives the join, because releases are
    joined by **union** and guards only shrink. -/
theorem the_join_preserves_a_refusal {c : Classes} {s t : State} {y : Name}
    (h : refuses c s y = true)
    (hprov : dischargedByProvenance (join s t) y = false) :
    refuses c (join s t) y = true := by
  obtain ⟨_, x, hx, hpeer, hguard⟩ := a_refusal_names_a_released_undischarged_peer h
  refine a_released_peer_refuses_the_read (x := x)
    (the_join_unions_the_releases s t x (Or.inl hx)) hpeer ?_ hprov
  -- The join keeps `s`'s bindings, so a definite alias survives it; and the
  -- guard list can only shrink.
  simp only [guardDischarges, Bool.and_eq_false_iff, Bool.not_eq_false'] at hguard ⊢
  cases hguard with
  | inl hguard =>
    refine Or.inl ?_
    simp only [dischargedByGuard, decide_eq_false_iff_not] at hguard ⊢
    exact fun hm => hguard (the_join_only_keeps_shared_guards hm).1
  | inr hguard => exact Or.inr (by simpa [definitelyAliased, denotes, join] using hguard)

/-- And a guard only one path proved does not survive: that is the direction a
    *must* fact has to move. -/
theorem the_join_intersects_the_guards {s t : State} {p : Name × Name}
    (h : p ∉ t.distinct) : p ∉ (join s t).distinct :=
  fun hm => h (the_join_only_keeps_shared_guards hm).2

/-- A guard both paths proved does survive, so the intersection is not the empty
    set by construction. -/
theorem the_join_keeps_a_guard_both_paths_proved {s t : State} {p : Name × Name}
    (hs : p ∈ s.distinct) (ht : p ∈ t.distinct) : p ∈ (join s t).distinct := by
  simp only [join, List.mem_filter, decide_eq_true_eq]
  exact ⟨hs, ht⟩

/-- The join's release list only grows, which — with the guard list only
    shrinking — is the finite-descent argument the work list needs. -/
theorem the_join_never_shortens_the_releases (s t : State) :
    s.released.length ≤ (join s t).released.length := by
  simp [join]

theorem the_join_never_lengthens_the_guards (s t : State) :
    (join s t).distinct.length ≤ s.distinct.length := by
  simpa [join] using List.length_filter_le (fun p => decide (p ∈ t.distinct)) s.distinct

/-! ## The rule adds refusals only -/

/-- A refusal forces `unresolved`. -/
theorem a_refusal_is_unresolved (before : Answer) : answer true before = Answer.unresolved := by
  simp [answer]

/-- And where it does not fire, the projection's own answer is untouched. -/
theorem no_refusal_changes_nothing (before : Answer) : answer false before = before := by
  simp [answer]

/-- The fail-closed direction that matters: this rule can never turn an
    `unresolved` answer into a `safe` one. Every movement it causes is
    `safe → unresolved`. -/
theorem the_rule_never_promotes {r : Bool} {before : Answer}
    (h : answer r before = Answer.safe) : before = Answer.safe := by
  cases r with
  | false => simpa [answer] using h
  | true => simp [answer] at h

/-- Non-vacuity in both directions: the rule does refuse somewhere, and does
    stay silent somewhere. Without this every refusal theorem above would hold
    of the empty rule. -/
theorem the_rule_is_not_vacuous :
    ∃ (c : Classes) (s : State) (y : Name),
      refuses c s y = true ∧ ∃ z, refuses c s z = false := by
  refine ⟨{ pointed := fun _ => [.record 0] },
          { released := [0], distinct := [], bound := fun _ => none }, 1, ?_, 0, ?_⟩ <;>
    simp [refuses, dischargedByProvenance, peer, sameTag, related, guardDischarges, dischargedByGuard]

/-- And each discharge is load-bearing: on its own it turns the measured
    refusal back into silence. -/
theorem the_guard_discharge_is_load_bearing :
    ∃ (c : Classes) (s : State) (y x : Name),
      refuses c s y = true ∧ refuses c (assumeDistinct s y x) y = false := by
  refine ⟨{ pointed := fun _ => [.record 0] },
          { released := [0], distinct := [], bound := fun _ => none }, 1, 0, ?_, ?_⟩ <;>
    simp [refuses, dischargedByProvenance, peer, sameTag, related, guardDischarges, dischargedByGuard,
      definitelyAliased, denotes, assumeDistinct, normalize]

theorem the_provenance_discharge_is_load_bearing :
    ∃ (c : Classes) (s : State) (y : Name),
      refuses c s y = true
        ∧ refuses c { s with
              bound := fun _ => some { site := some 0, bodyMade := true, live := true } } y
            = false := by
  refine ⟨{ pointed := fun _ => [.record 0] },
          { released := [0], distinct := [], bound := fun _ => none }, 1, ?_, ?_⟩ <;>
    simp [refuses, dischargedByProvenance, peer, sameTag, related, guardDischarges, dischargedByGuard]

/-! ## The definite-alias relation kind (ALIAS-LOCALS) -/

/-- The positive direction: two names the projection bound to one identity are
    a definite alias. -/
theorem two_names_bound_to_one_identity_are_definitely_aliased {s : State} {y x : Name}
    {b b' : Binding} {i : Site}
    (hy : s.bound y = some b) (hx : s.bound x = some b')
    (hby : b.site = some i) (hbx : b'.site = some i) :
    definitelyAliased s y x = true := by
  simp [definitelyAliased, denotes, hy, hx, hby, hbx]

/-- Distinct identities are not, which is what keeps the kind from holding of
    every pair. -/
theorem two_names_bound_to_different_identities_are_not {s : State} {y x : Name}
    {b b' : Binding} {i j : Site}
    (hy : s.bound y = some b) (hx : s.bound x = some b')
    (hby : b.site = some i) (hbx : b'.site = some j) (hne : i ≠ j) :
    definitelyAliased s y x = false := by
  simp [definitelyAliased, denotes, hy, hx, hby, hbx, hne]

/-- The relation is symmetric, as the guard question it answers requires. -/
theorem the_definite_relation_is_symmetric (s : State) (y x : Name) :
    definitelyAliased s y x = definitelyAliased s x y := by
  unfold definitelyAliased
  cases hy : denotes s y <;> cases hx : denotes s x <;> simp [beq_symm]

/-- Every way the projection declines to commit fails **closed**: an
    uncommitted binding is never a definite alias, so the guard keeps
    discharging exactly the pairs it discharged before this card. `site = none`
    is the model of `Denotation::settled` returning `None`, which covers an
    unbound name, an unknown pointer, an ambiguous target set and a
    possibly-null binding alike. -/
theorem an_uncommitted_binding_is_never_a_definite_alias {s : State} {y x : Name}
    (h : denotes s y = none) : definitelyAliased s y x = false := by
  simp [definitelyAliased, h]

/-- An unbound name denotes nothing, so it is never a definite alias either. -/
theorem an_unbound_name_is_never_a_definite_alias {s : State} {y x : Name}
    (h : s.bound y = none) : definitelyAliased s y x = false := by
  simp [definitelyAliased, denotes, h]

/-- **The exception, stated.** A definite alias defeats the guard: the branch
    asserts the two names are distinct while the projection has bound them to
    one identity, and the rule refuses on that contradiction. -/
theorem a_definite_alias_defeats_the_guard {s : State} {y x : Name}
    (h : definitelyAliased s y x = true) : guardDischarges s y x = false := by
  simp [guardDischarges, h]

/-- And where there is no definite alias the guard discharges exactly as it
    did, so this card weakened no discharge it did not mean to. -/
theorem the_guard_still_discharges_a_non_definite_pair {s : State} {y x : Name}
    (hguard : dischargedByGuard s y x = true) (h : definitelyAliased s y x = false) :
    guardDischarges s y x = true := by
  simp [guardDischarges, hguard, h]

/-- The composite direction: a released definite alias with no provenance is
    refused **even under a guard**. This is the shape card ALIAS-LOCALS
    measured, `one = b_open(...); two = one; if (one != two) { b_release(one);
    b_probe(two); }`. -/
theorem a_released_definite_alias_refuses_under_a_guard {c : Classes} {s : State} {x y : Name}
    (hx : x ∈ s.released)
    (hpeer : peer c y x = true)
    (halias : definitelyAliased s y x = true)
    (hprov : dischargedByProvenance s y = false) :
    refuses c s y = true :=
  a_released_peer_refuses_the_read hx hpeer (a_definite_alias_defeats_the_guard halias) hprov

/-- The exception is load-bearing and is not vacuous: one state, one pair, and
    the guard discharges it only when the bindings do not make it definite.
    Without this, `a_definite_alias_defeats_the_guard` would hold of a rule that
    never found a definite alias at all. -/
theorem the_definite_alias_exception_is_load_bearing :
    ∃ (c : Classes) (s : State) (y x : Name),
      dischargedByGuard s y x = true
        ∧ refuses c s y = true
        ∧ refuses c { s with bound := fun _ => none } y = false := by
  refine ⟨{ pointed := fun _ => [.record 0] },
          { released := [0], distinct := [(0, 1)],
            bound := fun _ => some { site := some 5, bodyMade := false, live := false } },
          1, 0, ?_, ?_, ?_⟩ <;>
    simp [refuses, dischargedByProvenance, peer, sameTag, related, guardDischarges, dischargedByGuard,
      definitelyAliased, denotes, normalize]

/-- The definite-alias kind **refines** the peer relation and never widens it:
    a pair the declared types do not relate stays unrelated however definite the
    projection's bindings are (`C02-P-ALIAS-UNTYPED`, retained). -/
theorem a_definite_alias_of_untyped_names_still_refuses_nothing {c : Classes} {s : State}
    {y : Name} (hy : c.pointed y = []) : refuses c s y = false := by
  simp only [refuses, Bool.and_eq_false_iff, List.any_eq_false]
  exact Or.inr (fun z _ => by simp [an_untyped_name_is_never_a_peer hy])

/-! ## Which accesses carry the obligation

Card **UNREAD-MEMBER-SPELLINGS**. `p->f`, `(*p).f`, `p[i].f` and `*p` read the
record `p` points to (C11 6.5.2.1p2, 6.5.2.3p4). Rust
`may_alias::carries_obligation`, shared vectors
`tests/vectors/record_access_obligation.vectors.json`. That Clang's tree gives
the first step is a review premise (trust boundary 28). -/

/-- The first step of an access from a name. -/
inductive Step where
  | arrow
  | star
  | element
  | dot
  deriving DecidableEq, Repr

def carries (step : Step) (recordPointer : Bool) : Bool :=
  match step with
  | .arrow => true
  | .star => recordPointer
  | .element => recordPointer
  | .dot => false

/-- Whether an access from `y` that starts with `step` is refused. -/
def refusesAccess (c : Classes) (s : State) (y : Name) (step : Step) : Bool :=
  carries step true && refuses c s y

/-- Every dereference of a record pointer is refused exactly as `y->f` is. -/
theorem every_dereference_is_refused_as_the_arrow (c : Classes) (s : State) (y : Name)
    (step : Step) (h : step ≠ .dot) :
    refusesAccess c s y step = refusesAccess c s y .arrow := by
  cases step <;> simp_all [refusesAccess, carries]

/-- The reading before the card, `->` only, let `p[i].f` pass. -/
theorem the_arrow_reading_missed_an_element :
    (Step.element == .arrow) = false ∧ carries .element true = true := by
  decide

/-! ## Record reads that start from no parameter or local

Cards **MAY-ALIAS-FILE-SCOPE-NAME**, **MAY-ALIAS-LOADED-POINTER** and
**MAY-ALIAS-POINTER-MEMBER-TEST**. Rust
`legacy_source_record_reads` and `may_alias::source_read_obliges`, shared vectors
`tests/vectors/record_access_obligation.vectors.json`. That Clang's tree gives
each read, its record and its place among the releases is a review premise
(trust boundary 28). -/

/-- What a release goes through: a name, by where it is declared, or a place
    with no name (`h->m`), which the model gives a name of its own. -/
inductive Scope where
  | own
  | file
  | place
  deriving DecidableEq, Repr

/-- What a record is read through: a name of the body, a file-scope name, a
    name of the body that only loads the pointer or is viewed as another
    record, and a pointer that has no name. -/
inductive Through where
  | own
  | file
  | toLoad
  | loaded
  deriving DecidableEq, Repr

/-- Whether a release through a name of `peer` can leave the read unresolved
    here. -/
def sourceReadObliges : Through → Scope → Bool
  -- MAY-ALIAS-RELEASED-PLACE
  | _, .place => true

  -- MAY-ALIAS-FILE-SCOPE-NAME
  | .file, _ => true
  | .own, .file => true
  | .toLoad, .file => true

  -- MAY-ALIAS-POINTER-MEMBER-TEST
  | .own, .own => true

  -- MAY-ALIAS-LOADED-POINTER
  | .toLoad, .own => true
  | .loaded, _ => true

/-- One record read of the source. -/
structure SourceRead where
  through : Through
  pointee : Pointed
  /-- The parameter or local it is read through, if any. -/
  name : Option Name
  /-- It is read at that name's own value, and its peers are names of the body. -/
  comparable : Bool

/-- Whether releasing `x` can compromise the read. A release through the name
    that is read is judged by that name's own rule. A name declared both in the
    body and at file scope is two names here. -/
def sourcePeer (c : Classes) (scope : Name → Scope) (r : SourceRead) (x : Name) : Bool :=
  !(r.name == some x) && sourceReadObliges r.through (scope x)
    && (c.pointed x).any (related r.pointee)

/-- Whether the read is refused here. -/
def refusesSource (c : Classes) (scope : Name → Scope) (s : State) (r : SourceRead) : Bool :=
  !(r.name.elim false (dischargedByProvenance s))
    && s.released.any (fun x => sourcePeer c scope r x
      && !(r.comparable && r.name.elim false (fun y => guardDischarges s y x)))

/-- A class names the record `t`, or may alias any object type (character or
    unread). -/
def Pointed.mayBe : Pointed → Tag → Prop
  | .record u, t => u = t
  | .scalar _, _ => False
  | .character, _ => True
  | .unread, _ => True

theorem classes_of_one_object_are_related {a b : Pointed} {t : Tag}
    (ha : a.mayBe t) (hb : b.mayBe t) : related a b = true := by
  cases a <;> cases b <;> simp_all [Pointed.mayBe, related]

/-- **Fail-closed**: a read with no name of the body has no discharge. When a
    released name and the read may point to one object, of record `t`, the read
    is refused. -/
theorem a_nameless_read_of_a_released_object_is_refused {c : Classes} {scope : Name → Scope}
    {s : State} {r : SourceRead} {x : Name} {p : Pointed} {t : Tag}
    (hname : r.name = none) (hobliges : sourceReadObliges r.through (scope x) = true)
    (hreleased : x ∈ s.released) (hx : p ∈ c.pointed x)
    (hp : p.mayBe t) (hr : r.pointee.mayBe t) : refusesSource c scope s r = true := by
  have hany : (c.pointed x).any (related r.pointee) = true :=
    List.any_eq_true.mpr ⟨p, hx, classes_of_one_object_are_related hr hp⟩
  have hall : s.released.any (fun x => sourcePeer c scope r x) = true :=
    List.any_eq_true.mpr ⟨x, hreleased, by simp [sourcePeer, hname, hobliges, hany]⟩
  simpa [refusesSource, hname] using hall

/-- Another record is never refused. -/
theorem a_source_read_of_another_record_is_not_refused {c : Classes} {scope : Name → Scope}
    {s : State} {r : SourceRead} {t : Tag} (hr : r.pointee = .record t)
    (h : ∀ x ∈ s.released, ∀ p ∈ c.pointed x, ∃ u, p = .record u ∧ t ≠ u) :
    refusesSource c scope s r = false := by
  have hnone : ∀ x ∈ s.released, (c.pointed x).any (related r.pointee) = false := by
    intro x hx
    rw [List.any_eq_false]
    intro p hp
    obtain ⟨u, rfl, hne⟩ := h x hx p hp
    simp [hr, related, hne]
  have : s.released.any (fun x => sourcePeer c scope r x
      && !(r.comparable && r.name.elim false (fun y => guardDischarges s y x))) = false := by
    rw [List.any_eq_false]
    intro x hx
    simp [sourcePeer, hnone x hx]
  rw [refusesSource, this, Bool.and_false]

/-- With no release on the path nothing is refused. -/
theorem no_release_refuses_no_source_read (c : Classes) (scope : Name → Scope) (s : State)
    (r : SourceRead) (h : s.released = []) : refusesSource c scope s r = false := by
  simp [refusesSource, h]

/-- A file-scope name is related to a release through any name, and a release
    through a file-scope name to a read through any other name. -/
theorem a_file_scope_name_obliges (peer : Scope) :
    sourceReadObliges .file peer = true ∧ sourceReadObliges .own .file = true
      ∧ sourceReadObliges .toLoad .file = true :=
  ⟨by cases peer <;> rfl, rfl, rfl⟩

/-- `k_free(q); return g->n;`: `g` is at file scope and has no class of its own,
    so the rule over names related it to nothing. -/
theorem the_rule_over_names_missed_a_file_scope_read :
    let c : Classes := { pointed := fun n => if n = 0 then [] else [.record 2] }
    let s : State := recordRelease State.initial 1
    refuses c s 0 = false
      ∧ refusesSource c (fun _ => .own) s ⟨.file, .record 2, none, false⟩ = true := by
  decide

/-- A pointer with no name is related to a release through any name, and so is
    the name it is loaded through. -/
theorem a_loaded_read_obliges (peer : Scope) :
    sourceReadObliges .loaded peer = true ∧ sourceReadObliges .toLoad .own = true :=
  ⟨by cases peer <;> rfl, rfl⟩

/-- `k_free(q); return h->m->n;`: `h` (0) points to record 1, `q` (1) and `h->m`
    to record 2. The rule over names answered by silence. -/
theorem the_rule_over_names_missed_a_loaded_read :
    let c : Classes := { pointed := fun n => [.record (n + 1)] }
    let s : State := recordRelease State.initial 1
    refuses c s 0 = false
      ∧ refusesSource c (fun _ => .own) s ⟨.loaded, .record 2, none, false⟩ = true := by
  decide

/-- **Fail-closed**: a read through `y`, in a branch as anywhere, is refused
    when the released `x` may be its object and neither discharge holds. -/
theorem a_read_through_a_name_of_a_released_object_is_refused {c : Classes}
    {scope : Name → Scope} {s : State} {r : SourceRead} {x y : Name} {p : Pointed} {t : Tag}
    (hname : r.name = some y) (hne : x ≠ y)
    (hreleased : x ∈ s.released) (hx : p ∈ c.pointed x)
    (hp : p.mayBe t) (hr : r.pointee.mayBe t)
    (hprov : dischargedByProvenance s y = false)
    (hguard : r.comparable = true → guardDischarges s y x = false) :
    refusesSource c scope s r = true := by
  have hany : (c.pointed x).any (related r.pointee) = true :=
    List.any_eq_true.mpr ⟨p, hx, classes_of_one_object_are_related hr hp⟩
  have hobliges : sourceReadObliges r.through (scope x) = true := by
    cases r.through <;> cases scope x <;> rfl
  have hall : s.released.any (fun x => sourcePeer c scope r x
      && !(r.comparable && r.name.elim false (fun y => guardDischarges s y x))) = true := by
    refine List.any_eq_true.mpr ⟨x, hreleased, ?_⟩
    have hyx : ¬ y = x := fun h => hne h.symm
    cases hc : r.comparable with
    | false => simp [sourcePeer, hname, hyx, hobliges, hany]
    | true => simp [sourcePeer, hname, hyx, hobliges, hany, hguard hc]
  rw [refusesSource, hall]
  simp [hname, hprov]

/-- Between two names of the body the reader of the source refuses exactly what
    the rule over names does, with the same two discharges. It adds the reads
    the typed rules ask nothing about, and no other answer. -/
theorem a_source_read_of_a_name_is_refused_as_the_rule_over_names (c : Classes) (s : State)
    (y : Name) (p : Pointed) (hy : c.pointed y = [p]) :
    refusesSource c (fun _ => .own) s ⟨.own, p, some y, true⟩ = refuses c s y := by
  have hpeer : ∀ x, sourcePeer c (fun _ => .own) ⟨.own, p, some y, true⟩ x = peer c y x := by
    intro x
    by_cases h : y = x
    · subst h; simp [sourcePeer, peer]
    · have one : (y == x) = false := by simpa using h
      have other : (x == y) = false := by simpa using fun e : x = y => h e.symm
      simp [sourcePeer, peer, sameTag, sourceReadObliges, hy, one, other]
  simp [refusesSource, refuses, hpeer]

/-- `k_free(q); if (p->next)`: the typed rules lower the branch with no question
    about `p` (0). The read of the source is refused, and `p != q` discharges it. -/
theorem a_test_of_a_pointer_member_is_refused :
    let c : Classes := { pointed := fun _ => [.record 2] }
    let s : State := recordRelease State.initial 1
    let r : SourceRead := ⟨.own, .record 2, some 0, true⟩
    refusesSource c (fun _ => .own) s r = true
      ∧ refusesSource c (fun _ => .own) (assumeDistinct s 0 1) r = false := by
  decide

/-! ### Pointer inequality and element offset (card MAY-ALIAS-ELEMENT-INEQUALITY)

A pointer-inequality guard `p != q` separates the base pointer `p` from `q`,
not `p + i` or `p + 1` from `q`: `p != q` can hold while `p + i == q` (for
example, `p` points to element 0 and `q` points to element 1 of an array).
Therefore `p != q` may discharge a read only when the access is at exact
offset 0 (`p->n`, `(*p).n`, `p[0].n`, `0[p].n`); a non-zero or variable
offset (`p[i].n`, `p[1].n`, `(p + i)->n`, `(p + 1)->n`) is never
`comparable` and keeps the may-alias obligation.

Models `crates/qcore-c-gateway/src/may_alias.rs` (`offset_comparable`) and
`crates/qcore-c-gateway/src/legacy_source_record_reads.rs` (`Read.exact`,
`SourceRead.comparable`, `Walk::expression` on `ArraySubscriptExpr`,
`Walk::note_as` on `+`/`-`). -/

/-- How a record read offsets its base pointer. -/
inductive AccessOffset where
  /-- Exact offset 0: `p->n`, `(*p).n`, `p[0].n`, `0[p].n`. -/
  | exactZero
  /-- Non-zero or statically unknown offset: `p[1].n`, `p[i].n`, `(p + 1)->n`,
      `(p + i)->n`, `(p - 1)->n`. -/
  | nonZeroOrUnknown
  deriving DecidableEq, Repr

/-- Whether a read through an own name at `offset` against an own peer is
    eligible for discharge by a pointer-inequality guard `p != q`. -/
def offsetComparable : AccessOffset → Bool
  | .exactZero => true
  | .nonZeroOrUnknown => false

/-- The `SourceRead` for a read through an own name `y` of pointee `p` at
    `offset`. -/
def ownSourceReadAt (p : Pointed) (y : Name) (offset : AccessOffset) : SourceRead :=
  ⟨.own, p, some y, offsetComparable offset⟩

/-- Exact offset 0 is comparable under `p != q`. -/
theorem exact_zero_offset_is_comparable : offsetComparable .exactZero = true := rfl

/-- A non-zero or variable offset is never comparable under `p != q`. -/
theorem nonzero_or_unknown_offset_is_not_comparable :
    offsetComparable .nonZeroOrUnknown = false := rfl

/-- **Fail-closed (MAY-ALIAS-ELEMENT-INEQUALITY)**: a non-zero or variable
    offset read (`p[i].n`, `p[1].n`, `(p + i)->n`, `(p + 1)->n`) is STILL
    refused even under a pointer-inequality guard `p != q`. -/
theorem a_nonzero_offset_read_is_not_discharged_by_inequality {c : Classes}
    {scope : Name → Scope} {s : State} {x y : Name} {p rp : Pointed} {t : Tag}
    (hne : x ≠ y) (hreleased : x ∈ s.released) (hx : p ∈ c.pointed x)
    (hp : p.mayBe t) (hr : rp.mayBe t)
    (hprov : dischargedByProvenance s y = false) :
    refusesSource c scope (assumeDistinct s y x) (ownSourceReadAt rp y .nonZeroOrUnknown) = true :=
  a_read_through_a_name_of_a_released_object_is_refused
    (r := ownSourceReadAt rp y .nonZeroOrUnknown)
    rfl hne (by simpa [assumeDistinct] using hreleased) hx hp hr
    (by simpa [dischargedByProvenance, assumeDistinct] using hprov)
    (by intro hc; simp [ownSourceReadAt, offsetComparable] at hc)

/-- **Exact-zero control**: an exact offset 0 read (`p->n`, `(*p).n`, `p[0].n`)
    of an own name is discharged by `p != q` when `x` is the sole released peer
    and `y` and `x` are not definitely aliased. -/
theorem an_exact_zero_offset_read_is_discharged_by_inequality {c : Classes}
    {s : State} {x y : Name} {rp : Pointed}
    (hrel : s.released = [x])
    (hnotalias : definitelyAliased s y x = false) :
    refusesSource c (fun _ => .own) (assumeDistinct s y x)
      (ownSourceReadAt rp y .exactZero) = false := by
  have hguard : guardDischarges (assumeDistinct s y x) y x = true := by
    simp [guardDischarges, dischargedByGuard, assumeDistinct,
      definitelyAliased, denotes] at hnotalias ⊢
    exact hnotalias
  have hrel' : (assumeDistinct s y x).released = [x] := hrel
  simp [refusesSource, ownSourceReadAt, offsetComparable, hrel', hguard]

/-- Provenance on `y` (fresh body acquisition) still discharges a non-zero or
    variable offset read of `y`. -/
theorem provenance_still_discharges_nonzero_offset_read {c : Classes}
    {scope : Name → Scope} {s : State} {y : Name} {rp : Pointed}
    (hprov : dischargedByProvenance s y = true) :
    refusesSource c scope s (ownSourceReadAt rp y .nonZeroOrUnknown) = false := by
  simp [refusesSource, ownSourceReadAt, hprov]

/-- **Load-bearing witness**: under `k_free(q); if (p != q) ...`, an exact
    offset 0 read (`p->n`, `(*p).n`, `p[0].n`) is discharged, while a non-zero
    or variable offset read (`p[i].n`, `p[1].n`, `(p + i)->n`, `(p + 1)->n`) is
    refused. -/
theorem element_inequality_distinction_is_load_bearing :
    let c : Classes := { pointed := fun _ => [.record 2] }
    let s : State := assumeDistinct (recordRelease State.initial 1) 0 1
    refusesSource c (fun _ => .own) s (ownSourceReadAt (.record 2) 0 .exactZero) = false
      ∧ refusesSource c (fun _ => .own) s (ownSourceReadAt (.record 2) 0 .nonZeroOrUnknown) = true := by
  decide

/-! ### A release through a pointer with no name

Card **MAY-ALIAS-RELEASED-PLACE**. `k_free(h->m)` releases an object no declared
name need denote. The place is a member of `released` with the record of its
expression, so everything above holds of it. Rust
`legacy_source_record_reads::Walk::releases`. -/

/-- A released place is related to every read of its record. -/
theorem a_released_place_obliges (through : Through) :
    sourceReadObliges through .place = true := by
  cases through <;> rfl

/-- **Fail-closed**: `k_free(h->m); return q->n;`. The place `x` and the read may
    be one object, and `q` has no provenance. No inequality counts: the place
    can change after a test, so no such read is `comparable`. -/
theorem a_read_after_a_release_of_a_place_is_refused {c : Classes} {scope : Name → Scope}
    {s : State} {r : SourceRead} {x y : Name} {p : Pointed} {t : Tag}
    (hname : r.name = some y) (hne : x ≠ y) (hscope : scope x = .place)
    (hreleased : x ∈ s.released) (hx : p ∈ c.pointed x)
    (hp : p.mayBe t) (hr : r.pointee.mayBe t)
    (hcomparable : r.comparable = false) (hprov : dischargedByProvenance s y = false) :
    refusesSource c scope s r = true := by
  have hany : (c.pointed x).any (related r.pointee) = true :=
    List.any_eq_true.mpr ⟨p, hx, classes_of_one_object_are_related hr hp⟩
  have hyx : (y == x) = false := by simpa using fun e : y = x => hne e.symm
  have hall : s.released.any (fun x => sourcePeer c scope r x) = true :=
    List.any_eq_true.mpr ⟨x, hreleased, by
      simp [sourcePeer, hname, hyx, hscope, a_released_place_obliges, hany]⟩
  simpa [refusesSource, hname, hcomparable, hprov] using hall

/-- The object this body acquired is another one, whatever place was released. -/
theorem provenance_discharges_a_released_place {c : Classes} {scope : Name → Scope}
    {s : State} {r : SourceRead} {y : Name} (hname : r.name = some y)
    (hprov : dischargedByProvenance s y = true) : refusesSource c scope s r = false := by
  simp [refusesSource, hname, hprov]

/-- `h->m` (7) and `q` (1) point to record 2. The rule over names knows no class
    of a place, so it answered by silence. -/
theorem the_rule_over_names_missed_a_released_place :
    let names : Classes := { pointed := fun n => if n = 7 then [] else [.record 2] }
    let all : Classes := { pointed := fun _ => [.record 2] }
    let scope : Name → Scope := fun n => if n = 7 then .place else .own
    let s : State := recordRelease State.initial 7
    refuses names s 1 = false
      ∧ refusesSource all scope s ⟨.own, .record 2, some 1, false⟩ = true := by
  decide

/-! ### A release through a `void *`

Card **MAY-ALIAS-VOID-RELEASE**. `void *` has no declared pointee class
(`a_void_pointer_has_no_class`), so `k_free(v); return q->n;` answered `Safe`.
A released `void *` with no fresh local provenance is treated as `Pointed.unread`
(related to every classed pointee), while a freshly locally acquired `void *` or
a non-void typed pointer keeps its declared classes. Rust
`legacy_source_record_reads::require_void_releases` and
`legacy_transfer::has_fresh_local_void_provenance`. -/

/-- Effective pointee classes under card **MAY-ALIAS-VOID-RELEASE**: a released
    `void *` (`isVoid n = true`) with no fresh local provenance
    (`freshLocalVoid n = false`) gains `Pointed.unread`; a freshly locally
    acquired `void *` or non-void pointer keeps its declared classes. -/
def voidReleaseClasses (c : Classes) (isVoid freshLocalVoid : Name → Bool) : Classes where
  pointed n :=
    if isVoid n && !freshLocalVoid n then
      .unread :: c.pointed n
    else
      c.pointed n

/-- A released `void *` with no fresh local provenance carries `Pointed.unread`. -/
theorem a_void_release_without_provenance_is_unread {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {x : Name}
    (hvoid : isVoid x = true) (hfresh : freshLocalVoid x = false) :
    .unread ∈ (voidReleaseClasses c isVoid freshLocalVoid).pointed x := by
  simp [voidReleaseClasses, hvoid, hfresh]

/-- A freshly locally acquired `void *` keeps its declared classes unchanged. -/
theorem a_fresh_local_void_release_keeps_its_declared_classes {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {x : Name}
    (hfresh : freshLocalVoid x = true) :
    (voidReleaseClasses c isVoid freshLocalVoid).pointed x = c.pointed x := by
  simp [voidReleaseClasses, hfresh]

/-- A non-void pointer keeps its declared classes unchanged. -/
theorem a_non_void_release_keeps_its_declared_classes {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {x : Name}
    (hvoid : isVoid x = false) :
    (voidReleaseClasses c isVoid freshLocalVoid).pointed x = c.pointed x := by
  simp [voidReleaseClasses, hvoid]

/-- **Fail-closed**: a read through a name `y` after a release of a `void *` `x`
    with no fresh local provenance is refused when `y` is undischarged. -/
theorem a_void_release_without_provenance_refuses_any_record_read {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {scope : Name → Scope} {s : State}
    {r : SourceRead} {x y : Name} {t : Tag}
    (hname : r.name = some y) (hne : x ≠ y)
    (hvoid : isVoid x = true) (hfresh : freshLocalVoid x = false)
    (hreleased : x ∈ s.released) (hr : r.pointee.mayBe t)
    (hprov : dischargedByProvenance s y = false)
    (hguard : r.comparable = true → guardDischarges s y x = false) :
    refusesSource (voidReleaseClasses c isVoid freshLocalVoid) scope s r = true :=
  a_read_through_a_name_of_a_released_object_is_refused hname hne hreleased
    (a_void_release_without_provenance_is_unread hvoid hfresh) trivial hr hprov hguard

/-- **Fail-closed**: a nameless read (`g->n`, `h->m->n`) after a release of a
    `void *` `x` with no fresh local provenance is refused. -/
theorem a_nameless_read_after_a_void_release_is_refused {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {scope : Name → Scope} {s : State}
    {r : SourceRead} {x : Name} {t : Tag}
    (hname : r.name = none) (hobliges : sourceReadObliges r.through (scope x) = true)
    (hvoid : isVoid x = true) (hfresh : freshLocalVoid x = false)
    (hreleased : x ∈ s.released) (hr : r.pointee.mayBe t) :
    refusesSource (voidReleaseClasses c isVoid freshLocalVoid) scope s r = true :=
  a_nameless_read_of_a_released_object_is_refused hname hobliges hreleased
    (a_void_release_without_provenance_is_unread hvoid hfresh) trivial hr

/-- A freshly locally acquired `void *` (whose declared class is `[]`) does not
    refuse an unrelated record read. -/
theorem a_fresh_local_void_release_does_not_refuse_unrelated_record {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {scope : Name → Scope} {s : State}
    {r : SourceRead} {x : Name}
    (hx : c.pointed x = []) (hfresh : freshLocalVoid x = true) (hrel : s.released = [x]) :
    refusesSource (voidReleaseClasses c isVoid freshLocalVoid) scope s r = false := by
  simp [refusesSource, sourcePeer, hrel,
    a_fresh_local_void_release_keeps_its_declared_classes hfresh, hx]

/-- **Monotonicity (fail-closed)**: adding `void *` release handling only adds
    refusals and never flips a previously refused read to `false`. -/
theorem void_release_only_adds_refusals {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {scope : Name → Scope} {s : State} {r : SourceRead}
    (h : refusesSource c scope s r = true) :
    refusesSource (voidReleaseClasses c isVoid freshLocalVoid) scope s r = true := by
  simp only [refusesSource, Bool.and_eq_true, List.any_eq_true] at h ⊢
  refine ⟨h.1, ?_⟩
  obtain ⟨x, hx, hpeer⟩ := h.2
  refine ⟨x, hx, ?_⟩
  simp only [sourcePeer, Bool.and_eq_true, List.any_eq_true] at hpeer ⊢
  refine ⟨⟨hpeer.1.1, ?_⟩, hpeer.2⟩
  obtain ⟨p, hp, hrel⟩ := hpeer.1.2
  refine ⟨p, ?_, hrel⟩
  dsimp only [voidReleaseClasses]
  split
  · exact List.mem_cons_of_mem _ hp
  · exact hp

/-- Provenance on the read target `y` still discharges a released `void *`. -/
theorem provenance_of_read_still_discharges_a_void_release {c : Classes}
    {isVoid freshLocalVoid : Name → Bool} {scope : Name → Scope} {s : State}
    {r : SourceRead} {y : Name}
    (hname : r.name = some y) (hprov : dischargedByProvenance s y = true) :
    refusesSource (voidReleaseClasses c isVoid freshLocalVoid) scope s r = false := by
  simp [refusesSource, hname, hprov]

/-- `int w(void *v, struct s *q) { k_free(v); return q->n; }`: before this card
    `v` (0) had class `[]` and `q` (1) was not refused; with `voidReleaseClasses`,
    `v` without fresh local provenance refuses `q`, while fresh local provenance
    on `v` preserves silence. -/
theorem the_rule_before_void_release_missed_a_released_void_pointer :
    let c : Classes := { pointed := fun n => if n = 0 then [] else [.record 2] }
    let s : State := recordRelease State.initial 0
    let r : SourceRead := ⟨.own, .record 2, some 1, true⟩
    refusesSource c (fun _ => .own) s r = false
      ∧ refusesSource (voidReleaseClasses c (fun n => n == 0) (fun _ => false))
          (fun _ => .own) s r = true
      ∧ refusesSource (voidReleaseClasses c (fun n => n == 0) (fun n => n == 0))
          (fun _ => .own) s r = false := by
  decide

/-! ### A release inside a same-TU callee

Card **MAY-ALIAS-RELEASED-IN-CALLEE**. With `static void d(struct h *p) { k_free(p->m); }`
in the unit, `int w(struct h *h, struct s *q) { d(h); return q->n; }` answered
`Safe` because `d`'s summary stated nothing of the record type of `p->m`.
A callee summary carries the record types its body releases through its formals
(including transitively across same-TU helpers), and a call of it in a caller is
treated as a release of a place (`Scope.place`) of each such record type. Rust
`legacy_source_record_reads::callee_released_records` and `Walk::releases`. -/

/-- Effective pointee classes under card **MAY-ALIAS-RELEASED-IN-CALLEE**: a
    call to a same-TU callee whose summary releases `releasedRecords` through
    its formals (or transitively through helpers) attaches those pointee classes
    to the callee's released place `calleePlace`. -/
def calleeSummaryClasses (c : Classes) (calleePlace : Name)
    (releasedRecords : List Pointed) : Classes where
  pointed n :=
    if n == calleePlace then
      releasedRecords ++ c.pointed n
    else
      c.pointed n

/-- Scope map treating `calleePlace` as a released place (`Scope.place`). -/
def calleeSummaryScope (scope : Name → Scope) (calleePlace : Name) : Name → Scope :=
  fun n => if n == calleePlace then .place else scope n

/-- Transitive record-type union of a callee's direct non-formal releases and
    those of a same-TU helper it calls. -/
def calleeTransitiveRecords (direct helper : List Pointed) : List Pointed :=
  direct ++ helper

/-- Every record type carried by a callee summary belongs to the callee place's
    pointee classes. -/
theorem a_callee_released_member_is_in_place_classes {c : Classes}
    {calleePlace : Name} {releasedRecords : List Pointed} {p : Pointed}
    (hp : p ∈ releasedRecords) :
    p ∈ (calleeSummaryClasses c calleePlace releasedRecords).pointed calleePlace := by
  simp [calleeSummaryClasses, List.mem_append, hp]

/-- How a callee's automatic local is declared: initialised by a call that
    returns a fresh owned object, without an initialiser, or otherwise (another
    initialiser, or a static, extern or thread-local object). -/
inductive CalleeDeclared where
  | freshCall
  | noInitialiser
  | other
  deriving DecidableEq, Repr

/-- `legacy_source_record_reads::collect_fresh_locals`: the local holds only
    objects the callee itself acquired. `assigned` says of each assignment
    whether its value is a fresh owned call's result; `mutated` is a step, a
    compound assignment or a taken address. A release of such a local states no
    record to the caller. -/
def holdsFresh (declared : CalleeDeclared) (assigned : List Bool) (mutated : Bool) : Bool :=
  !mutated && assigned.all id &&
    match declared with
    | .freshCall => true
    | .noInitialiser => !assigned.isEmpty
    | .other => false

/-- `T *ch = k_new();` and `T *ch; ch = k_new();` are read alike. -/
theorem an_assigned_fresh_result_is_the_initialised_one :
    holdsFresh .noInitialiser [true] false = holdsFresh .freshCall [] false := rfl

/-- One assignment of any other value withholds the local. -/
theorem another_assigned_value_withholds_the_fresh_local (declared : CalleeDeclared)
    (assigned : List Bool) (mutated : Bool) (h : false ∈ assigned) :
    holdsFresh declared assigned mutated = false := by
  have : assigned.all id = false := by
    rw [List.all_eq_false]
    exact ⟨false, h, by decide⟩
  simp [holdsFresh, this]

theorem a_mutated_or_otherwise_declared_local_is_not_fresh (declared : CalleeDeclared)
    (assigned : List Bool) (mutated : Bool) (h : mutated = true ∨ declared = .other) :
    holdsFresh declared assigned mutated = false := by
  rcases h with h | h <;> subst h <;> simp [holdsFresh]

/-- A local never given a value is not fresh: nothing says what it holds. -/
theorem an_unassigned_local_is_not_fresh (mutated : Bool) :
    holdsFresh .noInitialiser [] mutated = false := by
  cases mutated <;> rfl

/-- **Fail-closed**: `d(h); return q->n;` where `d` releases a member `p->m`
    whose record `t` matches `q`'s read, and `q` has no fresh provenance. -/
theorem a_callee_released_member_refuses_matching_read {c : Classes}
    {scope : Name → Scope} {s : State} {r : SourceRead}
    {calleePlace y : Name} {releasedRecords : List Pointed} {p : Pointed} {t : Tag}
    (hname : r.name = some y) (hne : calleePlace ≠ y)
    (hreleased : calleePlace ∈ s.released) (hmem : p ∈ releasedRecords)
    (hp : p.mayBe t) (hr : r.pointee.mayBe t)
    (hcomparable : r.comparable = false) (hprov : dischargedByProvenance s y = false) :
    refusesSource (calleeSummaryClasses c calleePlace releasedRecords)
      (calleeSummaryScope scope calleePlace) s r = true :=
  a_read_after_a_release_of_a_place_is_refused hname hne
    (by simp [calleeSummaryScope]) hreleased
    (a_callee_released_member_is_in_place_classes hmem) hp hr hcomparable hprov

/-- **Transitive soundness**: if helper `d1` releases record `t` and `d2` calls
    `d1`, calling `d2` refuses a matching record read of `q`. -/
theorem a_callee_released_member_transitively_refuses {c : Classes}
    {scope : Name → Scope} {s : State} {r : SourceRead}
    {calleePlace y : Name} {direct helper : List Pointed} {p : Pointed} {t : Tag}
    (hname : r.name = some y) (hne : calleePlace ≠ y)
    (hreleased : calleePlace ∈ s.released) (hmem : p ∈ helper)
    (hp : p.mayBe t) (hr : r.pointee.mayBe t)
    (hcomparable : r.comparable = false) (hprov : dischargedByProvenance s y = false) :
    refusesSource (calleeSummaryClasses c calleePlace (calleeTransitiveRecords direct helper))
      (calleeSummaryScope scope calleePlace) s r = true :=
  a_callee_released_member_refuses_matching_read hname hne hreleased
    (by simp [calleeTransitiveRecords, List.mem_append, hmem]) hp hr hcomparable hprov

/-- A callee releasing only record `t1` does not refuse a read of an unrelated
    record `t2 ≠ t1`. -/
theorem a_callee_released_member_does_not_refuse_unrelated_record {c : Classes}
    {scope : Name → Scope} {s : State} {r : SourceRead}
    {calleePlace : Name} {t1 t2 : Tag}
    (hnone : c.pointed calleePlace = []) (hrel : s.released = [calleePlace])
    (hpointee : r.pointee = .record t2) (hne : t2 ≠ t1) :
    refusesSource (calleeSummaryClasses c calleePlace [.record t1])
      (calleeSummaryScope scope calleePlace) s r = false := by
  have hneq : (t2 == t1) = false := beq_false_of_ne hne
  simp [refusesSource, sourcePeer, hrel, calleeSummaryClasses, hnone, hpointee, related, hneq]

/-- Fresh local provenance on the read target `y` still discharges a callee's
    released place. -/
theorem provenance_discharges_a_callee_released_member {c : Classes}
    {scope : Name → Scope} {s : State} {r : SourceRead}
    {calleePlace y : Name} {releasedRecords : List Pointed}
    (hname : r.name = some y) (hprov : dischargedByProvenance s y = true) :
    refusesSource (calleeSummaryClasses c calleePlace releasedRecords)
      (calleeSummaryScope scope calleePlace) s r = false :=
  provenance_discharges_a_released_place hname hprov

/-- **Monotonicity (fail-closed)**: adding callee-released record types only
    adds refusals and never flips a previously refused read to `false`. -/
theorem callee_released_member_only_adds_refusals {c : Classes}
    {scope : Name → Scope} {s : State} {r : SourceRead}
    {calleePlace : Name} {releasedRecords : List Pointed}
    (h : refusesSource c scope s r = true) :
    refusesSource (calleeSummaryClasses c calleePlace releasedRecords)
      (calleeSummaryScope scope calleePlace) s r = true := by
  simp only [refusesSource, Bool.and_eq_true, List.any_eq_true] at h ⊢
  refine ⟨h.1, ?_⟩
  obtain ⟨x, hx, hpeer⟩ := h.2
  refine ⟨x, hx, ?_⟩
  simp only [sourcePeer, Bool.and_eq_true, List.any_eq_true] at hpeer ⊢
  refine ⟨⟨?_, ?_⟩, hpeer.2⟩
  · dsimp only [calleeSummaryScope]
    split
    · exact ⟨hpeer.1.1.1, a_released_place_obliges r.through⟩
    · exact hpeer.1.1
  · obtain ⟨p, hp, hrel⟩ := hpeer.1.2
    refine ⟨p, ?_, hrel⟩
    dsimp only [calleeSummaryClasses]
    split
    · exact List.mem_append_right _ hp
    · exact hp

/-- Witness: `d(h); return q->n;` where `d` releases `p->m` (record 2) and `h`
    has record 1 (`d`'s summary previously recorded nothing of record 2 for
    callee place 9, so reading `q` of record 2 answered `false`, and now
    answers `true` while an unrelated record 3 stays `false`). -/
theorem the_rule_before_callee_release_missed_member_release :
    let c : Classes := { pointed := fun n => if n = 9 then [] else if n = 1 then [.record 2] else [.record 3] }
    let s : State := recordRelease State.initial 9
    let rq : SourceRead := ⟨.own, .record 2, some 1, false⟩
    let rr : SourceRead := ⟨.own, .record 3, some 2, false⟩
    refusesSource c (fun _ => .own) s rq = false
      ∧ refusesSource (calleeSummaryClasses c 9 [.record 2])
          (calleeSummaryScope (fun _ => .own) 9) s rq = true
      ∧ refusesSource (calleeSummaryClasses c 9 [.record 2])
          (calleeSummaryScope (fun _ => .own) 9) s rr = false := by
  decide

/-! ### A block that ends in `return`

Two statements on one line are told apart by the source. A release in a block
whose last statement is `return`, with no jump in it, never precedes a read
outside that block in one run of the body: control that is in the block leaves
the function (`legacy_source_record_reads::is_left_by_return`). -/

/-- The statements the reading tells apart. `jump` is any statement that leaves
    its block without returning: `break`, `continue`, `goto`. -/
inductive Block where
  | step
  | ret
  | jump
  | seq (first rest : Block)
  | branch (yes no : Block)
  | loop (body : Block)

/-- How one finished run of a statement ends. -/
inductive Exit where
  | normal
  | returned
  | jumped
  deriving DecidableEq

/-- The finished runs. A run that never ends reaches nothing after it. A jump
    in a loop may end the loop or leave it for a label outside. -/
inductive Runs : Block → Exit → Prop where
  | step : Runs .step .normal
  | ret : Runs .ret .returned
  | jump : Runs .jump .jumped
  | seqOn {a b : Block} {e : Exit} : Runs a .normal → Runs b e → Runs (.seq a b) e
  | seqOff {a b : Block} {e : Exit} : Runs a e → e ≠ .normal → Runs (.seq a b) e
  | yes {a b : Block} {e : Exit} : Runs a e → Runs (.branch a b) e
  | no {a b : Block} {e : Exit} : Runs b e → Runs (.branch a b) e
  | loopEnd {a : Block} : Runs (.loop a) .normal
  | loopOn {a : Block} {e : Exit} : Runs a .normal → Runs (.loop a) e → Runs (.loop a) e
  | loopReturn {a : Block} : Runs a .returned → Runs (.loop a) .returned
  | loopBreak {a : Block} : Runs a .jumped → Runs (.loop a) .normal
  | loopJump {a : Block} : Runs a .jumped → Runs (.loop a) .jumped

/-- No jump stands in the statement. -/
def Block.jumpFree : Block → Bool
  | .step | .ret => true
  | .jump => false
  | .seq a b | .branch a b => a.jumpFree && b.jumpFree
  | .loop a => a.jumpFree

theorem a_jump_free_run_does_not_jump {b : Block} {e : Exit} (run : Runs b e) :
    b.jumpFree = true → e ≠ .jumped := by
  induction run with
  | step | ret | loopEnd | loopReturn _ _ | loopBreak _ _ => intro _ h; cases h
  | jump => intro h; cases h
  | seqOn _ _ _ ih => intro h; exact ih (Bool.and_eq_true_iff.mp h).2
  | seqOff _ _ ih => intro h; exact ih (Bool.and_eq_true_iff.mp h).1
  | yes _ ih => intro h; exact ih (Bool.and_eq_true_iff.mp h).1
  | no _ ih => intro h; exact ih (Bool.and_eq_true_iff.mp h).2
  | loopOn _ _ _ ih => intro h; exact ih h
  | loopJump _ ih => intro h; exact ih h

/-- Every finished run of such a block returns from the function, so nothing
    after the block runs once control is in it. -/
theorem a_block_that_ends_in_return_is_left_by_return {b : Block} {e : Exit}
    (free : b.jumpFree = true) (run : Runs (.seq b .ret) e) : e = .returned := by
  cases run with
  | seqOn _ last => cases last; rfl
  | seqOff first off =>
    cases e with
    | normal => exact absurd rfl off
    | returned => rfl
    | jumped => exact absurd rfl (a_jump_free_run_does_not_jump first free)

/-- The jump premise is load-bearing: `{ break; return; }` is left by the jump. -/
theorem a_jump_leaves_the_block_without_returning :
    Runs (.seq .jump .ret) .jumped :=
  .seqOff .jump (by decide)

/-! ## Which node a read stands at, where statements share a line

The nodes know their lines only. The two theorems leave out a node that cannot
be the read's: the source orders the read and a call, and the node is reached
in the other order. `cut` holds of the edges that leave the call's nodes, or of
the edge into one arm of a test. -/

/-- A path of the graph `step`, with its edges. -/
inductive Path (step : Nat → Nat → Prop) : Nat → Nat → List (Nat × Nat) → Prop where
  | here {a : Nat} : Path step a a []
  | next {a b c : Nat} {edges : List (Nat × Nat)} :
      step a b → Path step b c edges → Path step a c ((a, b) :: edges)

theorem paths_compose {step : Nat → Nat → Prop} {a b c : Nat} {xs ys : List (Nat × Nat)}
    (first : Path step a b xs) (second : Path step b c ys) : Path step a c (xs ++ ys) := by
  induction first with
  | here => exact second
  | next edge _ ih => exact .next edge (ih second)

/-- A node behind an edge of the call has a path through that edge, so it is not
    the node of a read that every path reaches before the call. -/
theorem a_node_after_a_call_has_a_run_through_it {step : Nat → Nat → Prop}
    {cut : Nat × Nat → Prop} {entry call after node : Nat} {xs ys : List (Nat × Nat)}
    (to : Path step entry call xs) (edge : step call after) (leaves : cut (call, after))
    (on : Path step after node ys) :
    ¬ ∀ edges, Path step entry node edges → ∀ e ∈ edges, ¬ cut e := by
  intro before
  exact before _ (paths_compose to (.next edge on)) (call, after) (by simp) leaves

/-- A node the entry reaches without the cut has a path that never takes it, so
    it is not the node of a read that every path reaches through the cut. -/
theorem a_node_reached_around_the_cut_has_a_run_around_it {step : Nat → Nat → Prop}
    {cut : Nat × Nat → Prop} {entry node : Nat} {xs : List (Nat × Nat)}
    (around : Path (fun a b => step a b ∧ ¬ cut (a, b)) entry node xs) :
    ¬ ∀ edges, Path step entry node edges → ∃ e ∈ edges, cut e := by
  have avoids : Path step entry node xs ∧ ∀ e ∈ xs, ¬ cut e := by
    induction around with
    | here => exact ⟨.here, by simp⟩
    | next edge _ ih =>
      refine ⟨.next edge.1 ih.1, ?_⟩
      intro e member
      cases member with
      | head => exact edge.2
      | tail _ later => exact ih.2 e later
  intro through
  obtain ⟨e, member, taken⟩ := through xs avoids.1
  exact avoids.2 e member taken

/-! ## Released-here provenance discharge (card MAY-ALIAS-RELEASED-HERE)

`p = k_new(); … k_free(p); k = q->n;` with a formal or earlier-bound `q`:
the existing provenance discharge asks whether the *read* name `q` was acquired
by this body. Card **MAY-ALIAS-RELEASED-HERE** adds the dual discharge: if
every release of `p` on every path reaching the read was of a freshly acquired,
unescaped heap identity created by this body *after* `q` was last bound, then
`q` cannot alias any object `p` released, so the release leaves `q` alone.

Every path where `p` was not fresh, where `p` escaped before release, where `q`
was rebound (e.g. `q = p`) after `p` was acquired, or where the custody state
marks `p` and `q` definitely aliased stays fail-closed.

Models `crates/qcore-c-gateway/src/may_alias.rs` (`record_fresh_acquisition`,
`record_rebind_for_fresh`, `record_escape_for_fresh`,
`record_release_provenance`, `join_release_provenance`,
`released_here_discharges`) and `legacy_transfer::distinct_by_released_here`. -/

/-- Whether a plain name currently MUST hold a freshly acquired, unescaped heap
    identity created by this body, together with the plain names that MAY have
    been rebound since that acquisition. -/
inductive FreshStatus where
  | fresh (tainted : List Name)
  | notFresh
  deriving DecidableEq, Repr

/-- Join in the freshness lattice: `Fresh(T1) ⊔ Fresh(T2) = Fresh(T1 ∪ T2)`,
    anything with `NotFresh` is `NotFresh`. -/
def FreshStatus.join : FreshStatus → FreshStatus → FreshStatus
  | .fresh t1, .fresh t2 => .fresh (t1 ++ t2)
  | _, _ => .notFresh

/-- Per-name release provenance lattice:
    `NotReleased < FreshReleased(T) < UnrestrictedReleased`. -/
inductive ReleaseStatus where
  | notReleased
  | freshReleased (tainted : List Name)
  | unrestrictedReleased
  deriving DecidableEq, Repr

/-- Join in the release-provenance lattice. -/
def ReleaseStatus.join : ReleaseStatus → ReleaseStatus → ReleaseStatus
  | .notReleased, r => r
  | r, .notReleased => r
  | .freshReleased t1, .freshReleased t2 => .freshReleased (t1 ++ t2)
  | _, _ => .unrestrictedReleased

/-- Whether `r` records at least one release. -/
def ReleaseStatus.isReleased : ReleaseStatus → Bool
  | .notReleased => false
  | .freshReleased _ => true
  | .unrestrictedReleased => true

/-- One path's may-alias facts extended with released-here provenance. -/
structure ReleasedHereState where
  fresh : Name → FreshStatus
  rel : Name → ReleaseStatus
  distinct : List (Name × Name)
  bound : Name → Option Binding

/-- Initial state: nothing fresh, nothing released, nothing proved, nothing bound. -/
def ReleasedHereState.initial : ReleasedHereState :=
  { fresh := fun _ => .notFresh,
    rel := fun _ => .notReleased,
    distinct := [],
    bound := fun _ => none }

/-- Single non-null identity bound to `n`. -/
def denotesRH (s : ReleasedHereState) (n : Name) : Option Site :=
  (s.bound n).bind (fun b => b.site)

/-- Definite alias in `ReleasedHereState`. -/
def definitelyAliasedRH (s : ReleasedHereState) (y x : Name) : Bool :=
  match denotesRH s y, denotesRH s x with
  | some a, some b => a == b
  | _, _ => false

/-- Provenance discharge on the read name `y`. -/
def dischargedByProvenanceRH (s : ReleasedHereState) (y : Name) : Bool :=
  match s.bound y with
  | some b => b.site.isSome && b.bodyMade && b.live
  | none => false

/-- Guard discharge with definite-alias exception. -/
def guardDischargesRH (s : ReleasedHereState) (y x : Name) : Bool :=
  decide (normalize y x ∈ s.distinct) && !definitelyAliasedRH s y x

/-- Card **MAY-ALIAS-RELEASED-HERE**: whether every release of `x` on every
    path reaching this point was of a freshly acquired, unescaped body identity
    created after `y` was last bound, and `y` and `x` are not definitely
    aliased. -/
def releasedHereDischarges (s : ReleasedHereState) (y x : Name) : Bool :=
  match s.rel x with
  | .freshReleased tainted => !(decide (y ∈ tainted)) && !definitelyAliasedRH s y x
  | _ => false

/-- Whether releasing peer `x` refuses a read of `y` in `ReleasedHereState`. -/
def refusesPeerRH (c : Classes) (s : ReleasedHereState) (y x : Name) : Bool :=
  !dischargedByProvenanceRH s y
    && (s.rel x).isReleased
    && peer c y x
    && !guardDischargesRH s y x
    && !releasedHereDischarges s y x

/-- Record a fresh heap acquisition into `p`: `p` starts with an empty tainted
    set, and every other currently-fresh name adds `p` to its tainted set. -/
def acquireFresh (s : ReleasedHereState) (p : Name) : ReleasedHereState :=
  { s with
    fresh := fun n =>
      if n == p then .fresh []
      else match s.fresh n with
           | .fresh t => .fresh (p :: t)
           | .notFresh => .notFresh,
    distinct := s.distinct.filter (fun pair => !(pair.1 == p) && !(pair.2 == p)) }

/-- Record a non-fresh rebinding of `n` (including `n = p`): `n` loses freshness,
    every currently-fresh name adds `n` to its tainted set, and guards
    mentioning `n` are dropped. -/
def rebindNonFresh (s : ReleasedHereState) (n : Name) : ReleasedHereState :=
  { s with
    fresh := fun m =>
      if m == n then .notFresh
      else match s.fresh m with
           | .fresh t => .fresh (n :: t)
           | .notFresh => .notFresh,
    distinct := s.distinct.filter (fun pair => !(pair.1 == n) && !(pair.2 == n)) }

/-- Record that `p` may have escaped (stored into memory, consumed, retained,
    or passed to an unmodeled effect): `p` loses freshness. -/
def escapeFresh (s : ReleasedHereState) (p : Name) : ReleasedHereState :=
  { s with
    fresh := fun n => if n == p then .notFresh else s.fresh n }

/-- Record a release of `p`, joining its release provenance in the lattice
    `NotReleased < FreshReleased(T) < UnrestrictedReleased`. -/
def releaseWithProvenance (s : ReleasedHereState) (p : Name) : ReleasedHereState :=
  let contribution : ReleaseStatus :=
    match s.fresh p with
    | .fresh t => .freshReleased t
    | .notFresh => .unrestrictedReleased
  { s with
    fresh := fun n => if n == p then .notFresh else s.fresh n,
    rel := fun n => if n == p then (s.rel n).join contribution else s.rel n }

/-- Join two incoming `ReleasedHereState` paths. -/
def joinRH (s t : ReleasedHereState) : ReleasedHereState :=
  { fresh := fun n => (s.fresh n).join (t.fresh n),
    rel := fun n => (s.rel n).join (t.rel n),
    distinct := s.distinct.filter (fun pair => decide (pair ∈ t.distinct)),
    bound := s.bound }

/-- **Headline positive theorem**: acquiring `p` freshly and releasing `p`
    without rebinding `q` (and with no definite alias) discharges `q` against
    `p`'s release. -/
theorem fresh_release_discharges_untainted_peer {c : Classes} {s : ReleasedHereState}
    {p q : Name} (hrel : s.rel p = .notReleased)
    (hnotalias : definitelyAliasedRH s q p = false) :
    let s' := releaseWithProvenance (acquireFresh s p) p
    releasedHereDischarges s' q p = true ∧ refusesPeerRH c s' q p = false := by
  intro s'
  have hda : definitelyAliasedRH s' q p = false := by
    simpa [s', definitelyAliasedRH, denotesRH, releaseWithProvenance, acquireFresh] using hnotalias
  have hdis : releasedHereDischarges s' q p = true := by
    rw [releasedHereDischarges]
    have hrel' : s'.rel p = .freshReleased [] := by
      simp [s', releaseWithProvenance, acquireFresh, ReleaseStatus.join, hrel]
    simp [hrel', hda]
  exact ⟨hdis, by simp [refusesPeerRH, hdis]⟩

/-- **Fail-closed on copy/rebind**: if `q` is rebound (e.g. `q = p`) after `p`
    is freshly acquired and before `p` is released, `q` is tainted and the
    release is NOT discharged; a peer read of `q` is refused. -/
theorem rebind_after_acquire_taints_and_refuses {c : Classes} {s : ReleasedHereState}
    {p q : Name} (hne : p ≠ q)
    (hpeer : peer c q p = true)
    (hprov : dischargedByProvenanceRH s q = false)
    (hguard : guardDischargesRH (releaseWithProvenance (rebindNonFresh (acquireFresh s p) q) p) q p = false) :
    let s' := releaseWithProvenance (rebindNonFresh (acquireFresh s p) q) p
    releasedHereDischarges s' q p = false ∧ refusesPeerRH c s' q p = true := by
  intro s'
  have hprov' : dischargedByProvenanceRH s' q = false := by
    simpa [s', dischargedByProvenanceRH, releaseWithProvenance, rebindNonFresh, acquireFresh] using hprov
  have hrel_is : (s'.rel p).isReleased = true := by
    cases hr : s.rel p <;>
      simp [s', releaseWithProvenance, rebindNonFresh, acquireFresh, ReleaseStatus.join,
        ReleaseStatus.isReleased, hne, hr]
  have hdis : releasedHereDischarges s' q p = false := by
    cases hr : s.rel p <;>
      simp [s', releasedHereDischarges, releaseWithProvenance, rebindNonFresh, acquireFresh,
        ReleaseStatus.join, hne, hr]
  have hguard' : guardDischargesRH s' q p = false := hguard
  exact ⟨hdis, by simp [refusesPeerRH, hprov', hrel_is, hpeer, hguard', hdis]⟩

/-- **Fail-closed on non-fresh release**: releasing a name that is not known
    fresh moves it to `unrestrictedReleased` and never discharges any peer. -/
theorem non_fresh_release_never_discharges {c : Classes} {s : ReleasedHereState}
    {p q : Name} (hnotfresh : s.fresh p = .notFresh)
    (hpeer : peer c q p = true)
    (hprov : dischargedByProvenanceRH s q = false)
    (hguard : guardDischargesRH (releaseWithProvenance s p) q p = false) :
    let s' := releaseWithProvenance s p
    releasedHereDischarges s' q p = false ∧ refusesPeerRH c s' q p = true := by
  intro s'
  have hprov' : dischargedByProvenanceRH s' q = false := by
    simpa [s', dischargedByProvenanceRH, releaseWithProvenance] using hprov
  have hrel_is : (s'.rel p).isReleased = true := by
    cases hr : s.rel p <;>
      simp [s', releaseWithProvenance, ReleaseStatus.join, ReleaseStatus.isReleased, hnotfresh, hr]
  have hdis : releasedHereDischarges s' q p = false := by
    cases hr : s.rel p <;>
      simp [s', releasedHereDischarges, releaseWithProvenance, ReleaseStatus.join, hnotfresh, hr]
  have hguard' : guardDischargesRH s' q p = false := hguard
  exact ⟨hdis, by simp [refusesPeerRH, hprov', hrel_is, hpeer, hguard', hdis]⟩

/-- **Fail-closed on escape**: if `p` escapes before being released, freshness
    is cleared and the release does not discharge `q`. -/
theorem escape_invalidates_freshness {c : Classes} {s : ReleasedHereState}
    {p q : Name}
    (hpeer : peer c q p = true)
    (hprov : dischargedByProvenanceRH s q = false)
    (hguard : guardDischargesRH (releaseWithProvenance (escapeFresh (acquireFresh s p) p) p) q p = false) :
    let s' := releaseWithProvenance (escapeFresh (acquireFresh s p) p) p
    releasedHereDischarges s' q p = false ∧ refusesPeerRH c s' q p = true := by
  have hnf : (escapeFresh (acquireFresh s p) p).fresh p = .notFresh := by
    simp [escapeFresh]
  have hprov' : dischargedByProvenanceRH (escapeFresh (acquireFresh s p) p) q = false := by
    simpa [dischargedByProvenanceRH, escapeFresh, acquireFresh] using hprov
  exact non_fresh_release_never_discharges hnf hpeer hprov' hguard

/-- **Definite-alias exception**: a definite alias always defeats the
    released-here discharge, just as it defeats a pointer-inequality guard. -/
theorem definite_alias_defeats_released_here {s : ReleasedHereState} {y x : Name}
    (halias : definitelyAliasedRH s y x = true) :
    releasedHereDischarges s y x = false := by
  cases hr : s.rel x <;> simp [releasedHereDischarges, hr, halias]

/-- Joining a fresh release on one path with an unrestricted release on another
    path yields `unrestrictedReleased`, so no peer is discharged. -/
theorem join_of_fresh_and_unrestricted_is_unrestricted {s t : ReleasedHereState}
    {p q : Name} {tainted : List Name}
    (hs : s.rel p = .freshReleased tainted) (ht : t.rel p = .unrestrictedReleased) :
    (joinRH s t).rel p = .unrestrictedReleased
      ∧ releasedHereDischarges (joinRH s t) q p = false := by
  simp [joinRH, ReleaseStatus.join, releasedHereDischarges, hs, ht]

/-- Joining a fresh release on one path with `notReleased` on another path
    preserves the fresh release provenance (e.g. `if (c) { p = k_new(); k_free(p); }`). -/
theorem join_of_fresh_and_not_released_preserves_fresh {s t : ReleasedHereState}
    {p : Name} {tainted : List Name}
    (hs : s.rel p = .freshReleased tainted) (ht : t.rel p = .notReleased) :
    (joinRH s t).rel p = .freshReleased tainted := by
  simp [joinRH, ReleaseStatus.join, hs, ht]

/-- Joining two paths where `q` is tainted on either incoming path keeps `q`
    tainted and refuses discharge. -/
theorem join_unions_tainted_sets {s t : ReleasedHereState} {p q : Name}
    {t1 t2 : List Name}
    (hs : s.rel p = .freshReleased t1) (ht : t.rel p = .freshReleased t2)
    (hq : q ∈ t1 ∨ q ∈ t2) :
    releasedHereDischarges (joinRH s t) q p = false := by
  have hmem : q ∈ t1 ++ t2 := List.mem_append.mpr hq
  simp [joinRH, ReleaseStatus.join, releasedHereDischarges, hs, ht, hmem]

/-- **Loop soundness**: once `p` has been released while `q` was tainted (e.g.
    in iteration 1 after `q = p`), a subsequent fresh acquisition and release of
    `p` in iteration 2 NEVER clears `q`'s taint. -/
theorem prior_tainted_release_survives_later_fresh_release {s : ReleasedHereState}
    {p q : Name} {tainted : List Name}
    (hprior : s.rel p = .freshReleased tainted) (hq : q ∈ tainted) :
    let s' := releaseWithProvenance (acquireFresh s p) p
    releasedHereDischarges s' q p = false := by
  simp [releasedHereDischarges, releaseWithProvenance, acquireFresh, ReleaseStatus.join,
    hprior, hq]

/-- **Load-bearing witness**: `p = k_new(); k_free(p); q->n` was refused by the
    pre-card rule (`refuses`), is discharged by `refusesPeerRH`, and is still
    refused by `refusesPeerRH` when `q` is rebound after `p`'s acquisition. -/
theorem released_here_discharge_is_load_bearing :
    let c : Classes := { pointed := fun _ => [.record 0] }
    let oldState : State := recordRelease State.initial 0
    let freshRel := releaseWithProvenance (acquireFresh ReleasedHereState.initial 0) 0
    let aliasedRel :=
      releaseWithProvenance (rebindNonFresh (acquireFresh ReleasedHereState.initial 0) 1) 0
    refuses c oldState 1 = true
      ∧ refusesPeerRH c freshRel 1 0 = false
      ∧ refusesPeerRH c aliasedRel 1 0 = true := by
  decide

/-! ## Scalar pointees and the C11 6.5p7 character-type exception (MAY-ALIAS-SCALAR-POINTEE)

Card **MAY-ALIAS-SCALAR-POINTEE**: single-level pointers to scalar types now
carry their canonical C11 6.5p7 pointee class (`Pointed.scalar k`, with signed
and unsigned corresponding integer types sharing one key `k`, and character
types `char` / `signed char` / `unsigned char` carrying `Pointed.character`).
Character pointers relate to every object class; distinct non-character scalar
and record classes stay disjoint. -/

/-- Two distinct names pointing to the same canonical scalar class are peers. -/
theorem two_same_scalar_names_are_peers {c : Classes} {x y : Name} {k : Tag}
    (hne : x ≠ y) (hx : .scalar k ∈ c.pointed x) (hy : .scalar k ∈ c.pointed y) :
    peer c x y = true := by
  have h : ¬ (y = x) := fun h => hne h.symm
  have hs : sameTag c x y = true := by
    simp only [sameTag, List.any_eq_true]
    exact ⟨_, hx, _, hy, by simp [related]⟩
  simp [peer, hs, h]

/-- Distinct non-character scalar classes are never peers (C11 6.5p7). -/
theorem distinct_scalar_classes_are_not_peers {c : Classes} {x y : Name} {k l : Tag}
    (hx : c.pointed x = [.scalar k]) (hy : c.pointed y = [.scalar l]) (hne : k ≠ l) :
    peer c x y = false := by
  simp [peer, sameTag, related, hx, hy, hne]

/-- A non-character scalar pointer and a record pointer are not peers. -/
theorem scalar_and_record_are_not_peers {c : Classes} {x y : Name} {k t : Tag}
    (hx : c.pointed x = [.scalar k]) (hy : c.pointed y = [.record t]) :
    peer c x y = false := by
  simp [peer, sameTag, related, hx, hy]

/-- C11 6.5p7 character-type exception: a character pointer is a peer of every
    distinct name that has any object class at all (record, scalar, character,
    or unread). -/
theorem character_pointer_relates_to_every_class {c : Classes} {x y : Name}
    (hne : x ≠ y) (hx : .character ∈ c.pointed x) (hy : c.pointed y ≠ []) :
    peer c x y = true := by
  have h : ¬ (y = x) := fun h => hne h.symm
  obtain ⟨b, hb⟩ := List.exists_mem_of_ne_nil _ hy
  have hs : sameTag c x y = true := by
    simp only [sameTag, List.any_eq_true]
    exact ⟨_, hx, b, hb, by simp [related]⟩
  simp [peer, hs, h]

/-- A dereference (`*p` or `p[i]`) after releasing a same-typed scalar peer `q`
    is refused when neither provenance nor guard discharges it. -/
theorem a_released_same_scalar_peer_refuses_dereference {c : Classes} {s : State}
    {x y : Name} {k : Tag} (hne : y ≠ x)
    (hx : x ∈ s.released) (hpx : .scalar k ∈ c.pointed x) (hpy : .scalar k ∈ c.pointed y)
    (hguard : guardDischarges s y x = false) (hprov : dischargedByProvenance s y = false) :
    refuses c s y = true :=
  a_released_peer_refuses_the_read hx (two_same_scalar_names_are_peers hne hpy hpx) hguard hprov

/-- A read of any classed pointer `y` after releasing a character pointer `x`
    is refused when neither provenance nor guard discharges it. -/
theorem a_released_character_peer_refuses_any_read {c : Classes} {s : State}
    {x y : Name} (hne : y ≠ x)
    (hx : x ∈ s.released) (hpx : .character ∈ c.pointed x) (hpy : c.pointed y ≠ [])
    (hguard : guardDischarges s y x = false) (hprov : dischargedByProvenance s y = false) :
    refuses c s y = true := by
  have hpeer : peer c y x = true := by
    rw [peer_is_symmetric]
    exact character_pointer_relates_to_every_class (fun h => hne h.symm) hpx hpy
  exact a_released_peer_refuses_the_read hx hpeer hguard hprov

/-- Releasing a disjoint non-character scalar pointer refuses nothing on `y`. -/
theorem a_released_disjoint_scalar_refuses_nothing {c : Classes} {s : State}
    {x y : Name} {k l : Tag} (hs : s.released = [])
    (hpx : c.pointed x = [.scalar k]) (hpy : c.pointed y = [.scalar l]) (hne : l ≠ k) :
    refuses c (recordRelease s x) y = false :=
  releasing_a_non_peer_refuses_nothing hs (distinct_scalar_classes_are_not_peers hpy hpx hne)

/-- A typedef of a scalar keeps that scalar's class under a pointer. -/
theorem a_typedef_of_a_scalar_is_the_scalar {types : Typedefs} {s : Name} {k : Tag}
    (h : types s = some ⟨[], .scalar k⟩) :
    (viaTypedef types [.pointer] s).pointed = [.scalar k] := by
  simp [viaTypedef, h, Shape.pointed]

/-- A typedef of a character type keeps `.character` under a pointer. -/
theorem a_typedef_of_a_character_is_character {types : Typedefs} {s : Name}
    (h : types s = some ⟨[], .character⟩) :
    (viaTypedef types [.pointer] s).pointed = [.character] := by
  simp [viaTypedef, h, Shape.pointed]

/-- A pointer to a scalar pointer (`int **`) still has no single-level class. -/
theorem a_pointer_to_a_scalar_pointer_has_no_class {types : Typedefs} {p : Name} {k : Tag}
    (h : types p = some ⟨[.pointer], .scalar k⟩) :
    (viaTypedef types [.pointer] p).pointed = [] := by
  simp [viaTypedef, h, Shape.pointed]

/-! ## What discharges a scalar pair (card SCALAR-POINTEE-COMBINED)

`peer` relates two names whichever reader finds the read. In Rust the rule over
names (`MayAliasClasses::peers`) leaves a *scalar pair* to the reader of Clang's
tree (`legacy_source_record_reads`), the only one that asks what discharges it.
Beside provenance, an inequality of two names and the released-here discharge,
these facts do (`legacy_scalar_pair`, `legacy_owned_members`):

* **live**: what the read goes through denotes only objects this body acquired
  and that are live there, or null;
* **older**: it only ever holds what the caller passed, null, a string literal
  or the address of a variable, and the released name only ever holds null or a
  result of an acquisition of this body;
* **uncaptured**: the released name only ever holds such results and its value
  is never copied, and the read does not go through it;
* **owned members**: the premise that a record owns what its members point to,
  listed on every row that rests on it.

A pair of records, and one whose class is not read, has none of them. That
Clang's tree gives every write of a name, and that an acquisition returns an
object no earlier pointer denotes, are review premises (trust boundary 28; the
second is the premise of `dischargedByProvenance`). -/

/-- Both classes are read, they are related, and one is a scalar's
    (`record_pointer_class::scalar_pair`). -/
def scalarPair : Pointed → Pointed → Bool
  | .unread, _ | _, .unread => false
  | .record _, .record _ => false
  | a, b => related a b

theorem scalarPair_is_symmetric (a b : Pointed) : scalarPair a b = scalarPair b a := by
  cases a <;> cases b <;> simp [scalarPair, related_is_symmetric]

theorem a_scalar_pair_is_related {a b : Pointed} (h : scalarPair a b = true) :
    related a b = true := by
  cases a <;> cases b <;> simp_all [scalarPair]

/-- A class that is not read, a `void *` among them, is in no scalar pair. -/
theorem an_unread_class_is_in_no_scalar_pair (a : Pointed) :
    scalarPair .unread a = false ∧ scalarPair a .unread = false := by
  cases a <;> simp [scalarPair]

/-- The type an object is read as: a record, or a scalar of a class. -/
inductive ObjectType where
  | record (key : Tag)
  | scalar (key : Tag)

/-- C11 6.5p7: whether an object of this type may be read through a pointer of
    the class. -/
def Pointed.reads : Pointed → ObjectType → Prop
  | .record t, .record u => t = u
  | .scalar s, .scalar r => s = r
  | .character, _ => True
  | .unread, _ => True
  | _, _ => False

/-- Two pointers through which one object may be read are of related classes. -/
theorem two_readers_of_one_object_are_related {a b : Pointed} {t : ObjectType}
    (ha : a.reads t) (hb : b.reads t) : related a b = true := by
  cases a <;> cases b <;> cases t <;> simp_all [Pointed.reads, related]

/-! ### Objects -/

/-- What a run does to objects. Each acquisition returns an object of its own. -/
inductive Event where
  | acquire (o : Nat)
  | release (o : Nat)

structure Heap where
  /-- Every object there has been. -/
  existing : List Nat
  live : List Nat
  acquired : List Nat
  released : List Nat

/-- `none`: the event breaks a premise. An acquisition returns an object that
    was not there, and only a live object is released. -/
def Heap.step (h : Heap) : Event → Option Heap
  | .acquire o =>
    if o ∈ h.existing then none
    else some { h with existing := o :: h.existing, live := o :: h.live, acquired := o :: h.acquired }
  | .release o =>
    if o ∈ h.live then
      some { h with live := h.live.filter (· != o), released := o :: h.released }
    else none

def Heap.run (h : Heap) : List Event → Option Heap
  | [] => some h
  | e :: es => (h.step e).bind (fun next => next.run es)

/-- On entry the objects of the caller, the string literals and the variables
    exist. -/
def Heap.entry (objects : List Nat) : Heap := ⟨objects, objects, [], []⟩

structure Heap.Sound (objects : List Nat) (h : Heap) : Prop where
  live : ∀ o ∈ h.live, o ∈ h.existing ∧ o ∉ h.released
  released : ∀ o ∈ h.released, o ∈ h.existing
  acquired : ∀ o ∈ h.acquired, o ∉ objects
  entry : ∀ o ∈ objects, o ∈ h.existing

theorem Heap.step_keeps_sound {objects : List Nat} {h next : Heap} {e : Event}
    (sound : h.Sound objects) (step : h.step e = some next) : next.Sound objects := by
  obtain ⟨live, released, acquired, entry⟩ := sound
  cases e with
  | acquire o =>
    by_cases hin : o ∈ h.existing
    · simp [Heap.step, hin] at step
    · simp only [Heap.step, hin, ite_false, Option.some.injEq] at step
      subst step
      refine ⟨?_, ?_, ?_, ?_⟩
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · exact ⟨List.mem_cons_self, fun hr => hin (released _ hr)⟩
        · exact ⟨List.mem_cons_of_mem _ (live p hp).1, (live p hp).2⟩
      · exact fun p hp => List.mem_cons_of_mem _ (released p hp)
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · exact fun ho => hin (entry _ ho)
        · exact acquired p hp
      · exact fun p hp => List.mem_cons_of_mem _ (entry p hp)
  | release o =>
    by_cases hin : o ∈ h.live
    · simp only [Heap.step, hin, ite_true, Option.some.injEq] at step
      subst step
      refine ⟨?_, ?_, acquired, entry⟩
      · intro p hp
        obtain ⟨hp, hne⟩ := List.mem_filter.mp hp
        refine ⟨(live p hp).1, fun hr => ?_⟩
        rcases List.mem_cons.mp hr with rfl | hr
        · simp at hne
        · exact (live p hp).2 hr
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · exact (live _ hin).1
        · exact released p hp
    · simp [Heap.step, hin] at step

theorem Heap.run_keeps_sound {objects : List Nat} {es : List Event} :
    ∀ {h last : Heap}, h.Sound objects → h.run es = some last → last.Sound objects := by
  induction es with
  | nil => intro h last sound run; cases run; exact sound
  | cons e es ih =>
    intro h last sound run
    simp only [Heap.run, Option.bind_eq_some_iff] at run
    obtain ⟨next, step, run⟩ := run
    exact ih (Heap.step_keeps_sound sound step) run

theorem Heap.a_run_is_sound {objects : List Nat} {es : List Event} {last : Heap}
    (run : (Heap.entry objects).run es = some last) : last.Sound objects :=
  Heap.run_keeps_sound ⟨fun _ ho => ⟨ho, List.not_mem_nil⟩, fun _ ho => (List.not_mem_nil ho).elim,
    fun _ ho => (List.not_mem_nil ho).elim, fun _ ho => ho⟩ run

/-! ### The live discharge -/

/-- One object a pointer may denote, as the projection or a collection's
    ranges know it. -/
structure Target where
  own : Bool
  live : Bool

/-- `legacy_scalar_pair::is_live`: the pointer is known and denotes something,
    and every object it may denote is one this body acquired, live here. -/
def liveDischarge (known : Bool) (targets : List Target) : Bool :=
  known && !targets.isEmpty && targets.all (fun t => t.own && t.live)

/-- What the read denotes is none of the released objects, when the targets
    cover it and a target said to be live is. -/
theorem a_live_read_reads_no_released_object {objects : List Nat} {es : List Event} {last : Heap}
    {targets : List Target} {denotes : Target → Nat} {o : Nat}
    (run : (Heap.entry objects).run es = some last)
    (discharged : liveDischarge true targets = true)
    (covered : ∃ t ∈ targets, denotes t = o)
    (truth : ∀ t ∈ targets, t.live = true → denotes t ∈ last.live) : o ∉ last.released := by
  obtain ⟨t, ht, rfl⟩ := covered
  simp only [liveDischarge, Bool.and_eq_true, List.all_eq_true] at discharged
  exact ((Heap.a_run_is_sound run).live _ (truth t ht (discharged.2 t ht).2)).2

/-- **Fail-closed**: an unknown pointer, one that denotes nothing the projection
    knows, and one that may denote a dead or a caller's object. -/
theorem a_live_discharge_needs_every_target {targets : List Target} {t : Target}
    (ht : t ∈ targets) (h : (t.own && t.live) = false) (known : Bool) :
    liveDischarge known targets = false ∧ liveDischarge false targets = false
      ∧ liveDischarge known [] = false := by
  have : targets.all (fun t => t.own && t.live) = false :=
    List.all_eq_false.mpr ⟨t, ht, by simp [h]⟩
  simp [liveDischarge, this]

/-! ### The older discharge -/

/-- What one write to a name stores (`legacy_scalar_pair::Written`). -/
inductive Written where
  | null | acquired | declared | other
  deriving DecidableEq, Repr

/-- What the write leaves the name denoting. `declared` holds the objects there
    are on entry. -/
def Written.stores (objects : List Nat) (h : Heap) : Written → Option Nat → Prop
  | .null, v => v = none
  | .acquired, v => ∀ o, v = some o → o ∈ h.acquired
  | .declared, v => ∀ o, v = some o → o ∈ objects
  | .other, _ => True

def holdsOlder (parameter : Bool) (writes : List Written) : Bool :=
  (parameter || !writes.isEmpty) && writes.all (fun w => w == .null || w == .declared)

def holdsAcquired (parameter : Bool) (writes : List Written) : Bool :=
  !parameter && !writes.isEmpty && writes.all (fun w => w == .null || w == .acquired)

/-- A value of the name: what one of its writes stored, or what the caller
    passed. -/
def Holds (objects : List Nat) (h : Heap) (parameter : Bool) (writes : List Written)
    (v : Option Nat) : Prop :=
  (∃ w ∈ writes, w.stores objects h v)
    ∨ (parameter = true ∧ ∀ o, v = some o → o ∈ objects)

/-- The object read is not the one released. -/
theorem an_older_read_reads_no_acquired_object {objects : List Nat} {es : List Event}
    {last : Heap} {p q : Bool} {read released : List Written} {o r : Nat}
    (run : (Heap.entry objects).run es = some last)
    (older : holdsOlder p read = true) (acquired : holdsAcquired q released = true)
    (ho : Holds objects last p read (some o)) (hr : Holds objects last q released (some r)) :
    o ≠ r := by
  simp only [holdsOlder, Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true,
    beq_iff_eq] at older
  simp only [holdsAcquired, Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true, beq_iff_eq,
    Bool.not_eq_true'] at acquired
  have old : o ∈ objects := by
    rcases ho with ⟨w, hw, stored⟩ | ⟨_, passed⟩
    · rcases older.2 w hw with rfl | rfl
      · simp [Written.stores] at stored
      · exact stored o rfl
    · exact passed o rfl
  have new : r ∈ last.acquired := by
    rcases hr with ⟨w, hw, stored⟩ | ⟨isParameter, _⟩
    · rcases acquired.2 w hw with rfl | rfl
      · simp [Written.stores] at stored
      · exact stored r rfl
    · simp [acquired.1.1] at isParameter
  rintro rfl
  exact (Heap.a_run_is_sound run).acquired _ new old

/-- **Fail-closed**: one write that is not read ends both claims, and a
    parameter is never one that holds only acquired objects. -/
theorem a_write_that_is_not_read_ends_both_claims {writes : List Written} (h : .other ∈ writes)
    (parameter : Bool) :
    holdsOlder parameter writes = false ∧ holdsAcquired parameter writes = false := by
  have older : writes.all (fun w => w == .null || w == .declared) = false :=
    List.all_eq_false.mpr ⟨_, h, by decide⟩
  have acquired : writes.all (fun w => w == .null || w == .acquired) = false :=
    List.all_eq_false.mpr ⟨_, h, by decide⟩
  simp [holdsOlder, holdsAcquired, older, acquired]

theorem a_parameter_holds_no_acquired_object_only (writes : List Written) :
    holdsAcquired true writes = false := rfl

theorem a_name_never_written_holds_neither :
    holdsOlder false [] = false ∧ holdsAcquired false [] = false := ⟨rfl, rfl⟩

/-! ### The uncaptured discharge -/

/-- What a body does with pointers, seen from one name (`legacy_scalar_pair::Flow`).
    `mine`: the acquisition is written to that name. `capture`: its value is
    copied to where another pointer may be read. -/
inductive Act where
  | acquire (o : Nat) (mine : Bool)
  | capture (o : Nat)

structure Denoted where
  existing : List Nat
  /-- The objects the name has denoted. -/
  mine : List Nat
  /-- The objects any other pointer may denote. -/
  others : List Nat

def Denoted.step (d : Denoted) : Act → Option Denoted
  | .acquire o mine =>
    if o ∈ d.existing then none
    else if mine then some { d with existing := o :: d.existing, mine := o :: d.mine }
    else some { d with existing := o :: d.existing, others := o :: d.others }
  | .capture o => some { d with others := o :: d.others }

def Denoted.run (d : Denoted) : List Act → Option Denoted
  | [] => some d
  | a :: as => (d.step a).bind (fun next => next.run as)

def Denoted.entry (objects : List Nat) : Denoted := ⟨objects, [], objects⟩

def Act.captures : Act → Bool
  | .capture _ => true
  | _ => false

def Denoted.Apart (d : Denoted) : Prop :=
  (∀ o ∈ d.mine, o ∈ d.existing ∧ o ∉ d.others) ∧ ∀ o ∈ d.others, o ∈ d.existing

theorem Denoted.step_keeps_apart {d next : Denoted} {a : Act} (apart : d.Apart)
    (quiet : a.captures = false) (step : d.step a = some next) : next.Apart := by
  cases a with
  | capture o => simp [Act.captures] at quiet
  | acquire o mine =>
    by_cases hin : o ∈ d.existing
    · simp [Denoted.step, hin] at step
    · cases mine <;> simp only [Denoted.step, hin, ite_false, ite_true, Bool.false_eq_true,
        Option.some.injEq] at step <;> subst step
      · refine ⟨fun p hp => ⟨List.mem_cons_of_mem _ (apart.1 p hp).1, fun ho => ?_⟩, fun p hp => ?_⟩
        · rcases List.mem_cons.mp ho with rfl | ho
          · exact hin (apart.1 _ hp).1
          · exact (apart.1 p hp).2 ho
        · rcases List.mem_cons.mp hp with rfl | hp
          · exact List.mem_cons_self
          · exact List.mem_cons_of_mem _ (apart.2 p hp)
      · refine ⟨fun p hp => ?_, fun p hp => List.mem_cons_of_mem _ (apart.2 p hp)⟩
        rcases List.mem_cons.mp hp with rfl | hp
        · exact ⟨List.mem_cons_self, fun ho => hin (apart.2 _ ho)⟩
        · exact ⟨List.mem_cons_of_mem _ (apart.1 p hp).1, (apart.1 p hp).2⟩

theorem Denoted.run_keeps_apart {acts : List Act} :
    ∀ {d last : Denoted}, d.Apart → acts.all (fun a => !a.captures) = true →
      d.run acts = some last → last.Apart := by
  induction acts with
  | nil => intro d last apart _ run; cases run; exact apart
  | cons a as ih =>
    intro d last apart quiet run
    simp only [List.all_cons, Bool.and_eq_true, Bool.not_eq_true'] at quiet
    simp only [Denoted.run, Option.bind_eq_some_iff] at run
    obtain ⟨next, step, run⟩ := run
    exact ih (Denoted.step_keeps_apart apart quiet.1 step) quiet.2 run

/-- A name whose value is never copied: what any other pointer denotes is none
    of the objects released through the name. -/
theorem an_uncaptured_object_has_no_other_reader {objects : List Nat} {acts : List Act}
    {last : Denoted} {o r : Nat} (run : (Denoted.entry objects).run acts = some last)
    (quiet : acts.all (fun a => !a.captures) = true) (read : o ∈ last.others)
    (released : r ∈ last.mine) : o ≠ r := by
  have start : (Denoted.entry objects).Apart :=
    ⟨fun _ ho => (List.not_mem_nil ho).elim, fun _ ho => ho⟩
  rintro rfl
  exact ((Denoted.run_keeps_apart start quiet run).1 _ released).2 read

/-- One copy is enough to lose it: `m = k_new(); g = m; k_free(m); *g`. -/
theorem a_copy_ends_the_uncaptured_discharge :
    ((Denoted.entry []).run [.acquire 1 true, .capture 1]).any
      (fun last => last.others.any (last.mine.contains ·)) = true := by
  decide

/-! ### The premise that a record owns what its members point to -/

/-- What each member of each object points to. -/
abbrev Members := Nat → Name → Option Nat

/-- `legacy_owned_members::PREMISE`: each member points to an object of its
    own, and following members never comes back to a record. -/
structure Members.Owned (m : Members) : Prop where
  own : ∀ {a b : Nat} {f g : Name} {o : Nat}, m a f = some o → m b g = some o → a = b ∧ f = g
  deeper : ∃ depth : Nat → Nat, ∀ {a : Nat} {f : Name} {o : Nat}, m a f = some o → depth a < depth o

/-- A member path, its last member first: `o->c->a` is `[a, c]`. -/
def Members.follow (m : Members) (root : Nat) : List Name → Option Nat
  | [] => some root
  | f :: path => (m.follow root path).bind (fun a => m a f)

theorem Members.a_member_is_deeper {m : Members} {depth : Nat → Nat}
    (deeper : ∀ {a : Nat} {f : Name} {o : Nat}, m a f = some o → depth a < depth o) {root : Nat} :
    ∀ {path : List Name} {o : Nat}, m.follow root path = some o → path ≠ [] → depth root < depth o
  | [], _, _, h => absurd rfl h
  | f :: path, o, h, _ => by
    simp only [Members.follow, Option.bind_eq_some_iff] at h
    obtain ⟨a, ha, hf⟩ := h
    cases path with
    | nil =>
      simp only [Members.follow, Option.some.injEq] at ha
      subst ha
      exact deeper hf
    | cons g rest =>
      exact Nat.lt_trans (Members.a_member_is_deeper deeper ha (by simp)) (deeper hf)

/-- **The premise**: two paths from one record that reach one object are one
    path. So `*o`, `*o->a` and `*o->b` are three objects. -/
theorem Members.two_paths_reach_two_objects {m : Members} (owned : m.Owned) {root : Nat} :
    ∀ {p q : List Name} {o : Nat}, m.follow root p = some o → m.follow root q = some o → p = q
  | [], [], _, _, _ => rfl
  | [], g :: q, o, hp, hq => by
    obtain ⟨depth, deeper⟩ := owned.deeper
    simp only [Members.follow, Option.some.injEq] at hp
    subst hp
    exact absurd (Members.a_member_is_deeper deeper hq (by simp)) (Nat.lt_irrefl _)
  | f :: p, [], o, hp, hq => by
    obtain ⟨depth, deeper⟩ := owned.deeper
    simp only [Members.follow, Option.some.injEq] at hq
    subst hq
    exact absurd (Members.a_member_is_deeper deeper hp (by simp)) (Nat.lt_irrefl _)
  | f :: p, g :: q, o, hp, hq => by
    simp only [Members.follow, Option.bind_eq_some_iff] at hp hq
    obtain ⟨a, ha, hf⟩ := hp
    obtain ⟨b, hb, hg⟩ := hq
    obtain ⟨rfl, rfl⟩ := owned.own hf hg
    rw [Members.two_paths_reach_two_objects owned ha hb]

/-- What the reader asks of the pair (`OwnedMembers::tells_apart`): both are
    paths from one root, the released one has a member, the read is not at or
    under it, no member is a union's, and nothing on the way breaks the premise
    or binds the root again. -/
structure MemberPair where
  sameRoot : Bool
  released : List Name
  read : List Name
  union : Bool
  disturbed : Bool

def ownedMembersDischarge (pair : MemberPair) : Bool :=
  pair.sameRoot && !pair.released.isEmpty && !pair.released.isSuffixOf pair.read
    && !pair.union && !pair.disturbed

/-- The object read is not the one released. -/
theorem an_owned_member_is_not_the_released_one {m : Members} (owned : m.Owned) {root : Nat}
    {pair : MemberPair} {o r : Nat} (discharged : ownedMembersDischarge pair = true)
    (read : m.follow root pair.read = some o) (released : m.follow root pair.released = some r) :
    o ≠ r := by
  rintro rfl
  have same := Members.two_paths_reach_two_objects owned read released
  have itself : pair.released.isSuffixOf pair.released = true :=
    List.isSuffixOf_iff_suffix.mpr (List.suffix_refl _)
  simp [ownedMembersDischarge, same, itself] at discharged

/-- **Fail-closed**: one member released twice, and what lies under a released
    member, stay related. -/
theorem a_released_member_and_what_is_under_it_stay_related (pair : MemberPair)
    (under : ∃ more, pair.read = more ++ pair.released) : ownedMembersDischarge pair = false := by
  obtain ⟨more, h⟩ := under
  have : pair.released.isSuffixOf pair.read = true := by
    rw [List.isSuffixOf_iff_suffix, h]
    exact List.suffix_append more pair.released
  simp [ownedMembersDischarge, this]

/-- **Fail-closed**: a formal, a member of another record, a union's member and
    a record the body rearranged. -/
theorem the_premise_is_of_one_undisturbed_record (pair : MemberPair)
    (h : pair.sameRoot = false ∨ pair.released = [] ∨ pair.union = true ∨ pair.disturbed = true) :
    ownedMembersDischarge pair = false := by
  rcases h with h | h | h | h <;> simp [ownedMembersDischarge, h]

/-- What one store leaves. -/
def Members.store (m : Members) (a : Nat) (f : Name) (v : Option Nat) : Members :=
  fun b g => if b = a ∧ g = f then v else m b g

/-- Null stored to a member keeps the premise. -/
theorem Members.storing_null_keeps_it {m : Members} (owned : m.Owned) (a : Nat) (f : Name) :
    (m.store a f none).Owned := by
  have old : ∀ {b g o}, m.store a f none b g = some o → m b g = some o := by
    intro b g o h
    unfold Members.store at h
    split at h
    · simp at h
    · exact h
  obtain ⟨depth, deeper⟩ := owned.deeper
  exact ⟨fun h k => owned.own (old h) (old k), depth, fun h => deeper (old h)⟩

/-- So does a new object, to which nothing points and whose members point to
    nothing yet. -/
theorem Members.storing_a_new_object_keeps_it {m : Members} (owned : m.Owned) (a : Nat)
    (f : Name) (new : Nat) (other : new ≠ a) (unknown : ∀ b g, m b g ≠ some new)
    (empty : ∀ g, m new g = none) : (m.store a f (some new)).Owned := by
  obtain ⟨depth, deeper⟩ := owned.deeper
  refine ⟨?_, fun b => if b = new then depth a + 1 else depth b, ?_⟩
  · intro b c g k o hb hc
    unfold Members.store at hb hc
    split at hb <;> split at hc
    · rename_i h k
      exact ⟨h.1.trans k.1.symm, h.2.trans k.2.symm⟩
    · cases hb
      exact absurd hc (unknown _ _)
    · cases hc
      exact absurd hb (unknown _ _)
    · exact owned.own hb hc
  · intro b g o hb
    unfold Members.store at hb
    split at hb
    · rename_i h
      cases hb
      simp [h.1, Ne.symm other]
    · have hbn : b ≠ new := by
        rintro rfl
        simp [empty] at hb
      have hon : o ≠ new := by
        rintro rfl
        exact unknown _ _ hb
      simpa [hbn, hon] using deeper hb

/-- Any other pointer may break it: after `o->a = o->b` the two members are one
    object. -/
theorem storing_another_pointer_may_break_it :
    ∃ (m : Members) (o : Nat), m.Owned ∧ m 0 1 = some o ∧ ¬ (m.store 0 0 (some o)).Owned := by
  refine ⟨fun a f => if a = 0 ∧ f = 1 then some 7 else none, 7, ⟨?_, fun a => a, ?_⟩, by simp, ?_⟩
  · intro a b f g o h k
    simp only [Option.ite_none_right_eq_some] at h k
    exact ⟨h.1.1.trans k.1.1.symm, h.1.2.trans k.1.2.symm⟩
  · intro a f o h
    simp only [Option.ite_none_right_eq_some, Option.some.injEq] at h
    obtain ⟨⟨rfl, _⟩, rfl⟩ := h
    decide
  · intro broken
    have := broken.own (a := 0) (b := 0) (f := 0) (g := 1) (o := 7)
      (by simp [Members.store]) (by simp [Members.store])
    simp at this

/-! ### A call that takes an argument over

`m = k_adopt(u); k_free(m); k_use(t);`: `k_adopt` consumes `u` and returns an
owned object, which may be the one it consumed, and `t` may denote that too. So
such a result is new only when what it took was
(`legacy_transfer::taken_over`, `may_alias::adopted_tainted`). -/

/-- The modes of a parameter, as `may_alias::takes_over` divides them. -/
inductive ParameterMode where
  | borrowed | owned | out | consumed | released | releasedIfHeap | stored | removed
  -- Borrowed, and a clause beside it says some return consumes or releases it.
  | consumedOnNonnull | releasedOnReturn
  deriving DecidableEq, Repr

def takesOver : ParameterMode → Bool
  | .borrowed | .owned | .out => false
  | _ => true

/-- What the names taken leave known of the result: the join of what was known
    of each, each of them tainted itself. -/
def adopted (s : ReleasedHereState) : List Name → FreshStatus
  | [] => .fresh []
  | u :: us =>
    match s.fresh u with
    | .fresh t => (FreshStatus.fresh (u :: t)).join (adopted s us)
    | .notFresh => .notFresh

/-- `p` receives the result of a call that takes over the objects of `taken`. -/
def adoptInto (s : ReleasedHereState) (taken : List Name) (p : Name) : ReleasedHereState :=
  let after := rebindNonFresh s p
  { after with fresh := fun n => if n == p then adopted s taken else after.fresh n }

theorem adopting_one_that_is_not_fresh_is_not_fresh {s : ReleasedHereState} {u : Name}
    (hu : s.fresh u = .notFresh) : ∀ {taken : List Name}, u ∈ taken → adopted s taken = .notFresh
  | v :: vs, h => by
    rcases List.mem_cons.mp h with rfl | h
    · simp [adopted, hu]
    · have := adopting_one_that_is_not_fresh_is_not_fresh hu h
      cases hv : s.fresh v <;> simp [adopted, hv, this, FreshStatus.join]

/-- **Fail-closed**: the result of a call that took a caller's object discharges
    no read when it is released. -/
theorem an_adopted_result_never_discharges {s : ReleasedHereState} {taken : List Name}
    {u p q : Name} (hu : s.fresh u = .notFresh) (taking : u ∈ taken) :
    releasedHereDischarges (releaseWithProvenance (adoptInto s taken p) p) q p = false := by
  have hp : (adoptInto s taken p).fresh p = .notFresh := by
    simp [adoptInto, adopting_one_that_is_not_fresh_is_not_fresh hu taking]
  cases hr : (adoptInto s taken p).rel p <;>
    simp [releasedHereDischarges, releaseWithProvenance, ReleaseStatus.join, hp, hr]

/-- What was taken, and what was bound since it was acquired, stays related to
    the result. -/
theorem a_taken_name_is_tainted {s : ReleasedHereState} {u q : Name} {t : List Name}
    (hu : s.fresh u = .fresh t) (hq : q = u ∨ q ∈ t) :
    ∀ {taken known : List Name}, u ∈ taken → adopted s taken = .fresh known → q ∈ known
  | v :: vs, known, h, hk => by
    cases hv : s.fresh v with
    | notFresh => simp [adopted, hv] at hk
    | fresh tv =>
      cases hvs : adopted s vs with
      | notFresh => simp [adopted, hv, hvs, FreshStatus.join] at hk
      | fresh tvs =>
        simp only [adopted, hv, hvs, FreshStatus.join, FreshStatus.fresh.injEq] at hk
        subst hk
        rcases List.mem_cons.mp h with rfl | h
        · rw [hu, FreshStatus.fresh.injEq] at hv
          subst hv
          rcases hq with rfl | hq <;> simp [*]
        · exact List.mem_append_right _ (a_taken_name_is_tainted hu hq h hvs)

/-- `u = k_new(); m = k_adopt(u); k_free(m); k_use(t)` with an older `t` is
    discharged, `m = k_adopt(u)` of the caller's `u` is not, nor is a read of a
    copy of `u`. -/
theorem the_adoption_witnesses :
    let start := ReleasedHereState.initial
    let released (s : ReleasedHereState) := releaseWithProvenance s 1
    releasedHereDischarges (released (adoptInto (acquireFresh start 0) [0] 1)) 2 1 = true
      ∧ releasedHereDischarges (released (adoptInto start [0] 1)) 2 1 = false
      ∧ releasedHereDischarges
          (released (adoptInto (rebindNonFresh (acquireFresh start 0) 2) [0] 1)) 2 1 = false := by
  decide

/-! ### The refusal -/

/-- What this body shows of one related pair. `known`: provenance, an inequality
    or the released-here discharge, which every pair has. -/
structure PairFacts where
  known : Bool
  live : Bool
  older : Bool
  acquired : Bool
  uncaptured : Bool
  owned : Bool

/-- Whether a read of class `y` is refused after a release of class `x`. -/
def refusesPair (y x : Pointed) (facts : PairFacts) : Bool :=
  related y x && !facts.known
    && !(scalarPair y x && (facts.live || (facts.older && facts.acquired) || facts.uncaptured
      || facts.owned))

/-- Whether the answer rests on the premise, which the row then lists: nothing
    else discharges the pair. -/
def restsOnOwnership (y x : Pointed) (facts : PairFacts) : Bool :=
  !refusesPair y x facts && refusesPair y x { facts with owned := false }

/-- **Fail-closed**: two pointers through which one object may be read are
    refused when no fact discharges them. -/
theorem an_undischarged_pair_of_one_object_is_refused {y x : Pointed} {t : ObjectType}
    (hy : y.reads t) (hx : x.reads t) :
    refusesPair y x ⟨false, false, false, false, false, false⟩ = true := by
  simp [refusesPair, two_readers_of_one_object_are_related hy hx]

/-- A pair of records, and one whose class is not read, keeps its answer. -/
theorem a_record_pair_keeps_its_answer {y x : Pointed} (h : scalarPair y x = false)
    (facts : PairFacts) : refusesPair y x facts = (related y x && !facts.known) := by
  simp [refusesPair, h]

theorem only_a_scalar_pair_rests_on_ownership {y x : Pointed} (h : scalarPair y x = false)
    (facts : PairFacts) : restsOnOwnership y x facts = false := by
  simp only [restsOnOwnership, a_record_pair_keeps_its_answer h, Bool.not_and_self]

theorem without_the_premise_no_row_rests_on_it (y x : Pointed) (facts : PairFacts)
    (h : facts.owned = false) : restsOnOwnership y x facts = false := by
  obtain ⟨k, l, o, a, u, w⟩ := facts
  cases h
  simp [restsOnOwnership]

/-! The shared vectors. -/

inductive VectorTarget where
  | absent | live | dead | caller
  deriving DecidableEq, Repr

def VectorTarget.target : VectorTarget → Option Target
  | .absent => none
  | .live => some ⟨true, true⟩
  | .dead => some ⟨true, false⟩
  | .caller => some ⟨false, true⟩

def vectorLive (known : Bool) (one other : VectorTarget) : Bool :=
  liveDischarge known ([one, other].filterMap VectorTarget.target)

inductive VectorWritten where
  | absent | null | acquired | declared | other
  deriving DecidableEq, Repr

def VectorWritten.written : VectorWritten → Option Written
  | .absent => none
  | .null => some .null
  | .acquired => some .acquired
  | .declared => some .declared
  | .other => some .other

inductive VectorHeld where
  | older | acquired | both | neither
  deriving DecidableEq, Repr

def vectorHeld (parameter : Bool) (one two : VectorWritten) : VectorHeld :=
  let writes := [one, two].filterMap VectorWritten.written
  match holdsOlder parameter writes, holdsAcquired parameter writes with
  | true, true => .both
  | true, false => .older
  | false, true => .acquired
  | false, false => .neither

inductive VectorPair where
  | records | scalar | none
  deriving DecidableEq, Repr

/-- `records`: related, with the older answers only. -/
def vectorPair (one other : VectorPointed) : VectorPair :=
  if scalarPair one.pointed other.pointed then .scalar
  else if related one.pointed other.pointed then .records
  else .none

/-- Where a path of the vectors stands: `*o`, `*o->a`, `*o->b`, `*o->a->b`. -/
inductive VectorPath where
  | root | a | b | underA
  deriving DecidableEq, Repr

def VectorPath.path : VectorPath → List Name
  | .root => []
  | .a => [0]
  | .b => [1]
  | .underA => [1, 0]

def vectorOwned (released read : VectorPath) : Bool :=
  ownedMembersDischarge ⟨true, released.path, read.path, false, false⟩

end QCore.MayAlias
