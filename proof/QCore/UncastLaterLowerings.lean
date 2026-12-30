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

import QCore.CastSemantics

/-! # Uncast actuals after later lowerings (card FQ-70, gateway rule 12h amended)

Follow-up `GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`. Rule 12h's hook H-U0
reads an object view of a place at a call actual as that place, but it read
only one cast and was asked only of a statement's first classification. A
chain of views (`(char *)(void *) t`) was read as no place, and a route that
re-classifies the statement later (W44's call actuals, 10s, 10u, 10y, 11w,
the statement hooks after the fallback table) reads the actual as the lexical
classifier does. A model of `crates/qcore-c-gateway/src/legacy_cast_semantics.rs`
(`hides_a_place_decision`, `later_route_keeps`, hook H-U's kept-cast
decline) and of the guard in `legacy_route_table.rs` and `legacy_c.rs`.

Bound mechanically: `hidesAPlace` and `laterKeeps` by the single-source
vectors `tests/vectors/uncast_later_lowerings.vectors.json` (generated
`QCore.Vectors.UncastLaterLoweringsVectors`), which the Rust unit test
`fq70_uncast_later_lowerings_vectors_hold` runs against the Rust decisions
the hooks call; the route-G controls are `tests/fq70_uncast_later_lowerings.rs`.

Stated here:
* **A chain of views is its place** (`chain_preserves_identity`): converting
  a pointer through any list of object views keeps its identity, the
  induction of `QCore.CastSemantics.view_preserves_identity` over the chain.
* **What the later routes read** (`readLater`): a view of a member chain at
  a call actual (through any chain), a one-cast view at a variadic tail, or
  of a plain name whose
  spelling `cast_place` reads; never a chain of views over a plain name
  (`a_chain_of_name_views_is_never_read_later`)
  nor a type group `cast_place` does not read
  (`an_unreadable_name_view_is_unread`). The guard counts a hidden place no
  later route reads (`unreadHidden`).
* **The hidden set grows** (`one_cast_is_a_hidden_place`): every one-cast
  site H-U0 removed before the card is still named, so no earlier repair is
  lost; a chain is named too (`a_chain_of_views_is_a_hidden_place`), and no
  cast outside a call actual or a variadic tail, a qualified result, a
  non-view link or a non-place operand is (`only_a_view_of_a_place_hides`).
* **A later admission never hides a place** (`a_hidden_place_is_never_admitted_later`):
  outside hook H-U's own row, a later route's admission of a statement that
  hides a place is declined, so the statement is H-U's (which removes the
  casts) or keeps its refusal; a refusal and an admission of a statement
  hiding nothing are kept unchanged (`a_refusal_is_kept`,
  `nothing_hidden_is_the_identity`).
* **Hook H-U keeps nothing hidden** (`hu_never_lowers_a_kept_hidden_place`):
  where a cast that hides a place is not removed, H-U keeps the refusal.
* **At least as strict** (`the_guard_only_removes_admissions`): the guard
  turns admissions into declines and nothing else.

Premises stated, not proved: faithful Clang extraction of cast kinds, type
spellings and the token/AST match (trust boundary 28), and C11 6.3.2.3p7
(`P-ALIGNED-POINTER-CONVERSION`) for each link of a chain. -/
namespace QCore.UncastLaterLowerings

open QCore.CastSemantics

/-! ## The hidden-place decision -/

/-- Where a cast stands, as the decision reads it (Rust
`cast_semantics::Position`, every position other than the two actual
positions is `other`). -/
inductive CastPos where
  | callActual
  | variadicTail
  | other
  deriving DecidableEq, Repr

/-- An object view: one of hook H-U0's four classes with no
`volatile`/`_Atomic` result (Rust `object_view`). -/
def objectView (c : ConvClass) (qualified : Bool) : Bool :=
  (c == .byteView || c == .typedView || c == .punnedView || c == .qualifier) && !qualified

/-- Rust `hides_a_place_decision`. -/
def hidesAPlace (pos : CastPos) (c : ConvClass) (qualified chainViews place : Bool) : Bool :=
  (pos == .callActual || pos == .variadicTail) && objectView c qualified && chainViews && place

/-- Hook H-U0's one-cast set before the card (Rust `hides_an_identity`): no
chain. -/
def hidesAnIdentity (pos : CastPos) (c : ConvClass) (qualified place : Bool) : Bool :=
  (pos == .callActual || pos == .variadicTail) && objectView c qualified && place

theorem one_cast_is_a_hidden_place (pos : CastPos) (c : ConvClass) (q p : Bool)
    (h : hidesAnIdentity pos c q p = true) : hidesAPlace pos c q true p = true := by
  simpa [hidesAnIdentity, hidesAPlace] using h

theorem a_chain_of_views_is_a_hidden_place (c : ConvClass) (q p : Bool)
    (hv : objectView c q = true) (hp : p = true) :
    hidesAPlace .callActual c q true p = true := by
  simp [hidesAPlace, hv, hp]

theorem only_a_view_of_a_place_hides (pos : CastPos) (c : ConvClass) (q v p : Bool)
    (h : hidesAPlace pos c q v p = true) :
    (pos = .callActual ∨ pos = .variadicTail) ∧ objectView c q = true ∧ v = true ∧ p = true := by
  cases pos <;> simp_all [hidesAPlace]

/-! ## What the later routes already read -/

/-- Rust `read_by_later_routes_decision`: a member-chain place at a call
actual, through any chain of views (only W44's readers admit a member access
actual, and rule 10k's FL-05 typed reader peels nested identity views); or,
one cast deep, a variadic tail actual (rule 12g's tail reader) or a plain
name at a call actual whose spelling rule 12y's `cast_place` reads. -/
def readLater (pos : CastPos) (chained memberChain castPlaceReads : Bool) : Bool :=
  (pos == .callActual && memberChain) ||
    (!chained && (pos == .variadicTail || (pos == .callActual && castPlaceReads)))

/-- A site the guard counts: it hides a place and no later route reads it. -/
def unreadHidden (hides read : Bool) : Bool := hides && !read

theorem a_chain_of_name_views_is_never_read_later (pos : CastPos) (r : Bool) :
    readLater pos true false r = false := by
  cases pos <;> simp [readLater]

theorem an_unreadable_name_view_is_unread :
    readLater .callActual false false false = false := by
  decide

theorem nothing_outside_the_actuals_is_read_later (m r c : Bool) :
    readLater .other c m r = false := by
  cases c <;> simp [readLater]

/-! ## A chain of views keeps the identity -/

/-- Convert `v` through a chain of `(class, target)` links, innermost first. -/
def convertChain (transfer : Int → Int) : List (ConvClass × Pointee) → Val → Outcome
  | [], v => .value v
  | (c, target) :: rest, v =>
    match convert transfer c target v with
    | .value v' => convertChain transfer rest v'
    | .refuse => .refuse

/-- Every link of the chain is an object view (any qualification aside: the
qualifier only narrows which chains the decision names). -/
def AllViews (links : List (ConvClass × Pointee)) : Prop :=
  ∀ l ∈ links, l.1 = .byteView ∨ l.1 = .typedView ∨ l.1 = .punnedView ∨ l.1 = .qualifier

theorem chain_preserves_identity (transfer : Int → Int) :
    ∀ (links : List (ConvClass × Pointee)) (v v' : Val), AllViews links →
      convertChain transfer links v = .value v' → identityOf v' = identityOf v
  | [], v, v', _, h => by
    simp [convertChain] at h
    subst h
    rfl
  | (c, target) :: rest, v, v', hall, h => by
    have hc : c = .byteView ∨ c = .typedView ∨ c = .punnedView ∨ c = .qualifier :=
      hall (c, target) (List.mem_cons_self ..)
    have hrest : AllViews rest := fun l hl => hall l (List.mem_cons_of_mem _ hl)
    simp only [convertChain] at h
    cases hconv : convert transfer c target v with
    | value w =>
      rw [hconv] at h
      have h1 := view_preserves_identity transfer c target v w hc hconv
      have h2 := chain_preserves_identity transfer rest w v' hrest h
      rw [h2, h1]
    | refuse =>
      rw [hconv] at h
      cases h

/-! ## The later routes' guard -/

/-- A route's answer for a statement. -/
inductive Answer where
  | admit
  | refuse
  | decline
  deriving DecidableEq, Repr

/-- Rust `later_route_keeps`. -/
def laterKeeps (uncastRoute admitted hides : Bool) : Bool :=
  uncastRoute || !admitted || !hides

/-- A later route's answer after the guard (Rust `unless_a_hidden_place` and
the statement fallback table's `ask`). -/
def guarded (uncastRoute hides : Bool) (a : Answer) : Answer :=
  if laterKeeps uncastRoute (a == .admit) hides then a else .decline

theorem a_hidden_place_is_never_admitted_later (a : Answer) :
    guarded false true a ≠ .admit := by
  cases a <;> simp [guarded, laterKeeps]

theorem a_refusal_is_kept (u h : Bool) : guarded u h .refuse = .refuse := by
  simp [guarded, laterKeeps]

theorem nothing_hidden_is_the_identity (u : Bool) (a : Answer) : guarded u false a = a := by
  simp [guarded, laterKeeps]

theorem the_guard_only_removes_admissions (u h : Bool) (a : Answer) :
    guarded u h a = a ∨ (a = .admit ∧ guarded u h a = .decline) := by
  cases a <;> cases u <;> cases h <;> simp [guarded, laterKeeps]

/-! ## Hook H-U keeps nothing hidden -/

/-- Hook H-U's answer: a cast that hides a place and is not removed keeps the
refusal (Rust `uncast_value_statement`'s `uncast-hidden-kept`); otherwise the
uncast statement's lowering. -/
def hookHU (hiddenKept : Bool) (lowered : Answer) : Answer :=
  if hiddenKept then .decline else lowered

theorem hu_never_lowers_a_kept_hidden_place (lowered : Answer) :
    hookHU true lowered ≠ .admit := by
  simp [hookHU]

/-! ## Hook H-U0 at the first classification without a unique Clang node -/

/-- Card FQ70-FIRST-CLASSIFICATION-NO-NODE (rule 12h amended):
Rust `first_classification_keeps`. When the first classification admitted a
call (`admitted`) and no unique Clang node was found (`hasNode = false`),
hook H-U0 keeps the original admission only when no actual spells a pointer
cast (`spellsPointerCast = false`) or every cast actual was already read by
`cast_place` into the call's recorded arguments (`readByCastPlace = true`).
With a unique Clang node (`hasNode = true`), H-U0 inspects the AST instead. -/
def firstClassKeeps (admitted hasNode spellsPointerCast readByCastPlace : Bool) : Bool :=
  !admitted || hasNode || !spellsPointerCast || readByCastPlace

/-- Hook H-U0's no-node guard on the first classification's answer (Rust
`uncast_call_actuals` and `uncast_returned_call` when `typed_positions_index`
or `elaboration_node` returns `None`). -/
def hookHU0NoNode (spellsPointerCast readByCastPlace : Bool) (a : Answer) : Answer :=
  if firstClassKeeps (a == .admit) false spellsPointerCast readByCastPlace then a else .refuse

theorem no_node_unread_cast_is_never_admitted (a : Answer) :
    hookHU0NoNode true false a ≠ .admit := by
  cases a <;> simp [hookHU0NoNode, firstClassKeeps]

theorem no_node_refusal_is_kept (s r : Bool) :
    hookHU0NoNode s r .refuse = .refuse := by
  simp [hookHU0NoNode, firstClassKeeps]

theorem no_node_without_pointer_cast_is_identity (r : Bool) (a : Answer) :
    hookHU0NoNode false r a = a := by
  cases a <;> simp [hookHU0NoNode, firstClassKeeps]

theorem no_node_read_by_cast_place_is_identity (s : Bool) (a : Answer) :
    hookHU0NoNode s true a = a := by
  cases a <;> simp [hookHU0NoNode, firstClassKeeps]

theorem no_node_guard_only_removes_admissions (s r : Bool) (a : Answer) :
    hookHU0NoNode s r a = a ∨ (a = .admit ∧ hookHU0NoNode s r a = .refuse) := by
  cases a <;> cases s <;> cases r <;> simp [hookHU0NoNode, firstClassKeeps]

theorem with_node_first_class_keeps_defers_to_ast (a s r : Bool) :
    firstClassKeeps a true s r = true := by
  simp [firstClassKeeps]
/-! ## Hook H-U: chains of object views over a plain name (card FQ70-VIEW-CHAIN-PRECISION) -/

/-- Rust `removable_name_view_decision`: hook H-U removes an object view (or
chain of object views) over a plain object name at a value position
(`CallActual`, `VariadicTail`, `PointerStep`, `Initializer`,
`AssignmentValue`). Any non-view, carrier-crossing, integer or
`volatile`/`_Atomic`-qualified link in the chain fails closed (`false`). -/
def removableNameView (valuePos : Bool) (c : ConvClass)
    (qualified chainViews plainName : Bool) : Bool :=
  valuePos && objectView c qualified && chainViews && plainName

/-- Hook H-U's one-cast name-view set before card `FQ70-VIEW-CHAIN-PRECISION`:
no inner chain. -/
def removableOneNameView (valuePos : Bool) (c : ConvClass)
    (qualified plainName : Bool) : Bool :=
  valuePos && objectView c qualified && plainName

theorem one_name_view_is_removable (v : Bool) (c : ConvClass) (q n : Bool)
    (h : removableOneNameView v c q n = true) :
    removableNameView v c q true n = true := by
  simpa [removableOneNameView, removableNameView] using h

theorem chain_of_name_views_is_removable (c : ConvClass) (q : Bool)
    (hv : objectView c q = true) :
    removableNameView true c q true true = true := by
  simp [removableNameView, hv]

theorem only_view_chain_over_name_at_value_pos_removable
    (v : Bool) (c : ConvClass) (q cv n : Bool)
    (h : removableNameView v c q cv n = true) :
    v = true ∧ objectView c q = true ∧ cv = true ∧ n = true := by
  simp_all [removableNameView]

theorem non_view_chain_link_refused (v : Bool) (c : ConvClass) (q n : Bool) :
    removableNameView v c q false n = false := by
  simp [removableNameView]

theorem non_value_pos_refused (c : ConvClass) (q cv n : Bool) :
    removableNameView false c q cv n = false := by
  simp [removableNameView]

theorem hidden_plain_name_chain_is_removed (pos : CastPos) (c : ConvClass) (q cv : Bool)
    (h : hidesAPlace pos c q cv true = true) :
    removableNameView true c q cv true = true := by
  have ⟨_, hv, hcv, _⟩ := only_a_view_of_a_place_hides pos c q cv true h
  simp [removableNameView, hv, hcv]

theorem removable_name_view_preserves_identity (transfer : Int → Int)
    (v : Bool) (c : ConvClass) (q n : Bool)
    (inner : List (ConvClass × Pointee)) (target : Pointee) (val val' : Val)
    (hrem : removableNameView v c q true n = true)
    (hinner : AllViews inner)
    (hconv : convertChain transfer (inner ++ [(c, target)]) val = .value val') :
    identityOf val' = identityOf val := by
  have ⟨_, hobj, _, _⟩ := only_view_chain_over_name_at_value_pos_removable v c q true n hrem
  have hc : c = .byteView ∨ c = .typedView ∨ c = .punnedView ∨ c = .qualifier := by
    simp only [objectView, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq] at hobj
    rcases hobj with ⟨⟨⟨h | h⟩ | h⟩ | h, _⟩ <;> simp [h]
  have hall : AllViews (inner ++ [(c, target)]) := by
    intro l hl
    rcases List.mem_append.mp hl with h1 | h2
    · exact hinner l h1
    · simp only [List.mem_singleton] at h2
      subst h2
      exact hc
  exact chain_preserves_identity transfer (inner ++ [(c, target)]) val val' hall hconv

end QCore.UncastLaterLowerings
