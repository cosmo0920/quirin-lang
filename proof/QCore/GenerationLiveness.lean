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

import QCore.Concurrency

/-!
Cards CONF-LIFETIME-SOURCE-LOWERING and CONF-LIFETIME-SOURCE-SHAPES
(requirement row R01). The Lean twin of
`qcore_core::generation_liveness::check_facts`: a scoped-task run's Buffer
generations, read into one fact alphabet, lowered onto the event checker's
lifetime projection `QCore.Concurrency.Lifetime`, and decided.

`decideFacts` classifies as the Rust does: first the structural windows (an
identity is created once and before its uses, a lend lies in its borrower's
spawn..join window with no write since the spawn), then the checker, then that every created generation was
destroyed. It is bound to Rust by `generation_liveness.vectors.json`.

The theorems are about this model for every fact list, not per fixture. That
source text and the emitted C produce these facts is a correspondence kept by
tests; no refinement theorem is claimed. Two Rust-only refusals are outside
the model: identities beyond 32 bits and more holders than read shares.

A payload write is the root's. Rust cuts a generation into authority phases,
each its own checker resource, and ends a lent phase with the checker's
`Destroy` before the write. The model keeps one resource and states what that
`Destroy` decides (`Machine.exclusive`): every task the generation was lent to
so far is joined and every read is ordered before. That the two agree is proved
in `QCore.LivenessPhases.admitted_iff_certified`, for the Lean reading of the
phases; the Rust phases are bound to that reading by vectors.
-/
namespace QCore.GenerationLiveness

open QCore.Concurrency

inductive Fact where
  | create (generation : Nat)
  | spawn (child : Nat)
  | lend (borrower generation : Nat)
  | access (task generation : Nat)
  | write (generation : Nat)
  | join (child : Nat)
  | giveBack (borrower generation : Nat)
  | destroy (task generation : Nat)
  deriving DecidableEq, Repr

/-- The generation a fact uses. `create` starts one and is not a use. -/
def Fact.uses : Fact → Option Nat
  | .lend _ g | .access _ g | .giveBack _ g | .destroy _ g | .write g => some g
  | .create _ | .spawn _ | .join _ => none

inductive Verdict where
  | admitted
  | reusedGeneration
  | uncreatedGeneration
  | lendOutsideWindow
  | concurrencyRefused
  | undestroyedGeneration
  deriving DecidableEq, Repr

/-! ## The structural windows -/

structure Scan where
  created : List Nat := []
  spawned : List Nat := []
  joined : List Nat := []
  acted : List Nat := []
  lent : List (Nat × Nat) := [] -- generation, borrower
  /-- Generation, task: the payload was set after the task was created. -/
  unordered : List (Nat × Nat) := []
  deriving DecidableEq, Repr

def scanStep (s : Scan) : Fact → Except Verdict Scan
  | .create g =>
      if g ∈ s.created then .error .reusedGeneration
      else .ok { s with created := g :: s.created,
                        unordered := s.spawned.map (fun t => (g, t)) ++ s.unordered }
  | .write g =>
      if g ∉ s.created then .error .uncreatedGeneration
      else .ok { s with unordered := s.spawned.map (fun t => (g, t)) ++ s.unordered }
  | .spawn c => .ok { s with spawned := c :: s.spawned }
  | .join c => .ok { s with joined := c :: s.joined }
  | .lend b g =>
      if g ∉ s.created then .error .uncreatedGeneration
      else if b ∈ s.spawned ∧ b ∉ s.joined ∧ b ∉ s.acted ∧ (g, b) ∉ s.unordered then
        .ok { s with lent := (g, b) :: s.lent }
      else .error .lendOutsideWindow
  | .access t g =>
      if g ∉ s.created then .error .uncreatedGeneration
      else .ok { s with acted := t :: s.acted }
  | .giveBack b g =>
      if g ∉ s.created then .error .uncreatedGeneration
      else if b ∈ s.joined ∧ (g, b) ∈ s.lent then .ok s
      else .error .lendOutsideWindow
  | .destroy _ g =>
      if g ∉ s.created then .error .uncreatedGeneration else .ok s

def scan (s : Scan) : List Fact → Except Verdict Scan
  | [] => .ok s
  | f :: rest =>
      match scanStep s f with
      | .error v => .error v
      | .ok next => scan next rest

/-! ## The lowering onto the lifetime checker -/

/-- Who holds authority over which generation: the root over every one it
creates, and each borrower over what it was lent. -/
def holders (facts : List Fact) : List (Nat × Nat) :=
  facts.filterMap fun
    | .create g => some (g, 0)
    | .lend b g => some (g, b)
    | _ => none

def custody (facts : List Fact) : List (Nat × Nat) :=
  facts.filterMap fun
    | .create g => some (g, 0)
    | _ => none

def initial (facts : List Fact) : Lifetime.State :=
  { permissionHolders := holders facts, custody := custody facts }

structure Machine where
  life : Lifetime.State
  readers : List (Nat × Nat) := [] -- generation, task
  lent : List (Nat × Nat) := [] -- generation, borrower, so far
  deriving DecidableEq, Repr

/-- The vector clock's answer for this event shape, whose only edges are the
root's spawns and joins: a read is ordered before `task`'s next event exactly
when `task` made it itself or its reader was joined. -/
def Machine.ordered (m : Machine) (task generation : Nat) : Bool :=
  m.readers.all fun r => decide (r.1 ≠ generation ∨ r.2 = task ∨ r.2 ∈ m.life.terminalTasks)

/-- Write authority is whole again: every borrower so far is joined, and no
read is unordered with the root. -/
def Machine.exclusive (m : Machine) (generation : Nat) : Bool :=
  (m.lent.all fun r => decide (r.1 ≠ generation ∨ r.2 ∈ m.life.terminalTasks)) &&
    m.ordered 0 generation

def Machine.permits (m : Machine) : Fact → Bool
  | .write g => m.exclusive g
  | _ => true

def Machine.event (m : Machine) : Fact → Option Lifetime.Event
  | .create _ => none
  | .spawn c => some (.spawn 0 c)
  | .join c => some (.join 0 c)
  | .lend _ g | .giveBack _ g => some (.access 0 g)
  | .access t g => some (.access t g)
  | .write g => some (.access 0 g)
  | .destroy t g => some (.destroy t g (m.ordered t g))

def Machine.read (m : Machine) : Fact → List (Nat × Nat)
  | .lend _ g | .giveBack _ g => (g, 0) :: m.readers
  | .access t g => (g, t) :: m.readers
  | _ => m.readers

def Machine.lend (m : Machine) : Fact → List (Nat × Nat)
  | .lend b g => (g, b) :: m.lent
  | _ => m.lent

def step (m : Machine) (f : Fact) : Option Machine :=
  match m.event f with
  | none => some m
  | some e =>
      if m.permits f = true then
        (Lifetime.step m.life e).map fun life => { life, readers := m.read f, lent := m.lend f }
      else none

def run (m : Machine) : List Fact → Option Machine
  | [] => some m
  | f :: rest => (step m f).bind fun next => run next rest

/-- Every read is by a task that holds a share; the root's own lend and return
reads are authorized by its creation. -/
def authorized (facts : List Fact) : Bool :=
  facts.all fun
    | .access t g => decide ((g, t) ∈ holders facts)
    | _ => true

def allJoined (m : Machine) : Bool :=
  m.life.parents.all fun relation => decide (relation.1 ∈ m.life.terminalTasks)

def allDestroyed (facts : List Fact) (m : Machine) : Bool :=
  (custody facts).all fun entry => decide (entry.1 ∈ m.life.destroyedResources)

def decideFacts (facts : List Fact) : Verdict :=
  match scan {} facts with
  | .error v => v
  | .ok _ =>
      match run { life := initial facts } facts with
      | none => .concurrencyRefused
      | some m =>
          if authorized facts = true ∧ allJoined m = true then
            if allDestroyed facts m = true then .admitted else .undestroyedGeneration
          else .concurrencyRefused

/-! ## What admission means -/

theorem scan_error_is_not_admitted {s : Scan} {facts : List Fact} {v : Verdict}
    (failed : scan s facts = .error v) : v ≠ .admitted := by
  induction facts generalizing s with
  | nil => simp [scan] at failed
  | cons f rest ih =>
    simp only [scan] at failed
    split at failed
    · rename_i w stepFailed
      cases failed
      intro same
      subst same
      cases f <;> simp only [scanStep] at stepFailed
      all_goals repeat' split at stepFailed
      all_goals cases stepFailed
    · exact ih failed

theorem admitted_facts {facts : List Fact} (ok : decideFacts facts = .admitted) :
    (∃ s, scan {} facts = .ok s) ∧ authorized facts = true ∧
      ∃ m, run { life := initial facts } facts = some m ∧ allJoined m = true ∧
        allDestroyed facts m = true := by
  unfold decideFacts at ok
  split at ok
  · rename_i v failed
    exact absurd ok (scan_error_is_not_admitted failed)
  · rename_i s scanned
    split at ok
    · cases ok
    · rename_i m ran
      split at ok
      · rename_i both
        split at ok
        · rename_i gone
          exact ⟨⟨s, scanned⟩, both.1, m, ran, both.2, gone⟩
        · cases ok
      · cases ok

theorem run_append (m : Machine) (first second : List Fact) :
    run m (first ++ second) = (run m first).bind fun next => run next second := by
  induction first generalizing m with
  | nil => rfl
  | cons f rest ih =>
    simp only [List.cons_append, run]
    cases step m f with
    | none => rfl
    | some next => exact ih next

theorem step_life {m next : Machine} {f : Fact} (ok : step m f = some next) :
    next.life = m.life ∨ ∃ e, m.event f = some e ∧ Lifetime.step m.life e = some next.life := by
  unfold step at ok
  split at ok
  · cases ok
    exact .inl rfl
  · rename_i e event
    split at ok
    · cases stepped : Lifetime.step m.life e with
      | none => simp [stepped] at ok
      | some life =>
        simp only [stepped, Option.map_some, Option.some.injEq] at ok
        subst ok
        exact .inr ⟨e, event, stepped⟩
    · cases ok

theorem step_keeps_destroyed {m next : Machine} {f : Fact} {g : Nat}
    (dead : g ∈ m.life.destroyedResources) (ok : step m f = some next) :
    g ∈ next.life.destroyedResources := by
  rcases step_life ok with same | ⟨e, _, stepped⟩
  · rw [same]; exact dead
  · exact Lifetime.step_preserves_destroyed dead stepped

theorem run_keeps_destroyed {m last : Machine} {facts : List Fact} {g : Nat}
    (dead : g ∈ m.life.destroyedResources) (ok : run m facts = some last) :
    g ∈ last.life.destroyedResources := by
  induction facts generalizing m with
  | nil => cases ok; exact dead
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      exact ih (step_keeps_destroyed dead stepped) ok

theorem dead_generation_use_is_refused {m : Machine} {f : Fact} {g : Nat}
    (dead : g ∈ m.life.destroyedResources) (used : f.uses = some g) :
    step m f = none := by
  cases f <;> simp only [Fact.uses, Option.some.injEq, reduceCtorEq] at used
  all_goals subst used
  all_goals simp [step, Machine.event, Lifetime.step, Lifetime.State.Live, dead]

theorem destroy_marks_dead {m next : Machine} {t g : Nat}
    (ok : step m (.destroy t g) = some next) : g ∈ next.life.destroyedResources := by
  rcases step_life ok with same | ⟨e, event, stepped⟩
  · unfold step at ok
    simp only [Machine.event, Machine.permits, ite_true] at ok
    cases stepped : Lifetime.step m.life (.destroy t g (m.ordered t g)) with
    | none => simp [stepped] at ok
    | some life =>
      simp only [stepped, Option.map_some, Option.some.injEq] at ok
      subst ok
      exact Lifetime.destruction_invalidates_generation stepped
  · simp only [Machine.event, Option.some.injEq] at event
    subst event
    exact Lifetime.destruction_invalidates_generation stepped

/-- **Access after destroy.** After a generation is destroyed, no later fact
that uses it - a read by any task, a write, a lend, a return, a second
destruction -
belongs to an admitted run, whatever happens in between. -/
theorem use_after_destroy_is_never_admitted (before between after : List Fact)
    (t g : Nat) {use : Fact} (used : use.uses = some g) :
    decideFacts (before ++ .destroy t g :: (between ++ use :: after)) ≠ .admitted := by
  intro ok
  obtain ⟨_, _, last, ran, _, _⟩ := admitted_facts ok
  rw [run_append] at ran
  cases first : run { life := initial (before ++ .destroy t g :: (between ++ use :: after)) } before with
  | none => simp [first] at ran
  | some m =>
    simp only [first, Option.bind_some, run] at ran
    cases destroyed : step m (.destroy t g) with
    | none => simp [destroyed] at ran
    | some dead =>
      simp only [destroyed, Option.bind_some] at ran
      rw [run_append] at ran
      cases middle : run dead between with
      | none => simp [middle] at ran
      | some late =>
        have gone := run_keeps_destroyed (destroy_marks_dead destroyed) middle
        simp [middle, run, dead_generation_use_is_refused gone used] at ran

/-- **A stale generation after its successor is live.** Creating a new
generation - in memory, possibly at the destroyed one's address - does not make
the old generation usable. Facts carry no address, so none can change this. -/
theorem stale_use_after_successor_is_never_admitted
    (before between more after : List Fact) (t old fresh : Nat) {use : Fact}
    (used : use.uses = some old) :
    decideFacts (before ++ .destroy t old ::
      (between ++ .create fresh :: (more ++ use :: after))) ≠ .admitted := by
  have key := use_after_destroy_is_never_admitted before
    (between ++ .create fresh :: more) after t old used
  simpa using key

/-! ## An address is not an identity -/

theorem scan_created_stays {s last : Scan} {facts : List Fact} {g : Nat}
    (known : g ∈ s.created) (ok : scan s facts = .ok last) : .create g ∉ facts := by
  induction facts generalizing s with
  | nil => simp
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      have kept : g ∈ next.created ∧ f ≠ .create g := by
        cases f <;> simp only [scanStep] at stepped
        all_goals repeat' split at stepped
        all_goals cases stepped
        all_goals first
          | exact ⟨known, by simp⟩
          | (rename_i other fresh
             refine ⟨List.mem_cons_of_mem _ known, ?_⟩
             intro same
             cases same
             exact fresh known)
      intro member
      rcases List.mem_cons.mp member with same | later
      · exact kept.2 same.symm
      · exact ih kept.1 ok later

theorem scan_append_ok {s last : Scan} {first second : List Fact}
    (ok : scan s (first ++ second) = .ok last) : ∃ next, scan next second = .ok last := by
  induction first generalizing s with
  | nil => exact ⟨s, ok⟩
  | cons f rest ih =>
    simp only [List.cons_append, scan] at ok
    split at ok
    · cases ok
    · exact ih ok

/-- One identity created twice is never admitted. -/
theorem reused_identity_is_never_admitted (before between after : List Fact) (g : Nat) :
    decideFacts (before ++ .create g :: (between ++ .create g :: after)) ≠ .admitted := by
  intro ok
  obtain ⟨⟨s, scanned⟩, _⟩ := admitted_facts ok
  obtain ⟨mid, rest⟩ := scan_append_ok scanned
  simp only [scan] at rest
  split at rest
  · cases rest
  · rename_i next stepped
    have known : g ∈ next.created := by
      simp only [scanStep] at stepped
      split at stepped
      · cases stepped
      · cases stepped
        simp
    exact scan_created_stays known rest (by simp)

/-- The same fact with its generation named by `key`. -/
def Fact.rekey (key : Nat → Nat) : Fact → Fact
  | .create g => .create (key g)
  | .spawn c => .spawn c
  | .lend b g => .lend b (key g)
  | .access t g => .access t (key g)
  | .join c => .join c
  | .write g => .write (key g)
  | .giveBack b g => .giveBack b (key g)
  | .destroy t g => .destroy t (key g)

/-- **An address used as the identity fails closed.** If two generations of a
run occupy one address, the run read by address is refused rather than merging
the two lifetimes into one. -/
theorem address_as_identity_is_never_admitted (address : Nat → Nat)
    (before between after : List Fact) (old fresh : Nat)
    (reused : address fresh = address old) :
    decideFacts ((before ++ .create old :: (between ++ .create fresh :: after)).map
      (Fact.rekey address)) ≠ .admitted := by
  have key := reused_identity_is_never_admitted (before.map (Fact.rekey address))
    (between.map (Fact.rekey address)) (after.map (Fact.rekey address)) (address old)
  simpa [Fact.rekey, reused] using key

/-! ## Destruction needs quiescence -/

theorem lifetime_step_keeps_holders {state next : Lifetime.State} {e : Lifetime.Event}
    (ok : Lifetime.step state e = some next) :
    next.permissionHolders = state.permissionHolders := by
  cases e <;> simp only [Lifetime.step] at ok
  all_goals split at ok
  all_goals first | contradiction | (cases Option.some.inj ok; rfl)

theorem run_keeps_holders {m last : Machine} {facts : List Fact}
    (ok : run m facts = some last) :
    last.life.permissionHolders = m.life.permissionHolders := by
  induction facts generalizing m with
  | nil => cases ok; rfl
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      rw [ih ok]
      rcases step_life stepped with same | ⟨e, _, life⟩
      · rw [same]
      · exact lifetime_step_keeps_holders life

theorem step_terminal_is_joined {m next : Machine} {f : Fact} {b : Nat}
    (ok : step m f = some next) (terminal : b ∈ next.life.terminalTasks) :
    b ∈ m.life.terminalTasks ∨ f = .join b := by
  rcases step_life ok with same | ⟨e, event, life⟩
  · rw [same] at terminal; exact .inl terminal
  · cases f <;> simp only [Machine.event, Option.some.injEq, reduceCtorEq] at event
    all_goals subst event
    all_goals simp only [Lifetime.step] at life
    all_goals split at life
    all_goals first
      | contradiction
      | (have same := Option.some.inj life
         rw [← same] at terminal
         first
           | exact .inl terminal
           | (rcases List.mem_cons.mp terminal with now | earlier
              · exact .inr (by rw [now])
              · exact .inl earlier))

theorem run_terminal_is_joined {m last : Machine} {facts : List Fact} {b : Nat}
    (ok : run m facts = some last) (terminal : b ∈ last.life.terminalTasks) :
    b ∈ m.life.terminalTasks ∨ .join b ∈ facts := by
  induction facts generalizing m with
  | nil => cases ok; exact .inl terminal
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      rcases ih ok with earlier | later
      · rcases step_terminal_is_joined stepped earlier with before | now
        · exact .inl before
        · exact .inr (by simp [now])
      · exact .inr (List.mem_cons_of_mem _ later)

/-- **Destroy without quiescence.** An admitted run destroys a generation only
after every task it is lent to - before or after - has been joined, whichever
schedule those tasks ran under. -/
theorem destroy_waits_for_every_borrower (before after : List Fact) (g b : Nat)
    (borrower : b ≠ 0)
    (lent : Fact.lend b g ∈ before ++ .destroy 0 g :: after)
    (ok : decideFacts (before ++ .destroy 0 g :: after) = .admitted) :
    Fact.join b ∈ before := by
  obtain ⟨_, _, last, ran, _, _⟩ := admitted_facts ok
  rw [run_append] at ran
  cases first : run { life := initial (before ++ .destroy 0 g :: after) } before with
  | none => simp [first] at ran
  | some m =>
    simp only [first, Option.bind_some, run] at ran
    cases destroyed : step m (.destroy 0 g) with
    | none => simp [destroyed] at ran
    | some dead =>
      have quiet : m.life.OtherAuthorityQuiescent 0 g := by
        unfold step at destroyed
        simp only [Machine.event, Machine.permits, ite_true] at destroyed
        cases stepped : Lifetime.step m.life (.destroy 0 g (m.ordered 0 g)) with
        | none => simp [stepped] at destroyed
        | some life => exact (Lifetime.accepted_destruction_requires_quiescence stepped).1
      have held : (g, b) ∈ m.life.permissionHolders := by
        rw [run_keeps_holders first]
        simp only [initial, holders, List.mem_filterMap]
        exact ⟨_, lent, rfl⟩
      have gone := List.all_eq_true.mp quiet.1 (g, b) held
      simp only [ne_eq, not_true_eq_false, false_or, decide_eq_true_eq] at gone
      rcases gone with same | terminal
      · exact absurd same borrower
      · rcases run_terminal_is_joined first terminal with start | joined
        · simp [initial] at start
        · exact joined

/-! ## A write needs the whole authority back -/

theorem step_records_lend {m next : Machine} {b g : Nat}
    (ok : step m (.lend b g) = some next) : (g, b) ∈ next.lent := by
  simp only [step, Machine.event, Machine.permits, ite_true] at ok
  cases stepped : Lifetime.step m.life (.access 0 g) with
  | none => simp [stepped] at ok
  | some life =>
    simp only [stepped, Option.map_some, Option.some.injEq] at ok
    subst ok
    simp [Machine.lend]

theorem step_keeps_lent {m next : Machine} {f : Fact} {entry : Nat × Nat}
    (known : entry ∈ m.lent) (ok : step m f = some next) : entry ∈ next.lent := by
  unfold step at ok
  split at ok
  · cases ok; exact known
  · rename_i e _
    split at ok
    · cases stepped : Lifetime.step m.life e with
      | none => simp [stepped] at ok
      | some life =>
        simp only [stepped, Option.map_some, Option.some.injEq] at ok
        subst ok
        cases f <;> simp [Machine.lend, known]
    · cases ok

theorem run_keeps_lent {m last : Machine} {facts : List Fact} {entry : Nat × Nat}
    (known : entry ∈ m.lent) (ok : run m facts = some last) : entry ∈ last.lent := by
  induction facts generalizing m with
  | nil => cases ok; exact known
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      exact ih (step_keeps_lent known stepped) ok

theorem run_records_lend {m last : Machine} {facts : List Fact} {b g : Nat}
    (lent : .lend b g ∈ facts) (ok : run m facts = some last) : (g, b) ∈ last.lent := by
  induction facts generalizing m with
  | nil => cases lent
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      rcases List.mem_cons.mp lent with now | later
      · subst now
        exact run_keeps_lent (step_records_lend stepped) ok
      · exact ih later ok

/-- **Write without quiescence.** An admitted run writes a generation only
after every task it was lent to before has been joined. -/
theorem write_waits_for_every_borrower (before after : List Fact) (g b : Nat)
    (lent : Fact.lend b g ∈ before)
    (ok : decideFacts (before ++ .write g :: after) = .admitted) :
    Fact.join b ∈ before := by
  obtain ⟨_, _, last, ran, _, _⟩ := admitted_facts ok
  rw [run_append] at ran
  cases first : run { life := initial (before ++ .write g :: after) } before with
  | none => simp [first] at ran
  | some m =>
    simp only [first, Option.bind_some, run] at ran
    cases written : step m (.write g) with
    | none => simp [written] at ran
    | some next =>
      have whole : m.exclusive g = true := by
        cases held : m.exclusive g with
        | true => rfl
        | false => simp [step, Machine.event, Machine.permits, held] at written
      simp only [Machine.exclusive, Bool.and_eq_true] at whole
      have back := List.all_eq_true.mp whole.1 (g, b) (run_records_lend lent first)
      simp only [ne_eq, not_true_eq_false, false_or, decide_eq_true_eq] at back
      rcases run_terminal_is_joined first back with start | joined
      · simp [initial] at start
      · exact joined

theorem scan_split {s last : Scan} {first second : List Fact}
    (ok : scan s (first ++ second) = .ok last) :
    ∃ next, scan s first = .ok next ∧ scan next second = .ok last := by
  induction first generalizing s with
  | nil => exact ⟨s, rfl, ok⟩
  | cons f rest ih =>
    simp only [List.cons_append, scan] at ok ⊢
    split at ok
    · cases ok
    · exact ih ok

/-- What a scan has recorded, it keeps. -/
theorem scanStep_grows {s next : Scan} {f : Fact} (ok : scanStep s f = .ok next) :
    (∀ t ∈ s.spawned, t ∈ next.spawned) ∧ (∀ t ∈ s.acted, t ∈ next.acted) ∧
      ∀ entry ∈ s.unordered, entry ∈ next.unordered := by
  cases f <;> simp only [scanStep] at ok
  all_goals repeat' split at ok
  all_goals cases ok
  all_goals refine ⟨fun _ h => ?_, fun _ h => ?_, fun _ h => ?_⟩ <;> simp [h]

theorem scan_grows {s last : Scan} {facts : List Fact} (ok : scan s facts = .ok last) :
    (∀ t ∈ s.spawned, t ∈ last.spawned) ∧ (∀ t ∈ s.acted, t ∈ last.acted) ∧
      ∀ entry ∈ s.unordered, entry ∈ last.unordered := by
  induction facts generalizing s with
  | nil => cases ok; exact ⟨fun _ h => h, fun _ h => h, fun _ h => h⟩
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      have one := scanStep_grows stepped
      have more := ih ok
      exact ⟨fun t h => more.1 t (one.1 t h), fun t h => more.2.1 t (one.2.1 t h),
        fun e h => more.2.2 e (one.2.2 e h)⟩

theorem scan_records {s last : Scan} {facts : List Fact} (ok : scan s facts = .ok last) :
    (∀ b, .spawn b ∈ facts → b ∈ last.spawned) ∧
      ∀ b g, .access b g ∈ facts → b ∈ last.acted := by
  induction facts generalizing s with
  | nil => simp
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      have grown := scan_grows ok
      have more := ih ok
      refine ⟨fun b member => ?_, fun b g member => ?_⟩
      · rcases List.mem_cons.mp member with now | later
        · subst now
          simp only [scanStep] at stepped
          cases stepped
          exact grown.1 b (by simp)
        · exact more.1 b later
      · rcases List.mem_cons.mp member with now | later
        · subst now
          simp only [scanStep] at stepped
          split at stepped <;> cases stepped
          exact grown.2.1 b (by simp)
        · exact more.2 b g later

theorem scan_spawned_origin {s last : Scan} {facts : List Fact} {b : Nat}
    (ok : scan s facts = .ok last) (known : b ∈ last.spawned) :
    b ∈ s.spawned ∨ .spawn b ∈ facts := by
  induction facts generalizing s with
  | nil => cases ok; exact .inl known
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      rcases ih ok with here | later
      · cases f <;> simp only [scanStep] at stepped
        all_goals repeat' split at stepped
        all_goals cases stepped
        all_goals first
          | exact .inl here
          | (rcases List.mem_cons.mp here with now | earlier
             · exact .inr (by simp [now])
             · exact .inl earlier)
      · exact .inr (List.mem_cons_of_mem _ later)

theorem scanned_lend {s last : Scan} {b g : Nat} {after : List Fact}
    (ok : scan s (.lend b g :: after) = .ok last) :
    b ∈ s.spawned ∧ b ∉ s.acted ∧ (g, b) ∉ s.unordered := by
  simp only [scan] at ok
  split at ok
  · cases ok
  · rename_i next stepped
    simp only [scanStep] at stepped
    split at stepped
    · cases stepped
    · split at stepped
      · rename_i window
        exact ⟨window.1, window.2.2.1, window.2.2.2⟩
      · cases stepped

/-- **A lend after a write is to a task created after it**, so the creation
orders the write before everything the borrower does. -/
theorem lend_after_write_is_to_a_later_task (before between after : List Fact) (g b : Nat)
    (ok : decideFacts (before ++ .write g :: (between ++ .lend b g :: after)) = .admitted) :
    Fact.spawn b ∉ before ∧ Fact.spawn b ∈ between := by
  obtain ⟨⟨last, scanned⟩, _⟩ := admitted_facts ok
  obtain ⟨s, first, rest⟩ := scan_split scanned
  simp only [scan] at rest
  split at rest
  · cases rest
  · rename_i written stepped
    obtain ⟨late, middle, lend⟩ := scan_split rest
    have window := scanned_lend lend
    have same : written.spawned = s.spawned ∧
        ∀ t ∈ s.spawned, (g, t) ∈ written.unordered := by
      simp only [scanStep] at stepped
      split at stepped <;> cases stepped
      exact ⟨rfl, fun t h => by simp [h]⟩
    have fresh : b ∉ s.spawned := fun known =>
      window.2.2 ((scan_grows middle).2.2 _ (same.2 b known))
    refine ⟨fun early => fresh ((scan_records first).1 b early), ?_⟩
    rcases scan_spawned_origin middle window.1 with old | now
    · exact absurd (same.1 ▸ old) fresh
    · exact now

theorem admitted_read_was_lent {facts : List Fact} {g b : Nat} (borrower : b ≠ 0)
    (ok : decideFacts facts = .admitted) (reads : Fact.access b g ∈ facts) :
    Fact.lend b g ∈ facts := by
  obtain ⟨_, allowed, _⟩ := admitted_facts ok
  have held := List.all_eq_true.mp allowed _ reads
  simp only [decide_eq_true_eq, holders, List.mem_filterMap] at held
  obtain ⟨f, member, holds⟩ := held
  cases f <;> simp only [Option.some.injEq, Prod.mk.injEq, reduceCtorEq] at holds
  · exact absurd holds.2.symm borrower
  · obtain ⟨rfl, rfl⟩ := holds
    exact member

theorem run_keeps_terminal {m last : Machine} {facts : List Fact} {b : Nat}
    (done : b ∈ m.life.terminalTasks) (ok : run m facts = some last) :
    b ∈ last.life.terminalTasks := by
  induction facts generalizing m with
  | nil => cases ok; exact done
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      refine ih ?_ ok
      rcases step_life stepped with same | ⟨e, _, life⟩
      · rw [same]; exact done
      · exact Lifetime.step_preserves_terminal done life

theorem step_join_is_terminal {m next : Machine} {b : Nat}
    (ok : step m (.join b) = some next) : b ∈ next.life.terminalTasks := by
  simp only [step, Machine.event, Machine.permits, ite_true] at ok
  cases stepped : Lifetime.step m.life (.join 0 b) with
  | none => simp [stepped] at ok
  | some life =>
    simp only [stepped, Option.map_some, Option.some.injEq] at ok
    subst ok
    simp only [Lifetime.step] at stepped
    split at stepped
    · cases stepped; simp
    · cases stepped

/-- A joined task reads nothing later. -/
theorem read_after_own_join_is_never_admitted (before between after : List Fact) (b g : Nat) :
    decideFacts (before ++ .join b :: (between ++ .access b g :: after)) ≠ .admitted := by
  intro ok
  obtain ⟨_, _, last, ran, _, _⟩ := admitted_facts ok
  rw [run_append] at ran
  cases first : run { life := initial (before ++ .join b :: (between ++ .access b g :: after)) }
      before with
  | none => simp [first] at ran
  | some m =>
    simp only [first, Option.bind_some, run] at ran
    cases joined : step m (.join b) with
    | none => simp [joined] at ran
    | some done =>
      simp only [joined, Option.bind_some] at ran
      rw [run_append] at ran
      cases middle : run done between with
      | none => simp [middle] at ran
      | some late =>
        have gone := run_keeps_terminal (step_join_is_terminal joined) middle
        simp [middle, run, step, Machine.event, Machine.permits, Lifetime.step,
          Lifetime.State.Active, gone] at ran

/-- **No borrower's read races a write.** In an admitted run, a borrower that
reads a generation before a write of it is joined before that write, and one
that reads it after the write is created after that write. The order between
the two is therefore the root's own, whichever schedule the tasks ran under. -/
theorem every_read_is_ordered_with_every_write (before after : List Fact) (g b : Nat)
    (borrower : b ≠ 0) (ok : decideFacts (before ++ .write g :: after) = .admitted) :
    (Fact.access b g ∈ before → Fact.join b ∈ before) ∧
      (Fact.access b g ∈ after → Fact.spawn b ∉ before ∧ Fact.spawn b ∈ after) := by
  have lent (reads : Fact.access b g ∈ before ++ .write g :: after) :
      Fact.lend b g ∈ before ∨ Fact.lend b g ∈ after := by
    simpa using admitted_read_was_lent borrower ok reads
  refine ⟨fun reads => ?_, fun reads => ?_⟩
  · rcases lent (by simp [reads]) with early | late
    · exact write_waits_for_every_borrower before after g b early ok
    · obtain ⟨x, y, rfl⟩ := List.append_of_mem late
      obtain ⟨⟨last, scanned⟩, _⟩ := admitted_facts ok
      have shape : before ++ .write g :: (x ++ .lend b g :: y) =
          (before ++ .write g :: x) ++ .lend b g :: y := by simp
      rw [shape] at scanned
      obtain ⟨s, first, rest⟩ := scan_split scanned
      exact absurd ((scan_records first).2 b g (by simp [reads])) (scanned_lend rest).2.1
  · rcases lent (by simp [reads]) with early | late
    · have joined := write_waits_for_every_borrower before after g b early ok
      obtain ⟨x, y, rfl⟩ := List.append_of_mem joined
      obtain ⟨z, w, rfl⟩ := List.append_of_mem reads
      have shape : x ++ .join b :: y ++ .write g :: (z ++ .access b g :: w) =
          x ++ .join b :: ((y ++ .write g :: z) ++ .access b g :: w) := by simp
      rw [shape] at ok
      exact absurd ok (read_after_own_join_is_never_admitted x _ w b g)
    · obtain ⟨x, y, rfl⟩ := List.append_of_mem late
      have fresh := lend_after_write_is_to_a_later_task before x y g b ok
      exact ⟨fresh.1, by simp [fresh.2]⟩

/-- Every generation an admitted run creates, it also destroys. -/
theorem admitted_generations_are_destroyed {facts : List Fact} {g : Nat}
    (ok : decideFacts facts = .admitted) (made : Fact.create g ∈ facts) :
    ∃ m, run { life := initial facts } facts = some m ∧ g ∈ m.life.destroyedResources := by
  obtain ⟨_, _, m, ran, _, gone⟩ := admitted_facts ok
  refine ⟨m, ran, ?_⟩
  have entry : (g, 0) ∈ custody facts := by
    simp only [custody, List.mem_filterMap]
    exact ⟨_, made, rfl⟩
  simpa using List.all_eq_true.mp gone (g, 0) entry

/-! ## The finite vocabulary of the decision vectors -/

inductive Symbol where
  | create1 | create2
  | write1 | write2
  | spawn1 | spawn2 | spawn3
  | lend1g1 | lend2g1 | lend3g1 | lend3g2
  | read0g1 | read0g2 | read1g1 | read2g1 | read3g2
  | join1 | join2 | join3
  | return1g1 | return2g1 | return3g1 | return3g2
  | destroy0g1 | destroy0g2 | destroy1g1
  deriving DecidableEq, Repr

def Symbol.fact : Symbol → Fact
  | .create1 => .create 1
  | .create2 => .create 2
  | .write1 => .write 1
  | .write2 => .write 2
  | .spawn1 => .spawn 1
  | .spawn2 => .spawn 2
  | .spawn3 => .spawn 3
  | .lend1g1 => .lend 1 1
  | .lend2g1 => .lend 2 1
  | .lend3g1 => .lend 3 1
  | .lend3g2 => .lend 3 2
  | .read0g1 => .access 0 1
  | .read0g2 => .access 0 2
  | .read1g1 => .access 1 1
  | .read2g1 => .access 2 1
  | .read3g2 => .access 3 2
  | .join1 => .join 1
  | .join2 => .join 2
  | .join3 => .join 3
  | .return1g1 => .giveBack 1 1
  | .return2g1 => .giveBack 2 1
  | .return3g1 => .giveBack 3 1
  | .return3g2 => .giveBack 3 2
  | .destroy0g1 => .destroy 0 1
  | .destroy0g2 => .destroy 0 2
  | .destroy1g1 => .destroy 1 1

def decideSymbols (symbols : List Symbol) : Verdict :=
  decideFacts (symbols.map Symbol.fact)

end QCore.GenerationLiveness
