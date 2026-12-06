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
# Built-in type targets and the closed refinement prelude

Card R131-CONST-REFINES-MUT, contract specification §C04.23.6, gateway rule
113. The abstract rule implemented by `crates/qcore-contract/src/
view_refinement.rs` (the prelude, `check_prelude`, `Prelude::derivations`)
and the lifecycle-profiles relation of `contract_views.rs`
(`check_lifecycle_profiles`, `agree_signatures`).

USER DECISIONS 2026-12-06: traits may be implemented for built-in contract
types; refinement types are implemented by (type) traits in a closed
prelude, enabled explicitly per module or per function; refinement must be
mathematically consistent (the five points of C04.23.6).

## The model

* `Ty` is a depth-one built-in contract type with its pointee and lifetime
  erased (the Rust matcher binds a type variable only to a non-pointer, so a
  matched position is always depth one); `cat` is `abi_category`.
* A position's contract is a pair (`pre`, `post`) over a `World`, read at a
  `Role` (point 2): at a parameter the caller grants write permission
  (`granted`) and the callee may write through the pointer (`wrote`); at the
  result the caller may write through what it receives (`mayWrite`).
* `Refines V M` is the one ordering of point 1: `V ⊑ M` ("M refines V") iff
  `pre V ⇒ pre M` and `post M ⇒ post V`. The refining (detailed) side is on
  the right.
* `den c w`, a behaviour satisfying `c`: `pre ⇒ post`. The refinement-type
  reading of point 3 is `borrow_const_reading`.
* An `Impl` is a prelude impl (role, view pattern, model pattern), `Lawful`
  when it states a true refinement; `prelude` is the shipped one.
* `Accepts` is the consumer's check at one position: equal categories, or,
  with the relation enabled, one enabled impl (`Derives`). It does not
  compose chains; `Chain` is the relation the impls generate, closed under
  reflexivity and transitivity.

## The theorems

* `refines_refl`, `refines_trans`, `refinesAt_preorder`: the ordering is a
  preorder; `refines_sound`: a refinement keeps every behaviour.
* `const_borrow_refines_mut_ptr` (the prelude impl's witness),
  `mut_borrow_does_not_refine_const_ptr` (the reverse has no impl),
  `const_borrow_does_not_refine_mut_ptr_at_result` (variance by role),
  `borrow_const_reading`, `borrow_const_implies_ptr_mut`.
* `prelude_lawful`, `derives_sound`, `accepts_sound`, `signature_sound`:
  every accepted position is a true refinement.
* `chain_preorder`, `chain_sound`, `accepts_in_chain`,
  `lookup_is_incomplete`: the generated relation is a preorder contained in
  the semantic one, the lookup is inside it, and it does not compose chains
  (sound, incomplete; the chain policy).
* `not_enabled_is_exact`, `enabling_monotone`, `enabling_flag_monotone`,
  `derivations_are_propositional`: without enabling nothing changes;
  enabling only restricts where a true relation is used (point 5).
* `overwritable_relation_item_refused`, `unwitnessed_impl_refused`: the
  prelude's checks (points 4 and 5).
* `cio_chunk_is_locked_view_accepted`,
  `cio_chunk_is_locked_refused_without_enabling`: the shipped projection.

## What this is not

A model of parsing, pattern matching over written types, or the loader.
That the scanner reads the prelude as written, that `derivations` matches a
written type exactly when the erased `Ty` equals the impl's, and that the
views lock records the pair, are review premises (trust boundary 28), pinned
by `crates/qcore-contract/tests/contract_views.rs`,
`crates/qcore-contract/tests/contract_inherit.rs` and the corpus test.
-/

namespace QCore.ViewRefinement

inductive Mut where
  | mut
  | const
  deriving DecidableEq, Repr

/-- A depth-one built-in contract type, pointee and lifetime erased. -/
inductive Ty where
  | scalar (name : String)
  | ptr (m : Mut)
  | borrow (m : Mut)
  | own
  deriving DecidableEq, Repr

/-- The ABI category (`contract_views::abi_category`). -/
inductive Cat where
  | scalar (name : String)
  | ptr (m : Mut)
  deriving DecidableEq, Repr

def cat : Ty → Cat
  | .scalar n => .scalar n
  | .ptr m => .ptr m
  | .borrow m => .ptr m
  | .own => .ptr .mut

inductive Role where
  | parameter
  | result
  deriving DecidableEq, Repr

/-- What happens at one position of one call. -/
structure World where
  /-- The caller granted write permission through the argument. -/
  granted : Bool
  /-- The callee wrote through the pointer during the call. -/
  wrote : Bool
  /-- The caller may write through the returned pointer. -/
  mayWrite : Bool

/-- A position's contract: precondition and guarantee. -/
structure PosContract where
  pre : World → Prop
  post : World → Prop

/-- The contract a category states at a role. -/
def semCat : Role → Cat → PosContract
  | _, .scalar _ => ⟨fun _ => True, fun _ => True⟩
  | .parameter, .ptr .mut => ⟨fun w => w.granted = true, fun _ => True⟩
  | .parameter, .ptr .const => ⟨fun _ => True, fun w => w.wrote = false⟩
  | .result, .ptr .mut => ⟨fun _ => True, fun w => w.mayWrite = true⟩
  | .result, .ptr .const => ⟨fun _ => True, fun _ => True⟩

def sem (r : Role) (t : Ty) : PosContract := semCat r (cat t)

/-- `V ⊑ M`, read "M refines V" (point 1). -/
def Refines (V M : PosContract) : Prop :=
  (∀ w, V.pre w → M.pre w) ∧ (∀ w, M.post w → V.post w)

/-- The refinement at a position of a role (point 2): view `v`, model `m`. -/
def refinesAt (r : Role) (v m : Ty) : Prop := Refines (sem r v) (sem r m)

/-- A behaviour satisfies a contract. -/
def den (c : PosContract) (w : World) : Prop := c.pre w → c.post w

theorem refines_refl (c : PosContract) : Refines c c :=
  ⟨fun _ h => h, fun _ h => h⟩

theorem refines_trans {a b c : PosContract} (h1 : Refines a b) (h2 : Refines b c) :
    Refines a c :=
  ⟨fun w h => h2.1 w (h1.1 w h), fun w h => h1.2 w (h2.2 w h)⟩

theorem refinesAt_trans {r : Role} {a b c : Ty} (h1 : refinesAt r a b)
    (h2 : refinesAt r b c) : refinesAt r a c :=
  refines_trans h1 h2

theorem refinesAt_preorder (r : Role) :
    (∀ t, refinesAt r t t) ∧ (∀ a b c, refinesAt r a b → refinesAt r b c → refinesAt r a c) :=
  ⟨fun t => refines_refl (sem r t), fun _ _ _ h1 h2 => refinesAt_trans h1 h2⟩

/-- A refinement keeps every behaviour: whatever satisfies the model
satisfies the view. -/
theorem refines_sound {V M : PosContract} (h : Refines V M) (w : World) (hm : den M w) :
    den V w :=
  fun hp => h.2 w (hm (h.1 w hp))

theorem equal_categories_refine {r : Role} {v m : Ty} (h : cat v = cat m) :
    refinesAt r v m := by
  unfold refinesAt sem
  rw [h]
  exact refines_refl _

/-- The prelude impl's witness: `ptr<mut, _> ⊑ borrow<'a, const, _>` at a
parameter. -/
theorem const_borrow_refines_mut_ptr :
    refinesAt .parameter (.ptr .mut) (.borrow .const) := by
  refine ⟨?_, ?_⟩ <;> intro _ _ <;> trivial

/-- The reverse direction is unsound, so it has no impl. -/
theorem mut_borrow_does_not_refine_const_ptr :
    ¬ refinesAt .parameter (.ptr .const) (.borrow .mut) := by
  intro h
  have hpre := h.1 ⟨false, false, false⟩ trivial
  simp [sem, semCat, cat] at hpre

/-- Variance by role: the parameter relation does not hold at the result. -/
theorem const_borrow_does_not_refine_mut_ptr_at_result :
    ¬ refinesAt .result (.ptr .mut) (.borrow .const) := by
  intro h
  have hpost := h.2 ⟨false, false, false⟩ trivial
  simp [sem, semCat, cat] at hpost

/-- The refinement-type reading (point 3): `borrow<'a, const, T>` denotes
`{p : ptr<mut, T> | no write through p during the call}`. -/
theorem borrow_const_reading (w : World) :
    den (sem .parameter (.borrow .const)) w ↔
      (den (sem .parameter (.ptr .mut)) w ∧ w.wrote = false) := by
  simp [den, sem, semCat, cat]

/-- `borrow const ≤ ptr mut` is implication between those predicates. -/
theorem borrow_const_implies_ptr_mut (w : World)
    (h : den (sem .parameter (.borrow .const)) w) : den (sem .parameter (.ptr .mut)) w :=
  ((borrow_const_reading w).1 h).1

/-- A prelude impl: its role, view pattern and model pattern. -/
structure Impl where
  role : Role
  view : Ty
  model : Ty

def Lawful (i : Impl) : Prop := refinesAt i.role i.view i.model

/-- The shipped prelude (`view_refinement::PRELUDE_SOURCE`). -/
def prelude : List Impl := [⟨.parameter, .ptr .mut, .borrow .const⟩]

theorem prelude_lawful : ∀ i ∈ prelude, Lawful i := by
  intro i hi
  simp [prelude] at hi
  subst hi
  exact const_borrow_refines_mut_ptr

/-- One enabled impl derives the position. -/
def Derives (E : List Impl) (r : Role) (v m : Ty) : Prop :=
  ∃ i, i ∈ E ∧ i.role = r ∧ i.view = v ∧ i.model = m

theorem derives_sound {E : List Impl} {r : Role} {v m : Ty} (hE : ∀ i ∈ E, Lawful i)
    (h : Derives E r v m) : refinesAt r v m := by
  obtain ⟨i, hi, hr, hv, hm⟩ := h
  have hl := hE i hi
  unfold Lawful at hl
  rw [hr, hv, hm] at hl
  exact hl

/-- The consumer's check at one position: equal categories, or, with the
relation enabled, at least one derivation. -/
def Accepts (enabled : Bool) (E : List Impl) (r : Role) (v m : Ty) : Prop :=
  cat v = cat m ∨ (enabled = true ∧ Derives E r v m)

theorem accepts_sound {en : Bool} {E : List Impl} {r : Role} {v m : Ty}
    (hE : ∀ i ∈ E, Lawful i) (h : Accepts en E r v m) : refinesAt r v m := by
  rcases h with h | ⟨_, h⟩
  · exact equal_categories_refine h
  · exact derives_sound hE h

/-- Without enabling, a category difference refuses exactly as before. -/
theorem not_enabled_is_exact (E : List Impl) (r : Role) (v m : Ty) :
    Accepts false E r v m ↔ cat v = cat m := by
  unfold Accepts
  simp

/-- Enabling more impls never removes an accepted position. -/
theorem enabling_monotone {en : Bool} {E E' : List Impl} {r : Role} {v m : Ty}
    (hsub : ∀ i, i ∈ E → i ∈ E') (h : Accepts en E r v m) : Accepts en E' r v m := by
  rcases h with h | ⟨he, i, hi, rest⟩
  · exact Or.inl h
  · exact Or.inr ⟨he, i, hsub i hi, rest⟩

theorem enabling_flag_monotone {E : List Impl} {r : Role} {v m : Ty}
    (h : Accepts false E r v m) : Accepts true E r v m := by
  rcases h with h | ⟨he, _⟩
  · exact Or.inl h
  · exact absurd he (by decide)

/-- A relation is propositional: a second derivation of the same position is
not ambiguous, it is one more witness of the same proposition. -/
theorem derivations_are_propositional {E : List Impl} {r : Role} {v m : Ty} (i : Impl)
    (h : Derives E r v m) : Derives (i :: E) r v m := by
  obtain ⟨j, hj, rest⟩ := h
  exact ⟨j, List.mem_cons_of_mem i hj, rest⟩

/-- The relation the impls generate, closed under reflexivity (equal
categories) and transitivity. -/
inductive Chain (E : List Impl) (r : Role) : Ty → Ty → Prop where
  | same {v m : Ty} : cat v = cat m → Chain E r v m
  | step {a b c : Ty} : (cat a = cat b ∨ Derives E r a b) → Chain E r b c → Chain E r a c

theorem chain_trans {E : List Impl} {r : Role} {a b c : Ty} (h1 : Chain E r a b)
    (h2 : Chain E r b c) : Chain E r a c := by
  induction h1 with
  | same h => exact .step (Or.inl h) h2
  | step s _ ih => exact .step s (ih h2)

/-- The generated relation is a preorder. -/
theorem chain_preorder (E : List Impl) (r : Role) :
    (∀ t, Chain E r t t) ∧ (∀ a b c, Chain E r a b → Chain E r b c → Chain E r a c) :=
  ⟨fun _ => .same rfl, fun _ _ _ h1 h2 => chain_trans h1 h2⟩

/-- Over lawful impls the generated relation is contained in the semantic
refinement: composing chains would be sound. -/
theorem chain_sound {E : List Impl} {r : Role} {v m : Ty} (hE : ∀ i ∈ E, Lawful i)
    (h : Chain E r v m) : refinesAt r v m := by
  induction h with
  | same h => exact equal_categories_refine h
  | step s _ ih =>
    rcases s with s | s
    · exact refinesAt_trans (equal_categories_refine s) ih
    · exact refinesAt_trans (derives_sound hE s) ih

theorem accepts_in_chain {en : Bool} {E : List Impl} {r : Role} {v m : Ty}
    (h : Accepts en E r v m) : Chain E r v m := by
  rcases h with h | ⟨_, h⟩
  · exact .same h
  · exact .step (Or.inr h) (.same rfl)

/-- The chain policy: the lookup does not compose chains. `ptr<mut> ⊑
borrow<const>` and `borrow<const>` has the category of `ptr<const>`, so the
generated relation relates `ptr<mut>` to a raw `ptr<const>` model, which the
lookup refuses: sound and incomplete. -/
theorem lookup_is_incomplete :
    Chain prelude .parameter (.ptr .mut) (.ptr .const) ∧
      ¬ Accepts true prelude .parameter (.ptr .mut) (.ptr .const) := by
  constructor
  · exact .step (Or.inr ⟨⟨.parameter, .ptr .mut, .borrow .const⟩, by simp [prelude], rfl, rfl,
      rfl⟩) (.same rfl)
  · intro h
    rcases h with h | ⟨_, i, hi, _, _, hm⟩
    · simp [cat] at h
    · simp [prelude] at hi
      subst hi
      simp at hm

/-- A signature: every parameter position at the parameter role, and the
result at the result role, each `(view, model)`. -/
def AcceptsSig (en : Bool) (E : List Impl) (params : List (Ty × Ty)) (result : Ty × Ty) :
    Prop :=
  (∀ p ∈ params, Accepts en E .parameter p.1 p.2) ∧ Accepts en E .result result.1 result.2

theorem signature_sound {en : Bool} {E : List Impl} {params : List (Ty × Ty)}
    {result : Ty × Ty} (hE : ∀ i ∈ E, Lawful i) (h : AcceptsSig en E params result) :
    (∀ p ∈ params, refinesAt .parameter p.1 p.2) ∧ refinesAt .result result.1 result.2 :=
  ⟨fun p hp => accepts_sound hE (h.1 p hp), accepts_sound hE h.2⟩

/-- A relation item and the prelude's check of it (point 5). -/
structure RelationItem where
  name : String
  overwritable : Bool

def checkRelationItem (i : RelationItem) : Except String Unit :=
  if i.overwritable then .error i.name else .ok ()

theorem overwritable_relation_item_refused (i : RelationItem) (h : i.overwritable = true) :
    checkRelationItem i = .error i.name := by
  simp [checkRelationItem, h]

theorem sealed_relation_item_admitted (i : RelationItem) (h : i.overwritable = false) :
    checkRelationItem i = .ok () := by
  simp [checkRelationItem, h]

/-- A prelude impl is admitted only with a witness among the known theorems. -/
def witnessed (known : List String) : Option String → Bool
  | none => false
  | some name => known.contains name

theorem unwitnessed_impl_refused (known : List String) : witnessed known none = false := rfl

/-- The shipped projection: `cio_chunk_is_locked(ch: ptr<mut, u8>) -> i32`
under the model `(chunk: borrow<'call, const, Chunk>) -> i32`, enabled. -/
theorem cio_chunk_is_locked_view_accepted :
    AcceptsSig true prelude [(.ptr .mut, .borrow .const)] (.scalar "i32", .scalar "i32") := by
  constructor
  · intro p hp
    simp at hp
    subst hp
    exact Or.inr ⟨rfl, ⟨.parameter, .ptr .mut, .borrow .const⟩, by simp [prelude], rfl, rfl,
      rfl⟩
  · exact Or.inl rfl

theorem cio_chunk_is_locked_refused_without_enabling :
    ¬ AcceptsSig false prelude [(.ptr .mut, .borrow .const)] (.scalar "i32", .scalar "i32") := by
  intro h
  have hp := (not_enabled_is_exact _ _ _ _).1 (h.1 (.ptr .mut, .borrow .const) (by simp))
  simp [cat] at hp

end QCore.ViewRefinement
