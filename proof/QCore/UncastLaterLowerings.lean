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
import QCore.TypedActualCastSizeof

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
open QCore.TypedActualCastSizeof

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

/-! ## Return fallback table guard (card FQ70-RETURN-FALLBACK-HIDDEN-PLACES) -/

/-- The eight rules of the return fallback table `RETURN_FALLBACKS` in
`crates/qcore-c-gateway/src/legacy_route_table.rs` (10s, 10u, 10y, 10z, 11g,
11i, 11u, 12f). Unlike `STATEMENT_FALLBACKS`, none of these rows is hook
H-U's uncast row, so every row is guarded with `uncastRoute = false`. -/
inductive ReturnFallbackRule where
  | r10s
  | r10u
  | r10y
  | r10z
  | r11g
  | r11i
  | r11u
  | r12f
  deriving DecidableEq, Repr

/-- Rust `return_fallback_keeps`: kept when the fallback did not admit the
return or when the returned expression hides no unread place. -/
def returnFallbackKeeps (admitted hides : Bool) : Bool :=
  laterKeeps false admitted hides

/-- A single return fallback row's answer after the guard in
`ReturnFallback::ask` (Rust `unless_a_hidden_place` keyed on the returned
expression's Clang node). -/
def guardedReturnFallback (_rule : ReturnFallbackRule) (hides : Bool) (a : Answer) : Answer :=
  if returnFallbackKeeps (a == .admit) hides then a else .decline

/-- Consulting the guarded return fallback table in order (`ask_return_fallbacks`
with `arm_obligations::consult`): the first non-declining guarded answer wins;
if every row declines, the table declines and the original refused return
remains. -/
def consultReturnFallbacks (hides : Bool) : List (ReturnFallbackRule × Answer) → Answer
  | [] => .decline
  | (r, a) :: rest =>
    match guardedReturnFallback r hides a with
    | .decline => consultReturnFallbacks hides rest
    | other => other

theorem return_fallback_keeps_eq_later_keeps_false (admitted hides : Bool) :
    returnFallbackKeeps admitted hides = laterKeeps false admitted hides :=
  rfl

theorem return_fallback_never_admits_hidden_place (r : ReturnFallbackRule) (a : Answer) :
    guardedReturnFallback r true a ≠ .admit := by
  cases a <;> simp [guardedReturnFallback, returnFallbackKeeps, laterKeeps]

theorem return_fallback_keeps_refusal (r : ReturnFallbackRule) (h : Bool) :
    guardedReturnFallback r h .refuse = .refuse := by
  simp [guardedReturnFallback, returnFallbackKeeps, laterKeeps]

theorem return_fallback_nothing_hidden_is_identity (r : ReturnFallbackRule) (a : Answer) :
    guardedReturnFallback r false a = a := by
  simp [guardedReturnFallback, returnFallbackKeeps, laterKeeps]

theorem return_fallback_guard_only_removes_admissions (r : ReturnFallbackRule) (h : Bool)
    (a : Answer) :
    guardedReturnFallback r h a = a ∨ (a = .admit ∧ guardedReturnFallback r h a = .decline) := by
  cases a <;> cases h <;> simp [guardedReturnFallback, returnFallbackKeeps, laterKeeps]

theorem return_fallback_table_never_admits_hidden_place :
    ∀ (answers : List (ReturnFallbackRule × Answer)),
      consultReturnFallbacks true answers ≠ .admit
  | [] => by simp [consultReturnFallbacks]
  | (r, a) :: rest => by
    simp only [consultReturnFallbacks]
    have hhead : guardedReturnFallback r true a ≠ .admit :=
      return_fallback_never_admits_hidden_place r a
    cases h : guardedReturnFallback r true a with
    | decline => exact return_fallback_table_never_admits_hidden_place rest
    | admit => exact absurd h hhead
    | refuse => simp

/-! ## Plain-name views at a call actual narrowed to rule 10k's FL-05 table
(card R12H-PLAIN-NAME-VIEW-AT-ACTUAL, rule 12h amended) -/

/-- Base object-view predicate over a plain name at a value position. -/
def removableNameView (valuePos : Bool) (c : ConvClass)
    (qualified chainViews plainName : Bool) : Bool :=
  valuePos && objectView c qualified && chainViews && plainName

/-- Rust `removable_name_view_at_pos`: at a call actual (`callActual = true`),
hook H-U removes a plain-name view (or chain of views) only when rule 10k's
FL-05 table admits it (`actualAdmitted = true`, decided by
`QCore.TypedActualCastSizeof.admitCastChain` / `admitPointerCastActual`);
at every other value position (`callActual = false`), `removableNameView`
applies unchanged. -/
def removableNameViewAtPos (callActual actualAdmitted valuePos : Bool) (c : ConvClass)
    (qualified chainViews plainName : Bool) : Bool :=
  removableNameView valuePos c qualified chainViews plainName && (!callActual || actualAdmitted)

/-- Rust `plain_name_actual_view_keeps`: when a cast at a call actual is an
explicit pointer-view cast (or cast chain) of a plain object name
(`callActual && plainNameView`), hook H-U0 (`uncast_call_actuals`,
`uncast_returned_call`), the later-route guard (`unread_hidden_place`) and
rule 71a (`uncast_returned_views`) keep an admission only when rule 10k's
FL-05 table admits the cast (`actualAdmitted = true`). -/
def plainNameActualViewKeeps (callActual plainNameView actualAdmitted : Bool) : Bool :=
  !(callActual && plainNameView) || actualAdmitted

theorem call_actual_refused_by_fl05_is_never_removable (v : Bool) (c : ConvClass)
    (q cv n : Bool) :
    removableNameViewAtPos true false v c q cv n = false := by
  simp [removableNameViewAtPos]

theorem call_actual_punned_view_is_never_removable (links : Bool) (pos : ActualPosition)
    (vol : Bool) (pt : CastPointee) (v : Bool) (c : ConvClass) (q cv n : Bool) :
    removableNameViewAtPos true (admitCastChain ⟨links, pos, .punnedView, vol, pt⟩)
      v c q cv n = false := by
  rw [cast_chain_refuses_punned_composition]
  exact call_actual_refused_by_fl05_is_never_removable v c q cv n

theorem call_actual_unclassified_pointee_is_never_removable (links : Bool) (pos : ActualPosition)
    (cls : CastClass) (vol : Bool) (v : Bool) (c : ConvClass) (q cv n : Bool) :
    removableNameViewAtPos true (admitCastChain ⟨links, pos, cls, vol, .other⟩)
      v c q cv n = false := by
  have h : admitCastChain ⟨links, pos, cls, vol, .other⟩ = false := by
    simp [admitCastChain, CastChainInput.composed, pointer_cast_refuses_other_pointee]
  rw [h]
  exact call_actual_refused_by_fl05_is_never_removable v c q cv n

theorem call_actual_volatile_or_atomic_is_never_removable (links : Bool) (pos : ActualPosition)
    (cls : CastClass) (pt : CastPointee) (v : Bool) (c : ConvClass) (q cv n : Bool) :
    removableNameViewAtPos true (admitCastChain ⟨links, pos, cls, true, pt⟩)
      v c q cv n = false := by
  have h : admitCastChain ⟨links, pos, cls, true, pt⟩ = false := by
    simp [admitCastChain, CastChainInput.composed, pointer_cast_refuses_volatile_or_atomic]
  rw [h]
  exact call_actual_refused_by_fl05_is_never_removable v c q cv n

theorem removable_name_view_at_pos_refines (ca aa v : Bool) (c : ConvClass) (q cv n : Bool)
    (h : removableNameViewAtPos ca aa v c q cv n = true) :
    removableNameView v c q cv n = true := by
  simp only [removableNameViewAtPos, Bool.and_eq_true] at h
  exact h.1

theorem non_call_actual_name_view_unchanged (aa v : Bool) (c : ConvClass) (q cv n : Bool) :
    removableNameViewAtPos false aa v c q cv n = removableNameView v c q cv n := by
  simp [removableNameViewAtPos]

theorem plain_name_actual_view_refused_never_kept :
    plainNameActualViewKeeps true true false = false := by
  rfl

theorem plain_name_actual_punned_view_never_kept (links : Bool) (pos : ActualPosition)
    (vol : Bool) (pt : CastPointee) :
    plainNameActualViewKeeps true true (admitCastChain ⟨links, pos, .punnedView, vol, pt⟩) =
      false := by
  rw [cast_chain_refuses_punned_composition]
  rfl

theorem plain_name_actual_unclassified_pointee_never_kept (links : Bool) (pos : ActualPosition)
    (cls : CastClass) (vol : Bool) :
    plainNameActualViewKeeps true true (admitCastChain ⟨links, pos, cls, vol, .other⟩) =
      false := by
  have h : admitCastChain ⟨links, pos, cls, vol, .other⟩ = false := by
    simp [admitCastChain, CastChainInput.composed, pointer_cast_refuses_other_pointee]
  rw [h]
  rfl

theorem plain_name_actual_volatile_or_atomic_never_kept (links : Bool) (pos : ActualPosition)
    (cls : CastClass) (pt : CastPointee) :
    plainNameActualViewKeeps true true (admitCastChain ⟨links, pos, cls, true, pt⟩) =
      false := by
  have h : admitCastChain ⟨links, pos, cls, true, pt⟩ = false := by
    simp [admitCastChain, CastChainInput.composed, pointer_cast_refuses_volatile_or_atomic]
  rw [h]
  rfl

theorem plain_name_actual_valid_view_kept (ca pv : Bool) :
    plainNameActualViewKeeps ca pv true = true := by
  cases ca <;> cases pv <;> rfl

theorem non_call_actual_or_non_plain_view_kept (ca pv aa : Bool) :
    plainNameActualViewKeeps false pv aa = true ∧
      plainNameActualViewKeeps ca false aa = true := by
  constructor <;> cases ca <;> cases pv <;> cases aa <;> rfl

/-! ## First classification without a unique Clang node
(card FQ70-FIRST-CLASSIFICATION-NO-NODE, gateway rule 12h amended) -/

/-- Rust `first_classification_no_node_keeps`: when hook H-U0 is asked of a
statement's or returned call's first classification and no unique Clang node
is available (`hasUniqueNode = false`), an admission (`admitted = true`) is
refused fail-closed whenever an actual spells a pointer cast
(`actualPointerCast = true`) that rule 12y's `cast_place` does not read as a
plain object name (`castPlaceReads = false`). -/
def firstClassificationNoNodeKeeps
    (admitted hasUniqueNode actualPointerCast castPlaceReads : Bool) : Bool :=
  !admitted || hasUniqueNode || !actualPointerCast || castPlaceReads

/-- First classification's answer after hook H-U0's no-node guard. -/
def guardedFirstClassificationNoNode
    (hasUniqueNode actualPointerCast castPlaceReads : Bool) (a : Answer) : Answer :=
  if firstClassificationNoNodeKeeps (a == .admit) hasUniqueNode actualPointerCast castPlaceReads
  then a
  else .refuse

theorem first_classification_no_node_refuses_unread_cast (a : Answer) :
    guardedFirstClassificationNoNode false true false a ≠ .admit := by
  cases a <;> simp [guardedFirstClassificationNoNode, firstClassificationNoNodeKeeps]

theorem first_classification_no_node_keeps_refusal (u p r : Bool) :
    guardedFirstClassificationNoNode u p r .refuse = .refuse := by
  simp [guardedFirstClassificationNoNode, firstClassificationNoNodeKeeps]

theorem first_classification_no_node_only_removes_admissions (u p r : Bool) (a : Answer) :
    guardedFirstClassificationNoNode u p r a = a ∨
      (a = .admit ∧ guardedFirstClassificationNoNode u p r a = .refuse) := by
  cases a <;> cases u <;> cases p <;> cases r <;>
    simp [guardedFirstClassificationNoNode, firstClassificationNoNodeKeeps]

theorem first_classification_no_node_unique_node_unchanged (p r : Bool) (a : Answer) :
    guardedFirstClassificationNoNode true p r a = a := by
  simp [guardedFirstClassificationNoNode, firstClassificationNoNodeKeeps]

theorem first_classification_no_node_readable_cast_kept (u : Bool) (a : Answer) :
    guardedFirstClassificationNoNode u true true a = a := by
  cases a <;> cases u <;> simp [guardedFirstClassificationNoNode, firstClassificationNoNodeKeeps]

theorem first_classification_no_node_no_cast_kept (u r : Bool) (a : Answer) :
    guardedFirstClassificationNoNode u false r a = a := by
  cases a <;> cases u <;> cases r <;>
    simp [guardedFirstClassificationNoNode, firstClassificationNoNodeKeeps]
/-! ### Card R12H-TYPEDEF-POINTEE: a pointee spelled through a typedef

A typedef name is a synonym for its type (C11 6.7.8p3). Rust
`typedef_view_pointee::ViewPointees` replaces the name by what every typedef
declaration of it in the unit resolves to; rule 10k's table then decides. -/

/-- What one declaration of a typedef name resolves to. Two scalars and two
structs stand for any two different types of that kind. -/
inductive PointeeShape where
  | scalar
  | otherScalar
  | taggedStruct
  | otherStruct
  | opaque
  deriving DecidableEq, Repr

/-- Rust `typedef_view_pointee::Named`: the type every declaration names, or a
name that is not read. `hidden` is a `volatile` or `_Atomic` it hides. -/
inductive TypedefPointee where
  | type (shape : PointeeShape) (hidden : Bool)
  | opaque (hidden : Bool)
  deriving DecidableEq, Repr

def TypedefPointee.ofDecl : PointeeShape → Bool → TypedefPointee
  | .opaque, hidden => .opaque hidden
  | shape, hidden => .type shape hidden

def TypedefPointee.hidden : TypedefPointee → Bool
  | .type _ hidden => hidden
  | .opaque hidden => hidden

/-- Two declarations of one name agree or the name is not read. -/
def TypedefPointee.join (one other : TypedefPointee) : TypedefPointee :=
  if one = other then one else .opaque (one.hidden || other.hidden)

/-- The pointee class rule 10k's table reads. A struct counts only when its
tag is declared, since Clang may print an untagged record under its name. -/
def TypedefPointee.pointee (tagDeclared : Bool) : TypedefPointee → CastPointee
  | .type .scalar _ => .scalar
  | .type .otherScalar _ => .scalar
  | .type .taggedStruct _ => if tagDeclared then .taggedStruct else .other
  | .type .otherStruct _ => if tagDeclared then .taggedStruct else .other
  | .type .opaque _ => .other
  | .opaque _ => .other

/-- The table's answer for a view of an untyped pointer as the named type. -/
def TypedefPointee.admitted (tagDeclared : Bool) (named : TypedefPointee) : Bool :=
  admitPointerCastActual ⟨.borrowed, .typedView, named.hidden, named.pointee tagDeclared⟩

def typedefViewAdmitted (first : PointeeShape) (firstHidden : Bool) (second : PointeeShape)
    (secondHidden tagDeclared : Bool) : Bool :=
  ((TypedefPointee.ofDecl first firstHidden).join
    (TypedefPointee.ofDecl second secondHidden)).admitted tagDeclared

theorem one_declaration_repeated_is_itself (named : TypedefPointee) :
    named.join named = named := by
  simp [TypedefPointee.join]

theorem two_types_under_one_name_are_never_read (one other : TypedefPointee) (h : one ≠ other)
    (tag : Bool) : (one.join other).admitted tag = false := by
  simp [TypedefPointee.join, h, TypedefPointee.admitted, TypedefPointee.pointee,
    pointer_cast_refuses_other_pointee]

theorem a_name_that_is_not_read_is_refused (hidden tag : Bool) :
    (TypedefPointee.opaque hidden).admitted tag = false := by
  simp [TypedefPointee.admitted, TypedefPointee.pointee, pointer_cast_refuses_other_pointee]

theorem a_hidden_qualifier_survives_join (one other : TypedefPointee) :
    (one.join other).hidden = (one.hidden || other.hidden) := by
  unfold TypedefPointee.join
  split
  · next h => subst h; simp
  · rfl

/-- On the result's side or the operand's, at every class and pointee. -/
theorem a_hidden_qualifier_is_refused (named : TypedefPointee) (h : named.hidden = true)
    (pos : ActualPosition) (cls : CastClass) (written : Bool) (pt : CastPointee) :
    admitPointerCastActual ⟨pos, cls, written || named.hidden, pt⟩ = false := by
  simp [h, pointer_cast_refuses_volatile_or_atomic]

theorem an_undeclared_tag_is_refused (hidden : Bool) :
    (TypedefPointee.type .taggedStruct hidden).admitted false = false := by
  simp [TypedefPointee.admitted, TypedefPointee.pointee, pointer_cast_refuses_other_pointee]

/-- The name is read exactly as the type written out. -/
theorem a_named_type_is_read_as_written (pos : ActualPosition) (cls : CastClass) (hidden : Bool) :
    admitPointerCastActual ⟨pos, cls, (TypedefPointee.type .taggedStruct hidden).hidden,
        (TypedefPointee.type .taggedStruct hidden).pointee true⟩ =
      admitPointerCastActual ⟨pos, cls, hidden, .taggedStruct⟩ ∧
    admitPointerCastActual ⟨pos, cls, (TypedefPointee.type .scalar hidden).hidden,
        (TypedefPointee.type .scalar hidden).pointee true⟩ =
      admitPointerCastActual ⟨pos, cls, hidden, .scalar⟩ :=
  ⟨rfl, rfl⟩

/-! ## View-chain removal at value positions
(card FQ70-VIEW-CHAIN-PRECISION, gateway rule 12h amended) -/

theorem object_view_is_view_class (c : ConvClass) (q : Bool)
    (h : objectView c q = true) :
    c = .byteView ∨ c = .typedView ∨ c = .punnedView ∨ c = .qualifier := by
  cases c <;> simp [objectView] at h ⊢

theorem removable_name_view_requires_value_pos (ca aa : Bool) (c : ConvClass) (q cv n : Bool) :
    removableNameViewAtPos ca aa false c q cv n = false := by
  simp [removableNameViewAtPos, removableNameView]

theorem removable_name_view_requires_all_chain_views (ca aa v : Bool) (c : ConvClass)
    (q n : Bool) :
    removableNameViewAtPos ca aa v c q false n = false := by
  simp [removableNameViewAtPos, removableNameView]

theorem removable_name_view_requires_plain_name (ca aa v : Bool) (c : ConvClass) (q cv : Bool) :
    removableNameViewAtPos ca aa v c q cv false = false := by
  simp [removableNameViewAtPos, removableNameView]

theorem removable_name_view_rejects_qualified (ca aa v : Bool) (c : ConvClass) (cv n : Bool) :
    removableNameViewAtPos ca aa v c true cv n = false := by
  simp [removableNameViewAtPos, removableNameView, objectView]

theorem removable_name_view_rejects_integer_to_pointer (ca aa v q cv n : Bool) :
    removableNameViewAtPos ca aa v .integerToPointer q cv n = false := by
  simp [removableNameViewAtPos, removableNameView, objectView]

theorem removable_name_view_rejects_pointer_to_integer (ca aa v q cv n : Bool) :
    removableNameViewAtPos ca aa v .pointerToInteger q cv n = false := by
  simp [removableNameViewAtPos, removableNameView, objectView]

theorem removable_name_view_rejects_function_pointer (ca aa v q cv n : Bool) :
    removableNameViewAtPos ca aa v .functionPointer q cv n = false := by
  simp [removableNameViewAtPos, removableNameView, objectView]

theorem removable_name_view_admits_valid_chain_at_call_actual (c : ConvClass)
    (hv : objectView c false = true) :
    removableNameViewAtPos true true true c false true true = true := by
  simp [removableNameViewAtPos, removableNameView, hv]

theorem removable_name_view_chain_preserves_identity
    (transfer : Int → Int) (ca aa v : Bool) (c : ConvClass) (q cv n : Bool)
    (target : Pointee) (innerLinks : List (ConvClass × Pointee)) (val val' : Val)
    (hrem : removableNameViewAtPos ca aa v c q cv n = true)
    (hinner : AllViews innerLinks)
    (hconv : convertChain transfer (innerLinks ++ [(c, target)]) val = .value val') :
    identityOf val' = identityOf val := by
  have hbase : removableNameView v c q cv n = true :=
    removable_name_view_at_pos_refines ca aa v c q cv n hrem
  have hobj : objectView c q = true := by
    simp [removableNameView] at hbase
    exact hbase.1.1.2
  have hc : c = .byteView ∨ c = .typedView ∨ c = .punnedView ∨ c = .qualifier :=
    object_view_is_view_class c q hobj
  have hall : AllViews (innerLinks ++ [(c, target)]) := by
    intro l hl
    rw [List.mem_append] at hl
    cases hl with
    | inl h => exact hinner l h
    | inr h =>
      simp at h
      subst h
      exact hc
  exact chain_preserves_identity transfer (innerLinks ++ [(c, target)]) val val' hall hconv

end QCore.UncastLaterLowerings
