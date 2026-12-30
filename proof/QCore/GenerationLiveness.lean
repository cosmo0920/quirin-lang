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
spawn..join window with no write since the spawn), then the checker, then that
every created generation was destroyed. It is bound to Rust by `generation_liveness.vectors.json`.

The theorems are about this model for every fact list, not per fixture. That
source text and the emitted C produce these facts is a correspondence kept by
tests; no refinement theorem is claimed. Two Rust-only refusals are outside
the model: identities beyond 32 bits and more holders than read shares.

Rust cuts a generation into authority phases, each its own checker resource,
and ends a lent phase with the checker's `Destroy` before the root writes. The
model keeps one resource and states what that `Destroy` decides
(`Machine.exclusive`): every task the generation was lent to so far is joined
and every read is ordered before. That the two agree is proved in
`QCore.LivenessPhases.admitted_iff_certified`, for the Lean reading of the
phases; the Rust phases are bound to that reading by vectors.

A Buffer moved into a worker (`move`, `workerWrite`, `moveBack`) gets a phase
whose only holder is the worker, and the checker's `TransferCustody` hands it
over. The model has the same transfer on the generation itself. Its flag is
derived: a move is synchronized only as part of its worker's creation, and a
return only when the join is the next fact. The checker ties no access to
custody; the phases do, and `Machine.permits` states what they decide.

A worker's own generation (`workerCreate`) starts in the worker's custody and in
a phase that is the worker's alone. The creation is a write by that worker, so
the checker takes it from a running task only. For these four facts the two
readings are tied by vectors only, not by a proof.
-/
namespace QCore.GenerationLiveness

open QCore.Concurrency

inductive Fact where
  | create (generation : Nat)
  | spawn (child : Nat)
  | lend (borrower generation : Nat)
  | access (task generation : Nat)
  | write (generation : Nat)
  /-- The root moves the generation into `child` as part of creating it. -/
  | move (child generation : Nat)
  /-- A child starts a generation of its own and sets its payload. -/
  | workerCreate (task generation : Nat)
  /-- A child replaces the payload. -/
  | workerWrite (task generation : Nat)
  /-- `child` completes with the generation as its result. -/
  | moveBack (child generation : Nat)
  | join (child : Nat)
  | giveBack (borrower generation : Nat)
  | destroy (task generation : Nat)
  deriving DecidableEq, Repr

/-- The generation a fact uses. `create` starts one and is not a use. -/
def Fact.uses : Fact → Option Nat
  | .lend _ g | .access _ g | .giveBack _ g | .destroy _ g | .write g
  | .move _ g | .workerWrite _ g | .moveBack _ g => some g
  | .create _ | .workerCreate _ _ | .spawn _ | .join _ => none

/-- The fact starts the generation `g`. -/
def Fact.starts (g : Nat) : Fact → Prop
  | .create g' | .workerCreate _ g' => g' = g
  | _ => False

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
  | .workerCreate t g =>
      if g ∈ s.created then .error .reusedGeneration
      else .ok { s with created := g :: s.created, acted := t :: s.acted,
                        unordered := s.spawned.map (fun t => (g, t)) ++ s.unordered }
  | .write g =>
      if g ∉ s.created then .error .uncreatedGeneration
      else .ok { s with unordered := s.spawned.map (fun t => (g, t)) ++ s.unordered }
  | .move _ g => if g ∉ s.created then .error .uncreatedGeneration else .ok s
  | .workerWrite t g =>
      if g ∉ s.created then .error .uncreatedGeneration
      else .ok { s with acted := t :: s.acted,
                        unordered := s.spawned.map (fun t => (g, t)) ++ s.unordered }
  | .moveBack _ g =>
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

/-- Who holds a share of which generation beside its custodian: each borrower,
of what it was lent. The custodian's own share goes where custody goes, so it is
not listed; `Machine.permits` ties it to custody. -/
def holders (facts : List Fact) : List (Nat × Nat) :=
  facts.filterMap fun
    | .lend b g => some (g, b)
    | _ => none

/-- A generation's first custodian is the task that creates it. -/
def custody (facts : List Fact) : List (Nat × Nat) :=
  facts.filterMap fun
    | .create g => some (g, 0)
    | .workerCreate t g => some (g, t)
    | _ => none

def initial (facts : List Fact) : Lifetime.State :=
  { permissionHolders := holders facts, custody := custody facts }

structure Machine where
  life : Lifetime.State
  readers : List (Nat × Nat) := [] -- generation, task
  lent : List (Nat × Nat) := [] -- generation, borrower, so far
  /-- The child whose creation the last facts state. -/
  creating : Option Nat := none
  /-- The child that has completed with a generation and is not joined yet. -/
  returning : Option Nat := none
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

/-- `task` is the generation's custodian. -/
def Machine.keeps (m : Machine) (task generation : Nat) : Bool :=
  decide ((generation, task) ∈ m.life.custody)

/-- What the phases decide and the lifetime checker does not. It ties no access
to custody; the phases do, because a worker's phase has the worker as its only
holder. A payload that came back is the root's only after the join, so the
return and the join are one step: no fact may stand between them. -/
def Machine.permits (m : Machine) (f : Fact) : Bool :=
  (match m.returning with | none => true | some c => decide (f = .join c)) &&
    match f with
    | .write g => m.keeps 0 g && m.exclusive g
    | .lend _ g | .giveBack _ g => m.keeps 0 g
    | .access t g => m.keeps t g || decide (t ≠ 0 ∧ (g, t) ∈ m.lent)
    | .workerWrite t g => decide (t ≠ 0) && m.keeps t g
    | .workerCreate t _ => decide (t ≠ 0)
    | .move _ g => m.exclusive g
    | .moveBack c _ => decide (c ≠ 0)
    | _ => true

def Machine.event (m : Machine) : Fact → Option Lifetime.Event
  | .create _ => none
  | .spawn c => some (.spawn 0 c)
  | .join c => some (.join 0 c)
  | .lend _ g | .giveBack _ g => some (.access 0 g)
  | .access t g | .workerCreate t g | .workerWrite t g => some (.access t g)
  | .write g => some (.access 0 g)
  | .move c g => some (.transfer 0 c g (decide (m.creating = some c)))
  | .moveBack c g => some (.transfer c 0 g true)
  | .destroy t g => some (.destroy t g (m.ordered t g))

/-- The accesses an ordering question still has to ask about. A move is
permitted only when all of the generation's are ordered before it, and it
orders them before its worker. -/
def Machine.read (m : Machine) : Fact → List (Nat × Nat)
  | .lend _ g | .giveBack _ g => (g, 0) :: m.readers
  | .access t g | .workerCreate t g | .workerWrite t g => (g, t) :: m.readers
  | .move _ g => m.readers.filter fun r => decide (r.1 ≠ g)
  | _ => m.readers

def Machine.lend (m : Machine) : Fact → List (Nat × Nat)
  | .lend b g => (g, b) :: m.lent
  | _ => m.lent

def Machine.create (m : Machine) : Fact → Option Nat
  | .spawn c => some c
  | .move _ _ => m.creating
  | _ => none

def Fact.returns : Fact → Option Nat
  | .moveBack c _ => some c
  | _ => none

def Machine.next (m : Machine) (f : Fact) (life : Lifetime.State) : Machine :=
  { life, readers := m.read f, lent := m.lend f, creating := m.create f, returning := f.returns }

def step (m : Machine) (f : Fact) : Option Machine :=
  if m.permits f = true then
    match m.event f with
    | none => some (m.next f m.life)
    | some e => (Lifetime.step m.life e).map (m.next f)
  else none

def run (m : Machine) : List Fact → Option Machine
  | [] => some m
  | f :: rest => (step m f).bind fun next => run next rest

/-- Every read is by the root, which creates every generation, or by a task that
was lent or moved it, or created it, somewhere in the list. The checker's shares are fixed for
the whole list; when a share may be used is `Machine.permits`. -/
def authorized (facts : List Fact) : Bool :=
  facts.all fun
    | .access t g => decide (t = 0 ∨ (g, t) ∈ holders facts ∨ .move t g ∈ facts ∨ .workerCreate t g ∈ facts)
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

/-- A taken fact is permitted, and its event, if it has one, is the checker's. -/
theorem step_shape {m next : Machine} {f : Fact} (ok : step m f = some next) :
    m.permits f = true ∧ ∃ life, next = m.next f life ∧
      ((m.event f = none ∧ life = m.life) ∨
        ∃ e, m.event f = some e ∧ Lifetime.step m.life e = some life) := by
  unfold step at ok
  split at ok
  · rename_i allowed
    refine ⟨allowed, ?_⟩
    split at ok
    · rename_i event
      cases ok
      exact ⟨m.life, rfl, .inl ⟨event, rfl⟩⟩
    · rename_i e event
      cases stepped : Lifetime.step m.life e with
      | none => simp [stepped] at ok
      | some life =>
        simp only [stepped, Option.map_some, Option.some.injEq] at ok
        exact ⟨life, ok.symm, .inr ⟨e, event, stepped⟩⟩
  · cases ok

theorem step_life {m next : Machine} {f : Fact} (ok : step m f = some next) :
    next.life = m.life ∨ ∃ e, m.event f = some e ∧ Lifetime.step m.life e = some next.life := by
  obtain ⟨_, life, rfl, ⟨_, rfl⟩ | taken⟩ := step_shape ok
  · exact .inl rfl
  · exact .inr taken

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
  obtain ⟨_, life, rfl, ⟨event, _⟩ | ⟨e, event, stepped⟩⟩ := step_shape ok
  · cases event
  · cases event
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

theorem scanStep_creates {s next : Scan} {f : Fact} {g : Nat} (ok : scanStep s f = .ok next) :
    (g ∈ next.created ↔ g ∈ s.created ∨ f.starts g) ∧ (f.starts g → g ∉ s.created) := by
  cases f <;> simp only [scanStep] at ok
  all_goals repeat' split at ok
  all_goals cases ok
  all_goals simp only [Fact.starts, List.mem_cons, or_false, false_implies, and_true]
  all_goals grind

/-- An identity that exists is not created again, by any task. -/
theorem scan_started_stays {s last : Scan} {facts : List Fact} {g : Nat}
    (known : g ∈ s.created) (ok : scan s facts = .ok last) : ∀ f ∈ facts, ¬ f.starts g := by
  induction facts generalizing s with
  | nil => simp
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      have made := scanStep_creates (g := g) stepped
      intro f' member
      rcases List.mem_cons.mp member with rfl | later
      · exact fun starts => made.2 starts known
      · exact ih (made.1.mpr (.inl known)) ok f' later

theorem scan_created_stays {s last : Scan} {facts : List Fact} {g : Nat}
    (known : g ∈ s.created) (ok : scan s facts = .ok last) : .create g ∉ facts :=
  fun member => scan_started_stays known ok _ member rfl

theorem scan_created_origin {s last : Scan} {facts : List Fact} {g : Nat}
    (ok : scan s facts = .ok last) (known : g ∈ last.created) :
    g ∈ s.created ∨ ∃ f ∈ facts, f.starts g := by
  induction facts generalizing s with
  | nil => cases ok; exact .inl known
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      rcases ih ok with here | ⟨f', later, starts⟩
      · rcases (scanStep_creates stepped).1.mp here with old | now
        · exact .inl old
        · exact .inr ⟨f, by simp, now⟩
      · exact .inr ⟨f', by simp [later], starts⟩

theorem scan_records_creation {s last : Scan} {facts : List Fact} {g : Nat}
    (ok : scan s facts = .ok last) (made : .create g ∈ facts) : g ∈ last.created := by
  induction facts generalizing s with
  | nil => cases made
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      rcases List.mem_cons.mp made with rfl | later
      · have kept : ∀ {s : Scan} {facts}, scan s facts = .ok last → g ∈ s.created →
            g ∈ last.created := by
          intro s facts
          induction facts generalizing s with
          | nil => intro ok known; cases ok; exact known
          | cons f rest ih =>
            intro ok known
            simp only [scan] at ok
            split at ok
            · cases ok
            · rename_i next stepped
              exact ih ok ((scanStep_creates stepped).1.mpr (.inl known))
        exact kept ok ((scanStep_creates stepped).1.mpr (.inr rfl))
      · exact ih ok later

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

/-- Not by two tasks either: no fact starts an identity that another started. -/
theorem an_identity_has_one_creator (before between after : List Fact) (g : Nat)
    {first second : Fact} (one : first.starts g) (two : second.starts g) :
    decideFacts (before ++ first :: (between ++ second :: after)) ≠ .admitted := by
  intro ok
  obtain ⟨⟨s, scanned⟩, _⟩ := admitted_facts ok
  obtain ⟨mid, rest⟩ := scan_append_ok scanned
  simp only [scan] at rest
  split at rest
  · cases rest
  · rename_i next stepped
    exact scan_started_stays ((scanStep_creates stepped).1.mpr (.inr one)) rest second
      (by simp) two

/-- The same fact with its generation named by `key`. -/
def Fact.rekey (key : Nat → Nat) : Fact → Fact
  | .create g => .create (key g)
  | .workerCreate t g => .workerCreate t (key g)
  | .spawn c => .spawn c
  | .lend b g => .lend b (key g)
  | .access t g => .access t (key g)
  | .join c => .join c
  | .write g => .write (key g)
  | .move c g => .move c (key g)
  | .workerWrite t g => .workerWrite t (key g)
  | .moveBack c g => .moveBack c (key g)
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
        obtain ⟨_, life, _, ⟨event, _⟩ | ⟨e, event, stepped⟩⟩ := step_shape destroyed
        · cases event
        · cases event
          exact (Lifetime.accepted_destruction_requires_quiescence stepped).1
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
  obtain ⟨_, life, rfl, _⟩ := step_shape ok
  simp [Machine.next, Machine.lend]

theorem step_keeps_lent {m next : Machine} {f : Fact} {entry : Nat × Nat}
    (known : entry ∈ m.lent) (ok : step m f = some next) : entry ∈ next.lent := by
  obtain ⟨_, life, rfl, _⟩ := step_shape ok
  cases f <;> simp [Machine.next, Machine.lend, known]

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
      have whole := (step_shape written).1
      simp only [Machine.permits, Machine.exclusive, Bool.and_eq_true] at whole
      have back := List.all_eq_true.mp whole.2.2.1 (g, b) (run_records_lend lent first)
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

/-- The payload is set by a write or by the creation, whoever makes it. -/
def Fact.writes (g : Nat) : Fact → Prop
  | .write g' | .workerWrite _ g' | .create g' | .workerCreate _ g' => g' = g
  | _ => False

/-- The task that makes a write. -/
def Fact.writer : Fact → Nat
  | .workerWrite t _ | .workerCreate t _ => t
  | _ => 0

/-- **A lend after a write is to a task created after it**, so the creation
orders the write before everything the borrower does. The write may be the
root's or a worker's, and the one that starts the generation counts. -/
theorem lend_after_write_is_to_a_later_task (before between after : List Fact) (g b : Nat)
    {w : Fact} (writes : w.writes g)
    (ok : decideFacts (before ++ w :: (between ++ .lend b g :: after)) = .admitted) :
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
      cases w <;> simp only [Fact.writes] at writes
      all_goals subst writes
      all_goals simp only [scanStep] at stepped
      all_goals split at stepped <;> cases stepped
      all_goals exact ⟨rfl, fun t h => by simp [h]⟩
    have fresh : b ∉ s.spawned := fun known =>
      window.2.2 ((scan_grows middle).2.2 _ (same.2 b known))
    refine ⟨fun early => fresh ((scan_records first).1 b early), ?_⟩
    rcases scan_spawned_origin middle window.1 with old | now
    · exact absurd (same.1 ▸ old) fresh
    · exact now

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
  obtain ⟨_, life, rfl, ⟨event, _⟩ | ⟨e, event, stepped⟩⟩ := step_shape ok
  · cases event
  · cases event
    simp only [Lifetime.step] at stepped
    split at stepped
    · cases stepped; simp [Machine.next]
    · cases stepped

/-- A joined task reads and writes nothing later. -/
theorem joined_task_acts_no_more {m : Machine} {b g : Nat}
    (done : b ∈ m.life.terminalTasks) :
    step m (.access b g) = none ∧ step m (.workerWrite b g) = none := by
  constructor <;>
    simp [step, Machine.event, Lifetime.step, Lifetime.State.Active, done]

/-! ## Custody

What a run knows of the generations it moved, read from the facts so far. -/

structure Kept (all past : List Fact) (m : Machine) : Prop where
  /-- A generation has one custodian. -/
  single : ∀ g a b, (g, a) ∈ m.life.custody → (g, b) ∈ m.life.custody → a = b
  /-- A worker that has custody was moved the generation or is its creator. -/
  origin : ∀ g c, (g, c) ∈ m.life.custody → c ≠ 0 → .move c g ∈ past ∨ .workerCreate c g ∈ all
  /-- While a worker has custody, no borrower is left. -/
  whole : ∀ g c, (g, c) ∈ m.life.custody → c ≠ 0 → ∀ b, (g, b) ∈ m.lent →
    b ∈ m.life.terminalTasks
  /-- A worker keeps what it was moved until it returns it, destroys it or ends. -/
  moved : ∀ g c, .move c g ∈ past → c ∈ m.life.terminalTasks ∨ (g, c) ∈ m.life.custody ∨
    m.returning = some c ∨ g ∈ m.life.destroyedResources
  /-- So does a worker with a generation of its own. -/
  made : ∀ g c, c ≠ 0 → .workerCreate c g ∈ all → c ∈ m.life.terminalTasks ∨
    (g, c) ∈ m.life.custody ∨ m.returning = some c ∨ g ∈ m.life.destroyedResources
  lentPast : ∀ g b, (g, b) ∈ m.lent → .lend b g ∈ past
  lentNow : ∀ g b, .lend b g ∈ past → (g, b) ∈ m.lent
  child : ∀ g c, .move c g ∈ past → c ≠ 0
  root : 0 ∈ m.life.knownTasks ∧ 0 ∉ m.life.terminalTasks ∧ m.creating ≠ some 0 ∧
    ∀ parent, (0, parent) ∉ m.life.parents

/-- One creation, so one first custodian. -/
theorem scan_custody_is_single {s last : Scan} {facts : List Fact} {g a b : Nat}
    (ok : scan s facts = .ok last) (one : (g, a) ∈ custody facts) (two : (g, b) ∈ custody facts) :
    a = b := by
  induction facts generalizing s with
  | nil => simp [custody] at one
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      have never : f.starts g → ∀ t, (g, t) ∉ custody rest := by
        intro starts t member
        have stays := scan_started_stays ((scanStep_creates stepped).1.mpr (.inr starts)) ok
        simp only [custody, List.mem_filterMap] at member
        obtain ⟨f', here, holds⟩ := member
        have := stays f' here
        cases f' <;> simp [Fact.starts] at holds this
        all_goals grind
      have split' : ∀ t, (g, t) ∈ custody (f :: rest) →
          (g, t) ∈ custody [f] ∨ (g, t) ∈ custody rest := by
        intro t member
        have shape : custody (f :: rest) = custody [f] ++ custody rest := by
          rw [custody, ← List.singleton_append, List.filterMap_append]; rfl
        simpa [shape] using member
      have starts : ∀ t, (g, t) ∈ custody [f] → f.starts g := by
        intro t member
        cases f <;> simp [custody, Fact.starts] at member ⊢
        all_goals grind
      rcases split' a one with ha | ha <;> rcases split' b two with hb | hb
      · clear never split' starts stepped ih ok
        cases f <;> simp [custody] at ha hb
        all_goals grind
      · exact absurd hb (never (starts a ha) b)
      · exact absurd ha (never (starts b hb) a)
      · exact ih ok ha hb

theorem kept_start {facts : List Fact} {last : Scan} (scanned : scan {} facts = .ok last) :
    Kept facts [] { life := initial facts } := by
  have maker : ∀ g t, (g, t) ∈ custody facts → t ≠ 0 → .workerCreate t g ∈ facts := by
    intro g t member worker
    simp only [custody, List.mem_filterMap] at member
    obtain ⟨f, here, holds⟩ := member
    cases f <;> simp at holds
    · exact absurd holds.2.symm worker
    · obtain ⟨rfl, rfl⟩ := holds; exact here
  constructor <;> (try dsimp only [initial])
  · intro g a b ha hb; exact scan_custody_is_single scanned ha hb
  · intro g c h ne; exact .inr (maker g c h ne)
  · simp
  · simp
  · intro g c _ member
    refine .inr (.inl ?_)
    simp only [custody, List.mem_filterMap]
    exact ⟨_, member, rfl⟩
  all_goals simp

theorem kept_step {all past : List Fact} {m next : Machine} {f : Fact} (kept : Kept all past m)
    (ok : step m f = some next) : Kept all (past ++ [f]) next := by
  obtain ⟨allowed, life, rfl, taken⟩ := step_shape ok
  obtain ⟨single, origin, whole, moved, made, lentPast, lentNow, child, zero⟩ := kept
  have waits : ∀ c, m.returning = some c → f = .join c := by
    intro c h
    simp only [Machine.permits, Bool.and_eq_true, h, decide_eq_true_eq] at allowed
    exact allowed.1
  simp only [Machine.permits, Bool.and_eq_true] at allowed
  replace allowed := allowed.2
  cases f <;> simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and, false_or,
    exists_eq_left', true_and, or_false, exists_false] at taken
  case create g =>
    subst taken
    constructor <;> (try dsimp only [Machine.next, Machine.lend, Machine.create,
      Fact.returns]) <;> grind
  all_goals simp only [Lifetime.step] at taken
  all_goals split at taken
  all_goals first | contradiction | skip
  all_goals cases Option.some.inj taken
  all_goals simp only [Machine.keeps, Machine.exclusive, Bool.and_eq_true, List.all_eq_true,
    decide_eq_true_eq] at allowed
  all_goals constructor <;> simp only [Machine.next, Machine.lend, Machine.create, Fact.returns,
    List.mem_append, List.mem_cons, List.mem_filter, decide_eq_true_eq]
  all_goals grind

theorem kept_run {all past facts : List Fact} {m last : Machine} (kept : Kept all past m)
    (ok : run m facts = some last) : Kept all (past ++ facts) last := by
  induction facts generalizing past m with
  | nil => cases ok; simpa using kept
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      simpa using ih (kept_step kept stepped) ok

theorem step_keeps_known {m next : Machine} {f : Fact} {b : Nat} (known : b ∈ m.life.knownTasks)
    (ok : step m f = some next) : b ∈ next.life.knownTasks := by
  rcases step_life ok with same | ⟨e, _, life⟩
  · rw [same]; exact known
  · cases e <;> simp only [Lifetime.step] at life
    all_goals split at life
    all_goals first
      | contradiction
      | (rw [← Option.some.inj life]; simp [known])

theorem run_knows_spawned {m last : Machine} {facts : List Fact} {b : Nat}
    (ok : run m facts = some last) :
    (b ∈ m.life.knownTasks ∨ .spawn b ∈ facts → b ∈ last.life.knownTasks) ∧
      (b ∈ m.life.knownTasks → .spawn b ∉ facts) := by
  induction facts generalizing m with
  | nil => cases ok; simp
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      obtain ⟨knows, never⟩ := ih ok
      have here : f = .spawn b → b ∉ m.life.knownTasks ∧ b ∈ next.life.knownTasks := by
        rintro rfl
        obtain ⟨_, life, rfl, ⟨event, _⟩ | ⟨e, event, taken⟩⟩ := step_shape stepped
        · cases event
        · cases event
          simp only [Lifetime.step] at taken
          split at taken
          · rename_i h
            cases taken
            exact ⟨h.2, by simp [Machine.next]⟩
          · cases taken
      constructor
      · rintro (known | member)
        · exact knows (.inl (step_keeps_known known stepped))
        · rcases List.mem_cons.mp member with now | later
          · exact knows (.inl (here now.symm).2)
          · exact knows (.inr later)
      · intro known member
        rcases List.mem_cons.mp member with now | later
        · exact (here now.symm).1 known
        · exact never (step_keeps_known known stepped) later

/-- A move is part of its worker's creation: nothing but other moves of the same
creation stands between the two. -/
theorem run_moves_at_creation {m last : Machine} {facts : List Fact} {b g : Nat}
    (ok : run m facts = some last) (moves : .move b g ∈ facts) :
    m.creating = some b ∨ .spawn b ∈ facts := by
  induction facts generalizing m with
  | nil => cases moves
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      obtain ⟨_, life, rfl, taken⟩ := step_shape stepped
      rcases List.mem_cons.mp moves with now | later
      · subst now
        rcases taken with ⟨event, _⟩ | ⟨e, event, taken⟩
        · cases event
        · cases event
          simp only [Lifetime.step] at taken
          split at taken
          · rename_i h; exact .inl (by simpa using h.2.2.2.2)
          · cases taken
      · rcases ih ok later with h | h
        · cases f <;> simp only [Machine.next, Machine.create, reduceCtorEq,
            Option.some.injEq] at h
          · exact .inr (by simp [h])
          · exact .inl h
        · exact .inr (List.mem_cons_of_mem _ h)

/-- What an admitted run knows where it is cut. -/
theorem admitted_cut {before after : List Fact} {f : Fact}
    (ok : decideFacts (before ++ f :: after) = .admitted) :
    ∃ m next last, run { life := initial (before ++ f :: after) } before = some m ∧
      Kept (before ++ f :: after) before m ∧ step m f = some next ∧ run next after = some last := by
  obtain ⟨⟨_, scanned⟩, _, last, ran, _, _⟩ := admitted_facts ok
  rw [run_append] at ran
  cases first : run { life := initial (before ++ f :: after) } before with
  | none => simp [first] at ran
  | some m =>
    simp only [first, Option.bind_some, run] at ran
    cases stepped : step m f with
    | none => simp [stepped] at ran
    | some next =>
      simp only [stepped, Option.bind_some] at ran
      exact ⟨m, next, last, rfl, by simpa using kept_run (kept_start scanned) first, stepped, ran⟩

theorem terminal_was_joined {before facts : List Fact} {m : Machine} {b : Nat}
    (first : run { life := initial facts } before = some m) (done : b ∈ m.life.terminalTasks) :
    Fact.join b ∈ before :=
  (run_terminal_is_joined first done).resolve_left (by simp [initial])

/-- What a fact uses was started before it, and is not started again. -/
theorem used_was_started {before after : List Fact} {f : Fact} {g : Nat} (used : f.uses = some g)
    (ok : decideFacts (before ++ f :: after) = .admitted) :
    (∃ start ∈ before, start.starts g) ∧ ∀ later ∈ f :: after, ¬ later.starts g := by
  obtain ⟨⟨last, scanned⟩, _⟩ := admitted_facts ok
  obtain ⟨s, first, rest⟩ := scan_split scanned
  have known : g ∈ s.created := by
    simp only [scan] at rest
    split at rest
    · cases rest
    · rename_i next stepped
      cases f <;> simp only [Fact.uses, Option.some.injEq, reduceCtorEq] at used
      all_goals subst used
      all_goals simp only [scanStep] at stepped
      all_goals split at stepped
      all_goals first | contradiction | (rename_i h; simpa using h)
  exact ⟨(scan_created_origin first known).resolve_left (by simp), scan_started_stays known rest⟩

/-- A worker's own generation in use was created by it before. -/
theorem made_before {before after : List Fact} {f : Fact} {c g : Nat} (used : f.uses = some g)
    (ok : decideFacts (before ++ f :: after) = .admitted)
    (made : Fact.workerCreate c g ∈ before ++ f :: after) : Fact.workerCreate c g ∈ before := by
  rcases List.mem_append.mp made with here | later
  · exact here
  · exact absurd rfl ((used_was_started used ok).2 _ later)

/-- A joined task reads and writes nothing later. -/
theorem act_after_own_join_is_never_admitted (before between after : List Fact) (b g : Nat)
    {act : Fact} (acts : act = .access b g ∨ act = .workerWrite b g) :
    decideFacts (before ++ .join b :: (between ++ act :: after)) ≠ .admitted := by
  intro ok
  obtain ⟨m, done, last, _, _, joined, ran⟩ := admitted_cut ok
  rw [run_append] at ran
  cases middle : run done between with
  | none => simp [middle] at ran
  | some late =>
    have gone := run_keeps_terminal (step_join_is_terminal joined) middle
    rcases acts with rfl | rfl <;>
      simp [middle, run, joined_task_acts_no_more gone] at ran

theorem read_after_own_join_is_never_admitted (before between after : List Fact) (b g : Nat) :
    decideFacts (before ++ .join b :: (between ++ .access b g :: after)) ≠ .admitted :=
  act_after_own_join_is_never_admitted before between after b g (.inl rfl)

/-- **A move waits for every borrower**: nothing is moved while it is lent. -/
theorem move_waits_for_every_borrower (before after : List Fact) (c g b : Nat)
    (lent : Fact.lend b g ∈ before)
    (ok : decideFacts (before ++ .move c g :: after) = .admitted) : Fact.join b ∈ before := by
  obtain ⟨m, _, _, first, kept, stepped, _⟩ := admitted_cut ok
  have allowed := (step_shape stepped).1
  simp only [Machine.permits, Machine.exclusive, Bool.and_eq_true] at allowed
  have back := List.all_eq_true.mp allowed.2.1 (g, b) (kept.lentNow g b lent)
  simp only [ne_eq, not_true_eq_false, false_or, decide_eq_true_eq] at back
  exact terminal_was_joined first back

/-- A task other than the root reads only what it was lent, moved or created
before. -/
theorem admitted_read_was_given (before after : List Fact) (g b : Nat) (worker : b ≠ 0)
    (ok : decideFacts (before ++ .access b g :: after) = .admitted) :
    Fact.lend b g ∈ before ∨ Fact.move b g ∈ before ∨ Fact.workerCreate b g ∈ before := by
  obtain ⟨m, _, _, _, kept, stepped, _⟩ := admitted_cut ok
  have allowed := (step_shape stepped).1
  simp only [Machine.permits, Machine.keeps, Bool.and_eq_true, Bool.or_eq_true,
    decide_eq_true_eq] at allowed
  rcases allowed.2 with held | lent
  · exact .inr ((kept.origin g b held worker).imp id (made_before rfl ok))
  · exact .inl (kept.lentPast g b lent.2)

/-- **A worker writes only what it was moved or created.** A loan does not
authorize it. -/
theorem worker_write_needs_custody (before after : List Fact) (c g : Nat)
    (ok : decideFacts (before ++ .workerWrite c g :: after) = .admitted) :
    Fact.move c g ∈ before ∨ Fact.workerCreate c g ∈ before := by
  obtain ⟨m, _, _, _, kept, stepped, _⟩ := admitted_cut ok
  have allowed := (step_shape stepped).1
  simp only [Machine.permits, Machine.keeps, Bool.and_eq_true, decide_eq_true_eq] at allowed
  exact (kept.origin g c allowed.2.2 allowed.2.1).imp id (made_before rfl ok)

/-- What only the root does with a generation. -/
def Fact.creatorUses (g : Nat) : Fact → Prop
  | .access t g' => t = 0 ∧ g' = g
  | .write g' | .lend _ g' | .giveBack _ g' | .move _ g' => g' = g
  | .destroy t g' => t = 0 ∧ g' = g
  | _ => False

/-- A worker keeps custody until it hands the generation back or destroys it. -/
private theorem run_keeps_custody {m last : Machine} {all past facts : List Fact} {c g : Nat}
    (kept : Kept all past m) (worker : c ≠ 0) (ok : run m facts = some last)
    (held : (g, c) ∈ m.life.custody) :
    (g, c) ∈ last.life.custody ∨ g ∈ last.life.destroyedResources ∨ .moveBack c g ∈ facts := by
  induction facts generalizing m past with
  | nil => cases ok; exact .inl held
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      have now : (g, c) ∈ next.life.custody ∨ g ∈ next.life.destroyedResources ∨
          f = .moveBack c g := by
        obtain ⟨_, life, rfl, taken⟩ := step_shape stepped
        have single := kept.single
        clear ih stepped ok
        cases f <;> simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and,
          false_or, exists_eq_left', true_and, or_false, exists_false] at taken
        case create => subst taken; exact .inl held
        all_goals simp only [Lifetime.step] at taken
        all_goals split at taken
        all_goals first | contradiction | skip
        all_goals cases Option.some.inj taken
        all_goals simp only [Machine.next, List.mem_cons, List.mem_filter, decide_eq_true_eq]
        all_goals grind
      rcases now with h | h | h
      · rcases ih (kept_step kept stepped) ok h with h | h | h
        · exact .inl h
        · exact .inr (.inl h)
        · exact .inr (.inr (List.mem_cons_of_mem _ h))
      · exact .inr (.inl (run_keeps_destroyed h ok))
      · exact .inr (.inr (by simp [h]))

/-- A returned generation is taken at the join and nowhere else. -/
private theorem run_return_is_joined {m last : Machine} {facts : List Fact} {c : Nat}
    (ok : run m facts = some last) (waits : m.returning = some c) (done : last.returning ≠ some c) :
    .join c ∈ facts := by
  cases facts with
  | nil => cases ok; exact absurd waits done
  | cons f rest =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      have allowed := (step_shape stepped).1
      simp only [Machine.permits, waits, Bool.and_eq_true, decide_eq_true_eq] at allowed
      simp [allowed.1]

/-- Custody moves only by a use. -/
private theorem run_unused_custody {m last : Machine} {facts : List Fact} {c g : Nat}
    (unused : ∀ f ∈ facts, f.uses ≠ some g) (ok : run m facts = some last)
    (held : (g, c) ∈ m.life.custody) : (g, c) ∈ last.life.custody := by
  induction facts generalizing m with
  | nil => cases ok; exact held
  | cons f rest ih =>
    simp only [run] at ok
    cases stepped : step m f with
    | none => simp [stepped] at ok
    | some next =>
      rw [stepped] at ok
      refine ih (fun f' member => unused f' (by simp [member])) ok ?_
      have other := unused f (by simp)
      rcases step_life stepped with same | ⟨e, event, taken⟩
      · rw [same]; exact held
      · cases f <;> simp only [Machine.event, reduceCtorEq, Option.some.injEq] at event
        all_goals subst event
        all_goals simp only [Lifetime.step] at taken
        all_goals split at taken
        all_goals first | contradiction | skip
        all_goals rw [← Option.some.inj taken]
        all_goals simp only [Fact.uses, ne_eq, Option.some.injEq] at other
        all_goals grind

/-- While a worker has custody the creator uses nothing: its next use comes after
that worker's return and join. -/
private theorem creator_waits {next last : Machine} {all past between after : List Fact}
    {c g : Nat} {use : Fact} (creator : use.creatorUses g) (kept' : Kept all past next)
    (worker : c ≠ 0) (held : (g, c) ∈ next.life.custody)
    (ran : run next (between ++ use :: after) = some last) :
    Fact.moveBack c g ∈ between ∧ Fact.join c ∈ between := by
  rw [run_append] at ran
  cases middle : run next between with
  | none => simp [middle] at ran
  | some late =>
    simp only [middle, Option.bind_some, run] at ran
    cases used : step late use with
    | none => simp [used] at ran
    | some final =>
      have late' := kept_run kept' middle
      -- The creator's use needs its own custody of a live generation.
      have needs : (g, 0) ∈ late.life.custody ∧ g ∉ late.life.destroyedResources ∧
          late.returning = none := by
        obtain ⟨allowed, life, _, taken⟩ := step_shape used
        have free : ∀ d, late.returning = some d → use = .join d := by
          intro d h
          simp only [Machine.permits, Bool.and_eq_true, h, decide_eq_true_eq] at allowed
          exact allowed.1
        have none' : late.returning = none := by
          cases h : late.returning with
          | none => rfl
          | some d => have := free d h; subst this; exact creator.elim
        replace allowed := (Bool.and_eq_true _ _ ▸ allowed).2
        cases use <;> simp only [Fact.creatorUses] at creator
        all_goals simp only [Machine.keeps, Bool.and_eq_true, Bool.or_eq_true,
          decide_eq_true_eq] at allowed
        all_goals simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and, false_or,
          exists_eq_left', Lifetime.step] at taken
        all_goals split at taken
        all_goals first | contradiction | skip
        all_goals rename_i h
        all_goals simp only [Lifetime.State.Live] at h
        all_goals refine ⟨?_, ?_, none'⟩ <;> grind
      have back : .moveBack c g ∈ between := by
        rcases run_keeps_custody kept' worker middle held with h | h | h
        · exact absurd (late'.single g c 0 h needs.1) worker
        · exact absurd h needs.2.1
        · exact h
      refine ⟨back, ?_⟩
      obtain ⟨x, y, rfl⟩ := List.append_of_mem back
      rw [run_append] at middle
      cases early : run next x with
      | none => simp [early] at middle
      | some m₁ =>
        simp only [early, Option.bind_some, run] at middle
        cases returned : step m₁ (.moveBack c g) with
        | none => simp [returned] at middle
        | some m₂ =>
          simp only [returned, Option.bind_some] at middle
          obtain ⟨_, life, rfl, _⟩ := step_shape returned
          have := run_return_is_joined (c := c) middle rfl (by simp [needs.2.2])
          simp [this]

/-- **The creator has nothing after a move until the join.** If the creator uses
a generation it has moved into a worker - reads, writes, lends, moves or
destroys it - that worker returned it before, and was joined. -/
theorem creator_use_after_move_waits_for_the_return (before between after : List Fact)
    (c g : Nat) {use : Fact} (creator : use.creatorUses g)
    (ok : decideFacts (before ++ .move c g :: (between ++ use :: after)) = .admitted) :
    Fact.moveBack c g ∈ between ∧ Fact.join c ∈ between := by
  obtain ⟨m, next, last, _, kept, moved, ran⟩ := admitted_cut ok
  have kept' := kept_step kept moved
  have held : (g, c) ∈ next.life.custody := by
    obtain ⟨_, life, rfl, ⟨event, _⟩ | ⟨e, event, taken⟩⟩ := step_shape moved
    · cases event
    · cases event
      simp only [Lifetime.step] at taken
      split at taken
      · cases taken; simp [Machine.next]
      · cases taken
  exact creator_waits creator kept' (kept'.child g c (by simp)) held ran

/-- **The creator never has a worker's own generation before the join.** If the
root uses a generation that a worker created - reads, writes, lends, moves or
destroys it - that worker returned it before, and was joined. No premise says
how identities are chosen: the root may guess one. -/
theorem creator_use_of_a_workers_generation_waits_for_the_return
    (before between after : List Fact) (c g : Nat) {use : Fact} (creator : use.creatorUses g)
    (ok : decideFacts (before ++ .workerCreate c g :: (between ++ use :: after)) = .admitted) :
    Fact.moveBack c g ∈ between ∧ Fact.join c ∈ between := by
  obtain ⟨m, next, last, first, kept, made, ran⟩ := admitted_cut ok
  have worker : c ≠ 0 := by
    have allowed := (step_shape made).1
    simp only [Machine.permits, Bool.and_eq_true, decide_eq_true_eq] at allowed
    exact allowed.2
  have start : (g, c) ∈ custody (before ++ .workerCreate c g :: (between ++ use :: after)) := by
    simp only [custody, List.mem_filterMap]
    exact ⟨.workerCreate c g, by simp, rfl⟩
  obtain ⟨⟨_, scanned⟩, _⟩ := admitted_facts ok
  -- Nothing used the generation before it was created.
  have unused : ∀ f ∈ before, f.uses ≠ some g := by
    intro f member used
    obtain ⟨x, y, rfl⟩ := List.append_of_mem member
    have shape : x ++ f :: y ++ .workerCreate c g :: (between ++ use :: after) =
        x ++ f :: (y ++ .workerCreate c g :: (between ++ use :: after)) := by simp
    rw [shape] at ok
    exact (used_was_started used ok).2 (.workerCreate c g) (by simp) rfl
  have held : (g, c) ∈ m.life.custody := run_unused_custody unused first start
  have still : (g, c) ∈ next.life.custody := by
    obtain ⟨_, life, rfl, ⟨event, _⟩ | ⟨e, event, taken⟩⟩ := step_shape made
    · cases event
    · cases event
      simp only [Lifetime.step] at taken
      split at taken
      · cases taken; exact held
      · cases taken
  exact creator_waits creator (kept_step kept made) worker still ran

/-! ## Reads and writes are ordered -/

/-- **No worker's access races a write.** In an admitted run, take any write of a
generation, by the root or by the worker that has it, its creation included, and any worker other
than the writer. If that worker reads or writes the generation before the write,
it is joined before the write; if it does so after, it is created after. The
order is therefore the root's own, whichever schedule the tasks ran under. The
root's own accesses are `creator_use_after_move_waits_for_the_return`'s. -/
theorem every_access_is_ordered_with_every_write (before after : List Fact) (g b : Nat)
    {w act : Fact} (acts : act = .access b g ∨ act = .workerWrite b g) (writes : w.writes g) (worker : b ≠ 0) (other : b ≠ w.writer)
    (ok : decideFacts (before ++ w :: after) = .admitted) :
    (act ∈ before → Fact.join b ∈ before) ∧
      (act ∈ after → Fact.spawn b ∉ before ∧ Fact.spawn b ∈ after) := by
  have given_before (x y : List Fact) (ok : decideFacts (x ++ act :: y) = .admitted) :
      Fact.lend b g ∈ x ∨ Fact.move b g ∈ x ∨ Fact.workerCreate b g ∈ x := by
    rcases acts with rfl | rfl
    · exact admitted_read_was_given x y g b worker ok
    · exact .inr (worker_write_needs_custody x y b g ok)
  -- A write that starts the generation comes before every other fact about it.
  have first_of : w.starts g → ¬ (Fact.lend b g ∈ before ∨ Fact.move b g ∈ before ∨
      Fact.workerCreate b g ∈ before) := by
    intro starts given'
    have hit : ∃ f ∈ before, f.uses = some g ∨ f.starts g := by
      rcases given' with h | h | h
      · exact ⟨_, h, .inl rfl⟩
      · exact ⟨_, h, .inl rfl⟩
      · exact ⟨_, h, .inr rfl⟩
    obtain ⟨f, member, fact⟩ := hit
    obtain ⟨x, y, rfl⟩ := List.append_of_mem member
    have shape : x ++ f :: y ++ w :: after = x ++ f :: (y ++ w :: after) := by simp
    rw [shape] at ok
    rcases fact with used | started
    · exact (used_was_started used ok).2 w (by simp) starts
    · exact an_identity_has_one_creator x y after g started starts ok
  have once : ¬ w.starts g → ∀ f ∈ after, ¬ f.starts g := by
    intro not_start f member
    have used : w.uses = some g := by
      cases w <;> simp only [Fact.writes] at writes <;>
        first | exact absurd writes not_start | simp [Fact.uses, writes]
    exact (used_was_started used ok).2 f (by simp [member])
  obtain ⟨m, next, last, first, kept, stepped, ran⟩ := admitted_cut ok
  obtain ⟨allowed, life, same, taken⟩ := step_shape stepped
  have live : ¬ w.starts g → g ∉ m.life.destroyedResources := fun not_start dead => by
    have used : w.uses = some g := by
      cases w <;> simp only [Fact.writes] at writes <;>
        first | exact absurd writes not_start | simp [Fact.uses, writes]
    simp [dead_generation_use_is_refused dead used] at stepped
  -- Whoever was given the generation before the write is joined.
  have back : Fact.lend b g ∈ before ∨ Fact.move b g ∈ before ∨ Fact.workerCreate b g ∈ before →
      b ∈ m.life.terminalTasks := by
    intro given'
    have not_start : ¬ w.starts g := fun starts => first_of starts given'
    replace live := live not_start
    have free : ∀ d, m.returning = some d → w = .join d := by
      intro d h
      simp only [Machine.permits, Bool.and_eq_true, h, decide_eq_true_eq] at allowed
      exact allowed.1
    have none' : ∀ d, m.returning ≠ some d := by
      intro d h; have := free d h; subst this; exact writes.elim
    obtain ⟨single, origin, whole, moved, made, _, lentNow, _, _⟩ := kept
    replace made := fun h => made g b worker (List.mem_append_left _ h)
    clear ran same taken first ok first_of once given_before
    cases w <;> simp only [Fact.writes] at writes
    all_goals subst writes
    all_goals first | exact absurd rfl not_start | skip
    all_goals simp only [Fact.writer] at other
    all_goals simp only [Machine.permits, Machine.keeps, Machine.exclusive, Bool.and_eq_true,
      decide_eq_true_eq, List.all_eq_true] at allowed
    all_goals grind
  refine ⟨fun reads => ?_, fun reads => ?_⟩
  · obtain ⟨x, y, rfl⟩ := List.append_of_mem reads
    have shape : x ++ act :: y ++ w :: after = x ++ act :: (y ++ w :: after) := by
      simp
    have given' := given_before x (y ++ w :: after) (shape ▸ ok)
    exact terminal_was_joined first (back (by
      rcases given' with h | h | h
      · exact .inl (by simp [h])
      · exact .inr (.inl (by simp [h]))
      · exact .inr (.inr (by simp [h]))))
  · obtain ⟨x, y, rfl⟩ := List.append_of_mem reads
    have shape : before ++ w :: (x ++ act :: y) =
        (before ++ w :: x) ++ act :: y := by simp
    have given' := given_before (before ++ w :: x) y (shape ▸ ok)
    have open' : b ∉ m.life.terminalTasks := by
      intro done
      obtain ⟨p, q, eq⟩ := List.append_of_mem (terminal_was_joined first done)
      have shape' : before ++ w :: (x ++ act :: y) =
          p ++ .join b :: ((q ++ w :: x) ++ act :: y) := by simp [eq]
      rw [shape'] at ok
      exact act_after_own_join_is_never_admitted p _ y b g acts ok
    have early := fun h => open' (back h)
    have later : Fact.lend b g ∈ x ∨ Fact.move b g ∈ x := by
      have made : Fact.workerCreate b g ∈ w :: x → False := by
        intro member
        rcases List.mem_cons.mp member with now | later
        · subst now; exact other rfl
        · by_cases starts : w.starts g
          · obtain ⟨p, q, rfl⟩ := List.append_of_mem later
            exact an_identity_has_one_creator before p (q ++ act :: y) g starts
              (second := .workerCreate b g) rfl (by simpa using ok)
          · exact once starts (.workerCreate b g) (by simp [later]) rfl
      have none' : ∀ f : Fact, f = .lend b g ∨ f = .move b g → f ≠ w := by
        rintro f h rfl
        rcases h with rfl | rfl <;> exact writes
      simp only [List.mem_append, List.mem_cons] at given' made
      grind
    rcases later with lent | moves
    · obtain ⟨x', y', rfl⟩ := List.append_of_mem lent
      have fresh := lend_after_write_is_to_a_later_task before x' (y' ++ act :: y) g b
        writes (by simpa using ok)
      exact ⟨fresh.1, by simp [fresh.2]⟩
    · have idle : next.creating = none := by
        rw [same]
        cases w <;> simp only [Fact.writes] at writes <;> rfl
      have spawned := (run_moves_at_creation (b := b) (g := g) ran (by simp [moves])).resolve_left
        (by simp [idle])
      refine ⟨fun old => ?_, spawned⟩
      have known := step_keeps_known ((run_knows_spawned first).1 (.inr old)) stepped
      exact (run_knows_spawned ran).2 known spawned

/-- The same for the root's writes and the borrowers' reads. -/
theorem every_read_is_ordered_with_every_write (before after : List Fact) (g b : Nat)
    (borrower : b ≠ 0) (ok : decideFacts (before ++ .write g :: after) = .admitted) :
    (Fact.access b g ∈ before → Fact.join b ∈ before) ∧
      (Fact.access b g ∈ after → Fact.spawn b ∉ before ∧ Fact.spawn b ∈ after) :=
  every_access_is_ordered_with_every_write before after g b (w := .write g) (.inl rfl) rfl
    borrower borrower ok

/-- Every generation a worker of an admitted run creates is destroyed too. -/
theorem admitted_worker_generations_are_destroyed {facts : List Fact} {c g : Nat}
    (ok : decideFacts facts = .admitted) (made : Fact.workerCreate c g ∈ facts) :
    ∃ m, run { life := initial facts } facts = some m ∧ g ∈ m.life.destroyedResources := by
  obtain ⟨_, _, m, ran, _, gone⟩ := admitted_facts ok
  refine ⟨m, ran, ?_⟩
  have entry : (g, c) ∈ custody facts := by
    simp only [custody, List.mem_filterMap]
    exact ⟨_, made, rfl⟩
  simpa using List.all_eq_true.mp gone (g, c) entry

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
  | create1g1 | create2g1 | create2g2 | create3g2
  | write1 | write2
  | spawn1 | spawn2 | spawn3
  | lend1g1 | lend2g1 | lend3g1 | lend3g2
  | write1g1 | write2g1 | write2g2 | write3g2
  | move1g1 | move2g1 | move3g2
  | back1g1 | back2g1 | back2g2
  | read0g1 | read0g2 | read1g1 | read2g1 | read2g2 | read3g2
  | join1 | join2 | join3
  | return1g1 | return2g1 | return3g1 | return3g2
  | destroy0g1 | destroy0g2 | destroy1g1 | destroy2g1 | destroy2g2 | destroy3g2
  deriving DecidableEq, Repr

def Symbol.fact : Symbol → Fact
  | .create1 => .create 1
  | .create2 => .create 2
  | .create1g1 => .workerCreate 1 1
  | .create2g1 => .workerCreate 2 1
  | .create2g2 => .workerCreate 2 2
  | .create3g2 => .workerCreate 3 2
  | .write2g2 => .workerWrite 2 2
  | .back2g2 => .moveBack 2 2
  | .read2g2 => .access 2 2
  | .destroy2g2 => .destroy 2 2
  | .write1 => .write 1
  | .write2 => .write 2
  | .write1g1 => .workerWrite 1 1
  | .write2g1 => .workerWrite 2 1
  | .write3g2 => .workerWrite 3 2
  | .move1g1 => .move 1 1
  | .move2g1 => .move 2 1
  | .move3g2 => .move 3 2
  | .back1g1 => .moveBack 1 1
  | .back2g1 => .moveBack 2 1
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
  | .destroy2g1 => .destroy 2 1
  | .destroy3g2 => .destroy 3 2

def decideSymbols (symbols : List Symbol) : Verdict :=
  decideFacts (symbols.map Symbol.fact)

/-! ## Typed scalar payloads (card CONF-LIFETIME-SOURCE-SHAPES, slice 4) -/

/-- Every scalar payload type admitted in `own<Buffer<T>>` and
`borrow<Buffer<T>>`: `i32` plus the §G02t fixed-width scalar types (`bool`,
signed/unsigned fixed-width integers, pointer-width integers, and IEEE 754
`f32`/`f64`). Each is an immutable copy scalar that carries no custody and no
generation identity. -/
inductive PayloadType where
  | bool
  | i8 | i16 | i32 | i64 | isize
  | u8 | u16 | u32 | u64 | usize
  | f32 | f64
  deriving DecidableEq, Repr

/-- The byte extent of one payload value for a target with pointer width
`ptrBytes` (4 on 32-bit targets, 8 on 64-bit targets). -/
def PayloadType.extent (ptrBytes : Nat) : PayloadType → Nat
  | .bool | .i8 | .u8 => 1
  | .i16 | .u16 => 2
  | .i32 | .u32 | .f32 => 4
  | .i64 | .u64 | .f64 => 8
  | .isize | .usize => ptrBytes

/-- Every admitted scalar payload type has a strictly positive byte extent on
any target with a positive pointer width (in particular 4-byte and 8-byte
targets). -/
theorem PayloadType.extent_pos (ty : PayloadType) {ptrBytes : Nat} (h : 0 < ptrBytes) :
    0 < ty.extent ptrBytes := by
  cases ty <;> simp [PayloadType.extent, h]

/-- Surface types of `qcore_core::task_execution::ScalarType`, mirrored for the
generation-liveness shape filter (`worker_paths`). -/
inductive SurfaceType where
  | unit
  | scalar (ty : PayloadType)
  | ownedBuffer (ty : PayloadType)
  | readLoan (ty : PayloadType)
  | writeLease (ty : PayloadType)
  | record
  | stackLocal
  | stackBorrow
  | rawPointer
  deriving DecidableEq, Repr

/-- Whether `worker_paths` admits `ty` as a worker parameter type. -/
def SurfaceType.admittedParam : SurfaceType → Bool
  | .unit | .scalar _ | .ownedBuffer _ | .readLoan _ => true
  | .writeLease _ | .record | .stackLocal | .stackBorrow | .rawPointer => false

/-- Whether `worker_paths` admits `ty` as a worker result type. -/
def SurfaceType.admittedResult : SurfaceType → Bool
  | .unit | .scalar _ | .ownedBuffer _ => true
  | .readLoan _ | .writeLease _ | .record | .stackLocal | .stackBorrow | .rawPointer => false

theorem ownedBuffer_admitted_for_all_payloads (ty : PayloadType) :
    (SurfaceType.ownedBuffer ty).admittedParam = true ∧
      (SurfaceType.ownedBuffer ty).admittedResult = true :=
  ⟨rfl, rfl⟩

theorem readLoan_admitted_only_as_param (ty : PayloadType) :
    (SurfaceType.readLoan ty).admittedParam = true ∧
      (SurfaceType.readLoan ty).admittedResult = false :=
  ⟨rfl, rfl⟩

theorem writeLease_refused_for_all_payloads (ty : PayloadType) :
    (SurfaceType.writeLease ty).admittedParam = false ∧
      (SurfaceType.writeLease ty).admittedResult = false :=
  ⟨rfl, rfl⟩

theorem non_scalar_surface_shapes_refused :
    SurfaceType.record.admittedParam = false ∧
      SurfaceType.record.admittedResult = false ∧
      SurfaceType.stackLocal.admittedParam = false ∧
      SurfaceType.stackLocal.admittedResult = false ∧
      SurfaceType.stackBorrow.admittedParam = false ∧
      SurfaceType.stackBorrow.admittedResult = false ∧
      SurfaceType.rawPointer.admittedParam = false ∧
      SurfaceType.rawPointer.admittedResult = false :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- A generation-liveness fact whose creations carry their `PayloadType`.
Because scalar payloads carry no custody and every whole-Buffer access covers
the full positive extent `[0, extent)`, payload erasure is sound and exact. -/
inductive TypedFact where
  | create (ty : PayloadType) (generation : Nat)
  | workerCreate (ty : PayloadType) (task generation : Nat)
  | plain (fact : Fact)
  deriving DecidableEq, Repr

/-- Erase the scalar payload type of a typed fact, yielding the underlying
lifetime/authority/custody fact. -/
def TypedFact.erase : TypedFact → Fact
  | .create _ g => .create g
  | .workerCreate _ t g => .workerCreate t g
  | .plain f => f

/-- Retype every creation in a typed fact by `f`. -/
def TypedFact.retype (f : PayloadType → PayloadType) : TypedFact → TypedFact
  | .create ty g => .create (f ty) g
  | .workerCreate ty t g => .workerCreate (f ty) t g
  | .plain fact => .plain fact

theorem TypedFact.erase_retype (f : PayloadType → PayloadType) (tf : TypedFact) :
    (tf.retype f).erase = tf.erase := by
  cases tf <;> rfl

/-- Decide a typed-payload fact list by erasing its scalar payload types and
running `decideFacts`. -/
def decideTypedFacts (facts : List TypedFact) : Verdict :=
  decideFacts (facts.map TypedFact.erase)

/-- **Payload-type invariance.** Changing the scalar payload type of any
creation in a typed fact list leaves its liveness verdict unchanged. -/
theorem typed_retype_preserves_verdict (f : PayloadType → PayloadType) (facts : List TypedFact) :
    decideTypedFacts (facts.map (TypedFact.retype f)) = decideTypedFacts facts := by
  unfold decideTypedFacts
  rw [List.map_map]
  have h : (TypedFact.erase ∘ TypedFact.retype f) = TypedFact.erase := by
    funext tf
    exact TypedFact.erase_retype f tf
  rw [h]

/-- **Typed access after destroy.** No admitted typed run uses a generation
after destroying it, regardless of payload type. -/
theorem typed_use_after_destroy_is_never_admitted (before between after : List TypedFact)
    (t g : Nat) {use : TypedFact} (used : use.erase.uses = some g) :
    decideTypedFacts (before ++ .plain (.destroy t g) :: (between ++ use :: after)) ≠ .admitted := by
  unfold decideTypedFacts
  simp only [List.map_append, List.map_cons, TypedFact.erase]
  exact use_after_destroy_is_never_admitted (before.map TypedFact.erase)
    (between.map TypedFact.erase) (after.map TypedFact.erase) t g used

/-- **Typed destroy waits for every borrower.** An admitted typed run destroys
a generation only after every borrower it was lent to has been joined. -/
theorem typed_destroy_waits_for_every_borrower (before after : List TypedFact) (g b : Nat)
    (borrower : b ≠ 0)
    (lent : TypedFact.plain (.lend b g) ∈ before ++ .plain (.destroy 0 g) :: after)
    (ok : decideTypedFacts (before ++ .plain (.destroy 0 g) :: after) = .admitted) :
    Fact.join b ∈ before.map TypedFact.erase := by
  unfold decideTypedFacts at ok
  simp only [List.map_append, List.map_cons, TypedFact.erase] at ok
  have lent' :
      Fact.lend b g ∈ before.map TypedFact.erase ++ .destroy 0 g :: after.map TypedFact.erase := by
    have h := List.mem_map_of_mem (f := TypedFact.erase) lent
    simpa [List.map_append, List.map_cons, TypedFact.erase] using h
  exact destroy_waits_for_every_borrower (before.map TypedFact.erase)
    (after.map TypedFact.erase) g b borrower lent' ok

/-- **Typed creator use of a worker's generation waits for the return.** -/
theorem typed_creator_use_of_a_workers_generation_waits_for_the_return
    (before between after : List TypedFact) (ty : PayloadType) (c g : Nat) {use : TypedFact}
    (creator : use.erase.creatorUses g)
    (ok : decideTypedFacts (before ++ .workerCreate ty c g :: (between ++ use :: after)) = .admitted) :
    Fact.moveBack c g ∈ between.map TypedFact.erase ∧ Fact.join c ∈ between.map TypedFact.erase := by
  unfold decideTypedFacts at ok
  simp only [List.map_append, List.map_cons, TypedFact.erase] at ok
  exact creator_use_of_a_workers_generation_waits_for_the_return (before.map TypedFact.erase)
    (between.map TypedFact.erase) (after.map TypedFact.erase) c g creator ok

/-- **Every typed generation an admitted run creates is destroyed.** -/
theorem typed_admitted_generations_are_destroyed {facts : List TypedFact} {ty : PayloadType} {g : Nat}
    (ok : decideTypedFacts facts = .admitted) (made : TypedFact.create ty g ∈ facts) :
    ∃ m, run { life := initial (facts.map TypedFact.erase) } (facts.map TypedFact.erase) = some m ∧
      g ∈ m.life.destroyedResources := by
  have made' : Fact.create g ∈ facts.map TypedFact.erase := by
    have h := List.mem_map_of_mem (f := TypedFact.erase) made
    simpa [TypedFact.erase] using h
  exact admitted_generations_are_destroyed ok made'

/-- **Every worker-created typed generation in an admitted run is destroyed.** -/
theorem typed_admitted_worker_generations_are_destroyed {facts : List TypedFact}
    {ty : PayloadType} {c g : Nat}
    (ok : decideTypedFacts facts = .admitted) (made : TypedFact.workerCreate ty c g ∈ facts) :
    ∃ m, run { life := initial (facts.map TypedFact.erase) } (facts.map TypedFact.erase) = some m ∧
      g ∈ m.life.destroyedResources := by
  have made' : Fact.workerCreate c g ∈ facts.map TypedFact.erase := by
    have h := List.mem_map_of_mem (f := TypedFact.erase) made
    simpa [TypedFact.erase] using h
  exact admitted_worker_generations_are_destroyed ok made'

/-! ## Error-carrying Buffers and scalar value computations (card CONF-LIFETIME-SOURCE-SHAPES, slice 5) -/

/-- The channel by which a worker hands an owned `Buffer` back to the root at
its join: either a normal `Buffer` return or a typed error carrying an owned
`Buffer` (`ERROR_BUFFER`, `Raise { payload: Some(Move(_)) }` +
`TakeErrorPayload`). -/
inductive ReturnChannel where
  | value
  | errorPayload
  deriving DecidableEq, Repr

/-- Flip between a normal `Buffer` return and an error-carrying `Buffer`
return. -/
def ReturnChannel.flip : ReturnChannel → ReturnChannel
  | .value => .errorPayload
  | .errorPayload => .value

/-- A generation-liveness step carrying its worker-return channel and
pure/branching scalar value computation steps (`Compute` / `TryCompute`).
Scalar value computations touch neither Buffer custody nor generation identity,
so they erase to no liveness fact, while both worker-return channels erase to
`Fact.moveBack`. -/
inductive ShapeFact where
  | plain (fact : Fact)
  | returnBuffer (channel : ReturnChannel) (child generation : Nat)
  | compute (task : Nat) (succeeded : Bool)
  deriving DecidableEq, Repr

/-- Lower a `ShapeFact` list into the core `Fact` alphabet. -/
def ShapeFact.lower : List ShapeFact → List Fact
  | [] => []
  | .plain f :: rest => f :: ShapeFact.lower rest
  | .returnBuffer _ c g :: rest => .moveBack c g :: ShapeFact.lower rest
  | .compute _ _ :: rest => ShapeFact.lower rest

theorem ShapeFact.lower_append (xs ys : List ShapeFact) :
    ShapeFact.lower (xs ++ ys) = ShapeFact.lower xs ++ ShapeFact.lower ys := by
  induction xs with
  | nil => rfl
  | cons x rest ih =>
    cases x <;> simp [ShapeFact.lower, ih]

/-- Flip every `returnBuffer` channel in a `ShapeFact`. -/
def ShapeFact.flipChannel : ShapeFact → ShapeFact
  | .plain f => .plain f
  | .returnBuffer ch c g => .returnBuffer ch.flip c g
  | .compute t ok => .compute t ok

theorem ShapeFact.lower_flipChannel (facts : List ShapeFact) :
    ShapeFact.lower (facts.map ShapeFact.flipChannel) = ShapeFact.lower facts := by
  induction facts with
  | nil => rfl
  | cons f rest ih =>
    cases f <;> simp [ShapeFact.flipChannel, ShapeFact.lower, ih]

/-- Decide a `ShapeFact` list by lowering to `Fact` and running `decideFacts`. -/
def decideShapeFacts (facts : List ShapeFact) : Verdict :=
  decideFacts (ShapeFact.lower facts)

/-- **Scalar computation invariance.** Inserting a pure or fallible scalar
computation (`Compute` / `TryCompute`) anywhere in a path leaves its liveness
verdict unchanged. -/
theorem compute_preserves_verdict (before after : List ShapeFact) (task : Nat) (succeeded : Bool) :
    decideShapeFacts (before ++ .compute task succeeded :: after) =
      decideShapeFacts (before ++ after) := by
  unfold decideShapeFacts
  simp [ShapeFact.lower_append, ShapeFact.lower]

/-- **Return-channel invariance.** Returning an owned `Buffer` via a typed
error payload (`ERROR_BUFFER`) has the exact same liveness verdict as returning
it on the normal value channel. -/
theorem channel_invariance (facts : List ShapeFact) :
    decideShapeFacts (facts.map ShapeFact.flipChannel) = decideShapeFacts facts := by
  unfold decideShapeFacts
  rw [ShapeFact.lower_flipChannel]

/-- **Error-payload use after destroy.** No admitted run uses a generation
after destroying it, even when scalar computations or error-payload returns
occur around it. -/
theorem shape_use_after_destroy_is_never_admitted (before between after : List ShapeFact)
    (t g : Nat) {use : Fact} (used : use.uses = some g) :
    decideShapeFacts (before ++ .plain (.destroy t g) :: (between ++ .plain use :: after)) ≠
      .admitted := by
  unfold decideShapeFacts
  simp only [ShapeFact.lower_append, ShapeFact.lower]
  exact use_after_destroy_is_never_admitted (ShapeFact.lower before)
    (ShapeFact.lower between) (ShapeFact.lower after) t g used

/-- **Creator use after move waits for the return and join (either channel).**
Whether the worker returns the moved Buffer normally or inside a typed error
payload, any later creator use in an admitted run comes after both the worker's
return and its join. -/
theorem shape_creator_use_after_move_waits_for_return_and_join
    (before between after : List ShapeFact) (c g : Nat) {use : Fact}
    (creator : use.creatorUses g)
    (ok : decideShapeFacts
      (before ++ .plain (.move c g) :: (between ++ .plain use :: after)) = .admitted) :
    Fact.moveBack c g ∈ ShapeFact.lower between ∧ Fact.join c ∈ ShapeFact.lower between := by
  unfold decideShapeFacts at ok
  simp only [ShapeFact.lower_append, ShapeFact.lower] at ok
  exact creator_use_after_move_waits_for_the_return (ShapeFact.lower before)
    (ShapeFact.lower between) (ShapeFact.lower after) c g creator ok

/-- **Creator use of a worker-created generation waits for the return and join
(either channel).** -/
theorem shape_creator_use_of_worker_generation_waits_for_return_and_join
    (before between after : List ShapeFact) (c g : Nat) {use : Fact}
    (creator : use.creatorUses g)
    (ok : decideShapeFacts
      (before ++ .plain (.workerCreate c g) :: (between ++ .plain use :: after)) = .admitted) :
    Fact.moveBack c g ∈ ShapeFact.lower between ∧ Fact.join c ∈ ShapeFact.lower between := by
  unfold decideShapeFacts at ok
  simp only [ShapeFact.lower_append, ShapeFact.lower] at ok
  exact creator_use_of_a_workers_generation_waits_for_the_return (ShapeFact.lower before)
    (ShapeFact.lower between) (ShapeFact.lower after) c g creator ok

theorem ShapeFact.plain_mem_lower {facts : List ShapeFact} {f : Fact}
    (h : ShapeFact.plain f ∈ facts) : f ∈ ShapeFact.lower facts := by
  induction facts with
  | nil => cases h
  | cons x rest ih =>
    rcases List.mem_cons.mp h with rfl | later
    · simp [ShapeFact.lower]
    · cases x <;> simp [ShapeFact.lower, ih later]

/-- **Every generation in an admitted shape run is destroyed**, whether
returned normally or via an error payload (an unextracted or dropped-without-
destroy error payload is refused as `UndestroyedGeneration`). -/
theorem shape_admitted_generations_are_destroyed {facts : List ShapeFact} {g : Nat}
    (ok : decideShapeFacts facts = .admitted) (made : ShapeFact.plain (.create g) ∈ facts) :
    ∃ m, run { life := initial (ShapeFact.lower facts) } (ShapeFact.lower facts) = some m ∧
      g ∈ m.life.destroyedResources :=
  admitted_generations_are_destroyed ok (ShapeFact.plain_mem_lower made)

/-- **Observation boundary for `ErrorWithBuffer`.** Mirrors `facts_of_trace`
and `facts_of_rendered_trace`: a worker (`task ≠ 0`) completing with an error
carrying a Buffer maps to `Fact.moveBack`, whereas the root (`task = 0`)
completing with an error carrying a Buffer or a normal Buffer, or any failed
join, is refused (`none`). -/
inductive ObservedCompletion where
  | scalar (task : Nat)
  | buffer (task generation : Nat)
  | errorWithBuffer (task generation : Nat)
  | joinFailed (child : Nat)
  deriving DecidableEq, Repr

/-- Map one observed completion to `some (some fact)`, `some none` (skipped
scalar), or `none` (refused outside the shape). -/
def classifyCompletion : ObservedCompletion → Option (Option Fact)
  | .scalar _ => some none
  | .buffer task g => if task = 0 then none else some (some (.moveBack task g))
  | .errorWithBuffer task g => if task = 0 then none else some (some (.moveBack task g))
  | .joinFailed _ => none

theorem worker_error_with_buffer_maps_to_moveBack {task g : Nat} (worker : task ≠ 0) :
    classifyCompletion (.errorWithBuffer task g) = some (some (.moveBack task g)) := by
  simp [classifyCompletion, worker]

theorem root_error_with_buffer_is_refused (g : Nat) :
    classifyCompletion (.errorWithBuffer 0 g) = none :=
  rfl

theorem root_buffer_return_is_refused (g : Nat) :
    classifyCompletion (.buffer 0 g) = none :=
  rfl

theorem join_failed_is_refused (child : Nat) :
    classifyCompletion (.joinFailed child) = none :=
  rfl

end QCore.GenerationLiveness
