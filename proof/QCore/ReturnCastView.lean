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

/-!
# The return position's placement of the view removal (card CG10-READER-GAPS, rule 71a)

Rule 12i reads a refused whole-call return with rule W44 but declines a call
whose actuals hide places behind identity-preserving views (rule 15z's
guard). Rule 71a, at rule 12i's placement, removes **every** view the guard
names and reads the uncast call; it reads only when every removed view's
pointee is `void`, a character, a scalar (or a typedef of one) or a tagged
`struct` (`return_cast_view::read_uncast`, bound to `RETURN_VIEW_VECTORS`).

The model proves:

* the decision vectors, and that a view to any other pointee (a union, a
  record typedef: rule 10w's) or a non-whole-call return is never read;
* **nothing is left hidden**: after the removal no actual is a view the guard
  names, so the reason rule 15z declined (a hidden place W44 reads as no
  place) is gone;
* **the callee is handed the same identities**: removing the views keeps
  every actual's identity (`QCore.CastSemantics.view_preserves_identity` for
  each removed view), so the uncast call's reads decide exactly the objects
  the cast call hands over.

## What this is not

A model of the classifier or of W44: that rule 12i and W4 decide the uncast
call at the contract's positions is theirs (`QCore.ReturnCallActuals`), and
the token/AST match is trust boundary 28.
-/

namespace QCore.ReturnCastView

open QCore.CastSemantics

/-- What a removed view points at. -/
inductive ViewPointee where
  | byte
  | scalar
  | taggedStruct
  | other
  deriving DecidableEq, Repr

/-- A view whose pointee is not `other` is removed. -/
def removablePointee (v : ViewPointee) : Bool := v != .other

/-- Rule 71a's decision. -/
def readUncast (wholeCall : Bool) (views : List ViewPointee) : Bool :=
  wholeCall && !views.isEmpty && views.all removablePointee

/-- The Rust's `RETURN_VIEW_VECTORS`. -/
def returnViewVectors : List (Bool × List ViewPointee × Bool) :=
  [ (true, [.byte], true), (true, [.scalar], true), (true, [.taggedStruct], true),
    (true, [.byte, .byte], true), (true, [.other], false), (true, [.byte, .other], false),
    (false, [.byte], false), (true, [], false) ]

theorem return_view_vectors_hold :
    returnViewVectors.all (fun (w, vs, r) => readUncast w vs == r) = true := by
  decide

/-- Only a whole-call return is read. -/
theorem only_a_whole_call_is_read (vs : List ViewPointee) : readUncast false vs = false := by
  simp [readUncast]

/-- A view to a union or a record typedef (`other`) keeps the refusal. -/
theorem a_kept_view_keeps_the_refusal (w : Bool) (vs : List ViewPointee)
    (h : .other ∈ vs) : readUncast w vs = false := by
  cases w with
  | false => rfl
  | true =>
    simp only [readUncast, Bool.true_and, Bool.and_eq_false_iff]
    right
    simp only [List.all_eq_false]
    exact ⟨.other, h, by decide⟩

/-! ## Nothing is left hidden, and the identities are kept -/

/-- One actual of the returned call: a place's value (its identity), a view
of a place (the guard names it), or anything else. -/
inductive Actual where
  | place (identity : Nat)
  | view (identity : Nat)
  | other
  deriving DecidableEq, Repr

/-- The identity an actual hands the callee (`none`: no tracked identity). -/
def handed : Actual → Option Nat
  | .place i => some i
  | .view i => some i
  | .other => none

/-- Whether the guard names this actual. -/
def hides : Actual → Bool
  | .view _ => true
  | _ => false

/-- The removal of one view: its operand's place. -/
def uncast : Actual → Actual
  | .view i => .place i
  | a => a

/-- After the removal no actual hides a place. -/
theorem nothing_is_left_hidden (as : List Actual) : (as.map uncast).any hides = false := by
  induction as with
  | nil => rfl
  | cons a as ih =>
    cases a <;> simp_all [uncast, hides]

/-- The removal hands the callee exactly the identities the cast call does. -/
theorem the_same_identities_are_handed (as : List Actual) :
    (as.map uncast).map handed = as.map handed := by
  induction as with
  | nil => rfl
  | cons a as ih =>
    cases a <;> simp_all [uncast, handed]

/-- Each removed view is an identity-preserving conversion of its operand
(`view_preserves_identity`), which is what `handed (view i) = some i`
abstracts. -/
theorem a_removed_view_is_its_place (transfer : Int → Int) (c : ConvClass) (target : Pointee)
    (v v' : Val) (hc : c = .byteView ∨ c = .typedView ∨ c = .punnedView ∨ c = .qualifier)
    (h : convert transfer c target v = .value v') : identityOf v' = identityOf v :=
  view_preserves_identity transfer c target v v' hc h

/-! ## A returned load under an identity cast (card K6-RETURN-IDENTITY-CAST, rule 10k (2))

The typed return reader reads a top-level explicit cast of a returned value
as its operand only for a `qualifier`, `byte-view` or `typed-view` class with
no `volatile` or `_Atomic` result pointee
(`typed_access_positions::strips_return_cast`, bound by the single-source
`crates/qcore-c-gateway/tests/vectors/return_identity_cast.vectors.json`,
generated as `QCore.Vectors.ReturnCastViewVectors`). The operand is then read by the unchanged
reader under the unchanged never-bound, not-`may_bind` root premise. -/

/-- The classes a returned cast is read through. -/
def stripsReturnClass : ConvClass → Bool
  | .qualifier => true
  | .byteView => true
  | .typedView => true
  | _ => false

/-- Rule 10k (2)'s decision for a top-level cast of a returned value;
`qualifiedResult` is a `volatile` or `_Atomic` result pointee. -/
def stripsReturnCast (c : ConvClass) (qualifiedResult : Bool) : Bool :=
  !qualifiedResult && stripsReturnClass c

/-- Only the three identity-preserving classes the rule names are read
through. -/
theorem only_identity_classes_are_stripped (c : ConvClass) (q : Bool)
    (h : stripsReturnCast c q = true) :
    c = .qualifier ∨ c = .byteView ∨ c = .typedView := by
  cases q <;> cases c <;> simp_all [stripsReturnCast, stripsReturnClass]

/-- A `volatile` or `_Atomic` result pointee keeps the refusal. -/
theorem a_qualified_result_keeps_the_refusal (c : ConvClass) :
    stripsReturnCast c true = false := by
  simp [stripsReturnCast]

/-- A function pointer, a function/object conversion, an integer made a
pointer, a null pointer and a punned view keep the refusal. -/
theorem a_non_identity_cast_keeps_the_refusal (c : ConvClass) (q : Bool)
    (hc : c = .functionPointer ∨ c = .functionObject ∨ c = .integerToPointer ∨
      c = .nullPointer ∨ c = .punnedView) :
    stripsReturnCast c q = false := by
  rcases hc with rfl | rfl | rfl | rfl | rfl <;> simp [stripsReturnCast, stripsReturnClass]

/-- A stripped cast returns the identity its operand carries: the caller is
handed exactly the pointer the uncast return hands it. -/
theorem a_stripped_cast_returns_the_same_identity (transfer : Int → Int) (c : ConvClass)
    (q : Bool) (target : Pointee) (v v' : Val) (h : stripsReturnCast c q = true)
    (hv : convert transfer c target v = .value v') : identityOf v' = identityOf v := by
  have hc := only_identity_classes_are_stripped c q h
  rcases hc with rfl | rfl | rfl
  · exact view_preserves_identity transfer .qualifier target v v' (by simp) hv
  · exact view_preserves_identity transfer .byteView target v v' (by simp) hv
  · exact view_preserves_identity transfer .typedView target v v' (by simp) hv

/-- The return reader through a cast: the operand's read when the cast is
stripped, the refusal otherwise. -/
def readReturnCast {α β : Type} (read : α → Option β) (c : ConvClass) (q : Bool)
    (operand : α) : Option β :=
  if stripsReturnCast c q then read operand else none

/-- A stripped cast is read exactly as its operand: every refusal of the
operand's read (a released or tracked root, an interior address, a scalar
operand) stands. -/
theorem a_stripped_cast_is_its_operand {α β : Type} (read : α → Option β) (c : ConvClass)
    (q : Bool) (x : α) (h : stripsReturnCast c q = true) :
    readReturnCast read c q x = read x := by
  simp [readReturnCast, h]

/-- Every other cast keeps the refusal it had before the card. -/
theorem a_kept_cast_refuses {α β : Type} (read : α → Option β) (c : ConvClass) (q : Bool)
    (x : α) (h : stripsReturnCast c q = false) : readReturnCast read c q x = none := by
  simp [readReturnCast, h]

/-- The reading only adds answers: whatever it admits, the operand's read
admits. -/
theorem the_cast_reading_only_adds {α β : Type} (read : α → Option β) (c : ConvClass)
    (q : Bool) (x : α) (y : β) (h : readReturnCast read c q x = some y) : read x = some y := by
  unfold readReturnCast at h
  split at h
  · exact h
  · cases h

/-! ## Outer implicit view wrappers in `through_view` (card CG10-UNCAST-VIEW-CONST-TYPEDEF-BASE, amending rule 71a)

When an explicit view cast at a call actual converts implicitly to the
callee's parameter type (e.g. `(unsigned char *)item->valuestring` passed to
`void *` or `const unsigned char *`), Clang wraps the `CStyleCastExpr` in an
`ImplicitCastExpr` (`BitCast` or `NoOp`). Rule 71a's `through_view` peels
outer `ImplicitCastExpr` wrappers only when every peeled
implicit wrapper is an identity-preserving, non-punned object-pointer
conversion (`byteView`, `typedView`, `qualifier`) with neither `volatile` nor
`_Atomic` pointee (`peelsImplicitViewWrapper`, bound to Rust's
`return_cast_view::IMPLICIT_VIEW_WRAPPER_VECTORS`). -/

/-- Whether an outer `ImplicitCastExpr` wrapping a call actual's explicit
view cast may be peeled by `through_view`. -/
def peelsImplicitViewWrapper (c : ConvClass) (qualifiedPointee : Bool) : Bool :=
  !qualifiedPointee && stripsReturnClass c

/-- The Rust's `IMPLICIT_VIEW_WRAPPER_VECTORS`. -/
def implicitViewWrapperVectors : List (ConvClass × Bool × Bool) :=
  [ (.byteView, false, true),
    (.typedView, false, true),
    (.qualifier, false, true),
    (.byteView, true, false),
    (.typedView, true, false),
    (.qualifier, true, false),
    (.punnedView, false, false),
    (.functionPointer, false, false),
    (.functionObject, false, false),
    (.pointerToInteger, false, false),
    (.integerToPointer, false, false),
    (.nullPointer, false, false),
    (.nullTest, false, false),
    (.scalar, false, false),
    (.atomic, false, false),
    (.addressSpace, false, false),
    (.discard, false, false),
    (.arrayDecay, false, false),
    (.functionDecay, false, false),
    (.unlisted, false, false) ]

theorem implicit_view_wrapper_vectors_hold :
    implicitViewWrapperVectors.all (fun (c, q, r) => peelsImplicitViewWrapper c q == r) = true := by
  decide

/-- Only the three identity-preserving non-punned classes with unqualified
pointees are peeled as implicit wrappers. -/
theorem only_identity_implicit_wrappers_are_peeled (c : ConvClass) (q : Bool)
    (h : peelsImplicitViewWrapper c q = true) :
    (c = .qualifier ∨ c = .byteView ∨ c = .typedView) ∧ q = false := by
  cases q <;> cases c <;> simp_all [peelsImplicitViewWrapper, stripsReturnClass]

/-- A `volatile` or `_Atomic` pointee on either side of an implicit wrapper
keeps the refusal. -/
theorem qualified_implicit_wrapper_keeps_refusal (c : ConvClass) :
    peelsImplicitViewWrapper c true = false := by
  simp [peelsImplicitViewWrapper]

/-- Any non-identity or punned implicit wrapper keeps the refusal. -/
theorem non_identity_implicit_wrapper_keeps_refusal (c : ConvClass) (q : Bool)
    (hc : c = .punnedView ∨ c = .functionPointer ∨ c = .functionObject ∨
      c = .pointerToInteger ∨ c = .integerToPointer ∨ c = .nullPointer ∨
      c = .nullTest ∨ c = .scalar ∨ c = .atomic ∨ c = .addressSpace ∨
      c = .discard ∨ c = .arrayDecay ∨ c = .functionDecay ∨ c = .unlisted) :
    peelsImplicitViewWrapper c q = false := by
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    simp [peelsImplicitViewWrapper, stripsReturnClass]

/-- A peeled implicit wrapper preserves the object identity of the explicit
view cast it wraps. -/
theorem peeled_implicit_wrapper_preserves_identity (transfer : Int → Int) (c : ConvClass)
    (q : Bool) (target : Pointee) (v v' : Val)
    (h : peelsImplicitViewWrapper c q = true)
    (hv : convert transfer c target v = .value v') : identityOf v' = identityOf v := by
  have ⟨hc, _⟩ := only_identity_implicit_wrappers_are_peeled c q h
  rcases hc with rfl | rfl | rfl
  · exact view_preserves_identity transfer .qualifier target v v' (by simp) hv
  · exact view_preserves_identity transfer .byteView target v v' (by simp) hv
  · exact view_preserves_identity transfer .typedView target v v' (by simp) hv

/-- Evaluating a chain of outer implicit wrappers around a value. -/
def evalWrapperChain (transfer : Int → Int) : List (ConvClass × Pointee) → Val → Outcome
  | [], v => .value v
  | (c, target) :: rest, v =>
      match evalWrapperChain transfer rest v with
      | .value v' => convert transfer c target v'
      | other => other

/-- Any chain of peeled implicit wrappers preserves the inner operand's
identity. -/
theorem peeled_wrapper_chain_preserves_identity (transfer : Int → Int)
    (chain : List (ConvClass × Pointee)) (v v' : Val)
    (hpeel : ∀ step ∈ chain, peelsImplicitViewWrapper step.1 false = true)
    (heval : evalWrapperChain transfer chain v = .value v') :
    identityOf v' = identityOf v := by
  induction chain generalizing v' with
  | nil =>
    simp [evalWrapperChain] at heval
    subst heval
    rfl
  | cons step rest ih =>
    rcases step with ⟨c, target⟩
    simp only [evalWrapperChain] at heval
    cases hrest : evalWrapperChain transfer rest v with
    | value mid =>
      rw [hrest] at heval
      have h1 := peeled_implicit_wrapper_preserves_identity transfer c false target mid v'
        (hpeel (c, target) (by simp)) heval
      have h2 := ih mid (fun s hs => hpeel s (by simp [hs])) hrest
      exact h1.trans h2
    | refuse =>
      rw [hrest] at heval
      cases heval

end QCore.ReturnCastView
