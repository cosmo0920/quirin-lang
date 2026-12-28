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
# Declared members written through another type

Card **DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE** (gateway rules 10e and
38c amended). The Rust is `declared_member_write.rs` (`View`, `view_escapes`),
read by `legacy_declared_member_view.rs`, and `aggregate_value.rs`
(`peer_reaches`).

* `View` is what becomes of a pointer to storage with a declared member in it
  once it is converted to another type. **A converted pointer that is kept
  holds no clause** (`an_escaping_view_is_never_held`): a store through it names
  no member of the record.
* `Ty` is a record's layout. The members of a struct follow one another
  (`field`); those of a union start at one place (`peer`). `held` is the storage
  of the declared members, `place` the storage a path of names designates, and
  `writes` the reader's answer for a store to it. **A store the reader admits
  touches no byte of a declared member**
  (`an_admitted_store_is_disjoint_from_every_declared_member`), whatever unions
  lie on the path. Reading names alone missed a union's other member
  (`the_named_reading_missed_a_union_member`).
* **Vectors.** `view` and `shared`, shared with Rust.

**Not modelled** (trust boundary 28): that a use is classified rightly, padding,
bit-fields and arrays (an element is read as its whole array).
-/

namespace QCore.DeclaredMemberView

open QCore.CountedUsers

/-- Rust `declared_member_write::View`. -/
inductive View where
  | discarded
  | compared
  | read
  | handed
  | kept
  deriving DecidableEq, Repr

/-- Rust `declared_member_write::view_escapes`. -/
def viewEscapes : View → Bool
  | .kept => true
  | _ => false

/-- What the pass appends to every path of a body with these views. -/
def unseen (views : List View) : List UOp :=
  if views.any viewEscapes then [.opaque] else []

theorem an_admitted_view_is_accounted_for (view : View) (h : viewEscapes view = false) :
    view = .discarded ∨ view = .compared ∨ view = .read ∨ view = .handed := by
  cases view <;> simp_all [viewEscapes]

theorem an_escaping_view_is_never_held (views : List View) (kept : View.kept ∈ views)
    (ret d : Int) (operations : List UOp) (paths : List Path) :
    clauseVerdict ret d (⟨operations ++ unseen views, ret⟩ :: paths) ≠ .held := by
  have any : views.any viewEscapes = true := List.any_eq_true.mpr ⟨.kept, kept, rfl⟩
  simp only [unseen, any, ↓reduceIte]
  exact an_opaque_call_is_never_held ret d operations [] paths

/-- `int *a = (int *) t; *a = 5; return 0;`: with the conversion skipped the
path restored the count. -/
theorem the_skipped_view_held_a_clause :
    clauseVerdict 0 0 [⟨[], 0⟩] = .held ∧
      clauseVerdict 0 0 [⟨unseen [.kept], 0⟩] ≠ .held := by
  decide

/-- A layout: a record is the list of its members. -/
inductive Ty where
  | scalar (size : Nat)
  | done
  /-- A struct's member, then the ones after it. -/
  | field (name : String) (type rest : Ty)
  /-- A union's member, then the ones beside it. -/
  | peer (name : String) (type rest : Ty)
  deriving DecidableEq, Repr

def size : Ty → Nat
  | .scalar n => n
  | .done => 0
  | .field _ type rest => size type + size rest
  | .peer _ type rest => max (size type) (size rest)

/-- The start and length of every declared member. -/
def held (declared : String → Bool) (start : Nat) : Ty → List (Nat × Nat)
  | .scalar _ => []
  | .done => []
  | .field name type rest =>
      (if declared name then [(start, size type)] else []) ++
        (held declared start type ++ held declared (start + size type) rest)
  | .peer name type rest =>
      (if declared name then [(start, size type)] else []) ++
        (held declared start type ++ held declared start rest)

/-- The start and length of the place a path of names designates. -/
def place (start : Nat) : Ty → List String → Option (Nat × Nat)
  | type, [] => some (start, size type)
  | .field name type rest, step :: path =>
      if step = name then place start type path
      else place (start + size type) rest (step :: path)
  | .peer name type rest, step :: path =>
      if step = name then place start type path else place start rest (step :: path)
  | .scalar _, _ :: _ => none
  | .done, _ :: _ => none

/-- Rust `AggregateFacts::store_reaches`. -/
def reaches (declared : String → Bool) : Ty → Bool
  | .scalar _ => false
  | .done => false
  | .field name type rest => declared name || (reaches declared type || reaches declared rest)
  | .peer name type rest => declared name || (reaches declared type || reaches declared rest)

/-- Whether a store to the place may write a declared member: it is one, lies
in one, holds one, or shares a union with one (Rust `peer_reaches`). -/
def writes (declared : String → Bool) : Ty → List String → Bool
  | type, [] => reaches declared type
  | .field name type rest, step :: path =>
      if step = name then declared name || writes declared type path
      else writes declared rest (step :: path)
  | .peer name type rest, step :: path =>
      if step = name then declared name || (writes declared type path || reaches declared rest)
      else declared name || (reaches declared type || writes declared rest (step :: path))
  | .scalar _, _ :: _ => true
  | .done, _ :: _ => true

theorem an_unreached_type_holds_nothing (declared : String → Bool) (type : Ty) :
    ∀ start, reaches declared type = false → held declared start type = [] := by
  induction type with
  | scalar => intros; rfl
  | done => intros; rfl
  | field name type rest first second =>
      intro start h
      simp only [reaches, Bool.or_eq_false_iff] at h
      simp [held, h.1, first start h.2.1, second (start + size type) h.2.2]
  | peer name type rest first second =>
      intro start h
      simp only [reaches, Bool.or_eq_false_iff] at h
      simp [held, h.1, first start h.2.1, second start h.2.2]

theorem a_declared_member_lies_in_its_record (declared : String → Bool) (type : Ty) :
    ∀ start one, one ∈ held declared start type →
      start ≤ one.1 ∧ one.1 + one.2 ≤ start + size type := by
  induction type with
  | scalar => intro _ _ h; simp [held] at h
  | done => intro _ _ h; simp [held] at h
  | field name type rest first second =>
      intro start one h
      simp only [held, List.mem_append] at h
      rcases h with own | inside | after
      · split at own <;> simp at own
        subst own; simp only [size]; omega
      · have := first start one inside; simp only [size]; omega
      · have := second (start + size type) one after; simp only [size]; omega
  | peer name type rest first second =>
      intro start one h
      simp only [held, List.mem_append] at h
      rcases h with own | inside | after
      · split at own <;> simp at own
        subst own; simp only [size]; omega
      · have := first start one inside; simp only [size]; omega
      · have := second start one after; simp only [size]; omega

theorem a_place_lies_in_its_record (type : Ty) :
    ∀ start path one, place start type path = some one →
      start ≤ one.1 ∧ one.1 + one.2 ≤ start + size type := by
  induction type with
  | scalar n =>
      intro start path one h
      cases path <;> simp [place] at h
      subst h; simp only [size]; omega
  | done =>
      intro start path one h
      cases path <;> simp [place] at h
      subst h; simp only [size]; omega
  | field name type rest first second =>
      intro start path one h
      cases path with
      | nil => simp only [place, Option.some.injEq] at h; subst h; exact ⟨Nat.le_refl _, Nat.le_refl _⟩
      | cons step path =>
          simp only [place] at h
          split at h
          · have := first start path one h; simp only [size]; omega
          · have := second (start + size type) (step :: path) one h; simp only [size]; omega
  | peer name type rest first second =>
      intro start path one h
      cases path with
      | nil => simp only [place, Option.some.injEq] at h; subst h; exact ⟨Nat.le_refl _, Nat.le_refl _⟩
      | cons step path =>
          simp only [place] at h
          split at h
          · have := first start path one h; simp only [size]; omega
          · have := second start (step :: path) one h; simp only [size]; omega

/-- No byte belongs to both ranges. -/
def Disjoint (one other : Nat × Nat) : Prop :=
  one.1 + one.2 ≤ other.1 ∨ other.1 + other.2 ≤ one.1

theorem an_admitted_store_is_disjoint_from_every_declared_member (declared : String → Bool)
    (type : Ty) : ∀ start path stored, place start type path = some stored →
      writes declared type path = false →
      ∀ one, one ∈ held declared start type → Disjoint stored one := by
  induction type with
  | scalar => intro _ _ _ _ _ _ h; simp [held] at h
  | done => intro _ _ _ _ _ _ h; simp [held] at h
  | field name type rest first second =>
      intro start path stored at_ admitted one h
      cases path with
      | nil =>
          rw [an_unreached_type_holds_nothing declared _ start (by simpa [writes] using admitted)] at h
          simp at h
      | cons step path =>
          simp only [held, List.mem_append] at h
          simp only [place] at at_
          simp only [writes] at admitted
          split at at_
          · rename_i same
            simp only [same, ↓reduceIte, Bool.or_eq_false_iff] at admitted
            have inside := a_place_lies_in_its_record type start path stored at_
            rcases h with own | within | after
            · simp [admitted.1] at own
            · exact first start path stored at_ admitted.2 one within
            · have := a_declared_member_lies_in_its_record declared rest _ one after
              left; omega
          · rename_i other
            simp only [other, ↓reduceIte] at admitted
            have inside := a_place_lies_in_its_record rest _ (step :: path) stored at_
            rcases h with own | within | after
            · split at own <;> simp at own
              subst own; right; simp only; omega
            · have := a_declared_member_lies_in_its_record declared type _ one within
              right; omega
            · exact second _ (step :: path) stored at_ admitted one after
  | peer name type rest first second =>
      intro start path stored at_ admitted one h
      cases path with
      | nil =>
          rw [an_unreached_type_holds_nothing declared _ start (by simpa [writes] using admitted)] at h
          simp at h
      | cons step path =>
          simp only [held, List.mem_append] at h
          simp only [place] at at_
          simp only [writes] at admitted
          split at at_
          · rename_i same
            simp only [same, ↓reduceIte, Bool.or_eq_false_iff] at admitted
            rcases h with own | within | after
            · simp [admitted.1] at own
            · exact first start path stored at_ admitted.2.1 one within
            · simp [an_unreached_type_holds_nothing declared rest start admitted.2.2] at after
          · rename_i other
            simp only [other, ↓reduceIte, Bool.or_eq_false_iff] at admitted
            rcases h with own | within | after
            · simp [admitted.1] at own
            · simp [an_unreached_type_holds_nothing declared type start admitted.2.1] at within
            · exact second start (step :: path) stored at_ admitted.2.2 one after

/-- `struct { union { int users; int raw; }; int z; }`: the store names no
declared member and writes one. -/
theorem the_named_reading_missed_a_union_member :
    let record := Ty.peer "users" (.scalar 4) (.peer "raw" (.scalar 4) .done)
    place 0 record ["raw"] = some (0, 4) ∧ held (· == "users") 0 record = [(0, 4)] ∧
      writes (· == "users") record ["raw"] = true := by
  decide

/-- The stores of the shared vectors. -/
inductive Store where
  | besideInStruct
  | besideInUnion
  | insideUnionPeer
  | peerHoldsIt
  | afterTheUnion
  | plainUnion
  deriving DecidableEq, Repr

def Store.at : Store → Ty × List String
  | .besideInStruct =>
      (.field "users" (.scalar 4) (.field "raw" (.scalar 4) .done), ["raw"])
  | .besideInUnion =>
      (.peer "users" (.scalar 4) (.peer "raw" (.scalar 4) .done), ["raw"])
  | .insideUnionPeer =>
      (.peer "users" (.scalar 4)
        (.peer "in" (.field "a" (.scalar 4) (.field "raw" (.scalar 4) .done)) .done), ["in", "raw"])
  | .peerHoldsIt =>
      (.peer "raw" (.scalar 4) (.peer "in" (.field "users" (.scalar 4) .done) .done), ["raw"])
  | .afterTheUnion =>
      (.field "u" (.peer "users" (.scalar 4) (.peer "b" (.scalar 4) .done))
        (.field "raw" (.scalar 4) .done), ["raw"])
  | .plainUnion =>
      (.peer "a" (.scalar 4) (.peer "raw" (.scalar 4) .done), ["raw"])

/-- The table `shared`: a store beside the counter `users`. -/
def sharedStore (store : Store) : Bool :=
  writes (· == "users") store.at.1 store.at.2

end QCore.DeclaredMemberView
