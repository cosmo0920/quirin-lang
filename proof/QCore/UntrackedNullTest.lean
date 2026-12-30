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

import QCore.BorrowedPathLocal

/-!
# The null test of a local that can denote no tracked identity (card CG10-BOUND-ROOT-NULLABLE-OR-TRACKED, gateway rule 77a)

The abstract rule implemented by `crates/qcore-c-gateway/src/untracked_null_test.rs`
(`decide`) and its flow adapter `legacy_untracked_null_test.rs`.

A null test of a possibly-null borrowed alias took rule 10b's arm: the binding
is narrowed, but the identity is reported and both edges are marked
unmodelled, so rule 11d refused every later access through the name. The test
is decided where the name is an eligible automatic local, its binding has no
target, no place rooted at it is bound, no path reaching the test was refused,
and no path reaching the test tracks any custody.

## What is proved

* The decision is exactly the conjunction of the five premises
  (`the_test_is_decided_exactly_under_its_premises`), and each failing premise
  refuses.
* The decided test leaves rule 10b's state, moves no obligation and no other
  binding, and only drops the report and the unmodelled mark
  (`a_decided_test_reports_nothing_and_leaves_the_old_state`,
  `the_test_moves_no_obligation`, `the_test_narrows_only_its_name`).
* **Why nothing tracked is needed** (`a_value_held_before_any_acquisition_is_never_tracked`):
  over any run of acquisitions and releases that starts with nothing tracked,
  a value the local already holds is tracked at no later point, given that an
  acquisition yields an object distinct from every value held. Where something
  is tracked the claim fails (`a_tracked_start_admits_an_alias`), so condition 5
  is load-bearing.
* **No null-safety proof** (`a_join_with_an_untested_path_may_be_null`,
  `a_rebound_name_may_be_null`): the narrowing does not survive a join with a
  path that did not take the non-null edge, nor a rebinding.

## What this is not

A model of the decision and of an abstract run, no refinement theorem over the
Rust flow. That an acquisition is distinct from every pointer value the frame
already holds, that a refused statement is recorded on its path, and Clang's
extraction of declarations and `&` operands (trust boundary 28) are premises.
-/

namespace QCore.UntrackedNullTest

open QCore.BorrowedPathLocal (Binding State guard oldGuard narrow untracked)

/-- `untracked_null_test::Facts`. -/
structure Facts where
  eligible : Bool
  targetFree : Bool
  rooted : Bool
  pathRefused : Bool
  tracks : Bool
  deriving DecidableEq, Repr

/-- `untracked_null_test::Decision`. -/
inductive Decision where
  | decided
  | ineligible
  | bound
  | rootedPlace
  | pathRefused
  | tracks
  deriving DecidableEq, Repr

/-- `untracked_null_test::decide`. -/
def decide (f : Facts) : Decision :=
  if !f.eligible then .ineligible
  else if !f.targetFree then .bound
  else if f.rooted then .rootedPlace
  else if f.pathRefused then .pathRefused
  else if f.tracks then .tracks
  else .decided

theorem the_test_is_decided_exactly_under_its_premises (f : Facts) :
    decide f = .decided ↔
      f.eligible = true ∧ f.targetFree = true ∧ f.rooted = false ∧
        f.pathRefused = false ∧ f.tracks = false := by
  rcases f with ⟨e, t, r, p, k⟩
  cases e <;> cases t <;> cases r <;> cases p <;> cases k <;> simp [decide]

theorem an_ineligible_name_is_refused (f : Facts) (h : f.eligible = false) :
    decide f ≠ .decided := by
  simp [the_test_is_decided_exactly_under_its_premises, h]

theorem a_bound_name_is_refused (f : Facts) (h : f.targetFree = false) :
    decide f ≠ .decided := by
  simp [the_test_is_decided_exactly_under_its_premises, h]

theorem a_refused_path_stays_refused (f : Facts) (h : f.pathRefused = true) :
    decide f ≠ .decided := by
  simp [the_test_is_decided_exactly_under_its_premises, h]

theorem a_tracking_path_is_refused (f : Facts) (h : f.tracks = true) :
    decide f ≠ .decided := by
  simp [the_test_is_decided_exactly_under_its_premises, h]

/-! ## The decided test -/

/-- The facts' binding part, read off rule 77's abstract state. -/
def targetFreeIn (st : State) (x : Nat) : Bool :=
  match st.bindings x with
  | some b => b.untrackedIn st && b.unknown
  | none => false

/-- Rule 77a's arm: rule 77's guard, admitted by the decision. -/
def test (f : Facts) (st : State) (x : Nat) (assumeNull : Bool) : State × Bool × Bool :=
  guard (decide f == .decided) st x assumeNull

theorem a_decided_test_reports_nothing_and_leaves_the_old_state (f : Facts) (st : State)
    (x : Nat) (assumeNull : Bool) (hd : decide f = .decided)
    (hf : f.targetFree = targetFreeIn st x) :
    (test f st x assumeNull).2 = (false, false) ∧
      (test f st x assumeNull).1 = (oldGuard st x assumeNull).1 := by
  have ht := ((the_test_is_decided_exactly_under_its_premises f).mp hd).2.1
  rw [hf] at ht
  unfold targetFreeIn at ht
  cases hb : st.bindings x with
  | none => simp [hb] at ht
  | some b =>
      simp only [hb, Bool.and_eq_true] at ht
      unfold test
      rw [hd]
      exact ⟨QCore.BorrowedPathLocal.the_admitted_guard_reports_nothing st x b hb ht.1 ht.2 _,
        QCore.BorrowedPathLocal.the_admitted_guard_leaves_the_old_state st x b hb _⟩

theorem a_refused_test_is_the_old_guard (f : Facts) (st : State) (x : Nat) (assumeNull : Bool)
    (hd : decide f ≠ .decided) : test f st x assumeNull = oldGuard st x assumeNull := by
  have : (decide f == Decision.decided) = false := by simp [hd]
  unfold test
  rw [this]
  exact QCore.BorrowedPathLocal.a_withheld_guard_is_the_old_guard st x assumeNull

theorem the_test_moves_no_obligation (f : Facts) (st : State) (x : Nat) (assumeNull : Bool) :
    (test f st x assumeNull).1.obligations = st.obligations :=
  QCore.BorrowedPathLocal.the_guard_touches_no_obligation _ st x assumeNull

theorem the_test_narrows_only_its_name (f : Facts) (st : State) (x p : Nat) (hp : p ≠ x)
    (assumeNull : Bool) : (test f st x assumeNull).1.bindings p = st.bindings p :=
  QCore.BorrowedPathLocal.the_guard_narrows_only_its_binding _ st x p hp assumeNull

/-! ## Why nothing tracked is needed -/

/-- One custody event after the test: an acquisition of an object, or a
release, which keeps the object's identity tracked (its status changes). -/
inductive Event where
  | acquire (object : Nat)
  | release (object : Nat)
  deriving DecidableEq, Repr

/-- The tracked objects after a run of events. -/
def trackedAfter (start : List Nat) : List Event → List Nat
  | [] => start
  | .acquire o :: rest => trackedAfter (o :: start) rest
  | .release _ :: rest => trackedAfter start rest

/-- The premise: every acquisition of the run is distinct from `value`. -/
def Fresh (value : Nat) (events : List Event) : Prop :=
  ∀ o, Event.acquire o ∈ events → o ≠ value

theorem an_untracked_value_stays_untracked (value : Nat) (events : List Event)
    (hf : Fresh value events) (start : List Nat) (hs : value ∉ start) :
    value ∉ trackedAfter start events := by
  induction events generalizing start with
  | nil => simpa [trackedAfter] using hs
  | cons e rest ih =>
      have hr : Fresh value rest := fun o ho => hf o (List.mem_cons_of_mem _ ho)
      cases e with
      | acquire o =>
          have ho : o ≠ value := hf o List.mem_cons_self
          exact ih hr (o :: start) (by
            simp only [List.mem_cons, not_or]
            exact ⟨fun h => ho h.symm, hs⟩)
      | release o => exact ih hr start hs

/-- Where nothing is tracked at the test, the tested value is an alias of no
identity any later event tracks. -/
theorem a_value_held_before_any_acquisition_is_never_tracked (value : Nat)
    (events : List Event) (hf : Fresh value events) : value ∉ trackedAfter [] events :=
  an_untracked_value_stays_untracked value events hf [] (by simp)

/-- Condition 5 is load-bearing: with something tracked at the test, a
target-free value may be that object (a read back through a tracked owner). -/
theorem a_tracked_start_admits_an_alias :
    ∃ (value : Nat) (start : List Nat), start ≠ [] ∧ Fresh value [] ∧
      value ∈ trackedAfter start [] :=
  ⟨1, [1], by simp, by simp [Fresh], by simp [trackedAfter]⟩

/-! ## No null-safety proof -/

/-- The nullness join of one name's binding (`AbstractState::join`). -/
def joinNull (a b : Binding) : Bool := a.mayBeNull || b.mayBeNull

theorem the_non_null_edge_is_not_null (b : Binding) : (narrow b false).mayBeNull = false := by
  simp [narrow]

/-- A path that went around the test, or took its null edge, makes the name
possibly null again at the join: the access needs rule 14n's recorded premise. -/
theorem a_join_with_an_untested_path_may_be_null (tested around : Binding)
    (h : around.mayBeNull = true) : joinNull (narrow tested false) around = true := by
  simp [joinNull, h]

theorem a_join_with_the_null_edge_may_be_null (b : Binding) :
    joinNull (narrow b false) (narrow b true) = true := by
  simp [joinNull, narrow]

/-- What a pointer-valued path read binds, whatever the name held. -/
def loaded : Binding := { targets := [], unknown := true, mayBeNull := true, identity := true }

theorem a_rebound_name_may_be_null (st : State) (x : Nat) :
    ((QCore.BorrowedPathLocal.setBinding st x loaded).bindings x).map (·.mayBeNull)
      = some true := by
  simp [QCore.BorrowedPathLocal.setBinding, loaded]

/-! ## Returning an untracked alias (card CG10-UNTRACKED-ALIAS-RETURN) -/

/-- `untracked_null_test::ReturnFacts`. -/
structure ReturnFacts where
  base : Facts
  /-- Every write of the local is a load, null, a literal or a copy of another
  such local (`borrowed_path_local::loads_only`). -/
  loaded : Bool
  ownedReturnContract : Bool
  deriving DecidableEq, Repr

/-- `untracked_null_test::ReturnDecision`. -/
inductive ReturnDecision where
  | decided
  | base (d : Decision)
  | notLoaded
  | ownedReturnContract
  deriving DecidableEq, Repr

/-- `untracked_null_test::decide_return`. -/
def decideReturn (f : ReturnFacts) : ReturnDecision :=
  match decide f.base with
  | .decided =>
      if !f.loaded then .notLoaded
      else if f.ownedReturnContract then .ownedReturnContract else .decided
  | d => .base d

theorem the_return_is_decided_exactly_under_its_premises (f : ReturnFacts) :
    decideReturn f = .decided ↔
      f.base.eligible = true ∧ f.base.targetFree = true ∧ f.base.rooted = false ∧
        f.base.pathRefused = false ∧ f.base.tracks = false ∧
        f.loaded = true ∧ f.ownedReturnContract = false := by
  rcases f with ⟨⟨e, t, r, p, k⟩, l, o⟩
  cases e <;> cases t <;> cases r <;> cases p <;> cases k <;> cases l <;> cases o <;>
    simp [decideReturn, decide]

theorem an_owned_return_contract_refuses_untracked_return (f : ReturnFacts)
    (h : f.ownedReturnContract = true) : decideReturn f ≠ .decided := by
  simp [the_return_is_decided_exactly_under_its_premises, h]

/-- The fact `loaded` as rule 77 reads it: every written value admissible and
every use admitted (`QCore.BorrowedPathLocal.admits`). An interior address,
pointer arithmetic, a call's result and a load rooted at a static or
thread-local object are all `Written.other`. -/
theorem a_value_that_is_no_load_refuses_untracked_return (f : ReturnFacts)
    (values : List QCore.BorrowedPathLocal.Written) (uses : List QCore.BorrowedPathLocal.Use)
    (hf : f.loaded = QCore.BorrowedPathLocal.admits values uses)
    (h : QCore.BorrowedPathLocal.Written.other ∈ values) : decideReturn f ≠ .decided := by
  rw [QCore.BorrowedPathLocal.an_other_value_withholds values uses h] at hf
  simp [the_return_is_decided_exactly_under_its_premises, hf]

theorem a_tracking_path_refuses_untracked_return (f : ReturnFacts)
    (h : f.base.tracks = true) : decideReturn f ≠ .decided := by
  simp [the_return_is_decided_exactly_under_its_premises, h]

theorem a_refused_path_refuses_untracked_return (f : ReturnFacts)
    (h : f.base.pathRefused = true) : decideReturn f ≠ .decided := by
  simp [the_return_is_decided_exactly_under_its_premises, h]

/-- The return arm of CG10-UNTRACKED-ALIAS-RETURN: rule 77's return, admitted
by `decideReturn`. -/
def returned (f : ReturnFacts) (st : State) (x : Nat) : List Nat × Bool :=
  QCore.BorrowedPathLocal.returned (decideReturn f == .decided) st x

theorem a_decided_return_escapes_nothing (f : ReturnFacts) (st : State) (x : Nat)
    (hd : decideReturn f = .decided) (hf : f.base.targetFree = targetFreeIn st x) :
    returned f st x = ([], false) ∧ QCore.BorrowedPathLocal.escapes st x = [] := by
  have ht := ((the_return_is_decided_exactly_under_its_premises f).mp hd).2.1
  rw [hf] at ht
  unfold targetFreeIn at ht
  cases hb : st.bindings x with
  | none => simp [hb] at ht
  | some b =>
      simp only [hb, Bool.and_eq_true] at ht
      unfold returned
      rw [hd]
      exact ⟨QCore.BorrowedPathLocal.returning_an_untracked_local_escapes_nothing st x b hb ht.1,
        QCore.BorrowedPathLocal.the_old_return_escaped_nothing_either st x b hb ht.1⟩

theorem a_refused_return_keeps_the_old_report (f : ReturnFacts) (st : State) (x : Nat)
    (b : Binding) (hd : decideReturn f ≠ .decided) (hb : st.bindings x = some b) :
    returned f st x = (b.targets, b.unknown) := by
  have hfalse : (decideReturn f == ReturnDecision.decided) = false := by simp [hd]
  unfold returned QCore.BorrowedPathLocal.returned
  rw [hfalse, hb]
  simp

theorem a_decided_return_still_refuses_release (f : ReturnFacts) (st : State) (x : Nat)
    (hd : decideReturn f = .decided) (hf : f.base.targetFree = targetFreeIn st x) :
    QCore.BorrowedPathLocal.release st x = .refused := by
  have ht := ((the_return_is_decided_exactly_under_its_premises f).mp hd).2.1
  rw [hf] at ht
  unfold targetFreeIn at ht
  cases hb : st.bindings x with
  | none => simp [hb] at ht
  | some b =>
      simp only [hb, Bool.and_eq_true] at ht
      exact QCore.BorrowedPathLocal.a_release_of_an_untracked_local_still_refuses st x b hb ht.1

end QCore.UntrackedNullTest
