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
# Multi-parent borrowed result (Card U13, contract specification §C04.15.2)

Formalizes `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`
over the abstract parent liveness domain `ParentState`, matching
`crates/qcore-contract/src/multi_parent_borrow.rs` (`ParentState`,
`MultiParentBorrowDecision`, `Verdict`, `ViolationKind`,
`resolve_multi_parent_borrow`, `decide_use_action`, `decide_destroy_action`,
`decide_drop_without_destroy`). The shared decision vectors are single-sourced
in `crates/qcore-c-gateway/tests/vectors/multi_parent_borrow.vectors.json` and
checked by `QCore.Vectors.MultiParentBorrowVectors`.

## Semantics

Functions such as Fluent Bit's `flb_utils_resolve_config_path` (`src/flb_utils.c`)
return a pointer borrowed from one of multiple candidate input parents (`p1`,
`p2`, ...). Because the static checker cannot know which candidate parent the
returned pointer aliases at runtime, the returned view is:

* **Live (`MultiParentBorrowDecision.borrowedLive nullable`)** iff the parent
  list is non-empty and ALL candidate parents are proved `ParentState.live`.
  Using the view is `Verdict.safe`, dropping it without destroy is `Verdict.safe`,
  and destroying it directly is `Verdict.unsafe_` (`ViolationKind.invalidRelease`).
* **Dangling (`MultiParentBorrowDecision.dangling`)** as soon as ANY candidate
  parent is `ParentState.released` (regardless of the states of the other
  parents). Using the view is `Verdict.unsafe_` (`ViolationKind.useAfterRelease`),
  dropping it without use is `Verdict.safe`, and destroying it directly is
  `Verdict.unsafe_` (`ViolationKind.invalidRelease`).
* **Refused fail-closed (`MultiParentBorrowDecision.refuseUnknown`)** when the
  parent list is empty, or when no parent is `released` and at least one parent
  is `ParentState.unknown`. Using or dropping is `Verdict.unknown`, while
  destroying the borrowed view directly remains `Verdict.unsafe_`
  (`ViolationKind.invalidRelease`).
-/

namespace QCore.MultiParentBorrow

abbrev ParentId := Nat
abbrev HandleId := Nat

/-- Abstract liveness state of a candidate parent parameter. -/
inductive ParentState where
  | live
  | released
  | unknown
  deriving DecidableEq, Repr

/-- Resolved view state for `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`. -/
inductive MultiParentBorrowDecision where
  | borrowedLive (nullable : Bool)
  | dangling
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Recorded safety violation class. -/
inductive ViolationKind where
  | none
  | invalidRelease
  | useAfterRelease
  deriving DecidableEq, Repr

/-- Fail-closed multi-parent borrow decision matching
`multi_parent_borrow::resolve_multi_parent_borrow`. -/
def resolveMultiParentBorrow
    (parentStates : List ParentState)
    (nullable : Bool) : MultiParentBorrowDecision :=
  match parentStates with
  | [] => .refuseUnknown
  | _ :: _ =>
      if parentStates.any (· == .released) then
        .dangling
      else if parentStates.any (· == .unknown) then
        .refuseUnknown
      else
        .borrowedLive nullable

/-- Single-action verdict for dereferencing / reading the borrowed view. -/
def decideUseAction : MultiParentBorrowDecision → Verdict
  | .borrowedLive _ => .safe
  | .dangling => .unsafe_
  | .refuseUnknown => .unknown

/-- Single-action verdict for destroying the borrowed view directly.
A multi-parent borrowed view never carries ownership, so direct destruction
is always `unsafe_` (`invalidRelease`). -/
def decideDestroyAction : MultiParentBorrowDecision → Verdict
  | .borrowedLive _ => .unsafe_
  | .dangling => .unsafe_
  | .refuseUnknown => .unsafe_

/-- Single-action verdict for dropping the borrowed view without destroying it. -/
def decideDropWithoutDestroy : MultiParentBorrowDecision → Verdict
  | .borrowedLive _ => .safe
  | .dangling => .safe
  | .refuseUnknown => .unknown

/-- Violation kind for using the borrowed view. -/
def decideUseViolation : MultiParentBorrowDecision → ViolationKind
  | .borrowedLive _ => .none
  | .dangling => .useAfterRelease
  | .refuseUnknown => .none

/-- Violation kind for destroying the borrowed view directly. -/
def decideDestroyViolation : MultiParentBorrowDecision → ViolationKind
  | .borrowedLive _ => .invalidRelease
  | .dangling => .invalidRelease
  | .refuseUnknown => .invalidRelease

/-- Degradation ordering on `ParentState`: `live ≤ unknown ≤ released`. -/
def parentStateRank : ParentState → Nat
  | .live => 0
  | .unknown => 1
  | .released => 2

/-- Severity ordering on `Verdict`: `safe < unknown < unsafe_`. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .unknown => 1
  | .unsafe_ => 2

/-- One tracked multi-parent borrowed handle in the operational model. -/
structure BorrowHandle where
  id : HandleId
  parents : List ParentId
  nullable : Bool
  deriving DecidableEq, Repr

/-- Abstract operational checker state over parent liveness, borrowed handles,
fail-closed refusal, and safety violations. -/
structure State where
  nextId : HandleId
  parentStates : List (ParentId × ParentState)
  handles : List BorrowHandle
  refused : Bool
  violated : Bool
  violation : ViolationKind
  deriving DecidableEq, Repr

/-- Trace events for multi-parent borrowed results and parent/handle lifecycles. -/
inductive Event where
  | registerParent (p : ParentId) (st : ParentState)
  | releaseParent (p : ParentId)
  | markParentUnknown (p : ParentId)
  | callBorrowedFromAny (parents : List ParentId) (nullable : Bool)
  | useHandle (h : HandleId)
  | destroyHandle (h : HandleId)
  deriving DecidableEq, Repr

def emptyState : State :=
  { nextId := 0
  , parentStates := []
  , handles := []
  , refused := false
  , violated := false
  , violation := .none }

/-- Lookup a parent's current liveness state; absent parents fail closed to `unknown`. -/
def lookupParent (ps : List (ParentId × ParentState)) (p : ParentId) : ParentState :=
  match ps.find? (fun entry => entry.1 == p) with
  | some (_, st) => st
  | none => .unknown

/-- Set a parent's state by prepending its updated binding. -/
def setParent (ps : List (ParentId × ParentState)) (p : ParentId) (st : ParentState) :
    List (ParentId × ParentState) :=
  (p, st) :: ps

def findHandle (hs : List BorrowHandle) (h : HandleId) : Option BorrowHandle :=
  hs.find? (fun entry => entry.id == h)

def evalParents (s : State) (parents : List ParentId) (nullable : Bool) :
    MultiParentBorrowDecision :=
  resolveMultiParentBorrow (parents.map (lookupParent s.parentStates)) nullable

/-- Small-step transition for multi-parent borrow calls, parent releases,
and handle uses / direct destructions. -/
def step (s : State) : Event → State
  | .registerParent p st =>
      { s with parentStates := setParent s.parentStates p st }
  | .releaseParent p =>
      { s with parentStates := setParent s.parentStates p .released }
  | .markParentUnknown p =>
      match lookupParent s.parentStates p with
      | .released => s
      | _ => { s with parentStates := setParent s.parentStates p .unknown }
  | .callBorrowedFromAny parents nullable =>
      match evalParents s parents nullable with
      | .borrowedLive n =>
          { s with
            nextId := s.nextId + 1
            handles := { id := s.nextId, parents := parents, nullable := n } :: s.handles }
      | .dangling =>
          { s with
            nextId := s.nextId + 1
            handles := { id := s.nextId, parents := parents, nullable := nullable } :: s.handles }
      | .refuseUnknown =>
          { s with refused := true }
  | .useHandle h =>
      match findHandle s.handles h with
      | none =>
          { s with violated := true, violation := .useAfterRelease }
      | some entry =>
          match evalParents s entry.parents entry.nullable with
          | .borrowedLive _ => s
          | .dangling =>
              { s with violated := true, violation := .useAfterRelease }
          | .refuseUnknown =>
              { s with refused := true }
  | .destroyHandle _ =>
      { s with violated := true, violation := .invalidRelease }

/-- Multi-step execution over a finite event trace. -/
def run (s : State) (es : List Event) : State :=
  es.foldl step s

/-- Exit verdict following join order `safe < unknown < unsafe_`.
Multi-parent borrowed handles carry no ownership, so dropping them at exit
never leaks. -/
def exitVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else .safe

/-! ## Decision-table soundness, conjunction, symmetry, and fail-closed characterizations -/

/-- Empty parent list is always rejected fail-closed. -/
theorem resolve_empty_refuses_fail_closed (nullable : Bool) :
    resolveMultiParentBorrow [] nullable = .refuseUnknown :=
  rfl

/-- Exact characterization of `dangling`: at least one candidate parent is `released`. -/
theorem resolve_dangling_iff (ps : List ParentState) (nullable : Bool) :
    resolveMultiParentBorrow ps nullable = .dangling ↔ ParentState.released ∈ ps := by
  cases ps with
  | nil =>
      simp [resolveMultiParentBorrow]
  | cons p rest =>
      simp only [resolveMultiParentBorrow]
      by_cases hrel : (p :: rest).any (· == .released) = true
      · have hmem : ParentState.released ∈ (p :: rest) := by
          rcases List.any_eq_true.1 hrel with ⟨x, hx, hxq⟩
          cases beq_iff_eq.1 hxq
          exact hx
        simp [hrel, hmem]
      · have hnotrel : ParentState.released ∉ (p :: rest) := by
          intro hmem
          apply hrel
          rw [List.any_eq_true]
          exact ⟨.released, hmem, by decide⟩
        by_cases hunk : (p :: rest).any (· == .unknown) = true
        · simp [hrel, hunk, hnotrel]
        · simp [hrel, hunk, hnotrel]

/-- Exact characterization of `refuseUnknown`: either the parent list is empty, or
no parent is `released` and at least one parent is `unknown`. -/
theorem resolve_refuse_unknown_iff (ps : List ParentState) (nullable : Bool) :
    resolveMultiParentBorrow ps nullable = .refuseUnknown ↔
      (ps = [] ∨ (ParentState.released ∉ ps ∧ ParentState.unknown ∈ ps)) := by
  cases ps with
  | nil =>
      simp [resolveMultiParentBorrow]
  | cons p rest =>
      simp only [resolveMultiParentBorrow, List.cons_ne_nil, false_or]
      by_cases hrel : (p :: rest).any (· == .released) = true
      · have hmem : ParentState.released ∈ (p :: rest) := by
          rcases List.any_eq_true.1 hrel with ⟨x, hx, hxq⟩
          cases beq_iff_eq.1 hxq
          exact hx
        simp [hrel, hmem]
      · have hnotrel : ParentState.released ∉ (p :: rest) := by
          intro hmem
          apply hrel
          rw [List.any_eq_true]
          exact ⟨.released, hmem, by decide⟩
        by_cases hunk : (p :: rest).any (· == .unknown) = true
        · have hmem : ParentState.unknown ∈ (p :: rest) := by
            rcases List.any_eq_true.1 hunk with ⟨x, hx, hxq⟩
            cases beq_iff_eq.1 hxq
            exact hx
          simp [hrel, hunk, hnotrel, hmem]
        · have hnotunk : ParentState.unknown ∉ (p :: rest) := by
            intro hmem
            apply hunk
            rw [List.any_eq_true]
            exact ⟨.unknown, hmem, by decide⟩
          simp [hrel, hunk, hnotunk]

/-- Conjunction of parent liveness: the view is `borrowedLive n` iff the parent list
is non-empty, EVERY candidate parent is `live`, and `nullable = n`. -/
theorem resolve_borrowed_live_iff (ps : List ParentState) (nullable n : Bool) :
    resolveMultiParentBorrow ps nullable = .borrowedLive n ↔
      (ps ≠ [] ∧ (∀ s ∈ ps, s = .live) ∧ nullable = n) := by
  cases ps with
  | nil =>
      simp [resolveMultiParentBorrow]
  | cons p rest =>
      simp only [resolveMultiParentBorrow, ne_eq, List.cons_ne_nil, not_false_eq_true, true_and]
      by_cases hrel : (p :: rest).any (· == .released) = true
      · have hmem : ParentState.released ∈ (p :: rest) := by
          rcases List.any_eq_true.1 hrel with ⟨x, hx, hxq⟩
          cases beq_iff_eq.1 hxq
          exact hx
        simp only [hrel, ↓reduceIte, reduceCtorEq, false_iff, not_and]
        intro hall
        have := hall .released hmem
        cases this
      · by_cases hunk : (p :: rest).any (· == .unknown) = true
        · have hmem : ParentState.unknown ∈ (p :: rest) := by
            rcases List.any_eq_true.1 hunk with ⟨x, hx, hxq⟩
            cases beq_iff_eq.1 hxq
            exact hx
          simp only [hrel, Bool.false_eq_true, ↓reduceIte, hunk, reduceCtorEq, false_iff, not_and]
          intro hall
          have := hall .unknown hmem
          cases this
        · have hall : ∀ s ∈ (p :: rest), s = .live := by
            intro s hs
            cases s with
            | live => rfl
            | released =>
                exfalso
                apply hrel
                rw [List.any_eq_true]
                exact ⟨.released, hs, by decide⟩
            | unknown =>
                exfalso
                apply hunk
                rw [List.any_eq_true]
                exact ⟨.unknown, hs, by decide⟩
          simp only [hrel, hunk, Bool.false_eq_true, ↓reduceIte,
            MultiParentBorrowDecision.borrowedLive.injEq]
          exact ⟨fun h => ⟨hall, h⟩, fun ⟨_, h⟩ => h⟩

/-- Single-parent release immediately invalidates the view into `dangling`,
regardless of all other parents' states. -/
theorem single_parent_release_invalidates
    (ps : List ParentState) (nullable : Bool)
    (hrel : ParentState.released ∈ ps) :
    resolveMultiParentBorrow ps nullable = .dangling :=
  (resolve_dangling_iff ps nullable).2 hrel

/-- Any unknown parent (when no parent is released) forces fail-closed `refuseUnknown`. -/
theorem unknown_parent_refuses_fail_closed
    (ps : List ParentState) (nullable : Bool)
    (hnotrel : ParentState.released ∉ ps)
    (hunk : ParentState.unknown ∈ ps) :
    resolveMultiParentBorrow ps nullable = .refuseUnknown :=
  (resolve_refuse_unknown_iff ps nullable).2 (Or.inr ⟨hnotrel, hunk⟩)

/-- Order independence / extensionality: two parent-state lists containing the same
set of states produce the exact same decision. -/
theorem resolve_order_independent
    (ps₁ ps₂ : List ParentState) (nullable : Bool)
    (hmem : ∀ s, s ∈ ps₁ ↔ s ∈ ps₂) :
    resolveMultiParentBorrow ps₁ nullable = resolveMultiParentBorrow ps₂ nullable := by
  cases h₁ : resolveMultiParentBorrow ps₁ nullable with
  | borrowedLive n =>
      rcases (resolve_borrowed_live_iff ps₁ nullable n).1 h₁ with ⟨hne₁, hall₁, hnull⟩
      have hne₂ : ps₂ ≠ [] := by
        cases ps₁ with
        | nil => contradiction
        | cons x xs =>
            intro hnil
            have hx : x ∈ ps₂ := (hmem x).1 (List.mem_cons_self ..)
            simp [hnil] at hx
      have hall₂ : ∀ s ∈ ps₂, s = .live := fun s hs => hall₁ s ((hmem s).2 hs)
      exact ((resolve_borrowed_live_iff ps₂ nullable n).2 ⟨hne₂, hall₂, hnull⟩).symm
  | dangling =>
      have hrel₁ : ParentState.released ∈ ps₁ := (resolve_dangling_iff ps₁ nullable).1 h₁
      have hrel₂ : ParentState.released ∈ ps₂ := (hmem .released).1 hrel₁
      exact ((resolve_dangling_iff ps₂ nullable).2 hrel₂).symm
  | refuseUnknown =>
      rcases (resolve_refuse_unknown_iff ps₁ nullable).1 h₁ with rfl | ⟨hnotrel₁, hunk₁⟩
      · have hnil₂ : ps₂ = [] := by
          cases ps₂ with
          | nil => rfl
          | cons y ys =>
              have hy : y ∈ ([] : List ParentState) := (hmem y).2 (List.mem_cons_self ..)
              simp at hy
        subst hnil₂
        rfl
      · have hnotrel₂ : ParentState.released ∉ ps₂ := fun h => hnotrel₁ ((hmem .released).2 h)
        have hunk₂ : ParentState.unknown ∈ ps₂ := (hmem .unknown).1 hunk₁
        exact ((resolve_refuse_unknown_iff ps₂ nullable).2 (Or.inr ⟨hnotrel₂, hunk₂⟩)).symm

/-- Two-parent symmetry: swapping `p1` and `p2` never changes the decision. -/
theorem resolve_two_parent_symmetric (p1 p2 : ParentState) (nullable : Bool) :
    resolveMultiParentBorrow [p1, p2] nullable = resolveMultiParentBorrow [p2, p1] nullable := by
  apply resolve_order_independent
  intro s
  simp [or_comm]

/-- Reversing the parent list never changes the decision. -/
theorem resolve_reverse_invariant (ps : List ParentState) (nullable : Bool) :
    resolveMultiParentBorrow ps.reverse nullable = resolveMultiParentBorrow ps nullable := by
  apply resolve_order_independent
  intro s
  exact List.mem_reverse

/-- Concatenation commutativity: `ps₁ ++ ps₂` and `ps₂ ++ ps₁` yield the same decision. -/
theorem resolve_append_comm (ps₁ ps₂ : List ParentState) (nullable : Bool) :
    resolveMultiParentBorrow (ps₁ ++ ps₂) nullable =
      resolveMultiParentBorrow (ps₂ ++ ps₁) nullable := by
  apply resolve_order_independent
  intro s
  simp [List.mem_append, or_comm]

/-- Duplicate parents are idempotent: repeating a parent state does not change the decision. -/
theorem resolve_duplicate_idempotent (p : ParentState) (ps : List ParentState) (nullable : Bool) :
    resolveMultiParentBorrow (p :: p :: ps) nullable =
      resolveMultiParentBorrow (p :: ps) nullable := by
  apply resolve_order_independent
  intro s
  simp

/-- Monotonicity under adding a candidate parent: if a view is `borrowedLive` with an
extra parent `p`, then `p` must be `live` and the smaller non-empty parent list was
also `borrowedLive`. -/
theorem resolve_cons_borrowed_live
    (p : ParentState) (ps : List ParentState) (nullable n : Bool)
    (h : resolveMultiParentBorrow (p :: ps) nullable = .borrowedLive n) :
    p = .live ∧ (ps = [] ∨ resolveMultiParentBorrow ps nullable = .borrowedLive n) := by
  rcases (resolve_borrowed_live_iff (p :: ps) nullable n).1 h with ⟨_, hall, hnull⟩
  refine ⟨hall p (List.mem_cons_self ..), ?_⟩
  cases ps with
  | nil => exact Or.inl rfl
  | cons q qs =>
      right
      apply (resolve_borrowed_live_iff (q :: qs) nullable n).2
      refine ⟨List.cons_ne_nil q qs, ?_, hnull⟩
      intro s hs
      exact hall s (List.mem_cons_of_mem p hs)

/-- Pointwise degradation monotonicity on `decideUseAction`: degrading any parent
from `live` toward `unknown` or `released` never improves the use verdict. -/
theorem use_verdict_monotone_two_parent
    (a1 a2 b1 b2 : ParentState) (nullable : Bool)
    (h1 : parentStateRank a1 ≤ parentStateRank b1)
    (h2 : parentStateRank a2 ≤ parentStateRank b2) :
    verdictRank (decideUseAction (resolveMultiParentBorrow [a1, a2] nullable)) ≤
      verdictRank (decideUseAction (resolveMultiParentBorrow [b1, b2] nullable)) := by
  cases a1 <;> cases a2 <;> cases b1 <;> cases b2 <;> cases nullable <;>
    simp_all [parentStateRank, resolveMultiParentBorrow, decideUseAction, verdictRank]

/-! ## Single-action verdicts and violation kinds -/

/-- Direct destruction of a multi-parent borrowed view is ALWAYS `unsafe_`
(`invalidRelease`), regardless of whether the view is live, dangling, or unknown. -/
theorem destroy_always_unsafe (d : MultiParentBorrowDecision) :
    decideDestroyAction d = .unsafe_ := by
  cases d <;> rfl

/-- Direct destruction always classifies as `ViolationKind.invalidRelease`. -/
theorem destroy_always_invalid_release (d : MultiParentBorrowDecision) :
    decideDestroyViolation d = .invalidRelease := by
  cases d <;> rfl

/-- Using a `borrowedLive` view is `safe` with no violation. -/
theorem use_borrowed_live_is_safe (nullable : Bool) :
    decideUseAction (.borrowedLive nullable) = .safe ∧
      decideUseViolation (.borrowedLive nullable) = .none :=
  ⟨rfl, rfl⟩

/-- Using a `dangling` view is `unsafe_` with `ViolationKind.useAfterRelease`. -/
theorem use_dangling_is_use_after_release :
    decideUseAction .dangling = .unsafe_ ∧
      decideUseViolation .dangling = .useAfterRelease :=
  ⟨rfl, rfl⟩

/-- Using a `refuseUnknown` view fails closed to `unknown`. -/
theorem use_refuse_unknown_is_unknown :
    decideUseAction .refuseUnknown = .unknown :=
  rfl

/-- Dropping a `borrowedLive` or `dangling` view without destroying it is `safe`;
dropping a `refuseUnknown` view stays `unknown` (fail-closed). -/
theorem drop_without_destroy_characterization (nullable : Bool) :
    decideDropWithoutDestroy (.borrowedLive nullable) = .safe ∧
      decideDropWithoutDestroy .dangling = .safe ∧
      decideDropWithoutDestroy .refuseUnknown = .unknown :=
  ⟨rfl, rfl, rfl⟩

/-! ## Operational model monotonicity and lifecycle soundness -/

theorem run_append (s : State) (pre post : List Event) :
    run s (pre ++ post) = run (run s pre) post := by
  simp [run, List.foldl_append]

/-- Monotonicity of fail-closed refusal across a single step. -/
theorem step_preserves_refused (s : State) (e : Event) (h : s.refused = true) :
    (step s e).refused = true := by
  cases e with
  | registerParent p st => simpa [step] using h
  | releaseParent p => simpa [step] using h
  | markParentUnknown p =>
      dsimp only [step]
      cases lookupParent s.parentStates p <;> exact h
  | callBorrowedFromAny parents nullable =>
      dsimp only [step]
      cases evalParents s parents nullable with
      | borrowedLive _ => exact h
      | dangling => exact h
      | refuseUnknown => rfl
  | useHandle id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => exact h
      | some entry =>
          dsimp only
          cases evalParents s entry.parents entry.nullable with
          | borrowedLive _ => exact h
          | dangling => exact h
          | refuseUnknown => rfl
  | destroyHandle id =>
      simpa [step] using h

/-- Monotonicity of fail-closed refusal across any trace. -/
theorem run_preserves_refused (s : State) (es : List Event) (h : s.refused = true) :
    (run s es).refused = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih =>
      exact ih (step s e) (step_preserves_refused s e h)

/-- Monotonicity of safety violation across a single step. -/
theorem step_preserves_violated (s : State) (e : Event) (h : s.violated = true) :
    (step s e).violated = true := by
  cases e with
  | registerParent p st => simpa [step] using h
  | releaseParent p => simpa [step] using h
  | markParentUnknown p =>
      dsimp only [step]
      cases lookupParent s.parentStates p <;> exact h
  | callBorrowedFromAny parents nullable =>
      dsimp only [step]
      cases evalParents s parents nullable with
      | borrowedLive _ => exact h
      | dangling => exact h
      | refuseUnknown => exact h
  | useHandle id =>
      dsimp only [step]
      cases findHandle s.handles id with
      | none => rfl
      | some entry =>
          dsimp only
          cases evalParents s entry.parents entry.nullable with
          | borrowedLive _ => exact h
          | dangling => rfl
          | refuseUnknown => exact h
  | destroyHandle id =>
      rfl

/-- Monotonicity of safety violation across any trace. -/
theorem run_preserves_violated (s : State) (es : List Event) (h : s.violated = true) :
    (run s es).violated = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih =>
      exact ih (step s e) (step_preserves_violated s e h)

/-- A refused state never produces `Verdict.safe`. -/
theorem refused_never_safe (s : State) (h : s.refused = true) :
    exitVerdict s ≠ .safe := by
  simp only [exitVerdict, h]
  cases s.violated <;> simp

/-- A violated state always produces `Verdict.unsafe_`. -/
theorem violated_is_unsafe (s : State) (h : s.violated = true) :
    exitVerdict s = .unsafe_ := by
  simp [exitVerdict, h]

/-- Two live parents: call, use, and drop without destroy is `safe`. -/
theorem two_live_parents_use_and_drop_is_safe (p1 p2 : ParentId) (nullable : Bool)
    (hne : p1 ≠ p2) :
    exitVerdict (run emptyState
      [ .registerParent p1 .live
      , .registerParent p2 .live
      , .callBorrowedFromAny [p1, p2] nullable
      , .useHandle 0 ]) = .safe := by
  have hbeq : (p2 == p1) = false := beq_false_of_ne hne.symm
  simp [run, step, emptyState, evalParents, lookupParent, setParent,
        findHandle, resolveMultiParentBorrow, exitVerdict, hbeq]

/-- Direct destroy of a live multi-parent borrowed handle triggers `invalidRelease`
and stays `unsafe_` under any continuation. -/
theorem two_live_parents_destroy_is_invalid_release
    (p1 p2 : ParentId) (nullable : Bool) (hne : p1 ≠ p2) (post : List Event) :
    let s1 := run emptyState
      [ .registerParent p1 .live
      , .registerParent p2 .live
      , .callBorrowedFromAny [p1, p2] nullable
      , .destroyHandle 0 ]
    s1.violation = .invalidRelease ∧ exitVerdict (run s1 post) = .unsafe_ := by
  have hbeq : (p2 == p1) = false := beq_false_of_ne hne.symm
  have hviol :
      (run emptyState
        [ .registerParent p1 .live
        , .registerParent p2 .live
        , .callBorrowedFromAny [p1, p2] nullable
        , .destroyHandle 0 ]).violated = true := by
    simp [run, step, emptyState, evalParents, lookupParent, setParent,
          resolveMultiParentBorrow, hbeq]
  refine ⟨?_, violated_is_unsafe _ (run_preserves_violated _ post hviol)⟩
  simp [run, step, emptyState, evalParents, lookupParent, setParent,
        resolveMultiParentBorrow, hbeq]

/-- Releasing the first parent `p1` while `p2` stays live invalidates the view:
a subsequent use triggers `useAfterRelease` and stays `unsafe_`. -/
theorem release_first_parent_use_is_use_after_release
    (p1 p2 : ParentId) (nullable : Bool) (hne : p1 ≠ p2) (post : List Event) :
    let s1 := run emptyState
      [ .registerParent p1 .live
      , .registerParent p2 .live
      , .callBorrowedFromAny [p1, p2] nullable
      , .releaseParent p1
      , .useHandle 0 ]
    s1.violation = .useAfterRelease ∧ exitVerdict (run s1 post) = .unsafe_ := by
  have hbeq12 : (p1 == p2) = false := beq_false_of_ne hne
  have hbeq21 : (p2 == p1) = false := beq_false_of_ne hne.symm
  have hviol :
      (run emptyState
        [ .registerParent p1 .live
        , .registerParent p2 .live
        , .callBorrowedFromAny [p1, p2] nullable
        , .releaseParent p1
        , .useHandle 0 ]).violated = true := by
    simp [run, step, emptyState, evalParents, lookupParent, setParent,
          findHandle, resolveMultiParentBorrow, hbeq12, hbeq21]
  refine ⟨?_, violated_is_unsafe _ (run_preserves_violated _ post hviol)⟩
  simp [run, step, emptyState, evalParents, lookupParent, setParent,
        findHandle, resolveMultiParentBorrow, hbeq12, hbeq21]

/-- Releasing the second parent `p2` while `p1` stays live invalidates the view:
a subsequent use triggers `useAfterRelease` and stays `unsafe_`. -/
theorem release_second_parent_use_is_use_after_release
    (p1 p2 : ParentId) (nullable : Bool) (hne : p1 ≠ p2) (post : List Event) :
    let s1 := run emptyState
      [ .registerParent p1 .live
      , .registerParent p2 .live
      , .callBorrowedFromAny [p1, p2] nullable
      , .releaseParent p2
      , .useHandle 0 ]
    s1.violation = .useAfterRelease ∧ exitVerdict (run s1 post) = .unsafe_ := by
  have hbeq21 : (p2 == p1) = false := beq_false_of_ne hne.symm
  have hviol :
      (run emptyState
        [ .registerParent p1 .live
        , .registerParent p2 .live
        , .callBorrowedFromAny [p1, p2] nullable
        , .releaseParent p2
        , .useHandle 0 ]).violated = true := by
    simp [run, step, emptyState, evalParents, lookupParent, setParent,
          findHandle, resolveMultiParentBorrow, hbeq21]
  refine ⟨?_, violated_is_unsafe _ (run_preserves_violated _ post hviol)⟩
  simp [run, step, emptyState, evalParents, lookupParent, setParent,
        findHandle, resolveMultiParentBorrow, hbeq21]

/-- Releasing a parent and dropping the dangling handle without using or destroying it
is `safe`. -/
theorem release_parent_drop_without_use_is_safe
    (p1 p2 : ParentId) (nullable : Bool) (hne : p1 ≠ p2) :
    exitVerdict (run emptyState
      [ .registerParent p1 .live
      , .registerParent p2 .live
      , .callBorrowedFromAny [p1, p2] nullable
      , .releaseParent p1 ]) = .safe := by
  have hbeq21 : (p2 == p1) = false := beq_false_of_ne hne.symm
  simp [run, step, emptyState, evalParents, lookupParent, setParent,
        resolveMultiParentBorrow, exitVerdict, hbeq21]

/-- Calling with an empty parent list fails closed to `unknown` and never becomes `safe`
under any continuation. -/
theorem empty_parent_call_refuses_fail_closed (s : State) (nullable : Bool) (post : List Event) :
    (step s (.callBorrowedFromAny [] nullable)).refused = true ∧
      exitVerdict (run (step s (.callBorrowedFromAny [] nullable)) post) ≠ .safe := by
  have href : (step s (.callBorrowedFromAny [] nullable)).refused = true := by
    simp [step, evalParents, resolveMultiParentBorrow]
  exact ⟨href, refused_never_safe _ (run_preserves_refused _ post href)⟩

/-- Calling with an unknown parent (and no released parent) fails closed to `unknown`
and never becomes `safe` under any continuation. -/
theorem unknown_parent_call_refuses_fail_closed
    (p1 p2 : ParentId) (nullable : Bool) (hne : p1 ≠ p2) (post : List Event) :
    let s1 := run emptyState
      [ .registerParent p1 .live
      , .registerParent p2 .unknown
      , .callBorrowedFromAny [p1, p2] nullable ]
    exitVerdict s1 = .unknown ∧ exitVerdict (run s1 post) ≠ .safe := by
  have hbeq21 : (p2 == p1) = false := beq_false_of_ne hne.symm
  have href :
      (run emptyState
        [ .registerParent p1 .live
        , .registerParent p2 .unknown
        , .callBorrowedFromAny [p1, p2] nullable ]).refused = true := by
    simp [run, step, emptyState, evalParents, lookupParent, setParent,
          resolveMultiParentBorrow, hbeq21]
  refine ⟨?_, refused_never_safe _ (run_preserves_refused _ post href)⟩
  simp [run, step, emptyState, evalParents, lookupParent, setParent,
        resolveMultiParentBorrow, exitVerdict, hbeq21]

/-! ## Exhaustive two-parent state-space coverage -/

/-- Complete enumeration of all 18 `(ParentState, ParentState, Bool)` combinations. -/
def allTwoParentInputs : List (ParentState × ParentState × Bool) :=
  [ (.live, .live, true)
  , (.live, .live, false)
  , (.live, .released, true)
  , (.live, .released, false)
  , (.live, .unknown, true)
  , (.live, .unknown, false)
  , (.released, .live, true)
  , (.released, .live, false)
  , (.released, .released, true)
  , (.released, .released, false)
  , (.released, .unknown, true)
  , (.released, .unknown, false)
  , (.unknown, .live, true)
  , (.unknown, .live, false)
  , (.unknown, .released, true)
  , (.unknown, .released, false)
  , (.unknown, .unknown, true)
  , (.unknown, .unknown, false)
  ]

theorem all_two_parent_inputs_complete (p1 p2 : ParentState) (n : Bool) :
    (p1, p2, n) ∈ allTwoParentInputs := by
  cases p1 <;> cases p2 <;> cases n <;> decide

/-- Exhaustive 18-entry decision table over `allTwoParentInputs`. -/
def exhaustiveTwoParentTable :
    List ((ParentState × ParentState × Bool) × MultiParentBorrowDecision) :=
  [ ((.live, .live, true), .borrowedLive true)
  , ((.live, .live, false), .borrowedLive false)
  , ((.live, .released, true), .dangling)
  , ((.live, .released, false), .dangling)
  , ((.live, .unknown, true), .refuseUnknown)
  , ((.live, .unknown, false), .refuseUnknown)
  , ((.released, .live, true), .dangling)
  , ((.released, .live, false), .dangling)
  , ((.released, .released, true), .dangling)
  , ((.released, .released, false), .dangling)
  , ((.released, .unknown, true), .dangling)
  , ((.released, .unknown, false), .dangling)
  , ((.unknown, .live, true), .refuseUnknown)
  , ((.unknown, .live, false), .refuseUnknown)
  , ((.unknown, .released, true), .dangling)
  , ((.unknown, .released, false), .dangling)
  , ((.unknown, .unknown, true), .refuseUnknown)
  , ((.unknown, .unknown, false), .refuseUnknown)
  ]

theorem exhaustive_two_parent_table_covers_all :
    exhaustiveTwoParentTable.map Prod.fst = allTwoParentInputs := by
  decide

theorem exhaustive_two_parent_table_holds :
    exhaustiveTwoParentTable.all (fun ((p1, p2, n), expected) =>
      resolveMultiParentBorrow [p1, p2] n == expected) = true := by
  decide

end QCore.MultiParentBorrow
