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

import QCore.InteriorBorrow

/-!
# Derived-result bases through casts and member addresses (card DERIVED-BASE-CAST-READING, rule 12y amended)

The abstract reader implemented by
`crates/qcore-c-gateway/src/legacy_derived_base_reading.rs`
(`widened_derived_base`, `member_address_pointer`) beside `derived_base` of
`legacy_token_shapes.rs`.

## The model

A base actual is one of a few structural shapes over places (a root name and
`.`, `->` and constant-subscript steps). The reader before the card reads a
place, a place plus an offset, a literal and `&NAME`; every other shape is
`unmodeled`, and a bound derived result over it is refused. This reader takes
two more shapes, and only where the old reader said `unmodeled`:

* a pointer cast of a place, for the `borrowed` extent only (as rule 12y
  read it before; an exact or interior result over a cast is left to the
  typed statement fallback, rule 12h);
* a member address `& P -> m (. f)*`, for the `borrowed` extent only, as `P`
  plus an offset.

## The theorems

* `the_old_readings_are_unchanged`: every shape the old reader decided reads
  as before.
* `a_member_address_reads_only_for_a_borrow`: an exact or interior result is
  never read over a member address.
* `a_member_address_keeps_its_root`: the parent `P` has the member path's own
  root, so a store to the member (whose root is that root) is a mutation of
  the borrow's parent; `a_member_store_ends_the_borrow` composes it with
  `QCore.InteriorBorrow`.
* `a_member_address_borrow_stays_borrowed`: the offset never changes a borrow.
* `a_cast_reads_its_place`, `a_cast_is_read_lexically_only_for_a_borrow`,
  `an_unresolved_base_stays_refused`: a borrowed result's cast of a place is
  the place; a cast of anything else, a non-pointer cast and any
  other shape stay `unmodeled`.
* `base_reading_vectors_hold`: the table shared with Rust
  (`BASE_READING_VECTORS`).

## What this is not

A model of the lexer. That the token reader recognises exactly these shapes,
that a pointer cast group keeps the address (C11 6.3.2.3p7), that `&P->m`
designates a sub-object of `*P` (C11 6.5.2.3p4), and the frame premise rule
12y already names (P-BORROW-FRAME) are review premises (trust boundary 28),
pinned by the shared vectors and the route-G tests.
-/

namespace QCore.DerivedBaseReading

inductive Extent where
  | exact
  | interior
  | borrowed
  deriving DecidableEq, Repr

inductive Step where
  | dot (field : Nat)
  | arrow (field : Nat)
  | index (n : Nat)
  deriving DecidableEq, Repr

structure Place where
  root : Nat
  steps : List Step
  deriving DecidableEq, Repr

inductive Shape where
  /-- A place. -/
  | place (p : Place)
  /-- A place plus or minus one offset token. -/
  | placeOffset (p : Place)
  /-- A string literal. -/
  | literal
  /-- `&NAME`. -/
  | addrName (n : Nat)
  /-- `& path` for a path with at least one step. -/
  | addr (p : Place)
  /-- `( group ) place`, `pointerGroup` when the group ends in `*`. -/
  | cast (pointerGroup : Bool) (p : Place)
  /-- A cast of anything but a place (arithmetic after it included). -/
  | castOther
  /-- Anything else (a call, a variable subscript, ...). -/
  | other
  deriving DecidableEq, Repr

inductive Reading where
  | place (p : Place) (offset : Bool)
  | untracked
  | unmodeled
  deriving DecidableEq, Repr

/-- `derived_base`, before the card. -/
def oldReading : Shape → Reading
  | .place p => .place p false
  | .placeOffset p => .place p true
  | .literal => .untracked
  | .addrName _ => .untracked
  | _ => .unmodeled

/-- The steps before the last `->` of a reversed step list whose last steps
are `.` only. -/
def splitRev : List Step → Option (List Step)
  | [] => none
  | .dot _ :: rest => splitRev rest
  | .arrow _ :: rest => some rest.reverse
  | .index _ :: _ => none

/-- `member_address_pointer`: the pointer place `P` of `& P -> m (. f)*`. -/
def memberPointer (p : Place) : Option Place :=
  (splitRev p.steps.reverse).map fun steps => ⟨p.root, steps⟩

/-- `widened_derived_base`. -/
def widened (e : Extent) (s : Shape) : Reading :=
  if e = .borrowed then
    match s with
    | .cast true p => .place p false
    | .addr p =>
        match memberPointer p with
        | some q => .place q true
        | none => .unmodeled
    | _ => .unmodeled
  else .unmodeled

/-- The reader after the card (the hook in `legacy_classify.rs`). -/
def reading (e : Extent) (s : Shape) : Reading :=
  match oldReading s with
  | .unmodeled => widened e s
  | r => r

/-- `interior_extent`: an offset changes only an exact result. -/
def finalExtent (e : Extent) (offset : Bool) : Extent :=
  if offset && e == .exact then .interior else e

theorem the_old_readings_are_unchanged (e : Extent) (s : Shape)
    (h : oldReading s ≠ .unmodeled) : reading e s = oldReading s := by
  unfold reading
  split
  · contradiction
  · rfl

theorem a_member_address_reads_only_for_a_borrow (e : Extent) (p q : Place) (o : Bool)
    (h : reading e (.addr p) = .place q o) : e = .borrowed := by
  by_cases he : e = .borrowed
  · exact he
  · simp [reading, oldReading, widened, he] at h

theorem a_member_address_keeps_its_root (p q : Place) (h : memberPointer p = some q) :
    q.root = p.root := by
  unfold memberPointer at h
  cases hs : splitRev p.steps.reverse with
  | none => simp [hs] at h
  | some steps =>
      simp [hs] at h
      rw [← h]

theorem a_member_address_borrow_stays_borrowed (o : Bool) :
    finalExtent .borrowed o = .borrowed := by
  cases o <;> rfl

theorem a_cast_reads_its_place (p : Place) :
    reading .borrowed (.cast true p) = .place p false := rfl

/-- An exact or interior result over a cast is not read by this lexical
reader (the typed statement fallback, rule 12h, decides it). -/
theorem a_cast_is_read_lexically_only_for_a_borrow (e : Extent) (p : Place)
    (h : e ≠ .borrowed) : reading e (.cast true p) = .unmodeled := by
  simp [reading, oldReading, widened, h]

theorem an_unresolved_base_stays_refused (e : Extent) (p : Place) :
    reading e .other = .unmodeled ∧ reading e .castOther = .unmodeled
      ∧ reading e (.cast false p) = .unmodeled := by
  cases e <;> exact ⟨rfl, rfl, rfl⟩

/-- **A store to the member ends the borrow**: the borrow's parent is the
member path's root (name 0), a store to the member mutates that root, and a
later use of the borrow (name 1) is refused. -/
theorem a_member_store_ends_the_borrow :
    (InteriorBorrow.run InteriorBorrow.State.empty
      [.take 1 0 false, .mutate 0, .use 1]).refused = true ∧
    (InteriorBorrow.run InteriorBorrow.State.empty
      [.take 1 0 false, .release 0, .use 1]).refused = true ∧
    (InteriorBorrow.run InteriorBorrow.State.empty
      [.take 1 0 false, .use 1]).refused = false := by
  decide

/-! ## The shared vectors

`BASE_READING_VECTORS` of `legacy_derived_base_reading.rs`, in order. Names:
`ins` 1, `properties` 2, `ctx` 3, `p` 4, `head` 5, `a` 6, `s` 7, `m` 8, `q` 9. -/

def baseReadingVectors : List (Shape × Extent × Reading) := [
  (.addr ⟨1, [.arrow 2]⟩, .borrowed, .place ⟨1, []⟩ true),
  (.addr ⟨1, [.arrow 2]⟩, .borrowed, .place ⟨1, []⟩ true),
  (.addr ⟨3, [.arrow 1, .arrow 2]⟩, .borrowed, .place ⟨3, [.arrow 1]⟩ true),
  (.addr ⟨1, [.arrow 4, .dot 5]⟩, .borrowed, .place ⟨1, []⟩ true),
  (.addr ⟨1, [.arrow 2]⟩, .exact, .unmodeled),
  (.addr ⟨1, [.arrow 2]⟩, .interior, .unmodeled),
  (.addr ⟨1, [.arrow 6, .index 0]⟩, .borrowed, .unmodeled),
  (.addr ⟨7, [.dot 8]⟩, .borrowed, .unmodeled),
  (.other, .borrowed, .unmodeled),
  (.cast true ⟨7, []⟩, .borrowed, .place ⟨7, []⟩ false),
  (.cast true ⟨7, []⟩, .exact, .unmodeled),
  (.cast true ⟨7, []⟩, .interior, .unmodeled),
  (.cast true ⟨4, [.arrow 9]⟩, .borrowed, .place ⟨4, [.arrow 9]⟩ false),
  (.castOther, .borrowed, .unmodeled),
  (.cast false ⟨7, []⟩, .borrowed, .unmodeled)
]

theorem base_reading_vectors_hold :
    baseReadingVectors.all (fun (s, e, r) => reading e s == r) = true := by
  decide

theorem every_vector_was_unmodeled :
    baseReadingVectors.all (fun (s, _, _) => oldReading s == .unmodeled) = true := by
  decide

end QCore.DerivedBaseReading
