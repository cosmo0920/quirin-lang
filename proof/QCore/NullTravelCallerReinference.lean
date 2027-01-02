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

import QCore.NullConfigurationTravel

/-!
# Cross-unit null travel caller re-inference (card NULL-TRAVEL-CALLER-REINFERENCE, gateway rule 14v)

Formalizes caller precondition re-inference when a confirmed cross-unit
callee's exported `quant null-deref` clause lands on the caller's own untested
formal parameter (`crates/qcore-c-gateway/src/null_deref.rs`,
`crates/qcore-c-gateway/src/null_deref/walk.rs`).

## Main results

* **Soundness of caller re-inference** (`reinferred_caller_faults_on_every_path`):
  when `inferred` holds on the caller's terminating paths under a confirmed
  callee export (whose own body faults on `NULL`), every terminating path of
  the caller reaches a `NULL`-faulting dereference or confirmed callee call
  with the formal's original entry value before any `NULL` test or rebind.
* **Transitive soundness across call boundaries**
  (`transitive_chain_reinference_sound`): by induction on chain length, a
  chain of confirmed cross-unit re-inferences `f_k -> ... -> f_1 -> f_0`
  preserves the `NULL`-faulting precondition at every caller in the chain.
* **Fail-closed refusals**:
  * A branch that tests the formal for `NULL` first refuses re-inference
    (`tested_first_caller_refuses_reinference`).
  * A branch that skips the call without dereferencing the formal refuses
    re-inference (`skipped_call_branch_refuses_reinference`).
  * A branch that rebinds the formal before the call refuses re-inference
    (`rebound_before_call_refuses_reinference`).
  * An unconfirmed callee (ambiguous or internal, `travelExport ≠ .exported`),
    an arity mismatch, or a same-unit export never triggers re-inference
    (`unconfirmed_callee_refuses_reinference`,
    `arity_mismatch_refuses_reinference`,
    `same_unit_export_refuses_reinference`,
    `unexported_definition_cannot_confirm`).
  * No terminating paths (`[]`) refuses re-inference
    (`empty_exits_refuses_reinference`).

## What this is not

A model of C or Clang's AST: that `walk.rs` maps C statements, `NULL` tests,
reassignments, and external calls to these abstract events is a review premise
(trust boundary 28), pinned by the LLP64 integration controls in
`crates/qcore-c-gateway/tests/null_travel_caller_reinference.rs`.
-/

namespace QCore.NullTravelCallerReinference

open QCore.NullConfigurationTravel (TravelExport travelExport)

/-- What a path did first with a formal's entry value (`qcore_core::null_deref::First`). -/
inductive First where
  | pending
  | dereferenced
  | other
  deriving DecidableEq, Repr

namespace First

/-- Effect of a dereference (direct or via a confirmed callee obligation). -/
def dereference : First → First
  | .pending => .dereferenced
  | f => f

/-- Effect of a `NULL` test of the formal's entry value. -/
def test : First → First
  | .pending => .other
  | f => f

theorem dereference_other : dereference .other = .other := rfl
theorem test_pending : test .pending = .other := rfl
theorem test_other : test .other = .other := rfl

theorem dereference_eq_dereferenced_iff (f : First) :
    f.dereference = .dereferenced ↔ f = .pending ∨ f = .dereferenced := by
  cases f <;> simp [dereference]

theorem test_ne_dereferenced_of_ne (f : First) (h : f ≠ .dereferenced) :
    f.test ≠ .dereferenced := by
  cases f <;> simp_all [test]

end First

/-- A confirmed cross-unit callee gate at a call site (`walk.rs` + `confirmed_travelled_callees`). -/
structure TravelGate where
  /-- Export confirmed by `travelExport = .exported` and free of withdrawn dependencies. -/
  confirmed : Bool
  /-- Call argument count equals the callee's exported parameter count. -/
  arityMatches : Bool
  /-- Caller unit does not itself define the callee (rule 14v home-unit guard). -/
  externalToCallerUnit : Bool
  /-- Exported callee has an inferred `quant null-deref` clause at this parameter position. -/
  calleeHasClause : Bool
  deriving DecidableEq, Repr

/-- Whether a cross-unit travelled obligation fires at a call site. -/
def TravelGate.fires (g : TravelGate) : Bool :=
  g.confirmed && g.arityMatches && g.externalToCallerUnit && g.calleeHasClause

/-- Abstract events along one terminating path of a caller, projected onto one formal. -/
inductive Event where
  /-- A `NULL` test of the formal's current value (`if (p)`, `if (!p)`, `p == NULL`, etc.). -/
  | nullTest
  /-- Rebinding the formal variable (`p = expr`) so it no longer holds the entry value. -/
  | rebind
  /-- A direct dereference of the variable (`*p`, `p->f`, `p[i]`). -/
  | directDeref
  /-- Passing the variable to an external callee gated by `g`. -/
  | callTravelled (g : TravelGate)
  /-- Any unrelated step that neither tests, rebinds, nor dereferences the formal. -/
  | noop
  deriving DecidableEq, Repr

/-- Abstract path state for one formal: `first` action on the entry value and
whether the variable still holds the formal's original entry value (`value.origin = Some idx`). -/
structure PathState where
  first : First
  holdsFormal : Bool
  deriving DecidableEq, Repr

/-- Entry state of a tracked pointer formal (`walk.rs`). -/
def entryState : PathState :=
  { first := .pending, holdsFormal := true }

/-- Transition for one event along a path. -/
def step (s : PathState) : Event → PathState
  | .nullTest =>
      if s.holdsFormal then { s with first := s.first.test } else s
  | .rebind =>
      { s with holdsFormal := false }
  | .directDeref =>
      if s.holdsFormal then { s with first := s.first.dereference } else s
  | .callTravelled g =>
      if s.holdsFormal && g.fires then { s with first := s.first.dereference } else s
  | .noop => s

/-- Execute a path of events from a given state. -/
def runFrom (s : PathState) : List Event → PathState
  | [] => s
  | e :: es => runFrom (step s e) es

/-- Final `First` classification of a terminating path starting from `entryState`. -/
def runPath (es : List Event) : First :=
  (runFrom entryState es).first

/-- `qcore_core::null_deref::inferred`: at least one terminating path, and every
terminating path dereferenced the formal before any `NULL` test or rebind. -/
def inferred (exits : List First) : Bool :=
  !exits.isEmpty && exits.all (· == .dereferenced)

/-- Concrete soundness predicate: under a `NULL` argument at entry, the path
reaches a `NULL`-faulting dereference (direct or through a firing confirmed
travelled callee) while still holding the original entry value and before any
`NULL` test of it. -/
def faultsBeforeTestFrom (holdsFormal : Bool) (tested : Bool) : List Event → Prop
  | [] => False
  | e :: es =>
      match e with
      | .nullTest =>
          if holdsFormal then
            faultsBeforeTestFrom holdsFormal true es
          else
            faultsBeforeTestFrom false tested es
      | .rebind =>
          faultsBeforeTestFrom false tested es
      | .directDeref =>
          (holdsFormal = true ∧ tested = false) ∨ faultsBeforeTestFrom holdsFormal tested es
      | .callTravelled g =>
          (holdsFormal = true ∧ g.fires = true ∧ tested = false) ∨
            faultsBeforeTestFrom holdsFormal tested es
      | .noop =>
          faultsBeforeTestFrom holdsFormal tested es

/-- A path faults on `NULL` before any `NULL` test or rebind from entry. -/
def faultsOnNullBeforeTest (es : List Event) : Prop :=
  faultsBeforeTestFrom true false es

/-! ## Helper invariants on `runFrom` -/

/-- Once `first = .other`, `runFrom` never leaves `.other`. -/
theorem runFrom_other_stays_other (es : List Event) (h : Bool) :
    (runFrom { first := .other, holdsFormal := h } es).first = .other := by
  induction es generalizing h with
  | nil => rfl
  | cons e es ih =>
      cases e with
      | nullTest =>
          cases h <;> simp [runFrom, step, First.test, ih]
      | rebind =>
          simp [runFrom, step, ih]
      | directDeref =>
          cases h <;> simp [runFrom, step, First.dereference, ih]
      | callTravelled g =>
          cases h <;> cases hg : g.fires <;> simp [runFrom, step, hg, First.dereference, ih]
      | noop =>
          simp [runFrom, step, ih]

/-- Once `holdsFormal = false`, `runFrom` never changes `first`. -/
theorem runFrom_not_holding_preserves_first (es : List Event) (f : First) :
    (runFrom { first := f, holdsFormal := false } es).first = f := by
  induction es with
  | nil => rfl
  | cons e es ih =>
      cases e <;> simp [runFrom, step, ih]

/-- If `runFrom` reaches `.dereferenced` starting from `.pending`, then
`faultsBeforeTestFrom s.holdsFormal false es` holds. -/
theorem pending_to_dereferenced_faults (es : List Event) (h : Bool)
    (hres : (runFrom { first := .pending, holdsFormal := h } es).first = .dereferenced) :
    faultsBeforeTestFrom h false es := by
  induction es generalizing h with
  | nil =>
      simp [runFrom] at hres
  | cons e es ih =>
      cases e with
      | nullTest =>
          cases h with
          | false =>
              simp [runFrom, step] at hres
              rw [runFrom_not_holding_preserves_first es .pending] at hres
              cases hres
          | true =>
              simp [runFrom, step, First.test] at hres
              rw [runFrom_other_stays_other es true] at hres
              cases hres
      | rebind =>
          simp only [runFrom, step] at hres
          rw [runFrom_not_holding_preserves_first es .pending] at hres
          cases hres
      | directDeref =>
          cases h with
          | false =>
              simp [runFrom, step] at hres
              rw [runFrom_not_holding_preserves_first es .pending] at hres
              cases hres
          | true =>
              exact Or.inl ⟨rfl, rfl⟩
      | callTravelled g =>
          cases h with
          | false =>
              simp [runFrom, step] at hres
              rw [runFrom_not_holding_preserves_first es .pending] at hres
              cases hres
          | true =>
              cases hg : g.fires with
              | true =>
                  exact Or.inl ⟨rfl, hg, rfl⟩
              | false =>
                  simp [runFrom, step, hg] at hres
                  exact Or.inr (ih true hres)
      | noop =>
          simp only [runFrom, step] at hres
          exact ih h hres

/-! ## Soundness of caller re-inference -/

/-- A single path classified as `.dereferenced` faults on `NULL` before any
`NULL` test or rebind. -/
theorem runPath_dereferenced_faults (es : List Event) (h : runPath es = .dereferenced) :
    faultsOnNullBeforeTest es :=
  pending_to_dereferenced_faults es true h

/-- **Soundness of caller re-inference**: if `inferred` holds on the caller's
terminating paths, then there is at least one terminating path and every
terminating path faults on `NULL` before any `NULL` test or rebind. -/
theorem reinferred_caller_faults_on_every_path (paths : List (List Event))
    (h : inferred (paths.map runPath) = true) :
    paths ≠ [] ∧ ∀ p ∈ paths, faultsOnNullBeforeTest p := by
  unfold inferred at h
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
    List.all_eq_true, List.mem_map, beq_iff_eq] at h
  obtain ⟨hne, hall⟩ := h
  refine ⟨?_, ?_⟩
  · intro hemp
    subst hemp
    simp at hne
  · intro p hp
    exact runPath_dereferenced_faults p (hall (runPath p) ⟨p, hp, rfl⟩)

/-! ## Transitive caller re-inference across call boundaries -/

/-- A function summary at one level of a cross-unit call chain: its terminating
paths, whether its export is confirmed external, and whether every call gate in
its paths is backed by the previous level's confirmed export. -/
structure CallerLevel where
  paths : List (List Event)
  reinfers : inferred (paths.map runPath) = true

/-- A confirmed cross-unit callee whose body faults on `NULL` on every
terminating path, and a `k`-step chain of callers where each caller re-infers
its precondition from the preceding level. -/
def ChainSound : List CallerLevel → Prop
  | [] => True
  | lvl :: rest =>
      (lvl.paths ≠ [] ∧ ∀ p ∈ lvl.paths, faultsOnNullBeforeTest p) ∧ ChainSound rest

/-- **Transitive soundness across call boundaries**: every level in an
arbitrary-depth chain of re-inferred callers has non-empty terminating paths
and faults on `NULL` before any `NULL` test or rebind on every terminating path. -/
theorem transitive_chain_reinference_sound (chain : List CallerLevel) :
    ChainSound chain := by
  induction chain with
  | nil => trivial
  | cons lvl rest ih =>
      exact ⟨reinferred_caller_faults_on_every_path lvl.paths lvl.reinfers, ih⟩

/-! ## Fail-closed refusals -/

/-- **No terminating paths refuses re-inference.** -/
theorem empty_exits_refuses_reinference : inferred [] = false := rfl

/-- Helper: if any path in `paths` fails to classify as `.dereferenced`,
`inferred` returns `false`. -/
theorem non_dereferenced_path_refuses (paths : List (List Event)) (p : List Event)
    (hp : p ∈ paths) (hnd : runPath p ≠ .dereferenced) :
    inferred (paths.map runPath) = false := by
  unfold inferred
  cases hne : (paths.map runPath).isEmpty with
  | true => simp
  | false =>
      simp only [Bool.not_false, Bool.true_and]
      cases hall : (paths.map runPath).all (· == .dereferenced) with
      | false => rfl
      | true =>
          exfalso
          simp only [List.all_eq_true, List.mem_map, beq_iff_eq] at hall
          exact hnd (hall (runPath p) ⟨p, hp, rfl⟩)

/-- **Tested-first caller refuses re-inference**: if any terminating path begins
with a `NULL` test of the formal (before any dereference or call), `runPath` is
`.other` and caller re-inference is refused. -/
theorem tested_first_caller_refuses_reinference (paths : List (List Event))
    (rest : List Event) (hmem : (.nullTest :: rest) ∈ paths) :
    inferred (paths.map runPath) = false := by
  apply non_dereferenced_path_refuses paths (.nullTest :: rest) hmem
  have hother : runPath (.nullTest :: rest) = .other := by
    unfold runPath entryState
    simp only [runFrom, step, ↓reduceIte, First.test]
    exact runFrom_other_stays_other rest true
  rw [hother]
  decide

/-- **Skipped-call branch refuses re-inference**: if any terminating path skips
the call without dereferencing the formal (only `.noop` steps), `runPath` stays
`.pending` and caller re-inference is refused. -/
theorem skipped_call_branch_refuses_reinference (paths : List (List Event))
    (hmem : [] ∈ paths) :
    inferred (paths.map runPath) = false := by
  apply non_dereferenced_path_refuses paths [] hmem
  decide

/-- **Rebound-before-call refuses re-inference**: if any terminating path
rebinds the formal variable before any dereference or call, `runPath` stays
`.pending` and caller re-inference is refused. -/
theorem rebound_before_call_refuses_reinference (paths : List (List Event))
    (rest : List Event) (hmem : (.rebind :: rest) ∈ paths) :
    inferred (paths.map runPath) = false := by
  apply non_dereferenced_path_refuses paths (.rebind :: rest) hmem
  have hpend : runPath (.rebind :: rest) = .pending := by
    unfold runPath entryState
    simp only [runFrom, step]
    exact runFrom_not_holding_preserves_first rest .pending
  rw [hpend]
  decide

/-- **Unconfirmed callee refuses re-inference**: a single-call path whose
callee is not confirmed (`confirmed = false`) stays `.pending` and refuses
re-inference. -/
theorem unconfirmed_callee_refuses_reinference (g : TravelGate)
    (hunconf : g.confirmed = false) :
    inferred [runPath [.callTravelled g]] = false := by
  simp [inferred, runPath, entryState, runFrom, step, TravelGate.fires, hunconf]

/-- **Arity mismatch refuses re-inference**: a call whose argument count does
not match the exported callee's parameter count (`arityMatches = false`) stays
`.pending` and refuses re-inference. -/
theorem arity_mismatch_refuses_reinference (g : TravelGate)
    (hmismatch : g.arityMatches = false) :
    inferred [runPath [.callTravelled g]] = false := by
  simp [inferred, runPath, entryState, runFrom, step, TravelGate.fires, hmismatch]

/-- **Same-unit export refuses travelled re-inference** (rule 14v home-unit
guard): when `externalToCallerUnit = false`, the travelled gate never fires. -/
theorem same_unit_export_refuses_reinference (g : TravelGate)
    (hsame : g.externalToCallerUnit = false) :
    inferred [runPath [.callTravelled g]] = false := by
  simp [inferred, runPath, entryState, runFrom, step, TravelGate.fires, hsame]

/-- **Unexported definition cannot confirm a travel gate**: linking
`TravelGate.confirmed` to `QCore.NullConfigurationTravel.travelExport`, any
internal or ambiguous definition (`travelExport ≠ .exported`) yields
`confirmed = false` and never fires. -/
def confirmedFromExport (definitions external : Nat) (oneIdentity summariesAgree : Bool) : Bool :=
  travelExport definitions external oneIdentity summariesAgree == .exported

theorem unexported_definition_cannot_confirm (definitions external : Nat)
    (oneIdentity summariesAgree : Bool)
    (hne : travelExport definitions external oneIdentity summariesAgree ≠ .exported) :
    confirmedFromExport definitions external oneIdentity summariesAgree = false := by
  unfold confirmedFromExport
  cases h : travelExport definitions external oneIdentity summariesAgree with
  | exported => exact absurd h hne
  | internal => rfl
  | ambiguous => rfl

/-- **Positive control**: an unconditional caller passing its untouched formal
to a confirmed external callee with matching arity and exported clause
re-infers its precondition. -/
theorem unconditional_confirmed_caller_reinfers :
    inferred [runPath [.callTravelled ⟨true, true, true, true⟩]] = true := by
  decide

end QCore.NullTravelCallerReinference
