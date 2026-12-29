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

import QCore.LivenessMonitor

/-! Cards LIVENESS-SOURCE-TRACE-FRAGMENT and LIVENESS-PHASES-CUSTODY-PROOF:
the authority phases of `qcore_core::generation_liveness::lower_facts`, and
the proof that they pass the unedited checker model for every fact list,
including moved Buffers (`move`, `workerWrite`, `moveBack`) and worker-created
Buffers (`workerCreate`).

The Rust checker never sees a generation. It sees *phases*: a write after a
lend, a lend after a write, a move into a worker, or a root use after a worker
returns a Buffer ends the generation's current phase with the checker's own
`Destroy` and opens another, because the checker's shares are fixed for a whole
program. `QCore.GenerationLiveness` keeps one resource per generation instead
and states what such a `Destroy` and custody transfer decide.

`program` is the phase lowering, event for event. `state` is what
`QCore.Concurrency.check` is given for it: the lifetime events, whether each
access is authorized by the fixed shares, and whether two accesses conflict.
`admitted_program_is_certified` proves, for every fact list, that a list
`decideFacts` admits passes that check, and `admitted_iff_certified` that,
inside the structural windows, no other list does. -/

namespace QCore.LivenessPhases

open QCore.Concurrency QCore.GenerationLiveness QCore.LivenessMonitor

/-! ## The lowering -/

structure Phase where
  id : Nat
  written : Bool := false
  lent : Bool := false
  returned : Bool := false
  deriving DecidableEq, Repr

structure Phases where
  /-- Each generation's current phase. -/
  current : Nat → Phase
  /-- Task, generation: the phase that task was lent. -/
  reader : Nat → Nat → Option Nat
  /-- The last identity given to a phase after a generation's first. -/
  last : Nat
  /-- The child whose creation the last facts state. -/
  creating : Option Nat := none

def Phases.put (p : Phases) (g : Nat) (phase : Phase) : Phases :=
  { p with current := fun g' => if g' = g then phase else p.current g' }

def Phases.serve (p : Phases) (t g i : Nat) : Phases :=
  { p with reader := fun t' g' => if t' = t ∧ g' = g then some i else p.reader t' g' }

/-- End the current phase and open the next as `phase`. -/
def Phases.advance (p : Phases) (g : Nat) (written lent : Bool) : Phases :=
  { p.put g ⟨p.last + 1, written, lent, false⟩ with last := p.last + 1 }

/-- One event of the lowered program. A resource is a phase. -/
inductive Move where
  | access (task phase : Nat) (write : Bool)
  | transfer (sender to phase : Nat) (sync : Bool)
  | spawn (child : Nat)
  | join (child : Nat)
  | destroy (task phase : Nat)
  deriving DecidableEq, Repr

/-- The next phases, the events of one fact, and the shares it adds.
`next` is the following fact in the list (used to derive the synchronization
flag of `moveBack`, which holds iff the next fact is `join c`). -/
def Phases.step (p : Phases) (f : Fact) (next : Option Fact := none) :
    Phases × List Move × List (Nat × Nat) :=
  let p0 : Phases :=
    { p with creating := match f with
        | .spawn c => some c
        | .move c _ => if p.creating = some c then some c else none
        | _ => none }
  match f with
  | .create g => (p0.put g ⟨g, false, false, false⟩, [], [(g, 0)])
  | .workerCreate t g =>
      if t = 0 then
        ({ p0 with last := p0.last + 1 }, [.access 0 (p0.last + 1) true], [])
      else
        ({ p0.put g ⟨p0.last + 1, false, false, false⟩ with last := p0.last + 1 },
          [.access t (p0.last + 1) true], [(p0.last + 1, t)])
  | .spawn c => (p0, [.spawn c], [])
  | .join c => (p0, [.join c], [])
  | .write g =>
      if (p0.current g).returned || (p0.current g).lent then
        (p0.advance g true false,
          [.destroy 0 (p0.current g).id, .access 0 (p0.last + 1) true], [(p0.last + 1, 0)])
      else
        (p0.put g { p0.current g with written := true }, [.access 0 (p0.current g).id true], [])
  | .workerWrite t g =>
      if t = 0 then
        ({ p0 with last := p0.last + 1 }, [.access 0 (p0.last + 1) true], [])
      else
        (p0, [.access t ((p0.reader t g).getD (p0.current g).id) true], [])
  | .move c g =>
      (p0.advance g false false,
        [.destroy 0 (p0.current g).id,
          .transfer 0 c (p0.last + 1) (decide (p.creating = some c))],
        [(p0.last + 1, c)])
  | .moveBack c g =>
      (p0.put g { p0.current g with returned := true },
        [.transfer c 0 (p0.current g).id (decide (next = some (.join c)))], [])
  | .lend b g =>
      if (p0.current g).returned || (p0.current g).written then
        ((p0.advance g false true).serve b g (p0.last + 1),
          [.destroy 0 (p0.current g).id, .access 0 (p0.last + 1) false],
          [(p0.last + 1, 0), (p0.last + 1, b)])
      else
        ((p0.put g { p0.current g with lent := true }).serve b g (p0.current g).id,
          [.access 0 (p0.current g).id false], [((p0.current g).id, b)])
  | .giveBack _ g =>
      if (p0.current g).returned then
        (p0.advance g false false,
          [.destroy 0 (p0.current g).id, .access 0 (p0.last + 1) false], [(p0.last + 1, 0)])
      else
        (p0, [.access 0 (p0.current g).id false], [])
  | .access t g =>
      if t = 0 then
        if (p0.current g).returned then
          (p0.advance g false false,
            [.destroy 0 (p0.current g).id, .access 0 (p0.last + 1) false], [(p0.last + 1, 0)])
        else
          (p0, [.access 0 (p0.current g).id false], [])
      else
        (p0, [.access t ((p0.reader t g).getD (p0.current g).id) false], [])
  | .destroy t g => (p0, [.destroy t (p0.current g).id], [])

def Phases.lower (p : Phases) : List Fact → List Move × List (Nat × Nat)
  | [] => ([], [])
  | f :: rest =>
      let res := p.step f rest.head?
      (res.2.1 ++ (res.1.lower rest).1,
        res.2.2 ++ (res.1.lower rest).2)

/-- Phase identities after a generation's first start above every root generation. -/
def ceiling : List Fact → Nat
  | [] => 0
  | .create g :: rest => max g (ceiling rest)
  | _ :: rest => ceiling rest

def Phases.start (last : Nat) : Phases :=
  ⟨fun g => ⟨g, false, false, false⟩, fun _ _ => none, last, none⟩

/-- The lowered program: its events, and which task holds a share of which phase. -/
structure Program where
  moves : List Move
  shares : List (Nat × Nat)
  deriving DecidableEq, Repr

def program (facts : List Fact) : Program :=
  ⟨((Phases.start (ceiling facts)).lower facts).1, ((Phases.start (ceiling facts)).lower facts).2⟩

/-! ## What the checker is given -/

/-- What the checker's clocks know of the events so far, for this event shape:
the only edges are the root's creations and joins. -/
structure Replay where
  joined : List Nat := []
  /-- Phase, task, and whether it wrote. -/
  seen : List (Nat × Nat × Bool) := []

def Replay.next (r : Replay) : Move → Replay
  | .access t i w => { r with seen := (i, t, w) :: r.seen }
  | .join c => { r with joined := c :: r.joined }
  | _ => r

/-- A destruction carries the clock's answer: every access of the phase was made
by the destroying task or by a task it joined. -/
def Replay.event (r : Replay) : Move → Lifetime.Event
  | .access t i _ => .access t i
  | .transfer sender to i sync => .transfer sender to i sync
  | .spawn c => .spawn 0 c
  | .join c => .join 0 c
  | .destroy t i => .destroy t i
      (r.seen.all fun a => decide (a.1 ≠ i ∨ a.2.1 = t ∨ a.2.1 ∈ r.joined))

def Replay.events (r : Replay) : List Move → List Lifetime.Event
  | [] => []
  | move :: rest => r.event move :: (r.next move).events rest

/-- A read needs a share; a write needs the only one. Two tasks that touch one
phase conflict if either writes. That is stricter than the clocks, which may
order such a pair. -/
def Replay.check (r : Replay) (shares : List (Nat × Nat)) : Move → List AccessCheck
  | .access t i w =>
      [⟨decide ((i, t) ∈ shares) &&
          (!w || shares.all fun s => decide (s.1 ≠ i ∨ s.2 = t)),
        r.seen.all fun a => decide (a.1 ≠ i ∨ a.2.1 = t ∨ (a.2.2 = false ∧ w = false))⟩]
  | _ => []

def Replay.checks (r : Replay) (shares : List (Nat × Nat)) : List Move → List AccessCheck
  | [] => []
  | move :: rest => r.check shares move ++ (r.next move).checks shares rest

/-- Whether phase `i` was opened by a `move` from the root (initial custodian 0,
sole holder the worker). -/
def movedPhase (moves : List Move) (i : Nat) : Bool :=
  moves.any fun
    | .transfer 0 to i' _ => decide (to ≠ 0 ∧ i' = i)
    | _ => false

/-- The initial custodian of each opened phase: `0` for root-opened and moved
phases, `t` for a phase opened by `workerCreate t g`. -/
def firstCustody (moves : List Move) : List (Nat × Nat) → List Nat → List (Nat × Nat)
  | [], _ => []
  | (i, t) :: rest, seen =>
      if i ∈ seen then firstCustody moves rest seen
      else (i, if movedPhase moves i then 0 else t) :: firstCustody moves rest (i :: seen)

def Program.opened (p : Program) : List (Nat × Nat) :=
  firstCustody p.moves p.shares []

def Program.initial (p : Program) : Lifetime.State :=
  { permissionHolders := p.shares, custody := p.opened }

def Program.events (p : Program) : List Lifetime.Event := Replay.events {} p.moves

/-- `quiescent` says that no phase is left in custody at the end: the Rust
`UndestroyedGeneration` test. -/
def Program.state (p : Program) : ConcurrentState :=
  { accesses := Replay.checks {} p.shares p.moves
    lockCapabilities := []
    destructionCustody := p.opened.map Prod.fst
    outstandingTasks := p.moves.filterMap fun
      | .spawn c => if .join c ∈ p.moves then none else some c
      | _ => none
    quiescent := match Lifetime.run p.initial p.events with
      | some final => final.custody.isEmpty
      | none => false
    lifetimeInitial := p.initial
    lifetimeEvents := p.events }

/-! ## Initial phase custody -/

private theorem firstCustody_nodup (moves : List Move) (shares : List (Nat × Nat))
    (seen : List Nat) :
    ((firstCustody moves shares seen).map Prod.fst).Nodup ∧
      ∀ i t, (i, t) ∈ firstCustody moves shares seen → i ∉ seen := by
  induction shares generalizing seen with
  | nil => simp [firstCustody]
  | cons s rest ih =>
    rcases s with ⟨i, t⟩
    simp only [firstCustody]
    split
    · exact ih seen
    · rename_i fresh
      obtain ⟨nd, out⟩ := ih (i :: seen)
      refine ⟨List.nodup_cons.mpr ⟨fun h => ?_, nd⟩, ?_⟩
      · simp only [List.mem_map, Prod.exists] at h
        obtain ⟨_, t', mem, rfl⟩ := h
        exact out _ t' mem (by simp)
      · intro i' t' mem
        rcases List.mem_cons.mp mem with eq | mem
        · simp only [Prod.mk.injEq] at eq; exact eq.1 ▸ fresh
        · exact fun h => out i' t' mem (List.mem_cons_of_mem _ h)

private theorem firstCustody_unique {moves : List Move} {shares : List (Nat × Nat)}
    {i a b : Nat} (ha : (i, a) ∈ firstCustody moves shares [])
    (hb : (i, b) ∈ firstCustody moves shares []) : a = b := by
  have h : ∀ {l : List (Nat × Nat)}, (l.map Prod.fst).Nodup →
      (i, a) ∈ l → (i, b) ∈ l → a = b := by
    intro l
    induction l with
    | nil => intro _ ha; cases ha
    | cons x rest ih =>
      intro nd ha hb
      rcases x with ⟨j, u⟩
      simp only [List.map_cons, List.nodup_cons] at nd
      rcases List.mem_cons.mp ha with ea | ha <;> rcases List.mem_cons.mp hb with eb | hb
      · simp only [Prod.mk.injEq] at ea eb; rw [ea.2, eb.2]
      · simp only [Prod.mk.injEq] at ea
        exact absurd (ea.1 ▸ List.mem_map_of_mem (f := Prod.fst) hb) nd.1
      · simp only [Prod.mk.injEq] at eb
        exact absurd (eb.1 ▸ List.mem_map_of_mem (f := Prod.fst) ha) nd.1
      · exact ih nd.2 ha hb
  exact h (firstCustody_nodup moves shares []).1 ha hb

private theorem firstCustody_mem_shares {moves : List Move} {shares : List (Nat × Nat)}
    {seen : List Nat} {i t : Nat} (h : (i, t) ∈ firstCustody moves shares seen) :
    ∃ s, (i, s) ∈ shares := by
  induction shares generalizing seen with
  | nil => simp [firstCustody] at h
  | cons x rest ih =>
    rcases x with ⟨j, u⟩
    simp only [firstCustody] at h
    split at h
    · obtain ⟨s, ms⟩ := ih h
      exact ⟨s, List.mem_cons_of_mem _ ms⟩
    · rcases List.mem_cons.mp h with eq | h
      · simp only [Prod.mk.injEq] at eq
        exact ⟨u, by simp [eq.1]⟩
      · obtain ⟨s, ms⟩ := ih h
        exact ⟨s, List.mem_cons_of_mem _ ms⟩

private theorem firstCustody_append_fresh (moves : List Move) (past tail : List (Nat × Nat))
    (i firstHolder : Nat) (seen : List Nat) (hseen : i ∉ seen)
    (hpast : ∀ s, (i, s) ∉ past) :
    (i, if movedPhase moves i then 0 else firstHolder) ∈
      firstCustody moves (past ++ (i, firstHolder) :: tail) seen := by
  induction past generalizing seen with
  | nil => simp [firstCustody, hseen]
  | cons s rest ih =>
    rcases s with ⟨j, u⟩
    have ne : j ≠ i := fun eq => hpast u (by simp [eq])
    have hpast' : ∀ s, (i, s) ∉ rest := fun s h => hpast s (List.mem_cons_of_mem _ h)
    simp only [List.cons_append, firstCustody]
    split
    · exact ih seen hseen hpast'
    · exact List.mem_cons_of_mem _ (ih (j :: seen) (by simp [ne.symm, hseen]) hpast')

private theorem movedPhase_append (a b : List Move) (i : Nat) :
    movedPhase (a ++ b) i = (movedPhase a i || movedPhase b i) := by
  simp [movedPhase]

private theorem movedPhase_mem {moves : List Move} {c i : Nat} {sync : Bool}
    (cne : c ≠ 0) (h : .transfer 0 c i sync ∈ moves) : movedPhase moves i = true := by
  simp only [movedPhase, List.any_eq_true]
  exact ⟨.transfer 0 c i sync, h, by simp [cne]⟩

private theorem step_last_ge (p : Phases) (f : Fact) (next : Option Fact) :
    p.last ≤ (p.step f next).1.last := by
  cases f <;> simp only [Phases.step]
  all_goals try split
  all_goals try split
  all_goals simp [Phases.advance, Phases.put, Phases.serve]

private theorem movedPhase_step_le (p : Phases) (f : Fact) (next : Option Fact) {i : Nat}
    (h : i ≤ p.last) : movedPhase (p.step f next).2.1 i = false := by
  cases f <;> simp only [Phases.step]
  all_goals try split
  all_goals try split
  all_goals simp [movedPhase]
  · omega
  · rename_i c _
    cases c <;> simp

private theorem movedPhase_step_gt (p : Phases) (f : Fact) (next : Option Fact) {i : Nat}
    (h : (p.step f next).1.last < i) : movedPhase (p.step f next).2.1 i = false := by
  cases f
  case move c g =>
    simp only [Phases.step, Phases.advance, Phases.put] at h ⊢
    simp only [movedPhase, List.any_eq_false, List.mem_cons, List.not_mem_nil, or_false,
      forall_eq_or_imp, forall_eq]
    refine ⟨by simp, ?_⟩
    simp only [Bool.not_eq_true, decide_eq_false_iff_not, not_and]
    intro _; omega
  case moveBack c g =>
    simp only [Phases.step, movedPhase, List.any_eq_false, List.mem_singleton, forall_eq]
    cases c <;> simp
  case workerCreate t g =>
    simp only [Phases.step]; split <;> simp [movedPhase]
  case workerWrite t g =>
    simp only [Phases.step]; split <;> simp [movedPhase]
  case write g =>
    simp only [Phases.step]; split <;> simp [movedPhase]
  case lend b g =>
    simp only [Phases.step]; split <;> simp [movedPhase]
  case giveBack b g =>
    simp only [Phases.step]; split <;> simp [movedPhase]
  case access t g =>
    simp only [Phases.step]; split
    · split <;> simp [movedPhase]
    · simp [movedPhase]
  all_goals simp [Phases.step, movedPhase]

private theorem movedPhase_lower_le (facts : List Fact) :
    ∀ (p : Phases) {i : Nat}, i ≤ p.last → movedPhase (p.lower facts).1 i = false := by
  induction facts with
  | nil => intro p i _; simp [Phases.lower, movedPhase]
  | cons f rest ih =>
    intro p i le
    simp only [Phases.lower, movedPhase_append, Bool.or_eq_false_iff]
    exact ⟨movedPhase_step_le p f rest.head? le,
      ih _ (Nat.le_trans le (step_last_ge p f rest.head?))⟩

/-! ## The monitor invariant -/

/-- The generation exists and is not destroyed. -/
def Live (d : Mon) (g : Nat) : Prop := g ∈ d.scan.created ∧ g ∉ d.dead

/-- Monitor-only invariants, independent of phases. -/
structure MonOk (d : Mon) : Prop where
  liveHasCust : ∀ g, Live d g → ∃ t, (g, t) ∈ d.custody
  custLive : ∀ g t, (g, t) ∈ d.custody → Live d g
  custSingle : ∀ g a b, (g, a) ∈ d.custody → (g, b) ∈ d.custody → a = b
  root : 0 ∉ d.scan.spawned
  lentSpawned : ∀ g b, (g, b) ∈ d.scan.lent → b ∈ d.scan.spawned
  joinedSpawned : ∀ c ∈ d.scan.joined, c ∈ d.scan.spawned
  made : ∀ g ∈ d.dead, g ∈ d.scan.created
  lentMade : ∀ g b, (g, b) ∈ d.scan.lent → g ∈ d.scan.created
  retSpawned : ∀ c, d.returning = some c → c ∈ d.scan.spawned ∧ c ∉ d.scan.joined
  creatingChild : ∀ c, d.creating = some c → c ≠ 0

private theorem monOk_step {d d' : Mon} {f : Fact} (ok : MonOk d) (stepped : d.step f = some d') :
    MonOk d' := by
  obtain ⟨scanned, guarded, buried, moved, created', ret'⟩ := step_parts stepped
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait_, guarded⟩ := guarded
  obtain ⟨liveHasCust, custLive, custSingle, root, lentSpawned, joinedSpawned, made,
    lentMade, retSpawned, creatingChild⟩ := ok
  cases f <;> simp only [scanStep] at scanned <;>
    simp only [bury] at buried <;>
    simp only [transfer] at moved <;>
    simp only [Mon.create] at created' <;>
    simp only [Fact.returns] at ret' <;>
    simp only [decide_eq_true_eq, Bool.and_eq_true, back_iff] at guarded
  all_goals repeat' split at scanned
  all_goals first | cases scanned | skip
  all_goals have same := (Except.ok.inj scanned).symm
  all_goals constructor <;> simp only [Live, same, buried, moved, created', ret'] at * <;>
    first | assumption | grind

/-! ## The phase invariant -/

/-- The phases that have ended. -/
def ended (gone : List Nat) : List Move → List Nat
  | [] => gone
  | .destroy _ i :: rest => ended (i :: gone) rest
  | _ :: rest => ended gone rest

def Replay.after (r : Replay) : List Move → Replay
  | [] => r
  | move :: rest => (r.next move).after rest

/-- The phases, the shares given so far (`past`), the ended phases (`gone`) and
the accesses so far, against the monitor's reading of the same facts. -/
structure Inv (top : Nat) (past : List (Nat × Nat)) (p : Phases) (d : Mon) (gone : List Nat)
    (r : Replay) : Prop where
  mon : MonOk d
  floor : top ≤ p.last
  bound : ∀ i t, (i, t) ∈ past → i ≤ p.last ∧ (i ≤ top → i ∈ d.scan.created)
  gonePast : ∀ i ∈ gone, ∃ t, (i, t) ∈ past
  open_ : ∀ g, Live d g → (p.current g).id ∉ gone
  one : ∀ g g', Live d g → Live d g' → (p.current g).id = (p.current g').id → g = g'
  covered : ∀ i t, (i, t) ∈ past → i ∈ gone ∨ ∃ g, Live d g ∧ (p.current g).id = i
  rootOwn : ∀ g, (g, 0) ∈ d.custody → (p.current g).returned = false →
    ((p.current g).id, 0) ∈ past
  rootBorrowers : ∀ g b, (g, 0) ∈ d.custody → (p.current g).returned = false →
    ((p.current g).id, b) ∈ past → b = 0 ∨ (g, b) ∈ d.scan.lent
  rootUnlent : ∀ g b, (g, 0) ∈ d.custody → (p.current g).returned = false →
    (p.current g).lent = false → ((p.current g).id, b) ∈ past → b = 0
  rootWritten : ∀ g, (g, 0) ∈ d.custody → (p.current g).returned = false →
    (p.current g).written = true →
    (p.current g).lent = false ∧ ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined
  workerPhase : ∀ g c, (g, c) ∈ d.custody → c ≠ 0 →
    (p.current g).returned = false ∧ (p.current g).lent = false ∧
      (p.current g).written = false ∧
      ((p.current g).id, c) ∈ past ∧
      (∀ b, ((p.current g).id, b) ∈ past → b = c) ∧
      (∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined)
  returnedPhase : ∀ g, (g, 0) ∈ d.custody → (p.current g).returned = true →
    (p.current g).lent = false ∧ (p.current g).written = false ∧
      (∃ c, c ≠ 0 ∧ ((p.current g).id, c) ∈ past ∧
        (∀ b, ((p.current g).id, b) ∈ past → b = c) ∧
        (d.returning = some c ∨ c ∈ d.scan.joined)) ∧
      (∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined)
  reader : ∀ g b, Live d g → (g, b) ∈ d.scan.lent → b ∉ d.scan.joined →
    (g, 0) ∈ d.custody ∧ (p.current g).returned = false ∧
      p.reader b g = some (p.current g).id ∧ ((p.current g).id, b) ∈ past
  readerLent : ∀ g b i, p.reader b g = some i → (g, b) ∈ d.scan.lent
  rootReads : ∀ g, p.reader 0 g = none
  seen : ∀ i t w, (i, t, w) ∈ r.seen → (i, t) ∈ past
  wrote : ∀ i t, (i, t, true) ∈ r.seen →
    (∀ b, (i, b) ∈ past → b = t) ∧
    ∀ g, Live d g → (p.current g).id = i →
      (p.current g).written = true ∨ (p.current g).returned = true ∨ (g, 0) ∉ d.custody
  joins : r.joined = d.scan.joined
  creating : p.creating = d.creating

private theorem inv_hasShare {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d : Mon}
    {gone : List Nat} {r : Replay} (inv : Inv top past p d gone r) {g : Nat} (live : Live d g) :
    ∃ t, ((p.current g).id, t) ∈ past := by
  obtain ⟨c, hc⟩ := inv.mon.liveHasCust g live
  by_cases zero : c = 0
  · subst zero
    cases ret : (p.current g).returned with
    | false => exact ⟨0, inv.rootOwn g hc ret⟩
    | true =>
      obtain ⟨_, _, ⟨w, _, hw, _, _⟩, _⟩ := inv.returnedPhase g hc ret
      exact ⟨w, hw⟩
  · exact ⟨c, (inv.workerPhase g c hc zero).2.2.2.1⟩

/-- Helper: when `d.returning` is cleared (non-moveBack, non-join), any
returned phase already has its previous worker joined. -/
private theorem inv_ret_joined {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d : Mon}
    {gone : List Nat} {r : Replay} (inv : Inv top past p d gone r)
    (none' : d.returning = none) {g : Nat} (h0 : (g, 0) ∈ d.custody)
    (hret : (p.current g).returned = true) :
    (p.current g).lent = false ∧ (p.current g).written = false ∧
      (∃ c, c ≠ 0 ∧ ((p.current g).id, c) ∈ past ∧
        (∀ b, ((p.current g).id, b) ∈ past → b = c) ∧ c ∈ d.scan.joined) ∧
      (∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined) := by
  obtain ⟨hl, hw, ⟨c, cne, hp, hu, hr⟩, hb⟩ := inv.returnedPhase g h0 hret
  refine ⟨hl, hw, ⟨c, cne, hp, hu, hr.resolve_left (by simp [none'])⟩, hb⟩

/-- Advancing `g` to a fresh root phase `p.last + 1` (ending the old phase). -/
private theorem inv_advance_root {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {g : Nat} {written lent : Bool} {extraShares : List (Nat × Nat)}
    {nextMoves : List Move} {p' : Phases}
    (inv : Inv top past p d gone r) (mon' : MonOk d')
    (none' : d.returning = none)
    (hscan_created : d'.scan.created = d.scan.created)
    (hscan_joined : d'.scan.joined = d.scan.joined)
    (hdead : d'.dead = d.dead)
    (hcust : d'.custody = d.custody)
    (hcreating : p'.creating = d'.creating)
    (alive : Live d g)
    (h0 : (g, 0) ∈ d.custody)
    (back : ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined)
    (hp'last : p'.last = p.last + 1)
    (hp'cur : ∀ g', p'.current g' = if g' = g then ⟨p.last + 1, written, lent, false⟩ else p.current g')
    (hgone : ended gone nextMoves = (p.current g).id :: gone)
    (hshares : extraShares = [(p.last + 1, 0)] ∨ ∃ b, b ≠ 0 ∧ extraShares = [(p.last + 1, 0), (p.last + 1, b)] ∧ lent = true ∧ (g, b) ∈ d'.scan.lent)
    (hlent_sub : ∀ g' b, (g', b) ∈ d.scan.lent → (g', b) ∈ d'.scan.lent)
    (hlent_new : ∀ g' b, (g', b) ∈ d'.scan.lent → (g', b) ∈ d.scan.lent ∨ (g' = g ∧ (p.last + 1, b) ∈ extraShares ∧ p'.reader b g = some (p.last + 1)))
    (hreader_old : ∀ g' b, (g', b) ∈ d.scan.lent → b ∉ d.scan.joined → p'.reader b g' = p.reader b g')
    (hreader_lent : ∀ g' b i, p'.reader b g' = some i → (g', b) ∈ d'.scan.lent)
    (hrootReads : ∀ g', p'.reader 0 g' = none)
    (hseen_new : ∀ i t w, (i, t, w) ∈ (r.after nextMoves).seen →
      (i, t, w) ∈ r.seen ∨ (i = p.last + 1 ∧ t = 0 ∧ (w = true → written = true)))
    (hjoins : (r.after nextMoves).joined = d'.scan.joined)
    (hwr_unlent : written = true → lent = false) :
    Inv top (past ++ extraShares) p' d' (ended gone nextMoves) (r.after nextMoves) := by
  have fresh : ∀ b, (p.last + 1, b) ∉ past := fun b h => by have := (inv.bound _ _ h).1; omega
  have curLe : ∀ g', Live d g' → (p.current g').id ≤ p.last := fun g' l => by
    obtain ⟨t, ht⟩ := inv_hasShare inv l; exact (inv.bound _ _ ht).1
  have hcur : ∃ t, ((p.current g).id, t) ∈ past := inv_hasShare inv alive
  have hlive : ∀ g', Live d' g' ↔ Live d g' := by simp [Live, hscan_created, hdead]
  have hextra_id : ∀ i t, (i, t) ∈ extraShares → i = p.last + 1 := by
    rcases hshares with rfl | ⟨b, _, rfl, _, _⟩
    · intro i t h; simp only [List.mem_singleton, Prod.mk.injEq] at h; exact h.1
    · intro i t h
      simp only [List.mem_cons, Prod.mk.injEq, List.not_mem_nil, or_false] at h
      rcases h with h | h <;> exact h.1
  have hextra0 : (p.last + 1, 0) ∈ extraShares := by
    rcases hshares with rfl | ⟨b, _, rfl, _, _⟩ <;> simp
  have hextra_b : ∀ b, (p.last + 1, b) ∈ extraShares → b = 0 ∨ (lent = true ∧ (g, b) ∈ d'.scan.lent) := by
    rcases hshares with rfl | ⟨b', _, rfl, hl, hlb⟩
    · intro b h; simp at h; exact .inl h
    · intro b h
      simp only [List.mem_cons, Prod.mk.injEq, true_and, List.not_mem_nil, or_false] at h
      rcases h with rfl | rfl
      · exact .inl rfl
      · exact .inr ⟨hl, hlb⟩
  constructor
  · exact mon'
  · rw [hp'last]; have := inv.floor; omega
  · intro i t h
    rcases List.mem_append.mp h with h | h
    · obtain ⟨h1, h2⟩ := inv.bound i t h
      exact ⟨by rw [hp'last]; omega, fun le => by rw [hscan_created]; exact h2 le⟩
    · have hi := hextra_id i t h
      refine ⟨by rw [hp'last, hi]; exact Nat.le_refl _, fun le => ?_⟩
      have := inv.floor; omega
  · intro i h
    rw [hgone] at h
    rcases List.mem_cons.mp h with rfl | h
    · obtain ⟨t, ht⟩ := hcur; exact ⟨t, List.mem_append_left _ ht⟩
    · obtain ⟨t, ht⟩ := inv.gonePast i h; exact ⟨t, List.mem_append_left _ ht⟩
  · intro g' live'
    rw [hgone, hp'cur]
    have live : Live d g' := (hlive g').mp live'
    by_cases eq : g' = g
    · subst eq; simp only [ite_true, List.mem_cons, not_or]
      refine ⟨by have := curLe g' live; omega, fun h => ?_⟩
      obtain ⟨t, ht⟩ := inv.gonePast _ h; exact fresh t ht
    · simp only [eq, ite_false, List.mem_cons, not_or]
      exact ⟨fun same => eq (inv.one g' g live alive same), inv.open_ g' live⟩
  · intro g1 g2 l1 l2 same
    rw [hp'cur, hp'cur] at same
    have l1' := (hlive g1).mp l1; have l2' := (hlive g2).mp l2
    by_cases e1 : g1 = g <;> by_cases e2 : g2 = g
    · rw [e1, e2]
    · simp only [e1, e2, ite_true, ite_false] at same
      have := curLe g2 l2'; omega
    · simp only [e1, e2, ite_true, ite_false] at same
      have := curLe g1 l1'; omega
    · simp only [e1, e2, ite_false] at same
      exact inv.one g1 g2 l1' l2' same
  · intro i t h
    rw [hgone]
    rcases List.mem_append.mp h with h | h
    · rcases inv.covered i t h with h | ⟨g', live, rfl⟩
      · exact .inl (List.mem_cons_of_mem _ h)
      · by_cases eq : g' = g
        · subst eq; exact .inl (by simp)
        · exact .inr ⟨g', (hlive g').mpr live, by simp [hp'cur, eq]⟩
    · exact .inr ⟨g, (hlive g).mpr alive, by simp [hp'cur, hextra_id i t h]⟩
  · intro g' hc' hret'
    rw [hcust] at hc'
    rw [hp'cur] at hret' ⊢
    by_cases eq : g' = g
    · subst eq; simp only [ite_true]; exact List.mem_append_right _ hextra0
    · simp only [eq, ite_false] at hret' ⊢
      exact List.mem_append_left _ (inv.rootOwn g' hc' hret')
  · intro g' b hc' hret' hmem
    rw [hcust] at hc'
    rw [hp'cur] at hret' hmem
    by_cases eq : g' = g
    · subst eq; simp only [ite_true] at hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact absurd hmem (fresh b)
      · rcases hextra_b b hmem with rfl | ⟨_, hlb⟩
        · exact .inl rfl
        · exact .inr hlb
    · simp only [eq, ite_false] at hret' hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact (inv.rootBorrowers g' b hc' hret' hmem).imp id (hlent_sub g' b)
      · have hi := hextra_id _ b hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
  · intro g' b hc' hret' hunl hmem
    rw [hcust] at hc'
    rw [hp'cur] at hret' hunl hmem
    by_cases eq : g' = g
    · subst eq; simp only [ite_true] at hunl hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact absurd hmem (fresh b)
      · rcases hextra_b b hmem with rfl | ⟨hl, _⟩
        · rfl
        · rw [hunl] at hl; cases hl
    · simp only [eq, ite_false] at hret' hunl hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact inv.rootUnlent g' b hc' hret' hunl hmem
      · have hi := hextra_id _ b hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
  · intro g' hc' hret' hwr
    rw [hcust] at hc'
    rw [hp'cur] at hret' hwr ⊢
    by_cases eq : g' = g
    · subst eq; simp only [ite_true] at hwr ⊢
      refine ⟨hwr_unlent hwr, fun b hlb => ?_⟩
      rcases hlent_new g' b hlb with old | ⟨_, hmem, _⟩
      · rw [hscan_joined]; exact back b old
      · rcases hextra_b b hmem with rfl | ⟨hl, _⟩
        · exact absurd (mon'.lentSpawned g' 0 hlb) mon'.root
        · rw [hwr_unlent hwr] at hl; cases hl
    · simp only [eq, ite_false] at hret' hwr ⊢
      obtain ⟨hunl, hback⟩ := inv.rootWritten g' hc' hret' hwr
      refine ⟨hunl, fun b hlb => ?_⟩
      rcases hlent_new g' b hlb with old | ⟨hge, _, _⟩
      · rw [hscan_joined]; exact hback b old
      · exact absurd hge eq
  · intro g' c hc' cne
    rw [hcust] at hc'
    have ne : g' ≠ g := fun eq => cne (inv.mon.custSingle g' c 0 hc' (eq ▸ h0))
    simp only [hp'cur, ne, ite_false]
    obtain ⟨h1, h2, h3, h4, h5, h6⟩ := inv.workerPhase g' c hc' cne
    refine ⟨h1, h2, h3, List.mem_append_left _ h4, fun b hmem => ?_, fun b hlb => ?_⟩
    · rcases List.mem_append.mp hmem with hmem | hmem
      · exact h5 b hmem
      · have hi := hextra_id _ b hmem
        have := curLe g' (inv.mon.custLive g' c hc'); omega
    · rcases hlent_new g' b hlb with old | ⟨hge, _, _⟩
      · rw [hscan_joined]; exact h6 b old
      · exact absurd hge ne
  · intro g' hc' hret'
    rw [hcust] at hc'
    rw [hp'cur] at hret' ⊢
    by_cases eq : g' = g
    · subst eq; simp at hret'
    · simp only [eq, ite_false] at hret' ⊢
      obtain ⟨h1, h2, ⟨c, cne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' hc' hret'
      refine ⟨h1, h2, ⟨c, cne, List.mem_append_left _ hp, fun b hmem => ?_, .inr (hscan_joined ▸ hj)⟩,
        fun b hlb => ?_⟩
      · rcases List.mem_append.mp hmem with hmem | hmem
        · exact hu b hmem
        · have hi := hextra_id _ b hmem
          have := curLe g' (inv.mon.custLive g' 0 hc'); omega
      · rcases hlent_new g' b hlb with old | ⟨hge, _, _⟩
        · rw [hscan_joined]; exact hb b old
        · exact absurd hge eq
  · intro g' b live' hlb hnj
    have live := (hlive g').mp live'
    rw [hscan_joined] at hnj
    rcases hlent_new g' b hlb with old | ⟨rfl, hmem, hread⟩
    · have ne : g' ≠ g := fun eq => hnj (back b (eq ▸ old))
      obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b live old hnj
      refine ⟨hcust ▸ h1, by simp [hp'cur, ne, h2],
        by simp [hp'cur, ne, hreader_old g' b old hnj, h3],
        by simp [hp'cur, ne, h4]⟩
    · refine ⟨hcust ▸ h0, by simp [hp'cur],
        by simp [hp'cur, hread],
        by simp [hp'cur, hmem]⟩
  · exact hreader_lent
  · exact hrootReads
  · intro i t w h
    rcases hseen_new i t w h with old | ⟨rfl, rfl, _⟩
    · exact List.mem_append_left _ (inv.seen i t w old)
    · exact List.mem_append_right _ hextra0
  · intro i t h
    rcases hseen_new i t true h with old | ⟨rfl, rfl, hwr⟩
    · have sold := inv.seen i t true old
      have ne : i ≠ p.last + 1 := fun eq => fresh t (eq ▸ sold)
      obtain ⟨hu, hd⟩ := inv.wrote i t old
      refine ⟨fun b hmem => ?_, fun g' live' same => ?_⟩
      · rcases List.mem_append.mp hmem with hmem | hmem
        · exact hu b hmem
        · exact absurd (hextra_id i b hmem) ne
      · rw [hp'cur] at same ⊢
        by_cases eq : g' = g
        · simp only [eq, ite_true] at same; exact absurd same.symm ne
        · simp only [eq, ite_false] at same ⊢
          rw [hcust]; exact hd g' ((hlive g').mp live') same
    · have hw := hwr rfl
      have hunl := hwr_unlent hw
      refine ⟨fun b hmem => ?_, fun g' live' same => ?_⟩
      · rcases List.mem_append.mp hmem with hmem | hmem
        · exact absurd hmem (fresh b)
        · rcases hextra_b b hmem with rfl | ⟨hl, _⟩
          · rfl
          · rw [hunl] at hl; cases hl
      · rw [hp'cur] at same ⊢
        by_cases eq : g' = g
        · simp only [eq, ite_true]; exact .inl hw
        · simp only [eq, ite_false] at same
          have := curLe g' ((hlive g').mp live'); omega
  · exact hjoins
  · exact hcreating

/-- `inv_step`: every fact accepted by `Mon` preserves `Inv`. -/
private theorem inv_step {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {next : Option Fact}
    (inv : Inv top past p d gone r) (stepped : d.step f = some d')
    (low : ∀ g, f = .create g → g ≤ top) :
    Inv top (past ++ (p.step f next).2.2) (p.step f next).1 d' (ended gone (p.step f next).2.1)
      (r.after (p.step f next).2.1) := by
  have mon' := monOk_step inv.mon stepped
  obtain ⟨scanned, guarded, buried, moved, created', ret'⟩ := step_parts stepped
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait_, guarded⟩ := guarded
  have wait : ∀ c, d.returning = some c → f = .join c := fun c h => by
    rw [h] at wait_; exact decide_eq_true_eq.mp wait_
  have retNone : (∀ c, f ≠ .join c) → d.returning = none := fun ne => by
    cases h : d.returning with
    | none => rfl
    | some c => exact absurd (wait c h) (ne c)
  have freshNext : ∀ b, (p.last + 1, b) ∉ past := fun b h => by have := (inv.bound _ _ h).1; omega
  have curLe : ∀ g, Live d g → (p.current g).id ≤ p.last := fun g live => by
    obtain ⟨t, ht⟩ := inv_hasShare inv live; exact (inv.bound _ _ ht).1
  cases f
  case spawn c =>
    simp only [scanStep, Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    have none' := retNone fun _ h => by cases h
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, inv.seen, ?_, ?_, ?_⟩
    · intro i t h; rw [← scanned]; exact inv.bound i t h
    · intro g l; exact inv.open_ g (by simpa [Live, ← scanned, buried] using l)
    · intro g1 g2 l1 l2; exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
        (by simpa [Live, ← scanned, buried] using l2)
    · intro i t h; simpa [Live, ← scanned, buried] using inv.covered i t h
    · intro g hc; exact inv.rootOwn g (moved ▸ hc)
    · intro g b hc; rw [← scanned]; exact inv.rootBorrowers g b (moved ▸ hc)
    · intro g b hc; exact inv.rootUnlent g b (moved ▸ hc)
    · intro g hc; rw [← scanned]; exact inv.rootWritten g (moved ▸ hc)
    · intro g w hc; rw [← scanned]; exact inv.workerPhase g w (moved ▸ hc)
    · intro g hc hret
      obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret
      exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
    · intro g b l; rw [← scanned, moved]; exact inv.reader g b (by simpa [Live, ← scanned, buried] using l)
    · intro g b i; rw [← scanned]; exact inv.readerLent g b i
    · intro i t h
      refine ⟨(inv.wrote i t h).1, fun g l => ?_⟩
      rw [moved]; exact (inv.wrote i t h).2 g (by simpa [Live, ← scanned, buried] using l)
    · rw [← scanned]; exact inv.joins
    · simp [created']
  case join c =>
    simp only [scanStep, Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, inv.seen, ?_, ?_, ?_⟩
    · intro i t h; rw [← scanned]; exact inv.bound i t h
    · intro g l; exact inv.open_ g (by simpa [Live, ← scanned, buried] using l)
    · intro g1 g2 l1 l2; exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
        (by simpa [Live, ← scanned, buried] using l2)
    · intro i t h; simpa [Live, ← scanned, buried] using inv.covered i t h
    · intro g hc; exact inv.rootOwn g (moved ▸ hc)
    · intro g b hc; rw [← scanned]; exact inv.rootBorrowers g b (moved ▸ hc)
    · intro g b hc; exact inv.rootUnlent g b (moved ▸ hc)
    · intro g hc hret hwr
      obtain ⟨h1, h2⟩ := inv.rootWritten g (moved ▸ hc) hret hwr
      exact ⟨h1, fun b hb => by rw [← scanned] at hb ⊢; exact List.mem_cons_of_mem _ (h2 b hb)⟩
    · intro g w hc wne
      obtain ⟨h1, h2, h3, h4, h5, h6⟩ := inv.workerPhase g w (moved ▸ hc) wne
      exact ⟨h1, h2, h3, h4, h5, fun b hb => by rw [← scanned] at hb ⊢; exact List.mem_cons_of_mem _ (h6 b hb)⟩
    · intro g hc hret
      obtain ⟨h1, h2, ⟨w, wne, hp, hu, hr⟩, hb⟩ := inv.returnedPhase g (moved ▸ hc) hret
      refine ⟨h1, h2, ⟨w, wne, hp, hu, .inr ?_⟩, fun b hlb => by rw [← scanned] at hlb ⊢; exact List.mem_cons_of_mem _ (hb b hlb)⟩
      rw [← scanned]
      rcases hr with hret' | hj
      · have eq := wait w hret'; cases eq; exact List.mem_cons_self ..
      · exact List.mem_cons_of_mem _ hj
    · intro g b l hlb hnj
      rw [← scanned] at hlb hnj
      have hnj' : b ∉ d.scan.joined := fun h => hnj (List.mem_cons_of_mem _ h)
      rw [moved]
      exact inv.reader g b (by simpa [Live, ← scanned, buried] using l) hlb hnj'
    · intro g b i; rw [← scanned]; exact inv.readerLent g b i
    · intro i t h
      refine ⟨(inv.wrote i t h).1, fun g l => ?_⟩
      rw [moved]; exact (inv.wrote i t h).2 g (by simpa [Live, ← scanned, buried] using l)
    · rw [← scanned, inv.joins]
    · simp [created']
  case create g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    have none' := retNone fun _ h => by cases h
    have le := low g rfl
    have freshG : ∀ b, (g, b) ∉ past := fun b h => fresh ((inv.bound g b h).2 le)
    have unburied : g ∉ d.dead := fun h => fresh (inv.mon.made g h)
    have liveG : Live d' g := ⟨by rw [← scanned]; simp, by rw [buried]; exact unburied⟩
    simp only [Phases.step, ended, Replay.after, Phases.put]
    refine ⟨mon', inv.floor, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, ?_, ?_, ?_, ?_⟩
    · intro i t h
      rcases List.mem_append.mp h with h | h
      · obtain ⟨h1, h2⟩ := inv.bound i t h
        exact ⟨h1, fun hi => by rw [← scanned]; exact List.mem_cons_of_mem _ (h2 hi)⟩
      · simp only [List.mem_singleton, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        exact ⟨Nat.le_trans le inv.floor, fun _ => by rw [← scanned]; simp⟩
    · intro i h; obtain ⟨t, ht⟩ := inv.gonePast i h; exact ⟨t, List.mem_append_left _ ht⟩
    · intro g' l'
      by_cases eq : g' = g
      · subst eq; simp only [ite_true]; intro hg; obtain ⟨t, ht⟩ := inv.gonePast g' hg; exact freshG t ht
      · simp only [eq, ite_false]
        exact inv.open_ g' (by simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at l'; exact l')
    · intro g1 g2 l1 l2 same
      by_cases e1 : g1 = g <;> by_cases e2 : g2 = g
      · rw [e1, e2]
      · simp only [e1, e2, ite_true, ite_false] at same
        have l2' : Live d g2 := by simp only [Live, ← scanned, buried, List.mem_cons, e2, false_or] at l2; exact l2
        obtain ⟨t, ht⟩ := inv_hasShare inv l2'
        exact absurd (same ▸ ht) (freshG t)
      · simp only [e1, e2, ite_true, ite_false] at same
        have l1' : Live d g1 := by simp only [Live, ← scanned, buried, List.mem_cons, e1, false_or] at l1; exact l1
        obtain ⟨t, ht⟩ := inv_hasShare inv l1'
        exact absurd (same.symm ▸ ht) (freshG t)
      · simp only [e1, e2, ite_false] at same
        exact inv.one g1 g2
          (by simp only [Live, ← scanned, buried, List.mem_cons, e1, false_or] at l1; exact l1)
          (by simp only [Live, ← scanned, buried, List.mem_cons, e2, false_or] at l2; exact l2) same
    · intro i t h
      rcases List.mem_append.mp h with h | h
      · rcases inv.covered i t h with h | ⟨g', l', rfl⟩
        · exact .inl h
        · have ne : g' ≠ g := fun eq => fresh (eq ▸ l'.1)
          exact .inr ⟨g', ⟨by rw [← scanned]; exact List.mem_cons_of_mem _ l'.1, by rw [buried]; exact l'.2⟩,
            by simp [ne]⟩
      · simp only [List.mem_singleton, Prod.mk.injEq] at h
        exact .inr ⟨g, liveG, by simp [h.1]⟩
    · intro g' hc hret
      by_cases eq : g' = g
      · subst eq; simp
      · simp only [eq, ite_false] at hret ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [eq])
        exact List.mem_append_left _ (inv.rootOwn g' hc' hret)
    · intro g' b hc hret hmem
      by_cases eq : g' = g
      · subst eq; simp only [ite_true] at hmem
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact absurd hmem (freshG b)
        · simp at hmem; exact .inl hmem
      · simp only [eq, ite_false] at hret hmem
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [eq])
        rcases List.mem_append.mp hmem with hmem | hmem
        · rw [← scanned]; exact inv.rootBorrowers g' b hc' hret hmem
        · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
          obtain ⟨hge, _⟩ := hmem
          obtain ⟨t, ht⟩ := inv_hasShare inv (inv.mon.custLive g' 0 hc')
          exact absurd (hge ▸ ht) (freshG t)
    · intro g' b hc hret hunl hmem
      by_cases eq : g' = g
      · subst eq; simp only [ite_true] at hmem
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact absurd hmem (freshG b)
        · simp at hmem; exact hmem
      · simp only [eq, ite_false] at hret hunl hmem
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [eq])
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact inv.rootUnlent g' b hc' hret hunl hmem
        · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
          obtain ⟨hge, _⟩ := hmem
          obtain ⟨t, ht⟩ := inv_hasShare inv (inv.mon.custLive g' 0 hc')
          exact absurd (hge ▸ ht) (freshG t)
    · intro g' hc hret hwr
      by_cases eq : g' = g
      · subst eq; simp at hwr
      · simp only [eq, ite_false] at hret hwr ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [eq])
        rw [← scanned]; exact inv.rootWritten g' hc' hret hwr
    · intro g' c hc cne
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact cne h.2
        · exact fresh (eq ▸ (inv.mon.custLive g' c h).1)
      have hc' : (g', c) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [ne])
      simp only [ne, ite_false]
      obtain ⟨h1, h2, h3, h4, h5, h6⟩ := inv.workerPhase g' c hc' cne
      refine ⟨h1, h2, h3, List.mem_append_left _ h4, fun b hmem => ?_, by rw [← scanned]; exact h6⟩
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact h5 b hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        exact absurd (hmem.1 ▸ h4) (freshG c)
    · intro g' hc hret
      by_cases eq : g' = g
      · subst eq; simp at hret
      · simp only [eq, ite_false] at hret ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [eq])
        obtain ⟨h1, h2, ⟨c, cne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' hc' hret
        refine ⟨h1, h2, ⟨c, cne, List.mem_append_left _ hp, fun b hmem => ?_, .inr (by rw [← scanned]; exact hj)⟩,
          by rw [← scanned]; exact hb⟩
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact hu b hmem
        · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
          exact absurd (hmem.1 ▸ hp) (freshG c)
    · intro g' b l' hlb hnj
      rw [← scanned] at hlb hnj
      have ne : g' ≠ g := fun eq => fresh (eq ▸ inv.mon.lentMade g' b hlb)
      have l : Live d g' := by simp only [Live, ← scanned, buried, List.mem_cons, ne, false_or] at l'; exact l'
      obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b l hlb hnj
      exact ⟨by rw [moved]; exact List.mem_cons_of_mem _ h1, by simp [ne, h2],
        by simp [ne, h3], by simp [ne, h4]⟩
    · intro g' b i; rw [← scanned]; exact inv.readerLent g' b i
    · intro i t w h; exact List.mem_append_left _ (inv.seen i t w h)
    · intro i t h
      have sold := inv.seen i t true h
      have ne : i ≠ g := fun eq => freshG t (eq ▸ sold)
      obtain ⟨hu, hd⟩ := inv.wrote i t h
      refine ⟨fun b hmem => ?_, fun g' l' same => ?_⟩
      · rcases List.mem_append.mp hmem with hmem | hmem
        · exact hu b hmem
        · simp [ne] at hmem
      · by_cases eq : g' = g
        · simp only [eq, ite_true] at same; exact absurd same.symm ne
        · simp only [eq, ite_false] at same ⊢
          have l : Live d g' := by simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at l'; exact l'
          rcases hd g' l same with w | ret | nc
          · exact .inl w
          · exact .inr (.inl ret)
          · exact .inr (.inr fun hc => nc (by rw [moved] at hc; exact (List.mem_cons.mp hc).resolve_left (by simp [eq])))
    · rw [← scanned]; exact inv.joins
    · simp [created']
  case workerCreate t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have tne : t ≠ 0 := guarded.1
    have unburied : g ∉ d.dead := fun h => fresh (inv.mon.made g h)
    have liveG : Live d' g := ⟨by rw [← scanned]; simp, by rw [buried]; exact unburied⟩
    simp only [Phases.step, tne, ite_false, ended, Replay.after, Replay.next, Phases.put]
    refine ⟨mon', by dsimp only; have := inv.floor; omega, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, ?_, ?_, ?_, ?_⟩
    · intro i t' h
      rcases List.mem_append.mp h with h | h
      · obtain ⟨h1, h2⟩ := inv.bound i t' h
        exact ⟨by dsimp only; omega, fun hi => by rw [← scanned]; exact List.mem_cons_of_mem _ (h2 hi)⟩
      · simp only [List.mem_singleton, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        exact ⟨Nat.le_refl _, fun hi => by have := inv.floor; omega⟩
    · intro i h; obtain ⟨t', ht⟩ := inv.gonePast i h; exact ⟨t', List.mem_append_left _ ht⟩
    · intro g' l'
      by_cases eq : g' = g
      · subst eq; simp only [ite_true]; intro hg; obtain ⟨t', ht⟩ := inv.gonePast _ hg; exact freshNext t' ht
      · simp only [eq, ite_false]
        exact inv.open_ g' (by simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at l'; exact l')
    · intro g1 g2 l1 l2 same
      by_cases e1 : g1 = g <;> by_cases e2 : g2 = g
      · rw [e1, e2]
      · simp only [e1, e2, ite_true, ite_false] at same
        have l2' : Live d g2 := by simp only [Live, ← scanned, buried, List.mem_cons, e2, false_or] at l2; exact l2
        have := curLe g2 l2'; omega
      · simp only [e1, e2, ite_true, ite_false] at same
        have l1' : Live d g1 := by simp only [Live, ← scanned, buried, List.mem_cons, e1, false_or] at l1; exact l1
        have := curLe g1 l1'; omega
      · simp only [e1, e2, ite_false] at same
        exact inv.one g1 g2
          (by simp only [Live, ← scanned, buried, List.mem_cons, e1, false_or] at l1; exact l1)
          (by simp only [Live, ← scanned, buried, List.mem_cons, e2, false_or] at l2; exact l2) same
    · intro i t' h
      rcases List.mem_append.mp h with h | h
      · rcases inv.covered i t' h with h | ⟨g', l', rfl⟩
        · exact .inl h
        · have ne : g' ≠ g := fun eq => fresh (eq ▸ l'.1)
          exact .inr ⟨g', ⟨by rw [← scanned]; exact List.mem_cons_of_mem _ l'.1, by rw [buried]; exact l'.2⟩,
            by simp [ne]⟩
      · simp only [List.mem_singleton, Prod.mk.injEq] at h
        exact .inr ⟨g, liveG, by simp [h.1]⟩
    · intro g' hc hret
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact tne h.2.symm
        · exact fresh (eq ▸ (inv.mon.custLive g' 0 h).1)
      have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [ne])
      simp only [ne, ite_false] at hret ⊢
      exact List.mem_append_left _ (inv.rootOwn g' hc' hret)
    · intro g' b hc hret hmem
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact tne h.2.symm
        · exact fresh (eq ▸ (inv.mon.custLive g' 0 h).1)
      have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [ne])
      simp only [ne, ite_false] at hret hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · rw [← scanned]; exact inv.rootBorrowers g' b hc' hret hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
    · intro g' b hc hret hunl hmem
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact tne h.2.symm
        · exact fresh (eq ▸ (inv.mon.custLive g' 0 h).1)
      have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [ne])
      simp only [ne, ite_false] at hret hunl hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact inv.rootUnlent g' b hc' hret hunl hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
    · intro g' hc hret hwr
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact tne h.2.symm
        · exact fresh (eq ▸ (inv.mon.custLive g' 0 h).1)
      have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [ne])
      simp only [ne, ite_false] at hret hwr ⊢
      rw [← scanned]; exact inv.rootWritten g' hc' hret hwr
    · intro g' c hc cne
      rw [moved] at hc
      by_cases eq : g' = g
      · subst eq
        have hct : c = t := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact h.2
          · exact absurd (inv.mon.custLive g' c h).1 fresh
        subst hct
        refine ⟨by simp, by simp, by simp, by simp, fun b hmem => ?_, fun b hlb => ?_⟩
        · simp only [ite_true] at hmem
          rcases List.mem_append.mp hmem with hmem | hmem
          · exact absurd hmem (freshNext b)
          · simp at hmem; exact hmem
        · rw [← scanned] at hlb; exact absurd (inv.mon.lentMade g' b hlb) fresh
      · have hc' : (g', c) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [eq])
        simp only [eq, ite_false]
        obtain ⟨h1, h2, h3, h4, h5, h6⟩ := inv.workerPhase g' c hc' cne
        refine ⟨h1, h2, h3, List.mem_append_left _ h4, fun b hmem => ?_, by rw [← scanned]; exact h6⟩
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact h5 b hmem
        · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
          have := curLe g' (inv.mon.custLive g' c hc'); omega
    · intro g' hc hret
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact tne h.2.symm
        · exact fresh (eq ▸ (inv.mon.custLive g' 0 h).1)
      have hc' : (g', 0) ∈ d.custody := (List.mem_cons.mp hc).resolve_left (by simp [ne])
      simp only [ne, ite_false] at hret ⊢
      obtain ⟨h1, h2, ⟨c, cne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' hc' hret
      refine ⟨h1, h2, ⟨c, cne, List.mem_append_left _ hp, fun b hmem => ?_, .inr (by rw [← scanned]; exact hj)⟩,
        by rw [← scanned]; exact hb⟩
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact hu b hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
    · intro g' b l' hlb hnj
      rw [← scanned] at hlb hnj
      have ne : g' ≠ g := fun eq => fresh (eq ▸ inv.mon.lentMade g' b hlb)
      have l : Live d g' := by simp only [Live, ← scanned, buried, List.mem_cons, ne, false_or] at l'; exact l'
      obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b l hlb hnj
      exact ⟨by rw [moved]; exact List.mem_cons_of_mem _ h1, by simp [ne, h2],
        by simp [ne, h3], by simp [ne, h4]⟩
    · intro g' b i; rw [← scanned]; exact inv.readerLent g' b i
    · intro i t' w h
      rcases List.mem_cons.mp h with h | h
      · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; simp
      · exact List.mem_append_left _ (inv.seen i t' w h)
    · intro i t' h
      rcases List.mem_cons.mp h with h | h
      · simp only [Prod.mk.injEq] at h
        obtain ⟨rfl, rfl, _⟩ := h
        refine ⟨by simp [freshNext], fun g' l' same => ?_⟩
        by_cases eq : g' = g
        · subst eq
          refine .inr (.inr fun h0 => ?_)
          rw [moved] at h0
          rcases List.mem_cons.mp h0 with h0 | h0
          · simp only [Prod.mk.injEq] at h0; exact tne h0.2.symm
          · exact fresh (inv.mon.custLive _ _ h0).1
        · simp only [eq, ite_false] at same
          have l : Live d g' := by simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at l'; exact l'
          have := curLe g' l; omega
      · have old := inv.seen i t' true h
        have ne : i ≠ p.last + 1 := fun eq => freshNext t' (eq ▸ old)
        obtain ⟨hu, hd⟩ := inv.wrote i t' h
        refine ⟨fun b hmem => ?_, fun g' l' same => ?_⟩
        · rcases List.mem_append.mp hmem with hmem | hmem
          · exact hu b hmem
          · simp [ne] at hmem
        · by_cases eq : g' = g
          · simp only [eq, ite_true] at same; exact absurd same.symm ne
          · simp only [eq, ite_false] at same ⊢
            have l : Live d g' := by simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at l'; exact l'
            rcases hd g' l same with w | ret | nc
            · exact .inl w
            · exact .inr (.inl ret)
            · exact .inr (.inr fun h0 => nc (by rw [moved] at h0; exact (List.mem_cons.mp h0).resolve_left (by simp [eq])))
    · rw [← scanned]; exact inv.joins
    · simp [created']
  case giveBack b g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    simp only [Phases.step]
    split
    · rename_i hret
      obtain ⟨_, _, _, back⟩ := inv.returnedPhase g guarded.2 hret
      exact inv_advance_root (written := false) (lent := false) inv mon' none' (by rw [← scanned]) (by rw [← scanned])
        buried moved (by simp [created', Phases.advance, Phases.put]) alive guarded.2 back
        (by simp [Phases.advance, Phases.put]) (fun g' => by simp [Phases.advance, Phases.put])
        (by simp [ended]) (.inl rfl) (by rw [← scanned]; exact fun _ _ h => h)
        (by rw [← scanned]; exact fun _ _ h => .inl h) (fun _ _ _ _ => rfl)
        (by rw [← scanned]; exact inv.readerLent) inv.rootReads
        (by intro i t w h; simp only [Replay.after, Replay.next, List.mem_cons] at h
            rcases h with h | h
            · simp only [Prod.mk.injEq] at h; exact .inr ⟨h.1, h.2.1, fun hw => by cases h.2.2.symm.trans hw⟩
            · exact .inl h)
        (by simp [Replay.after, Replay.next, ← scanned, inv.joins]) (by simp)
    · rename_i nret
      have mine := inv.rootOwn g guarded.2 (by simpa using nret)
      simp only [ended, Replay.after, Replay.next, List.append_nil]
      refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
        inv.rootReads, ?_, ?_, ?_, ?_⟩
      · intro i t h; rw [← scanned]; exact inv.bound i t h
      · intro g' l; exact inv.open_ g' (by simpa [Live, ← scanned, buried] using l)
      · intro g1 g2 l1 l2; exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
          (by simpa [Live, ← scanned, buried] using l2)
      · intro i t h; simpa [Live, ← scanned, buried] using inv.covered i t h
      · intro g' hc; exact inv.rootOwn g' (moved ▸ hc)
      · intro g' b' hc; rw [← scanned]; exact inv.rootBorrowers g' b' (moved ▸ hc)
      · intro g' b' hc; exact inv.rootUnlent g' b' (moved ▸ hc)
      · intro g' hc; rw [← scanned]; exact inv.rootWritten g' (moved ▸ hc)
      · intro g' w hc; rw [← scanned]; exact inv.workerPhase g' w (moved ▸ hc)
      · intro g' hc hret'
        obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret'
        exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
      · intro g' b' l; rw [← scanned, moved]; exact inv.reader g' b' (by simpa [Live, ← scanned, buried] using l)
      · intro g' b' i; rw [← scanned]; exact inv.readerLent g' b' i
      · intro i t w h
        rcases List.mem_cons.mp h with h | h
        · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; exact mine
        · exact inv.seen i t w h
      · intro i t h
        have h' : (i, t, true) ∈ r.seen := by simpa using h
        refine ⟨(inv.wrote i t h').1, fun g' l => ?_⟩
        rw [moved]; exact (inv.wrote i t h').2 g' (by simpa [Live, ← scanned, buried] using l)
      · rw [← scanned]; exact inv.joins
      · simp [created']
  case access t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    simp only [Phases.step]
    split
    · rename_i zero
      subst zero
      have hc0 : (g, 0) ∈ d.custody := by
        rcases guarded.2 with ⟨_, h⟩ | h
        · exact h
        · exact absurd h.1 inv.mon.root
      split
      · rename_i hret
        obtain ⟨_, _, _, back⟩ := inv.returnedPhase g hc0 hret
        exact inv_advance_root (written := false) (lent := false) inv mon' none' (by rw [← scanned]) (by rw [← scanned])
          buried moved (by simp [created', Phases.advance, Phases.put]) alive hc0 back
          (by simp [Phases.advance, Phases.put]) (fun g' => by simp [Phases.advance, Phases.put])
          (by simp [ended]) (.inl rfl) (by rw [← scanned]; exact fun _ _ h => h)
          (by rw [← scanned]; exact fun _ _ h => .inl h) (fun _ _ _ _ => rfl)
          (by rw [← scanned]; exact inv.readerLent) inv.rootReads
          (by intro i t' w h; simp only [Replay.after, Replay.next, List.mem_cons] at h
              rcases h with h | h
              · simp only [Prod.mk.injEq] at h; exact .inr ⟨h.1, h.2.1, fun hw => by cases h.2.2.symm.trans hw⟩
              · exact .inl h)
          (by simp [Replay.after, Replay.next, ← scanned, inv.joins]) (by simp)
      · rename_i nret
        have mine := inv.rootOwn g hc0 (by simpa using nret)
        simp only [ended, Replay.after, Replay.next, List.append_nil]
        refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
          inv.rootReads, ?_, ?_, ?_, ?_⟩
        · intro i t' h; rw [← scanned]; exact inv.bound i t' h
        · intro g' l; exact inv.open_ g' (by simpa [Live, ← scanned, buried] using l)
        · intro g1 g2 l1 l2; exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
            (by simpa [Live, ← scanned, buried] using l2)
        · intro i t' h; simpa [Live, ← scanned, buried] using inv.covered i t' h
        · intro g' hc; exact inv.rootOwn g' (moved ▸ hc)
        · intro g' b' hc; rw [← scanned]; exact inv.rootBorrowers g' b' (moved ▸ hc)
        · intro g' b' hc; exact inv.rootUnlent g' b' (moved ▸ hc)
        · intro g' hc; rw [← scanned]; exact inv.rootWritten g' (moved ▸ hc)
        · intro g' w hc; rw [← scanned]; exact inv.workerPhase g' w (moved ▸ hc)
        · intro g' hc hret'
          obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret'
          exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
        · intro g' b' l; rw [← scanned, moved]; exact inv.reader g' b' (by simpa [Live, ← scanned, buried] using l)
        · intro g' b' i; rw [← scanned]; exact inv.readerLent g' b' i
        · intro i t' w h
          rcases List.mem_cons.mp h with h | h
          · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; exact mine
          · exact inv.seen i t' w h
        · intro i t' h
          have h' : (i, t', true) ∈ r.seen := by simpa using h
          refine ⟨(inv.wrote i t' h').1, fun g' l => ?_⟩
          rw [moved]; exact (inv.wrote i t' h').2 g' (by simpa [Live, ← scanned, buried] using l)
        · rw [← scanned]; exact inv.joins
        · simp [created']
    · rename_i tne
      have hact := guarded.2.resolve_left (fun h => tne h.1)
      have held : (((p.reader t g).getD (p.current g).id), t) ∈ past := by
        rcases hact.2.2 with own | lent
        · have wp := inv.workerPhase g t own tne
          cases hr : p.reader t g with
          | none => simpa [hr] using wp.2.2.2.1
          | some i => exact absurd (wp.2.2.2.2.2 t (inv.readerLent g t i hr)) hact.2.1
        · obtain ⟨_, _, at_, share⟩ := inv.reader g t alive lent hact.2.1
          simpa [at_] using share
      simp only [ended, Replay.after, Replay.next, List.append_nil]
      refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
        inv.rootReads, ?_, ?_, ?_, ?_⟩
      · intro i t' h; rw [← scanned]; exact inv.bound i t' h
      · intro g' l; exact inv.open_ g' (by simpa [Live, ← scanned, buried] using l)
      · intro g1 g2 l1 l2; exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
          (by simpa [Live, ← scanned, buried] using l2)
      · intro i t' h; simpa [Live, ← scanned, buried] using inv.covered i t' h
      · intro g' hc; exact inv.rootOwn g' (moved ▸ hc)
      · intro g' b' hc; rw [← scanned]; exact inv.rootBorrowers g' b' (moved ▸ hc)
      · intro g' b' hc; exact inv.rootUnlent g' b' (moved ▸ hc)
      · intro g' hc; rw [← scanned]; exact inv.rootWritten g' (moved ▸ hc)
      · intro g' w hc; rw [← scanned]; exact inv.workerPhase g' w (moved ▸ hc)
      · intro g' hc hret'
        obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret'
        exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
      · intro g' b' l; rw [← scanned, moved]; exact inv.reader g' b' (by simpa [Live, ← scanned, buried] using l)
      · intro g' b' i; rw [← scanned]; exact inv.readerLent g' b' i
      · intro i t' w h
        rcases List.mem_cons.mp h with h | h
        · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; exact held
        · exact inv.seen i t' w h
      · intro i t' h
        have h' : (i, t', true) ∈ r.seen := by simpa using h
        refine ⟨(inv.wrote i t' h').1, fun g' l => ?_⟩
        rw [moved]; exact (inv.wrote i t' h').2 g' (by simpa [Live, ← scanned, buried] using l)
      · rw [← scanned]; exact inv.joins
      · simp [created']
  case workerWrite t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have tne : t ≠ 0 := guarded.1
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.2.2.2.1⟩
    have wp := inv.workerPhase g t guarded.2.2.2.2 tne
    have at_ : p.reader t g = none := by
      cases hr : p.reader t g with
      | none => rfl
      | some i => exact absurd (wp.2.2.2.2.2 t (inv.readerLent g t i hr)) guarded.2.2.1
    simp only [Phases.step, tne, ite_false, at_, Option.getD_none, ended, Replay.after,
      Replay.next, List.append_nil]
    refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, ?_, ?_, ?_, ?_⟩
    · intro i t' h; rw [← scanned]; exact inv.bound i t' h
    · intro g' l; exact inv.open_ g' (by simpa [Live, ← scanned, buried] using l)
    · intro g1 g2 l1 l2; exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
        (by simpa [Live, ← scanned, buried] using l2)
    · intro i t' h; simpa [Live, ← scanned, buried] using inv.covered i t' h
    · intro g' hc; exact inv.rootOwn g' (moved ▸ hc)
    · intro g' b' hc; rw [← scanned]; exact inv.rootBorrowers g' b' (moved ▸ hc)
    · intro g' b' hc; exact inv.rootUnlent g' b' (moved ▸ hc)
    · intro g' hc; rw [← scanned]; exact inv.rootWritten g' (moved ▸ hc)
    · intro g' w hc; rw [← scanned]; exact inv.workerPhase g' w (moved ▸ hc)
    · intro g' hc hret'
      obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret'
      exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
    · intro g' b' l; rw [← scanned, moved]; exact inv.reader g' b' (by simpa [Live, ← scanned, buried] using l)
    · intro g' b' i; rw [← scanned]; exact inv.readerLent g' b' i
    · intro i t' w h
      rcases List.mem_cons.mp h with h | h
      · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; exact wp.2.2.2.1
      · exact inv.seen i t' w h
    · intro i t' h
      rcases List.mem_cons.mp h with h | h
      · simp only [Prod.mk.injEq] at h
        obtain ⟨rfl, rfl, _⟩ := h
        refine ⟨wp.2.2.2.2.1, fun g' l' same => ?_⟩
        have eq := inv.one g' g (by simpa [Live, ← scanned, buried] using l') alive same
        subst eq
        exact .inr (.inr fun h0 => tne (inv.mon.custSingle g' t' 0 guarded.2.2.2.2 (moved ▸ h0)))
      · refine ⟨(inv.wrote i t' h).1, fun g' l' => ?_⟩
        rw [moved]; exact (inv.wrote i t' h).2 g' (by simpa [Live, ← scanned, buried] using l')
    · rw [← scanned]; exact inv.joins
    · simp [created']
  case write g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1.1⟩
    simp only [Phases.step]
    split
    · exact inv_advance_root (written := true) (lent := false) inv mon' none' (by rw [← scanned]) (by rw [← scanned])
        buried moved (by simp [created', Phases.advance, Phases.put]) alive guarded.1.2 guarded.2
        (by simp [Phases.advance, Phases.put]) (fun g' => by simp [Phases.advance, Phases.put])
        (by simp [ended]) (.inl rfl) (by rw [← scanned]; exact fun _ _ h => h)
        (by rw [← scanned]; exact fun _ _ h => .inl h) (fun _ _ _ _ => rfl)
        (by rw [← scanned]; exact inv.readerLent) inv.rootReads
        (by intro i t' w h; simp only [Replay.after, Replay.next, List.mem_cons] at h
            rcases h with h | h
            · simp only [Prod.mk.injEq] at h; exact .inr ⟨h.1, h.2.1, fun _ => rfl⟩
            · exact .inl h)
        (by simp [Replay.after, Replay.next, ← scanned, inv.joins]) (by simp)
    · rename_i cond
      simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at cond
      have mine := inv.rootOwn g guarded.1.2 cond.1
      simp only [ended, Replay.after, Replay.next, Phases.put, List.append_nil]
      refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
        inv.rootReads, ?_, ?_, ?_, ?_⟩
      · intro i t' h; rw [← scanned]; exact inv.bound i t' h
      · intro g' l; by_cases eq : g' = g
        · subst eq; simp; exact inv.open_ g' (by simpa [Live, ← scanned, buried] using l)
        · simp [eq]; exact inv.open_ g' (by simpa [Live, ← scanned, buried] using l)
      · intro g1 g2 l1 l2 same
        have h1 : (if g1 = g then { p.current g with written := true } else p.current g1).id = (p.current g1).id := by
          split <;> (rename_i heq; try subst heq) <;> rfl
        have h2 : (if g2 = g then { p.current g with written := true } else p.current g2).id = (p.current g2).id := by
          split <;> (rename_i heq; try subst heq) <;> rfl
        rw [h1, h2] at same
        exact inv.one g1 g2 (by simpa [Live, ← scanned, buried] using l1)
          (by simpa [Live, ← scanned, buried] using l2) same
      · intro i t' h
        rcases inv.covered i t' h with h | ⟨g', l', rfl⟩
        · exact .inl h
        · exact .inr ⟨g', by simpa [Live, ← scanned, buried] using l', by by_cases eq : g' = g <;> simp [eq]⟩
      · intro g' hc hret; by_cases eq : g' = g
        · subst eq; simp at hret ⊢; exact inv.rootOwn g' (moved ▸ hc) hret
        · simp [eq] at hret ⊢; exact inv.rootOwn g' (moved ▸ hc) hret
      · intro g' b' hc hret; rw [← scanned]; by_cases eq : g' = g
        · subst eq; simp at hret ⊢; exact inv.rootBorrowers g' b' (moved ▸ hc) hret
        · simp [eq] at hret ⊢; exact inv.rootBorrowers g' b' (moved ▸ hc) hret
      · intro g' b' hc hret hunl; by_cases eq : g' = g
        · subst eq; simp at hret hunl ⊢; exact inv.rootUnlent g' b' (moved ▸ hc) hret hunl
        · simp [eq] at hret hunl ⊢; exact inv.rootUnlent g' b' (moved ▸ hc) hret hunl
      · intro g' hc hret hwr
        rw [← scanned]
        by_cases eq : g' = g
        · subst eq; simp [cond.2]; exact guarded.2
        · simp only [eq, ite_false] at hret hwr ⊢
          exact inv.rootWritten g' (moved ▸ hc) hret hwr
      · intro g' c hc cne
        have ne : g' ≠ g := fun eq => cne (inv.mon.custSingle g' c 0 (moved ▸ hc) (eq ▸ guarded.1.2))
        simp only [ne, ite_false]; rw [← scanned]; exact inv.workerPhase g' c (moved ▸ hc) cne
      · intro g' hc hret
        by_cases eq : g' = g
        · subst eq; simp [cond.1] at hret
        · simp only [eq, ite_false] at hret ⊢
          obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret
          exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
      · intro g' b' l hlb hnj
        rw [← scanned] at hlb hnj
        have ne : g' ≠ g := fun eq => hnj (guarded.2 b' (eq ▸ hlb))
        simp only [ne, ite_false, moved]
        exact inv.reader g' b' (by simpa [Live, ← scanned, buried] using l) hlb hnj
      · intro g' b' i; rw [← scanned]; exact inv.readerLent g' b' i
      · intro i t' w h
        rcases List.mem_cons.mp h with h | h
        · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; exact mine
        · exact inv.seen i t' w h
      · intro i t' h
        rcases List.mem_cons.mp h with h | h
        · simp only [Prod.mk.injEq] at h
          obtain ⟨rfl, rfl, _⟩ := h
          refine ⟨fun b' hmem => inv.rootUnlent g b' guarded.1.2 cond.1 cond.2 hmem, fun g' l' same => ?_⟩
          have hid : (if g' = g then { p.current g with written := true } else p.current g').id = (p.current g').id := by
            split <;> (rename_i heq; try subst heq) <;> rfl
          rw [hid] at same
          have eq := inv.one g' g (by simpa [Live, ← scanned, buried] using l') alive same
          subst eq; exact .inl (by simp)
        · refine ⟨(inv.wrote i t' h).1, fun g' l' same => ?_⟩
          have hid : (if g' = g then { p.current g with written := true } else p.current g').id = (p.current g').id := by
            split <;> (rename_i heq; try subst heq) <;> rfl
          rw [hid] at same
          by_cases eq : g' = g
          · subst eq; exact .inl (by simp)
          · simp only [eq, ite_false, moved]
            exact (inv.wrote i t' h).2 g' (by simpa [Live, ← scanned, buried] using l') same
      · rw [← scanned]; exact inv.joins
      · simp [created']
  case move c g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1.2.2.2.1⟩
    have cne : c ≠ 0 := guarded.1.1
    have h0 : (g, 0) ∈ d.custody := guarded.1.2.2.2.2.1
    have hcur : ∃ t, ((p.current g).id, t) ∈ past := inv_hasShare inv alive
    have hlive : ∀ g', Live d' g' ↔ Live d g' := by simp [Live, ← scanned, buried]
    simp only [Phases.step, ended, Replay.after, Replay.next, Phases.advance, Phases.put]
    refine ⟨mon', by dsimp only; have := inv.floor; omega, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, ?_, ?_, ?_, ?_⟩
    · intro i t' h
      rcases List.mem_append.mp h with h | h
      · obtain ⟨h1, h2⟩ := inv.bound i t' h
        exact ⟨by dsimp only; omega, fun le => by rw [← scanned]; exact h2 le⟩
      · simp only [List.mem_singleton, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        exact ⟨Nat.le_refl _, fun le => by have := inv.floor; omega⟩
    · intro i h
      rcases List.mem_cons.mp h with rfl | h
      · obtain ⟨t', ht⟩ := hcur; exact ⟨t', List.mem_append_left _ ht⟩
      · obtain ⟨t', ht⟩ := inv.gonePast i h; exact ⟨t', List.mem_append_left _ ht⟩
    · intro g' l'
      have l := (hlive g').mp l'
      by_cases eq : g' = g
      · subst eq; simp only [ite_true, List.mem_cons, not_or]
        refine ⟨by have := curLe g' l; omega, fun hg => ?_⟩
        obtain ⟨t', ht⟩ := inv.gonePast _ hg; exact freshNext t' ht
      · simp only [eq, ite_false, List.mem_cons, not_or]
        exact ⟨fun same => eq (inv.one g' g l alive same), inv.open_ g' l⟩
    · intro g1 g2 l1 l2 same
      have l1' := (hlive g1).mp l1; have l2' := (hlive g2).mp l2
      by_cases e1 : g1 = g <;> by_cases e2 : g2 = g
      · rw [e1, e2]
      · simp only [e1, e2, ite_true, ite_false] at same; have := curLe g2 l2'; omega
      · simp only [e1, e2, ite_true, ite_false] at same; have := curLe g1 l1'; omega
      · simp only [e1, e2, ite_false] at same; exact inv.one g1 g2 l1' l2' same
    · intro i t' h
      rcases List.mem_append.mp h with h | h
      · rcases inv.covered i t' h with h | ⟨g', l', rfl⟩
        · exact .inl (List.mem_cons_of_mem _ h)
        · by_cases eq : g' = g
          · subst eq; exact .inl (by simp)
          · exact .inr ⟨g', (hlive g').mpr l', by simp [eq]⟩
      · simp only [List.mem_singleton, Prod.mk.injEq] at h
        exact .inr ⟨g, (hlive g).mpr alive, by simp [h.1]⟩
    · intro g' hc hret
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact cne h.2.symm
        · simp only [List.mem_filter, decide_eq_true_eq] at h; exact h.2 eq
      have hc' : (g', 0) ∈ d.custody := by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact absurd h.1 ne
        · exact (List.mem_filter.mp h).1
      simp only [ne, ite_false] at hret ⊢
      exact List.mem_append_left _ (inv.rootOwn g' hc' hret)
    · intro g' b hc hret hmem
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact cne h.2.symm
        · simp only [List.mem_filter, decide_eq_true_eq] at h; exact h.2 eq
      have hc' : (g', 0) ∈ d.custody := by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact absurd h.1 ne
        · exact (List.mem_filter.mp h).1
      simp only [ne, ite_false] at hret hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · rw [← scanned]; exact inv.rootBorrowers g' b hc' hret hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
    · intro g' b hc hret hunl hmem
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact cne h.2.symm
        · simp only [List.mem_filter, decide_eq_true_eq] at h; exact h.2 eq
      have hc' : (g', 0) ∈ d.custody := by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact absurd h.1 ne
        · exact (List.mem_filter.mp h).1
      simp only [ne, ite_false] at hret hunl hmem
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact inv.rootUnlent g' b hc' hret hunl hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
    · intro g' hc hret hwr
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact cne h.2.symm
        · simp only [List.mem_filter, decide_eq_true_eq] at h; exact h.2 eq
      have hc' : (g', 0) ∈ d.custody := by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact absurd h.1 ne
        · exact (List.mem_filter.mp h).1
      simp only [ne, ite_false] at hret hwr ⊢
      rw [← scanned]; exact inv.rootWritten g' hc' hret hwr
    · intro g' w hc wne
      rw [moved] at hc
      by_cases eq : g' = g
      · subst eq
        have hwc : w = c := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact h.2
          · simp only [List.mem_filter, decide_eq_true_eq] at h; exact absurd rfl h.2
        subst hwc
        refine ⟨by simp, by simp, by simp, by simp, fun b hmem => ?_, by rw [← scanned]; exact guarded.2⟩
        simp only [ite_true] at hmem
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact absurd hmem (freshNext b)
        · simp at hmem; exact hmem
      · have hc' : (g', w) ∈ d.custody := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact absurd h.1 eq
          · exact (List.mem_filter.mp h).1
        simp only [eq, ite_false]
        obtain ⟨h1, h2, h3, h4, h5, h6⟩ := inv.workerPhase g' w hc' wne
        refine ⟨h1, h2, h3, List.mem_append_left _ h4, fun b hmem => ?_, by rw [← scanned]; exact h6⟩
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact h5 b hmem
        · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
          have := curLe g' (inv.mon.custLive g' w hc'); omega
    · intro g' hc hret
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact cne h.2.symm
        · simp only [List.mem_filter, decide_eq_true_eq] at h; exact h.2 eq
      have hc' : (g', 0) ∈ d.custody := by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact absurd h.1 ne
        · exact (List.mem_filter.mp h).1
      simp only [ne, ite_false] at hret ⊢
      obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' hc' hret
      refine ⟨h1, h2, ⟨w, wne, List.mem_append_left _ hp, fun b hmem => ?_, .inr (by rw [← scanned]; exact hj)⟩,
        by rw [← scanned]; exact hb⟩
      rcases List.mem_append.mp hmem with hmem | hmem
      · exact hu b hmem
      · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
        have := curLe g' (inv.mon.custLive g' 0 hc'); omega
    · intro g' b l' hlb hnj
      rw [← scanned] at hlb hnj
      have ne : g' ≠ g := fun eq => hnj (guarded.2 b (eq ▸ hlb))
      obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b ((hlive g').mp l') hlb hnj
      refine ⟨by rw [moved]; exact List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨h1, by simp [ne]⟩),
        by simp [ne, h2], by simp [ne, h3], by simp [ne, h4]⟩
    · intro g' b i; rw [← scanned]; exact inv.readerLent g' b i
    · intro i t' w h; exact List.mem_append_left _ (inv.seen i t' w h)
    · intro i t' h
      have old := inv.seen i t' true h
      have ne : i ≠ p.last + 1 := fun eq => freshNext t' (eq ▸ old)
      obtain ⟨hu, hd⟩ := inv.wrote i t' h
      refine ⟨fun b hmem => ?_, fun g' l' same => ?_⟩
      · rcases List.mem_append.mp hmem with hmem | hmem
        · exact hu b hmem
        · simp [ne] at hmem
      · by_cases eq : g' = g
        · simp only [eq, ite_true] at same; exact absurd same.symm ne
        · simp only [eq, ite_false] at same ⊢
          rcases hd g' ((hlive g').mp l') same with w | ret | nc
          · exact .inl w
          · exact .inr (.inl ret)
          · exact .inr (.inr fun hc => nc (by
              rw [moved] at hc
              rcases List.mem_cons.mp hc with hc | hc
              · simp only [Prod.mk.injEq] at hc; exact absurd hc.1 eq
              · exact (List.mem_filter.mp hc).1))
    · rw [← scanned]; exact inv.joins
    · simp only [created', inv.creating, guarded.1.2.2.2.2.2, ite_true]
  case moveBack c g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.2.2.2.1⟩
    have cne : c ≠ 0 := guarded.1
    have wp := inv.workerPhase g c guarded.2.2.2.2 cne
    have hlive : ∀ g', Live d' g' ↔ Live d g' := by simp [Live, ← scanned, buried]
    simp only [Phases.step, ended, Replay.after, Replay.next, Phases.put, List.append_nil]
    refine ⟨mon', inv.floor, ?_, inv.gonePast, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, inv.seen, ?_, ?_, ?_⟩
    · intro i t' h; rw [← scanned]; exact inv.bound i t' h
    · intro g' l'; by_cases eq : g' = g
      · subst eq; simp; exact inv.open_ g' ((hlive g').mp l')
      · simp [eq]; exact inv.open_ g' ((hlive g').mp l')
    · intro g1 g2 l1 l2 same
      have h1 : (if g1 = g then { p.current g with returned := true } else p.current g1).id = (p.current g1).id := by
        split <;> (rename_i heq; try subst heq) <;> rfl
      have h2 : (if g2 = g then { p.current g with returned := true } else p.current g2).id = (p.current g2).id := by
        split <;> (rename_i heq; try subst heq) <;> rfl
      rw [h1, h2] at same; exact inv.one g1 g2 ((hlive g1).mp l1) ((hlive g2).mp l2) same
    · intro i t' h
      rcases inv.covered i t' h with h | ⟨g', l', rfl⟩
      · exact .inl h
      · exact .inr ⟨g', (hlive g').mpr l', by by_cases eq : g' = g <;> simp [eq]⟩
    · intro g' hc hret
      by_cases eq : g' = g
      · subst eq; simp at hret
      · simp only [eq, ite_false] at hret ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact absurd h.1 eq
          · exact (List.mem_filter.mp h).1
        exact inv.rootOwn g' hc' hret
    · intro g' b hc hret
      by_cases eq : g' = g
      · subst eq; simp at hret
      · simp only [eq, ite_false] at hret ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact absurd h.1 eq
          · exact (List.mem_filter.mp h).1
        rw [← scanned]; exact inv.rootBorrowers g' b hc' hret
    · intro g' b hc hret hunl
      by_cases eq : g' = g
      · subst eq; simp at hret
      · simp only [eq, ite_false] at hret hunl ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact absurd h.1 eq
          · exact (List.mem_filter.mp h).1
        exact inv.rootUnlent g' b hc' hret hunl
    · intro g' hc hret hwr
      by_cases eq : g' = g
      · subst eq; simp at hret
      · simp only [eq, ite_false] at hret hwr ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact absurd h.1 eq
          · exact (List.mem_filter.mp h).1
        rw [← scanned]; exact inv.rootWritten g' hc' hret hwr
    · intro g' w hc wne
      rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact wne h.2
        · simp only [List.mem_filter, decide_eq_true_eq] at h; exact h.2 eq
      have hc' : (g', w) ∈ d.custody := by
        rcases List.mem_cons.mp hc with h | h
        · simp only [Prod.mk.injEq] at h; exact absurd h.1 ne
        · exact (List.mem_filter.mp h).1
      simp only [ne, ite_false]; rw [← scanned]; exact inv.workerPhase g' w hc' wne
    · intro g' hc hret
      by_cases eq : g' = g
      · subst eq
        refine ⟨by simp [wp.2.1], by simp [wp.2.2.1],
          ⟨c, cne, by simp [wp.2.2.2.1], by simpa using wp.2.2.2.2.1, .inl ret'⟩,
          by rw [← scanned]; exact wp.2.2.2.2.2⟩
      · simp only [eq, ite_false] at hret ⊢
        rw [moved] at hc
        have hc' : (g', 0) ∈ d.custody := by
          rcases List.mem_cons.mp hc with h | h
          · simp only [Prod.mk.injEq] at h; exact absurd h.1 eq
          · exact (List.mem_filter.mp h).1
        obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' hc' hret
        exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
    · intro g' b l' hlb hnj
      rw [← scanned] at hlb hnj
      have ne : g' ≠ g := fun eq => hnj (wp.2.2.2.2.2 b (eq ▸ hlb))
      obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b ((hlive g').mp l') hlb hnj
      refine ⟨by rw [moved]; exact List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨h1, by simp [ne]⟩),
        by simp [ne, h2], by simp [ne, h3], by simp [ne, h4]⟩
    · intro g' b i; rw [← scanned]; exact inv.readerLent g' b i
    · intro i t' h
      refine ⟨(inv.wrote i t' h).1, fun g' l' same => ?_⟩
      by_cases eq : g' = g
      · subst eq; exact .inr (.inl (by simp))
      · simp only [eq, ite_false] at same ⊢
        rcases (inv.wrote i t' h).2 g' ((hlive g').mp l') same with w | ret | nc
        · exact .inl w
        · exact .inr (.inl ret)
        · exact .inr (.inr fun hc => nc (by
            rw [moved] at hc
            rcases List.mem_cons.mp hc with hc | hc
            · simp only [Prod.mk.injEq] at hc; exact absurd hc.1 eq
            · exact (List.mem_filter.mp hc).1))
    · rw [← scanned]; exact inv.joins
    · simp [created']
  case lend b g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    rename_i windows
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    have child : b ≠ 0 := fun h => inv.mon.root (h ▸ windows.1)
    simp only [Phases.step]
    split
    · rename_i cond
      have back : ∀ b', (g, b') ∈ d.scan.lent → b' ∈ d.scan.joined := by
        rcases Bool.or_eq_true_iff.mp cond with hret | hwr
        · exact (inv.returnedPhase g guarded.2 hret).2.2.2
        · by_cases hret : (p.current g).returned = true
          · exact (inv.returnedPhase g guarded.2 hret).2.2.2
          · exact (inv.rootWritten g guarded.2 (by simpa using hret) hwr).2
      exact inv_advance_root (written := false) (lent := true) inv mon' none' (by rw [← scanned]) (by rw [← scanned])
        buried moved (by simp [created', Phases.serve, Phases.advance, Phases.put]) alive guarded.2 back
        (by simp [Phases.serve, Phases.advance, Phases.put])
        (fun g' => by simp [Phases.serve, Phases.advance, Phases.put])
        (by simp [ended])
        (.inr ⟨b, child, rfl, rfl, by rw [← scanned]; simp⟩)
        (by rw [← scanned]; exact fun _ _ h => List.mem_cons_of_mem _ h)
        (by intro g' b' h; rw [← scanned] at h
            rcases List.mem_cons.mp h with h | h
            · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl⟩ := h
              exact .inr ⟨rfl, by simp, by simp [Phases.serve]⟩
            · exact .inl h)
        (fun g' b' old hnj => by
          have ne : g' ≠ g := fun eq => hnj (back b' (eq ▸ old))
          simp [Phases.serve, Phases.advance, Phases.put, ne])
        (by intro g' b' i h; rw [← scanned]
            simp only [Phases.serve, Phases.advance, Phases.put] at h
            split at h
            · rename_i heq; simp [heq.1, heq.2]
            · exact List.mem_cons_of_mem _ (inv.readerLent g' b' i h))
        (by intro g'; simp [Phases.serve, Phases.advance, Phases.put, child.symm, inv.rootReads])
        (by intro i t' w h; simp only [Replay.after, Replay.next, List.mem_cons] at h
            rcases h with h | h
            · simp only [Prod.mk.injEq] at h; exact .inr ⟨h.1, h.2.1, fun hw => by cases h.2.2.symm.trans hw⟩
            · exact .inl h)
        (by simp [Replay.after, Replay.next, ← scanned, inv.joins]) (by simp)
    · rename_i cond
      simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at cond
      have mine := inv.rootOwn g guarded.2 cond.1
      have hlive : ∀ g', Live d' g' ↔ Live d g' := by simp [Live, ← scanned, buried]
      simp only [ended, Replay.after, Replay.next, Phases.put, Phases.serve]
      refine ⟨mon', inv.floor, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
      · intro i t' h
        rcases List.mem_append.mp h with h | h
        · rw [← scanned]; exact inv.bound i t' h
        · simp only [List.mem_singleton, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          rw [← scanned]; exact inv.bound _ 0 mine
      · intro i h; obtain ⟨t', ht⟩ := inv.gonePast i h; exact ⟨t', List.mem_append_left _ ht⟩
      · intro g' l'; by_cases eq : g' = g
        · subst eq; simp; exact inv.open_ g' ((hlive g').mp l')
        · simp [eq]; exact inv.open_ g' ((hlive g').mp l')
      · intro g1 g2 l1 l2 same
        have h1 : (if g1 = g then { p.current g with lent := true } else p.current g1).id = (p.current g1).id := by
          split <;> (rename_i heq; try subst heq) <;> rfl
        have h2 : (if g2 = g then { p.current g with lent := true } else p.current g2).id = (p.current g2).id := by
          split <;> (rename_i heq; try subst heq) <;> rfl
        rw [h1, h2] at same; exact inv.one g1 g2 ((hlive g1).mp l1) ((hlive g2).mp l2) same
      · intro i t' h
        rcases List.mem_append.mp h with h | h
        · rcases inv.covered i t' h with h | ⟨g', l', rfl⟩
          · exact .inl h
          · exact .inr ⟨g', (hlive g').mpr l', by by_cases eq : g' = g <;> simp [eq]⟩
        · simp only [List.mem_singleton, Prod.mk.injEq] at h
          exact .inr ⟨g, (hlive g).mpr alive, by simp [h.1]⟩
      · intro g' hc hret; by_cases eq : g' = g
        · subst eq; simp at hret ⊢; exact .inl (inv.rootOwn g' (moved ▸ hc) hret)
        · simp [eq] at hret ⊢; exact .inl (inv.rootOwn g' (moved ▸ hc) hret)
      · intro g' b' hc hret hmem
        rw [← scanned]
        by_cases eq : g' = g
        · subst eq; simp only [ite_true] at hmem
          rcases List.mem_append.mp hmem with hmem | hmem
          · exact (inv.rootBorrowers g' b' (moved ▸ hc) cond.1 hmem).imp id (List.mem_cons_of_mem _)
          · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
            exact .inr (by simp [hmem.2])
        · simp only [eq, ite_false] at hret hmem
          rcases List.mem_append.mp hmem with hmem | hmem
          · exact (inv.rootBorrowers g' b' (moved ▸ hc) hret hmem).imp id (List.mem_cons_of_mem _)
          · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
            exact absurd (inv.one g' g (inv.mon.custLive g' 0 (moved ▸ hc)) alive hmem.1) eq
      · intro g' b' hc hret hunl hmem
        by_cases eq : g' = g
        · subst eq; simp at hunl
        · simp only [eq, ite_false] at hret hunl hmem
          rcases List.mem_append.mp hmem with hmem | hmem
          · exact inv.rootUnlent g' b' (moved ▸ hc) hret hunl hmem
          · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
            exact absurd (inv.one g' g (inv.mon.custLive g' 0 (moved ▸ hc)) alive hmem.1) eq
      · intro g' hc hret hwr
        by_cases eq : g' = g
        · subst eq; simp [cond.2] at hwr
        · simp only [eq, ite_false] at hret hwr ⊢
          obtain ⟨h1, h2⟩ := inv.rootWritten g' (moved ▸ hc) hret hwr
          refine ⟨h1, fun b' hlb => ?_⟩
          rw [← scanned] at hlb ⊢
          rcases List.mem_cons.mp hlb with hlb | hlb
          · simp only [Prod.mk.injEq] at hlb; exact absurd hlb.1 eq
          · exact h2 b' hlb
      · intro g' c hc cne
        have ne : g' ≠ g := fun eq => cne (inv.mon.custSingle g' c 0 (moved ▸ hc) (eq ▸ guarded.2))
        simp only [ne, ite_false]
        obtain ⟨h1, h2, h3, h4, h5, h6⟩ := inv.workerPhase g' c (moved ▸ hc) cne
        refine ⟨h1, h2, h3, List.mem_append_left _ h4, fun b' hmem => ?_, fun b' hlb => ?_⟩
        · rcases List.mem_append.mp hmem with hmem | hmem
          · exact h5 b' hmem
          · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
            exact absurd (inv.one g' g (inv.mon.custLive g' c (moved ▸ hc)) alive hmem.1) ne
        · rw [← scanned] at hlb ⊢
          rcases List.mem_cons.mp hlb with hlb | hlb
          · simp only [Prod.mk.injEq] at hlb; exact absurd hlb.1 ne
          · exact h6 b' hlb
      · intro g' hc hret
        by_cases eq : g' = g
        · subst eq; simp [cond.1] at hret
        · simp only [eq, ite_false] at hret ⊢
          obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (moved ▸ hc) hret
          refine ⟨h1, h2, ⟨w, wne, List.mem_append_left _ hp, fun b' hmem => ?_,
            .inr (by rw [← scanned]; exact hj)⟩, fun b' hlb => ?_⟩
          · rcases List.mem_append.mp hmem with hmem | hmem
            · exact hu b' hmem
            · simp only [List.mem_singleton, Prod.mk.injEq] at hmem
              exact absurd (inv.one g' g (inv.mon.custLive g' 0 (moved ▸ hc)) alive hmem.1) eq
          · rw [← scanned] at hlb ⊢
            rcases List.mem_cons.mp hlb with hlb | hlb
            · simp only [Prod.mk.injEq] at hlb; exact absurd hlb.1 eq
            · exact hb b' hlb
      · intro g' b' l' hlb hnj
        rw [← scanned] at hlb hnj
        rcases List.mem_cons.mp hlb with hlb | hlb
        · simp only [Prod.mk.injEq] at hlb; obtain ⟨rfl, rfl⟩ := hlb
          exact ⟨moved ▸ guarded.2, by simp [cond.1], by simp, by simp⟩
        · obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b' ((hlive g').mp l') hlb hnj
          refine ⟨moved ▸ h1, by by_cases eq : g' = g <;> simp [eq, h2, cond.1], ?_, ?_⟩
          · by_cases heq : b' = b ∧ g' = g
            · simp [heq.1, heq.2]
            · simp only [heq, ite_false, h3]
              by_cases eq : g' = g <;> simp [eq]
          · by_cases eq : g' = g
            · subst eq; simp [h4]
            · simp [eq, h4]
      · intro g' b' i h; rw [← scanned]
        dsimp only at h
        split at h
        · rename_i heq; simp [heq.1, heq.2]
        · exact List.mem_cons_of_mem _ (inv.readerLent g' b' i h)
      · intro g'; simp [child.symm, inv.rootReads]
      · intro i t' w h
        rcases List.mem_cons.mp h with h | h
        · simp only [Prod.mk.injEq] at h; obtain ⟨rfl, rfl, _⟩ := h; exact List.mem_append_left _ mine
        · exact List.mem_append_left _ (inv.seen i t' w h)
      · intro i t' h
        have h' : (i, t', true) ∈ r.seen := by simpa using h
        have ne : (p.current g).id ≠ i := fun same => by
          rcases (inv.wrote i t' h').2 g alive same with w | ret | nc
          · rw [cond.2] at w; cases w
          · rw [cond.1] at ret; cases ret
          · exact nc guarded.2
        obtain ⟨hu, hd⟩ := inv.wrote i t' h'
        refine ⟨fun b' hmem => ?_, fun g' l' same => ?_⟩
        · rcases List.mem_append.mp hmem with hmem | hmem
          · exact hu b' hmem
          · simp [ne.symm] at hmem
        · by_cases eq : g' = g
          · simp only [eq, ite_true] at same; exact absurd same ne
          · simp only [eq, ite_false] at same ⊢
            rw [moved]; exact hd g' ((hlive g').mp l') same
      · rw [← scanned]; exact inv.joins
      · simp [created']
  case destroy t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Mon.create] at created'; simp only [Fact.returns] at ret'
    simp only [Bool.and_eq_true, decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1.2.1⟩
    have hcur : ∃ t', ((p.current g).id, t') ∈ past := inv_hasShare inv alive
    have liveOld : ∀ g', Live d' g' → Live d g' ∧ g' ≠ g := fun g' l' => by
      simp only [Live, ← scanned, buried, List.mem_cons, not_or] at l'
      exact ⟨⟨l'.1, l'.2.2⟩, l'.2.1⟩
    have custOld : ∀ g' c, (g', c) ∈ d'.custody → (g', c) ∈ d.custody ∧ g' ≠ g := fun g' c hc => by
      rw [moved] at hc
      have := List.mem_filter.mp hc
      exact ⟨this.1, decide_eq_true_eq.mp this.2⟩
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    refine ⟨mon', inv.floor, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_,
      inv.rootReads, inv.seen, ?_, ?_, ?_⟩
    · intro i t' h; rw [← scanned]; exact inv.bound i t' h
    · intro i h
      rcases List.mem_cons.mp h with rfl | h
      · exact hcur
      · exact inv.gonePast i h
    · intro g' l'
      obtain ⟨l, ne⟩ := liveOld g' l'
      simp only [List.mem_cons, not_or]
      exact ⟨fun same => ne (inv.one g' g l alive same), inv.open_ g' l⟩
    · intro g1 g2 l1 l2 same
      exact inv.one g1 g2 (liveOld g1 l1).1 (liveOld g2 l2).1 same
    · intro i t' h
      rcases inv.covered i t' h with h | ⟨g', l', rfl⟩
      · exact .inl (List.mem_cons_of_mem _ h)
      · by_cases eq : g' = g
        · subst eq; exact .inl (by simp)
        · exact .inr ⟨g', ⟨by rw [← scanned]; exact l'.1, by rw [buried]; simp [eq, l'.2]⟩, rfl⟩
    · intro g' hc; exact inv.rootOwn g' (custOld g' 0 hc).1
    · intro g' b hc; rw [← scanned]; exact inv.rootBorrowers g' b (custOld g' 0 hc).1
    · intro g' b hc; exact inv.rootUnlent g' b (custOld g' 0 hc).1
    · intro g' hc; rw [← scanned]; exact inv.rootWritten g' (custOld g' 0 hc).1
    · intro g' w hc; rw [← scanned]; exact inv.workerPhase g' w (custOld g' w hc).1
    · intro g' hc hret
      obtain ⟨h1, h2, ⟨w, wne, hp, hu, hj⟩, hb⟩ := inv_ret_joined inv none' (custOld g' 0 hc).1 hret
      exact ⟨h1, h2, ⟨w, wne, hp, hu, .inr (by rw [← scanned]; exact hj)⟩, by rw [← scanned]; exact hb⟩
    · intro g' b l' hlb hnj
      obtain ⟨l, ne⟩ := liveOld g' l'
      rw [← scanned] at hlb hnj
      obtain ⟨h1, h2, h3, h4⟩ := inv.reader g' b l hlb hnj
      exact ⟨by rw [moved]; exact List.mem_filter.mpr ⟨h1, by simp [ne]⟩, h2, h3, h4⟩
    · intro g' b i; rw [← scanned]; exact inv.readerLent g' b i
    · intro i t' h
      refine ⟨(inv.wrote i t' h).1, fun g' l' same => ?_⟩
      obtain ⟨l, ne⟩ := liveOld g' l'
      rcases (inv.wrote i t' h).2 g' l same with w | ret | nc
      · exact .inl w
      · exact .inr (.inl ret)
      · exact .inr (.inr fun hc => nc (custOld g' 0 hc).1)
    · rw [← scanned]; exact inv.joins
    · simp [created']

/-! ## Shares still to come -/

/-- No later fact can share phase `i`: it is behind the counter, and a
generation still using it has written it, returned it, or is held by a worker. -/
structure Shut (top : Nat) (p : Phases) (d : Mon) (i : Nat) : Prop where
  behind : i ≤ p.last
  first : i ≤ top → i ∈ d.scan.created
  dirty : ∀ g, Live d g → (p.current g).id = i →
    (p.current g).written = true ∨ (p.current g).returned = true ∨ (g, 0) ∉ d.custody

private theorem shut_step {top : Nat} {p : Phases} {d d' : Mon} {f : Fact} {next : Option Fact}
    {i : Nat} (shut : Shut top p d i) (stepped : d.step f = some d')
    (low : ∀ g, f = .create g → g ≤ top) :
    Shut top (p.step f next).1 d' i ∧ ∀ b, (i, b) ∉ (p.step f next).2.2 := by
  obtain ⟨scanned, guarded, buried, moved, c_, r_⟩ := step_parts stepped
  clear c_ r_
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait_, guarded⟩ := guarded
  clear wait_
  obtain ⟨behind, first, dirty⟩ := shut
  cases f
  case create g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    have ne : i ≠ g := fun h => fresh (h ▸ first (h.symm ▸ low g rfl))
    refine ⟨⟨behind, fun h => by rw [← scanned]; exact List.mem_cons_of_mem _ (first h), ?_⟩,
      by simp [ne]⟩
    intro g' live same
    dsimp only [Phases.put] at same ⊢
    by_cases eq : g' = g
    · simp [eq] at same; exact absurd same.symm ne
    · simp only [eq, ite_false] at same ⊢
      have l : Live d g' := by
        simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at live; exact live
      rcases dirty g' l same with w | ret | nc
      · exact .inl w
      · exact .inr (.inl ret)
      · exact .inr (.inr fun hc => nc (by rw [moved] at hc; exact (List.mem_cons.mp hc).resolve_left (by simp [eq])))
  case workerCreate t g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have tne : t ≠ 0 := guarded.1
    have ne : i ≠ p.last + 1 := by omega
    simp only [tne, ite_false]
    refine ⟨⟨by dsimp only; omega, fun h => by rw [← scanned]; exact List.mem_cons_of_mem _ (first h), ?_⟩,
      by simp [ne]⟩
    intro g' live same
    dsimp only [Phases.put] at same ⊢
    by_cases eq : g' = g
    · simp [eq] at same; exact absurd same.symm ne
    · simp only [eq, ite_false] at same ⊢
      have l : Live d g' := by
        simp only [Live, ← scanned, buried, List.mem_cons, eq, false_or] at live; exact live
      rcases dirty g' l same with w | ret | nc
      · exact .inl w
      · exact .inr (.inl ret)
      · exact .inr (.inr fun hc => nc (by rw [moved] at hc; exact (List.mem_cons.mp hc).resolve_left (by simp [eq])))
  case spawn c =>
    simp only [scanStep, Except.ok.injEq] at scanned; simp only [bury] at buried
    simp only [transfer] at moved; simp only [Phases.step]
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    intro g' live same; rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
  case join c =>
    simp only [scanStep, Except.ok.injEq] at scanned; simp only [bury] at buried
    simp only [transfer] at moved; simp only [Phases.step]
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    intro g' live same; rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
  case giveBack b g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    have ne : i ≠ p.last + 1 := by omega
    split
    · refine ⟨⟨by simp [Phases.advance, Phases.put]; omega,
        by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
      intro g' live same
      dsimp only [Phases.advance, Phases.put] at same ⊢
      by_cases eq : g' = g
      · simp [eq] at same; omega
      · simp only [eq, ite_false] at same ⊢
        rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
    · refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
      intro g' live same; rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
  case access t g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    have ne : i ≠ p.last + 1 := by omega
    split
    · split
      · refine ⟨⟨by simp [Phases.advance, Phases.put]; omega,
          by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
        intro g' live same
        dsimp only [Phases.advance, Phases.put] at same ⊢
        by_cases eq : g' = g
        · simp [eq] at same; omega
        · simp only [eq, ite_false] at same ⊢
          rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
      · refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
        intro g' live same; rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
    · refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
      intro g' live same; rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
  case workerWrite t g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have tne : t ≠ 0 := guarded.1
    simp only [tne, ite_false]
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    intro g' live same; rw [moved]; exact dirty g' (by simpa [Live, ← scanned, buried] using live) same
  case destroy t g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    intro g' live same
    simp only [Live, ← scanned, buried, List.mem_cons, not_or] at live
    rcases dirty g' ⟨live.1, live.2.2⟩ same with w | ret | nc
    · exact .inl w
    · exact .inr (.inl ret)
    · exact .inr (.inr fun hc => nc (by rw [moved] at hc; exact (List.mem_filter.mp hc).1))
  case write g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    have ne : i ≠ p.last + 1 := by omega
    have live' : ∀ g', Live d' g' → Live d g' := by simp [Live, ← scanned, buried]
    split
    · refine ⟨⟨by simp [Phases.advance, Phases.put]; omega,
        by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
      intro g' live same
      dsimp only [Phases.advance, Phases.put] at same ⊢
      by_cases eq : g' = g
      · simp [eq] at same; omega
      · simp only [eq, ite_false] at same ⊢
        rw [moved]; exact dirty g' (live' g' live) same
    · refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
      intro g' live same
      dsimp only [Phases.put] at same ⊢
      by_cases eq : g' = g
      · subst eq; simp
      · simp only [eq, ite_false] at same ⊢
        rw [moved]; exact dirty g' (live' g' live) same
  case move c g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    have ne : i ≠ p.last + 1 := by omega
    have live' : ∀ g', Live d' g' → Live d g' := by simp [Live, ← scanned, buried]
    refine ⟨⟨by simp [Phases.advance, Phases.put]; omega,
      by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
    intro g' live same
    dsimp only [Phases.advance, Phases.put] at same ⊢
    by_cases eq : g' = g
    · simp [eq] at same; omega
    · simp only [eq, ite_false] at same ⊢
      rcases dirty g' (live' g' live) same with w | ret | nc
      · exact .inl w
      · exact .inr (.inl ret)
      · exact .inr (.inr fun hc => nc (by
          rw [moved] at hc
          rcases List.mem_cons.mp hc with hc | hc
          · simp only [Prod.mk.injEq] at hc; exact absurd hc.1 eq
          · exact (List.mem_filter.mp hc).1))
  case moveBack c g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    have live' : ∀ g', Live d' g' → Live d g' := by simp [Live, ← scanned, buried]
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    intro g' live same
    dsimp only [Phases.put] at same ⊢
    by_cases eq : g' = g
    · subst eq; simp
    · simp only [eq, ite_false] at same ⊢
      rcases dirty g' (live' g' live) same with w | ret | nc
      · exact .inl w
      · exact .inr (.inl ret)
      · exact .inr (.inr fun hc => nc (by
          rw [moved] at hc
          rcases List.mem_cons.mp hc with hc | hc
          · simp only [Prod.mk.injEq] at hc; exact absurd hc.1 eq
          · exact (List.mem_filter.mp hc).1))
  case lend b g =>
    simp only [scanStep] at scanned; simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step]
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have ne : i ≠ p.last + 1 := by omega
    have live' : ∀ g', Live d' g' → Live d g' := by simp [Live, ← scanned, buried]
    split
    · refine ⟨⟨by simp [Phases.serve, Phases.advance, Phases.put]; omega,
        by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
      intro g' live same
      dsimp only [Phases.serve, Phases.advance, Phases.put] at same ⊢
      by_cases eq : g' = g
      · simp [eq] at same; omega
      · simp only [eq, ite_false] at same ⊢
        rw [moved]; exact dirty g' (live' g' live) same
    · rename_i cond
      simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at cond
      have neCur : i ≠ (p.current g).id := fun h => by
        rcases dirty g ⟨Decidable.not_not.mp made, guarded.1⟩ h.symm with w | ret | nc
        · rw [cond.2] at w; cases w
        · rw [cond.1] at ret; cases ret
        · exact nc guarded.2
      refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp [neCur]⟩
      intro g' live same
      dsimp only [Phases.serve, Phases.put] at same ⊢
      by_cases eq : g' = g
      · simp [eq] at same; exact absurd same.symm neCur
      · simp only [eq, ite_false] at same ⊢
        rw [moved]; exact dirty g' (live' g' live) same

private theorem mon_cons {d last : Mon} {f : Fact} {rest : List Fact}
    (ok : d.run (f :: rest) = some last) : ∃ next, d.step f = some next ∧
      next.run rest = some last := by
  simp only [Mon.run] at ok
  cases stepped : d.step f with
  | none => simp [stepped] at ok
  | some next => exact ⟨next, rfl, by simpa [stepped] using ok⟩

private theorem shut_shares {top : Nat} (rest : List Fact) :
    ∀ {p : Phases} {d last : Mon} {i : Nat}, Shut top p d i → d.run rest = some last →
      (∀ g, .create g ∈ rest → g ≤ top) → ∀ b, (i, b) ∉ (p.lower rest).2 := by
  induction rest with
  | nil => intro p d last i _ _ _ b h; simp [Phases.lower] at h
  | cons f rest ih =>
    intro p d last i shut ok low b h
    obtain ⟨next, stepped, ran⟩ := mon_cons ok
    obtain ⟨shut', now⟩ := shut_step shut stepped fun g h => low g (by simp [h])
    simp only [Phases.lower, List.mem_append] at h
    rcases h with h | h
    · exact now b h
    · exact ih shut' ran (fun g h => low g (List.mem_cons_of_mem _ h)) b h

/-! ## The replay -/

/-- The checker's lifetime state after some facts; `S` is every share of the
whole program and `O` is every phase's initial custodian. -/
structure Sim (S O : List (Nat × Nat)) (past : List (Nat × Nat)) (p : Phases) (d : Mon)
    (gone : List Nat) (life : Lifetime.State) : Prop where
  known : life.knownTasks = d.scan.spawned ++ [0]
  terminal : life.terminalTasks = d.scan.joined
  parents : life.parents = d.scan.spawned.map fun c => (c, 0)
  dead : life.destroyedResources = gone
  guards : life.guardHolders = []
  holders : life.permissionHolders = S
  custody : ∀ i t, (i, t) ∈ life.custody ↔
    i ∉ gone ∧
    ((∃ g, Live d g ∧ (p.current g).id = i ∧ (g, t) ∈ d.custody) ∨
     ((∀ s, (i, s) ∉ past) ∧ (i, t) ∈ O))

private theorem sim_destroy_phase {S O past : List (Nat × Nat)} {p : Phases} {d : Mon}
    {gone : List Nat} {life : Lifetime.State} {t i : Nat}
    (sim : Sim S O past p d gone life) (active : life.Active t)
    (fresh : i ∉ gone) (owned : (i, t) ∈ life.custody)
    (back : ∀ b, (i, b) ∈ S → b = t ∨ b ∈ d.scan.joined) :
    Lifetime.step life (.destroy t i true) =
      some { life with
        destroyedResources := i :: life.destroyedResources
        custody := life.custody.filter fun entry => decide (entry.1 ≠ i) } := by
  have quiet : life.OtherAuthorityQuiescent t i := by
    refine ⟨?_, by simp [sim.guards]⟩
    simp only [List.all_eq_true, decide_eq_true_eq, sim.holders, sim.terminal]
    rintro ⟨i', b⟩ held
    by_cases eq : i' = i
    · subst eq; exact .inr (back b held)
    · exact .inl eq
  have live : life.Live i := by simpa [Lifetime.State.Live, sim.dead] using fresh
  simp only [Lifetime.step, active, live, owned, quiet, and_self, ite_true]

private theorem sim_transfer_phase {life : Lifetime.State} {sender to i : Nat}
    (actS : life.Active sender) (actT : life.Active to) (live : life.Live i)
    (owned : (i, sender) ∈ life.custody) :
    Lifetime.step life (.transfer sender to i true) =
      some { life with
        custody := (i, to) :: life.custody.filter fun entry => decide (entry.1 ≠ i) } := by
  simp only [Lifetime.step, actS, actT, live, owned, and_self, ite_true]

private def openedHolder : Fact → Nat → Nat
  | .move _ _, _ => 0
  | _, t => t

private theorem life_step {top : Nat} {past S O : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {next : Option Fact} {life : Lifetime.State}
    (inv : Inv top past p d gone r) (stepped : d.step f = some d')
    (sim : Sim S O past p d gone life)
    (low : ∀ g, f = .create g → g ≤ top)
    (oUniq : ∀ i a b, (i, a) ∈ O → (i, b) ∈ O → a = b)
    (oNew : ∀ i t, (p.step f next).2.2 = (i, t) :: ((p.step f next).2.2).tail →
      (∀ s, (i, s) ∉ past) →
      (i, openedHolder f t) ∈ O)
    (retSync : ∀ c g, f = .moveBack c g → next = some (.join c))
    (quiet : ∀ t i, .destroy t i ∈ (p.step f next).2.1 →
      ∀ b, (i, b) ∈ S → b = t ∨ b ∈ d.scan.joined) :
    ∃ life', Lifetime.run life (r.events (p.step f next).2.1) = some life' ∧
      Sim S O (past ++ (p.step f next).2.2) (p.step f next).1 d'
        (ended gone (p.step f next).2.1) life' := by
  obtain ⟨scanned, guarded, buried, moved, created', ret'⟩ := step_parts stepped
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait_, guarded⟩ := guarded
  have active0 : life.Active 0 := by
    simp only [Lifetime.State.Active, sim.known, sim.terminal]
    exact ⟨by simp, fun h => inv.mon.root (inv.mon.joinedSpawned 0 h)⟩
  have activeOf {t : Nat} (h : t ∈ d.scan.spawned ∧ t ∉ d.scan.joined) : life.Active t := by
    simp only [Lifetime.State.Active, sim.known, sim.terminal]
    exact ⟨by simp [h.1], h.2⟩
  have reach {t i : Nat} (act : life.Active t) (h : i ∉ gone) :
      Lifetime.step life (.access t i) = some life := by
    have live : life.Live i := by simpa [Lifetime.State.Live, sim.dead] using h
    simp [Lifetime.step, act, live]
  have freshNext : ∀ b, (p.last + 1, b) ∉ past := fun b h => by have := (inv.bound _ _ h).1; omega
  have curLe : ∀ g, Live d g → (p.current g).id ≤ p.last := fun g l => by
    obtain ⟨t, ht⟩ := inv_hasShare inv l; exact (inv.bound _ _ ht).1
  have freshGone : p.last + 1 ∉ gone := fun h => by
    obtain ⟨t, ht⟩ := inv.gonePast _ h; exact freshNext t ht
  -- Ending the current phase of a generation whose custodian is `t` and whose
  -- other holders are all joined.
  have finish {t g : Nat} (act : life.Active t) (live : Live d g) (held : (g, t) ∈ d.custody)
      (back : ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined)
      (none' : d.returning = none)
      (here : .destroy t (p.current g).id ∈ (p.step f next).2.1) :
      Lifetime.step life (r.event (.destroy t (p.current g).id)) =
        some { life with
          destroyedResources := (p.current g).id :: life.destroyedResources
          custody := life.custody.filter fun entry => decide (entry.1 ≠ (p.current g).id) } := by
    have shares : ∀ b, ((p.current g).id, b) ∈ past → b = t ∨ b ∈ d.scan.joined := by
      intro b h
      by_cases zero : t = 0
      · subst zero
        cases hret : (p.current g).returned with
        | false => exact (inv.rootBorrowers g b held hret h).imp id (back b)
        | true =>
          obtain ⟨_, _, ⟨w, _, _, hu, hj⟩, _⟩ := inv_ret_joined inv none' held hret
          exact .inr (hu b h ▸ hj)
      · exact .inl ((inv.workerPhase g t held zero).2.2.2.2.1 b h)
    have ordered : (r.seen.all fun a =>
        decide (a.1 ≠ (p.current g).id ∨ a.2.1 = t ∨ a.2.1 ∈ r.joined)) = true := by
      simp only [List.all_eq_true, decide_eq_true_eq, inv.joins]
      rintro ⟨i, u, w⟩ h
      by_cases eq : i = (p.current g).id
      · subst eq; exact .inr (shares u (inv.seen _ _ _ h))
      · exact .inl eq
    have owned : ((p.current g).id, t) ∈ life.custody :=
      (sim.custody _ _).mpr ⟨inv.open_ g live, .inl ⟨g, live, rfl, held⟩⟩
    simp only [Replay.event, ordered]
    exact sim_destroy_phase sim act (inv.open_ g live) owned (quiet t (p.current g).id here)
  -- Helper: advancing `g` to a fresh root phase `p.last + 1` after ending `(p.current g).id`.
  have advRoot {g : Nat} {written lent : Bool} {p' : Phases}
      (alive : Live d g) (h0 : (g, 0) ∈ d.custody)
      (back : ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined)
      (none' : d.returning = none)
      (hscan_c : d'.scan.created = d.scan.created)
      (hscan_s : d'.scan.spawned = d.scan.spawned)
      (hscan_j : d'.scan.joined = d.scan.joined)
      (hdead : d'.dead = d.dead) (hcust : d'.custody = d.custody)
      (hp'cur : ∀ g', p'.current g' = if g' = g then ⟨p.last + 1, written, lent, false⟩ else p.current g')
      (hmov : (p.step f next).2.1 = [.destroy 0 (p.current g).id, .access 0 (p.last + 1) written])
      (hsh : (p.step f next).2.2 = (p.last + 1, 0) :: ((p.step f next).2.2).tail)
      (hsh_id : ∀ i' s, (i', s) ∈ (p.step f next).2.2 → i' = p.last + 1)
      (hO0 : (p.last + 1, 0) ∈ O) :
      ∃ life', Lifetime.run life (r.events (p.step f next).2.1) = some life' ∧
        Sim S O (past ++ (p.step f next).2.2) p' d'
          (ended gone (p.step f next).2.1) life' := by
    have took := finish active0 alive h0 back none' (by simp [hmov])
    let life' : Lifetime.State :=
      { life with
        destroyedResources := (p.current g).id :: life.destroyedResources
        custody := life.custody.filter fun entry => decide (entry.1 ≠ (p.current g).id) }
    have act' : life'.Active 0 := by
      simp only [life', Lifetime.State.Active, sim.known, sim.terminal]
      exact ⟨by simp, fun h => inv.mon.root (inv.mon.joinedSpawned 0 h)⟩
    have hneNext : p.last + 1 ≠ (p.current g).id := by have := curLe g alive; omega
    have liveNext : life'.Live (p.last + 1) := by
      simp only [life', Lifetime.State.Live, sim.dead, List.mem_cons, not_or]
      exact ⟨hneNext, freshGone⟩
    have acc : Lifetime.step life' (.access 0 (p.last + 1)) = some life' := by
      simp [Lifetime.step, act', liveNext]
    refine ⟨life', ?_, ?_⟩
    · rw [hmov]
      simp only [Replay.events, Lifetime.run, took, Option.bind_some]
      simp only [Replay.event]
      rw [acc]
      rfl
    · constructor
      · simp [life', sim.known, hscan_s]
      · simp [life', sim.terminal, hscan_j]
      · simp [life', sim.parents, hscan_s]
      · simp [life', sim.dead, hmov, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i t
        simp only [life', hmov, ended, List.mem_filter, decide_eq_true_eq, sim.custody,
          List.mem_cons, not_or, List.mem_append]
        constructor
        · rintro ⟨⟨ng, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩, neOld⟩
          · have neg : g' ≠ g := fun eq => neOld (eq ▸ hid.symm)
            exact ⟨⟨neOld, ng⟩, .inl ⟨g', by simpa [Live, hscan_c, hdead] using l', by simp [hp'cur, neg, hid], hcust ▸ hc'⟩⟩
          · by_cases eqi : i = p.last + 1
            · subst eqi
              have tz : t = 0 := oUniq _ t 0 ho hO0
              subst tz
              exact ⟨⟨neOld, ng⟩, .inl ⟨g, by simpa [Live, hscan_c, hdead] using alive, by simp [hp'cur], hcust ▸ h0⟩⟩
            · exact ⟨⟨neOld, ng⟩, .inr ⟨fun s => ⟨np s, fun h' => eqi (hsh_id i s h')⟩, ho⟩⟩
        · rintro ⟨⟨neOld, ng⟩, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
          · rw [hcust] at hc'
            have l'' : Live d g' := by simpa [Live, hscan_c, hdead] using l'
            by_cases eqg : g' = g
            · subst eqg
              simp only [hp'cur, ite_true] at hid
              subst hid
              have tz : t = 0 := inv.mon.custSingle g' t 0 hc' h0
              subst tz
              exact ⟨⟨ng, .inr ⟨freshNext, hO0⟩⟩, neOld⟩
            · simp only [hp'cur, eqg, ite_false] at hid
              exact ⟨⟨ng, .inl ⟨g', l'', hid, hc'⟩⟩, neOld⟩
          · exact ⟨⟨ng, .inr ⟨fun s => (np s).1, ho⟩⟩, neOld⟩
  have retNone : (∀ c, f ≠ .join c) → d.returning = none := fun ne => by
    cases h : d.returning with
    | none => rfl
    | some c => rw [h] at wait_; exact absurd (decide_eq_true_eq.mp wait_) (ne c)
  cases f <;> simp only [scanStep] at scanned <;>
    simp only [bury] at buried <;>
    simp only [transfer] at moved <;>
    simp only [Mon.create] at created' <;>
    simp only [Fact.returns] at ret'
  case create g =>
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    have freshG : ∀ s, (g, s) ∉ past := fun s hs => fresh ((inv.bound g s hs).2 (low g rfl))
    have hO : (g, 0) ∈ O := by simpa [openedHolder] using oNew g 0 (by simp [Phases.step]) freshG
    have unburied : g ∉ d.dead := fun h => fresh (inv.mon.made g h)
    refine ⟨life, by simp [Phases.step, Replay.events, Lifetime.run], ?_⟩
    constructor
    · simp [sim.known, ← scanned]
    · simp [sim.terminal, ← scanned]
    · simp [sim.parents, ← scanned]
    · simp [sim.dead, Phases.step, ended]
    · exact sim.guards
    · exact sim.holders
    · intro i t
      simp only [sim.custody, Phases.step, ended, Phases.put, List.mem_append, List.mem_singleton,
        Prod.mk.injEq]
      constructor
      · rintro ⟨ng, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
        · have neg : g' ≠ g := fun eq => fresh (eq ▸ l'.1)
          exact ⟨ng, .inl ⟨g', ⟨by rw [← scanned]; exact List.mem_cons_of_mem _ l'.1, by rw [buried]; exact l'.2⟩,
            by simp [neg, hid], by rw [moved]; exact List.mem_cons_of_mem _ hc'⟩⟩
        · by_cases eqi : i = g
          · subst eqi
            have tz : t = 0 := oUniq _ t 0 ho hO
            subst tz
            exact ⟨ng, .inl ⟨i, ⟨by rw [← scanned]; simp, by rw [buried]; exact unburied⟩,
              by simp, by rw [moved]; simp⟩⟩
          · exact ⟨ng, .inr ⟨fun s h => h.elim (np s) fun h' => eqi h'.1, ho⟩⟩
      · rintro ⟨ng, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
        · by_cases eqg : g' = g
          · subst eqg
            simp only [ite_true] at hid; subst hid
            rw [moved] at hc'
            have tz : t = 0 := by
              rcases List.mem_cons.mp hc' with hc' | hc'
              · simp only [Prod.mk.injEq] at hc'; exact hc'.2
              · exact absurd (inv.mon.custLive g' t hc').1 fresh
            subst tz
            exact ⟨ng, .inr ⟨freshG, hO⟩⟩
          · simp only [eqg, ite_false] at hid
            rw [moved] at hc'
            have hc'' : (g', t) ∈ d.custody := (List.mem_cons.mp hc').resolve_left (by simp [eqg])
            exact ⟨ng, .inl ⟨g', inv.mon.custLive g' t hc'', hid, hc''⟩⟩
        · exact ⟨ng, .inr ⟨fun s hs => np s (.inl hs), ho⟩⟩
  case workerCreate t g =>
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have tne : t ≠ 0 := guarded.1
    have hO : (p.last + 1, t) ∈ O := by
      simpa [Phases.step, tne, openedHolder] using oNew (p.last + 1) t (by simp [Phases.step, tne]) freshNext
    have unburied : g ∉ d.dead := fun h => fresh (inv.mon.made g h)
    refine ⟨life, by
      simp [Phases.step, tne, Replay.events, Replay.event, Lifetime.run,
        reach (activeOf ⟨guarded.2.1, guarded.2.2⟩) freshGone], ?_⟩
    constructor
    · simp [sim.known, ← scanned]
    · simp [sim.terminal, ← scanned]
    · simp [sim.parents, ← scanned]
    · simp [sim.dead, Phases.step, tne, ended]
    · exact sim.guards
    · exact sim.holders
    · intro i u
      simp only [sim.custody, Phases.step, tne, ite_false, ended, Phases.put, List.mem_append,
        List.mem_singleton, Prod.mk.injEq]
      constructor
      · rintro ⟨ng, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
        · have neg : g' ≠ g := fun eq => fresh (eq ▸ l'.1)
          exact ⟨ng, .inl ⟨g', ⟨by rw [← scanned]; exact List.mem_cons_of_mem _ l'.1, by rw [buried]; exact l'.2⟩,
            by simp [neg, hid], by rw [moved]; exact List.mem_cons_of_mem _ hc'⟩⟩
        · by_cases eqi : i = p.last + 1
          · subst eqi
            have ut : u = t := oUniq _ u t ho hO
            subst ut
            exact ⟨ng, .inl ⟨g, ⟨by rw [← scanned]; simp, by rw [buried]; exact unburied⟩,
              by simp, by rw [moved]; simp⟩⟩
          · exact ⟨ng, .inr ⟨fun s h => h.elim (np s) fun h' => eqi h'.1, ho⟩⟩
      · rintro ⟨ng, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
        · by_cases eqg : g' = g
          · subst eqg
            simp only [ite_true] at hid; subst hid
            rw [moved] at hc'
            have ut : u = t := by
              rcases List.mem_cons.mp hc' with hc' | hc'
              · simp only [Prod.mk.injEq] at hc'; exact hc'.2
              · exact absurd (inv.mon.custLive g' u hc').1 fresh
            subst ut
            exact ⟨ng, .inr ⟨freshNext, hO⟩⟩
          · simp only [eqg, ite_false] at hid
            rw [moved] at hc'
            have hc'' : (g', u) ∈ d.custody := (List.mem_cons.mp hc').resolve_left (by simp [eqg])
            exact ⟨ng, .inl ⟨g', inv.mon.custLive g' u hc'', hid, hc''⟩⟩
        · exact ⟨ng, .inr ⟨fun s hs => np s (.inl hs), ho⟩⟩
  case spawn c =>
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have fresh : c ∉ life.knownTasks := by simpa [sim.known, guarded.1] using guarded.2
    refine ⟨_, by
      simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step, active0,
        fresh, not_false_eq_true, and_self, ite_true, Option.bind_some]; rfl, ?_⟩
    constructor
    · simp [sim.known, ← scanned]
    · simp [sim.terminal, ← scanned]
    · simp [sim.parents, ← scanned]
    · simp [sim.dead, Phases.step, ended]
    · exact sim.guards
    · exact sim.holders
    · intro i u; simpa [Phases.step, ended, Live, ← scanned, buried, moved] using sim.custody i u
  case join c =>
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have child := activeOf guarded
    have parent : (c, 0) ∈ life.parents := by simpa [sim.parents] using guarded.1
    have quiet : life.ChildQuiescent c := by
      refine ⟨by simp [sim.guards], ?_⟩
      simp only [List.all_eq_true, decide_eq_true_eq, sim.parents, List.mem_map]
      rintro _ ⟨c', _, rfl⟩
      refine .inl fun h => inv.mon.root ?_
      have h' : 0 = c := h
      rw [h']; exact guarded.1
    refine ⟨{ life with terminalTasks := c :: life.terminalTasks }, by
      simp [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step, active0,
        child, parent, quiet, sim.guards], ?_⟩
    constructor
    · simp [sim.known, ← scanned]
    · simp [sim.terminal, ← scanned]
    · simp [sim.parents, ← scanned]
    · simp [sim.dead, Phases.step, ended]
    · exact sim.guards
    · exact sim.holders
    · intro i u; simpa [Phases.step, ended, Live, ← scanned, buried, moved] using sim.custody i u
  case giveBack b g =>
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    by_cases hret : (p.current g).returned = true
    · obtain ⟨_, _, _, back⟩ := inv.returnedPhase g guarded.2 hret
      have hO0 : (p.last + 1, 0) ∈ O := by
        simpa [Phases.step, hret, openedHolder] using oNew (p.last + 1) 0 (by simp [Phases.step, hret]) freshNext
      exact advRoot (written := false) (lent := false) alive guarded.2 back none'
        (by rw [← scanned]) (by rw [← scanned]) (by rw [← scanned]) buried moved
        (fun g' => by simp [Phases.step, hret, Phases.advance, Phases.put])
        (by simp [Phases.step, hret]) (by simp [Phases.step, hret])
        (by intro i' s h; simp [Phases.step, hret] at h; exact h.1) hO0
    · refine ⟨life, by
        simp [Phases.step, hret, Replay.events, Replay.event, Lifetime.run,
          reach active0 (inv.open_ g alive)], ?_⟩
      constructor
      · simp [sim.known, ← scanned]
      · simp [sim.terminal, ← scanned]
      · simp [sim.parents, ← scanned]
      · simp [sim.dead, Phases.step, hret, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i u; simpa [Phases.step, hret, ended, Live, ← scanned, buried, moved] using sim.custody i u
  case access t g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    by_cases zero : t = 0
    · subst zero
      have hc0 : (g, 0) ∈ d.custody := by
        rcases guarded.2 with ⟨_, h⟩ | h
        · exact h
        · exact absurd h.1 inv.mon.root
      by_cases hret : (p.current g).returned = true
      · obtain ⟨_, _, _, back⟩ := inv.returnedPhase g hc0 hret
        have hO0 : (p.last + 1, 0) ∈ O := by
          simpa [Phases.step, hret, openedHolder] using oNew (p.last + 1) 0 (by simp [Phases.step, hret]) freshNext
        exact advRoot (written := false) (lent := false) alive hc0 back none'
          (by rw [← scanned]) (by rw [← scanned]) (by rw [← scanned]) buried moved
          (fun g' => by simp [Phases.step, hret, Phases.advance, Phases.put])
          (by simp [Phases.step, hret]) (by simp [Phases.step, hret])
          (by intro i' s h; simp [Phases.step, hret] at h; exact h.1) hO0
      · refine ⟨life, by
          simp [Phases.step, hret, Replay.events, Replay.event, Lifetime.run,
            reach active0 (inv.open_ g alive)], ?_⟩
        constructor
        · simp [sim.known, ← scanned]
        · simp [sim.terminal, ← scanned]
        · simp [sim.parents, ← scanned]
        · simp [sim.dead, Phases.step, hret, ended]
        · exact sim.guards
        · exact sim.holders
        · intro i u; simpa [Phases.step, hret, ended, Live, ← scanned, buried, moved] using sim.custody i u
    · have hact := guarded.2.resolve_left (fun h => zero h.1)
      have at_ : (p.reader t g).getD (p.current g).id = (p.current g).id := by
        rcases hact.2.2 with own | lent
        · have wp := inv.workerPhase g t own zero
          cases hr : p.reader t g with
          | none => rfl
          | some i => exact absurd (wp.2.2.2.2.2 t (inv.readerLent g t i hr)) hact.2.1
        · simp [(inv.reader g t alive lent hact.2.1).2.2.1]
      refine ⟨life, by
        simp [Phases.step, zero, at_, Replay.events, Replay.event, Lifetime.run,
          reach (activeOf ⟨hact.1, hact.2.1⟩) (inv.open_ g alive)], ?_⟩
      constructor
      · simp [sim.known, ← scanned]
      · simp [sim.terminal, ← scanned]
      · simp [sim.parents, ← scanned]
      · simp [sim.dead, Phases.step, zero, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i u; simpa [Phases.step, zero, ended, Live, ← scanned, buried, moved] using sim.custody i u
  case workerWrite t g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have tne : t ≠ 0 := guarded.1
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.2.2.2.1⟩
    have wp := inv.workerPhase g t guarded.2.2.2.2 tne
    have at_ : p.reader t g = none := by
      cases hr : p.reader t g with
      | none => rfl
      | some i => exact absurd (wp.2.2.2.2.2 t (inv.readerLent g t i hr)) guarded.2.2.1
    refine ⟨life, by
      simp [Phases.step, tne, at_, Replay.events, Replay.event, Lifetime.run,
        reach (activeOf ⟨guarded.2.1, guarded.2.2.1⟩) (inv.open_ g alive)], ?_⟩
    constructor
    · simp [sim.known, ← scanned]
    · simp [sim.terminal, ← scanned]
    · simp [sim.parents, ← scanned]
    · simp [sim.dead, Phases.step, tne, ended]
    · exact sim.guards
    · exact sim.holders
    · intro i u; simpa [Phases.step, tne, ended, Live, ← scanned, buried, moved] using sim.custody i u
  case write g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1.1⟩
    by_cases cond : ((p.current g).returned || (p.current g).lent) = true
    · have hO0 : (p.last + 1, 0) ∈ O := by
        simpa [Phases.step, cond, openedHolder] using oNew (p.last + 1) 0 (by simp [Phases.step, cond]) freshNext
      exact advRoot (written := true) (lent := false) alive guarded.1.2 guarded.2 none'
        (by rw [← scanned]) (by rw [← scanned]) (by rw [← scanned]) buried moved
        (fun g' => by simp [Phases.step, cond, Phases.advance, Phases.put])
        (by simp [Phases.step, cond]) (by simp [Phases.step, cond])
        (by intro i' s h; simp [Phases.step, cond] at h; exact h.1) hO0
    · refine ⟨life, by
        simp [Phases.step, cond, Replay.events, Replay.event, Lifetime.run,
          reach active0 (inv.open_ g alive)], ?_⟩
      constructor
      · simp [sim.known, ← scanned]
      · simp [sim.terminal, ← scanned]
      · simp [sim.parents, ← scanned]
      · simp [sim.dead, Phases.step, cond, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i u
        have hstep : p.step (.write g) next =
            ({ p.put g { p.current g with written := true } with creating := none },
              [.access 0 (p.current g).id true], []) := by
          simp [Phases.step, cond, Phases.put]
        rw [hstep]
        simp only [ended, Phases.put, List.append_nil, sim.custody, Live, ← scanned, buried, moved]
        have hid : ∀ g', (if g' = g then { p.current g with written := true } else p.current g').id = (p.current g').id := by
          intro g'; split <;> (rename_i heq; try subst heq) <;> rfl
        simp only [hid]
  case lend b g =>
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    by_cases cond : ((p.current g).returned || (p.current g).written) = true
    · have back : ∀ b', (g, b') ∈ d.scan.lent → b' ∈ d.scan.joined := by
        rcases Bool.or_eq_true_iff.mp cond with hret | hwr
        · exact (inv.returnedPhase g guarded.2 hret).2.2.2
        · by_cases hret : (p.current g).returned = true
          · exact (inv.returnedPhase g guarded.2 hret).2.2.2
          · exact (inv.rootWritten g guarded.2 (by simpa using hret) hwr).2
      have hO0 : (p.last + 1, 0) ∈ O := by
        simpa [Phases.step, cond, openedHolder] using oNew (p.last + 1) 0 (by simp [Phases.step, cond]) freshNext
      exact advRoot (written := false) (lent := true) alive guarded.2 back none'
        (by rw [← scanned]) (by rw [← scanned]) (by rw [← scanned]) buried moved
        (fun g' => by simp [Phases.step, cond, Phases.serve, Phases.advance, Phases.put])
        (by simp [Phases.step, cond]) (by simp [Phases.step, cond])
        (by intro i' s h; simp [Phases.step, cond] at h; rcases h with h | h <;> exact h.1) hO0
    · have cond' : (p.current g).returned = false ∧ (p.current g).written = false := by
        simpa [Bool.or_eq_true, not_or] using cond
      have mine := inv.rootOwn g guarded.2 cond'.1
      refine ⟨life, by
        simp [Phases.step, cond, Replay.events, Replay.event, Lifetime.run,
          reach active0 (inv.open_ g alive)], ?_⟩
      constructor
      · simp [sim.known, ← scanned]
      · simp [sim.terminal, ← scanned]
      · simp [sim.parents, ← scanned]
      · simp [sim.dead, Phases.step, cond, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i u
        have hstep : p.step (.lend b g) next =
            ({ (p.put g { p.current g with lent := true }).serve b g (p.current g).id with creating := none },
              [.access 0 (p.current g).id false], [((p.current g).id, b)]) := by
          simp [Phases.step, cond, Phases.serve, Phases.put]
        rw [hstep]
        simp only [ended, Phases.serve, Phases.put, List.mem_append, List.mem_singleton,
          sim.custody, Live, ← scanned, buried, moved]
        have hid : ∀ g', (if g' = g then { p.current g with lent := true } else p.current g').id = (p.current g').id := by
          intro g'; split <;> (rename_i heq; try subst heq) <;> rfl
        simp only [hid]
        constructor
        · rintro ⟨ng, hcur | ⟨np, ho⟩⟩
          · exact ⟨ng, .inl hcur⟩
          · exact ⟨ng, .inr ⟨fun s h => h.elim (np s) fun h' => np 0 (by cases h'; exact mine), ho⟩⟩
        · rintro ⟨ng, hcur | ⟨np, ho⟩⟩
          · exact ⟨ng, .inl hcur⟩
          · exact ⟨ng, .inr ⟨fun s hs => np s (.inl hs), ho⟩⟩
  case move c g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have none' := retNone fun _ h => by cases h
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1.2.2.2.1⟩
    have h0 : (g, 0) ∈ d.custody := guarded.1.2.2.2.2.1
    have hO0 : (p.last + 1, 0) ∈ O := by
      simpa [Phases.step, openedHolder] using oNew (p.last + 1) c (by simp [Phases.step]) freshNext
    have took := finish active0 alive h0 guarded.2 none' (by simp [Phases.step])
    let life1 : Lifetime.State :=
      { life with
        destroyedResources := (p.current g).id :: life.destroyedResources
        custody := life.custody.filter fun entry => decide (entry.1 ≠ (p.current g).id) }
    have act0' : life1.Active 0 := by
      simp only [life1, Lifetime.State.Active, sim.known, sim.terminal]
      exact ⟨by simp, fun h => inv.mon.root (inv.mon.joinedSpawned 0 h)⟩
    have actC' : life1.Active c := by
      simp only [life1, Lifetime.State.Active, sim.known, sim.terminal]
      exact ⟨by simp [guarded.1.2.1], guarded.1.2.2.1⟩
    have hneNext : p.last + 1 ≠ (p.current g).id := by have := curLe g alive; omega
    have liveNext : life1.Live (p.last + 1) := by
      simp only [life1, Lifetime.State.Live, sim.dead, List.mem_cons, not_or]
      exact ⟨hneNext, freshGone⟩
    have ownedNext : (p.last + 1, 0) ∈ life1.custody := by
      simp only [life1, List.mem_filter, decide_eq_true_eq, sim.custody]
      exact ⟨⟨freshGone, .inr ⟨freshNext, hO0⟩⟩, hneNext⟩
    have tr := sim_transfer_phase act0' actC' liveNext ownedNext
    have hsync : decide (p.creating = some c) = true := by
      simp [inv.creating, guarded.1.2.2.2.2.2]
    refine ⟨{ life1 with
        custody := (p.last + 1, c) :: life1.custody.filter fun entry => decide (entry.1 ≠ p.last + 1) },
      ?_, ?_⟩
    · have hmov : (p.step (.move c g) next).2.1 =
          [.destroy 0 (p.current g).id, .transfer 0 c (p.last + 1) true] := by
        simp [Phases.step, hsync]
      rw [hmov]
      simp only [Replay.events, Lifetime.run, took, Option.bind_some]
      simp only [Replay.event]
      rw [tr]
      rfl
    · constructor
      · simp [life1, sim.known, ← scanned]
      · simp [life1, sim.terminal, ← scanned]
      · simp [life1, sim.parents, ← scanned]
      · simp [life1, sim.dead, Phases.step, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i u
        simp only [life1, Phases.step, ended, Phases.advance, Phases.put, List.mem_cons,
          List.mem_filter, decide_eq_true_eq, sim.custody, not_or, List.mem_append,
          Prod.mk.injEq]
        constructor
        · rintro (⟨rfl, rfl⟩ | ⟨⟨⟨ng, hcur | ⟨np, ho⟩⟩, neOld⟩, neNew⟩)
          · refine ⟨⟨by have := curLe g alive; omega, freshGone⟩,
              .inl ⟨g, by simpa [Live, ← scanned, buried] using alive, by simp, by rw [moved]; simp⟩⟩
          · refine ⟨⟨neOld, ng⟩, ?_⟩
            rcases hcur with ⟨g', l', hid, hc'⟩
            have neg : g' ≠ g := fun eq => neOld (eq ▸ hid.symm)
            exact .inl ⟨g', by simpa [Live, ← scanned, buried] using l', by simp [neg, hid],
              by rw [moved]; exact List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨hc', by simp [neg]⟩)⟩
          · exact ⟨⟨neOld, ng⟩, .inr ⟨fun s => ⟨np s, ⟨fun h' => neNew h'.1, by simp⟩⟩, ho⟩⟩
        · rintro ⟨⟨neOld, ng⟩, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
          · by_cases eqg : g' = g
            · subst eqg
              simp only [ite_true] at hid; subst hid
              rw [moved] at hc'
              have uc : u = c := by
                rcases List.mem_cons.mp hc' with hc' | hc'
                · simp only [Prod.mk.injEq] at hc'; exact hc'.2
                · simp only [List.mem_filter, decide_eq_true_eq] at hc'; exact absurd rfl hc'.2
              subst uc; exact .inl ⟨rfl, rfl⟩
            · simp only [eqg, ite_false] at hid
              rw [moved] at hc'
              have hc'' : (g', u) ∈ d.custody := by
                rcases List.mem_cons.mp hc' with hc' | hc'
                · simp only [Prod.mk.injEq] at hc'; exact absurd hc'.1 eqg
                · exact (List.mem_filter.mp hc').1
              have neNew : i ≠ p.last + 1 := by
                have hle := curLe g' (inv.mon.custLive g' u hc''); rw [hid] at hle
                exact Nat.ne_of_lt (Nat.lt_succ_of_le hle)
              exact .inr ⟨⟨⟨ng, .inl ⟨g', inv.mon.custLive g' u hc'', hid, hc''⟩⟩, neOld⟩, neNew⟩
          · have neNew : i ≠ p.last + 1 := fun eq => (np c).2.1 ⟨eq, rfl⟩
            exact .inr ⟨⟨⟨ng, .inr ⟨fun s => (np s).1, ho⟩⟩, neOld⟩, neNew⟩
  case moveBack c g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.2.2.2.1⟩
    have hc : (g, c) ∈ d.custody := guarded.2.2.2.2
    have hsync : decide (next = some (.join c)) = true := by simp [retSync c g rfl]
    have owned : ((p.current g).id, c) ∈ life.custody :=
      (sim.custody _ _).mpr ⟨inv.open_ g alive, .inl ⟨g, alive, rfl, hc⟩⟩
    have liveCur : life.Live (p.current g).id := by
      simpa [Lifetime.State.Live, sim.dead] using inv.open_ g alive
    have tr := sim_transfer_phase (activeOf ⟨guarded.2.1, guarded.2.2.1⟩) active0 liveCur owned
    refine ⟨{ life with custody := ((p.current g).id, 0) ::
        life.custody.filter fun e => decide (e.1 ≠ (p.current g).id) }, ?_, ?_⟩
    · have hmov : (p.step (.moveBack c g) next).2.1 = [.transfer c 0 (p.current g).id true] := by
        simp [Phases.step, hsync]
      rw [hmov]
      simp only [Replay.events, Replay.event, Lifetime.run, tr, Option.bind_some]
    · constructor
      · simp [sim.known, ← scanned]
      · simp [sim.terminal, ← scanned]
      · simp [sim.parents, ← scanned]
      · simp [sim.dead, Phases.step, ended]
      · exact sim.guards
      · exact sim.holders
      · intro i u
        have hid : ∀ g', (if g' = g then { p.current g with returned := true } else p.current g').id = (p.current g').id := by
          intro g'; split <;> (rename_i heq; try subst heq) <;> rfl
        simp only [Phases.step, ended, Phases.put, List.append_nil, List.mem_cons,
          List.mem_filter, decide_eq_true_eq, sim.custody, Prod.mk.injEq, hid]
        constructor
        · rintro (⟨rfl, rfl⟩ | ⟨⟨ng, ⟨g', l', hid', hc'⟩ | ⟨np, ho⟩⟩, neCur⟩)
          · exact ⟨inv.open_ g alive,
              .inl ⟨g, by simpa [Live, ← scanned, buried] using alive, rfl, by rw [moved]; simp⟩⟩
          · have neg : g' ≠ g := fun eq => neCur (eq ▸ hid'.symm)
            exact ⟨ng, .inl ⟨g', by simpa [Live, ← scanned, buried] using l', hid',
              by rw [moved]; exact List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨hc', by simp [neg]⟩)⟩⟩
          · exact ⟨ng, .inr ⟨np, ho⟩⟩
        · rintro ⟨ng, ⟨g', l', hid', hc'⟩ | ⟨np, ho⟩⟩
          · by_cases eqg : g' = g
            · subst eqg; subst hid'
              rw [moved] at hc'
              have uz : u = 0 := by
                rcases List.mem_cons.mp hc' with hc' | hc'
                · simp only [Prod.mk.injEq] at hc'; exact hc'.2
                · simp only [List.mem_filter, decide_eq_true_eq] at hc'; exact absurd rfl hc'.2
              subst uz; exact .inl ⟨rfl, rfl⟩
            · rw [moved] at hc'
              have hc'' : (g', u) ∈ d.custody := by
                rcases List.mem_cons.mp hc' with hc' | hc'
                · simp only [Prod.mk.injEq] at hc'; exact absurd hc'.1 eqg
                · exact (List.mem_filter.mp hc').1
              have neCur : i ≠ (p.current g).id := fun eq =>
                eqg (inv.one g' g (inv.mon.custLive g' u hc'') alive (hid'.trans eq))
              exact .inr ⟨⟨ng, .inl ⟨g', inv.mon.custLive g' u hc'', hid', hc''⟩⟩, neCur⟩
          · have neCur : i ≠ (p.current g).id := fun eq => by
              obtain ⟨s, hs⟩ := inv_hasShare inv alive; exact np s (eq ▸ hs)
            exact .inr ⟨⟨ng, .inr ⟨np, ho⟩⟩, neCur⟩
  case destroy t g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have none' := retNone fun _ h => by cases h
    obtain ⟨⟨who, alive', held⟩, back⟩ := guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, alive'⟩
    have act : life.Active t := by
      rcases who with rfl | h
      · exact active0
      · exact activeOf h
    have took := finish act alive held back none' (by simp [Phases.step])
    refine ⟨{ life with
        destroyedResources := (p.current g).id :: life.destroyedResources
        custody := life.custody.filter fun entry => decide (entry.1 ≠ (p.current g).id) },
      by simp only [Phases.step, Replay.events, Lifetime.run, took, Option.bind_some], ?_⟩
    constructor
    · simp [sim.known, ← scanned]
    · simp [sim.terminal, ← scanned]
    · simp [sim.parents, ← scanned]
    · simp [sim.dead, Phases.step, ended]
    · exact sim.guards
    · exact sim.holders
    · intro i u
      simp only [Phases.step, ended, List.append_nil, List.mem_filter, decide_eq_true_eq,
        sim.custody, List.mem_cons, not_or]
      constructor
      · rintro ⟨⟨ng, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩, neCur⟩
        · have neg : g' ≠ g := fun eq => neCur (eq ▸ hid.symm)
          exact ⟨⟨neCur, ng⟩, .inl ⟨g', ⟨by rw [← scanned]; exact l'.1, by rw [buried]; simp [neg, l'.2]⟩,
            hid, by rw [moved]; exact List.mem_filter.mpr ⟨hc', by simp [neg]⟩⟩⟩
        · exact ⟨⟨neCur, ng⟩, .inr ⟨np, ho⟩⟩
      · rintro ⟨⟨neCur, ng⟩, ⟨g', l', hid, hc'⟩ | ⟨np, ho⟩⟩
        · rw [moved] at hc'
          have hc'' := (List.mem_filter.mp hc').1
          exact ⟨⟨ng, .inl ⟨g', inv.mon.custLive g' u hc'', hid, hc''⟩⟩, neCur⟩
        · exact ⟨⟨ng, .inr ⟨np, ho⟩⟩, neCur⟩

private theorem events_append (r : Replay) (a b : List Move) :
    r.events (a ++ b) = r.events a ++ (r.after a).events b := by
  induction a generalizing r with
  | nil => rfl
  | cons m rest ih => simp [Replay.events, Replay.after, ih]

private theorem checks_append (r : Replay) (S : List (Nat × Nat)) (a b : List Move) :
    r.checks S (a ++ b) = r.checks S a ++ (r.after a).checks S b := by
  induction a generalizing r with
  | nil => rfl
  | cons m rest ih => simp [Replay.checks, Replay.after, ih]

theorem life_append (state : Lifetime.State) (a b : List Lifetime.Event) :
    Lifetime.run state (a ++ b) =
      (Lifetime.run state a).bind fun next => Lifetime.run next b := by
  induction a generalizing state with
  | nil => rfl
  | cons e rest ih =>
    simp only [List.cons_append, Lifetime.run]
    cases Lifetime.step state e with
    | none => rfl
    | some next => exact ih next

private theorem seen_after (moves : List Move) :
    ∀ (r : Replay), ∀ a ∈ r.seen, a ∈ (r.after moves).seen := by
  induction moves with
  | nil => intro r a h; exact h
  | cons m rest ih =>
    intro r a h
    refine ih _ a ?_
    cases m <;> simp [Replay.next, h]

/-- What makes every access of some events pass, read off the accesses recorded
at their end. -/
private theorem checks_hold {S : List (Nat × Nat)} (moves : List Move) :
    ∀ (r : Replay), (∀ i t w, (i, t, w) ∈ (r.after moves).seen → (i, t) ∈ S) →
      (∀ i t, (i, t, true) ∈ (r.after moves).seen → ∀ b, (i, b) ∈ S → b = t) →
      ∀ c ∈ r.checks S moves, c.authorized = true ∧ c.conflictsOrdered = true := by
  induction moves with
  | nil => intro r _ _ c h; simp [Replay.checks] at h
  | cons m rest ih =>
    intro r share alone c h
    simp only [Replay.checks, List.mem_append] at h
    rcases h with h | h
    · cases m <;> simp only [Replay.check, List.mem_singleton, List.not_mem_nil] at h
      rename_i t i w
      subst h
      have now : (i, t, w) ∈ (r.after (.access t i w :: rest)).seen :=
        seen_after rest _ _ (by simp [Replay.next])
      have past : ∀ a ∈ r.seen, a ∈ (r.after (.access t i w :: rest)).seen := fun a h =>
        seen_after rest _ _ (by simp [Replay.next, h])
      constructor
      · simp only [Bool.and_eq_true, decide_eq_true_eq]
        refine ⟨share _ _ _ now, ?_⟩
        cases w with
        | false => rfl
        | true =>
          simp only [Bool.not_true, Bool.false_or, List.all_eq_true, decide_eq_true_eq]
          rintro ⟨i', b⟩ h
          by_cases eq : i' = i
          · subst eq; exact .inr (alone _ _ now b h)
          · exact .inl eq
      · simp only [List.all_eq_true, decide_eq_true_eq]
        rintro ⟨i', t', w'⟩ h
        by_cases eq : i' = i
        · subst eq
          refine .inr ?_
          have old := past _ h
          cases w' with
          | true => exact .inl (alone _ _ old t (share _ _ _ now)).symm
          | false =>
            cases w with
            | true => exact .inl (alone _ _ now t' (share _ _ _ old))
            | false => exact .inr ⟨rfl, rfl⟩
        · exact .inl eq
    · exact ih _ share alone c h

private theorem replay {top : Nat} {allMoves : List Move} {S : List (Nat × Nat)} (facts : List Fact) :
    ∀ {pastMoves : List Move} {past : List (Nat × Nat)} {p : Phases} {d last : Mon}
      {gone : List Nat} {r : Replay} {life : Lifetime.State},
      Inv top past p d gone r → Sim S (firstCustody allMoves S []) past p d gone life →
      allMoves = pastMoves ++ (p.lower facts).1 →
      (∀ i, p.last < i → movedPhase pastMoves i = false) →
      S = past ++ (p.lower facts).2 → d.run facts = some last → last.closed = true →
      (∀ g, .create g ∈ facts → g ≤ top) →
      ∃ life' p' gone' r', Lifetime.run life (r.events (p.lower facts).1) = some life' ∧
        Sim S (firstCustody allMoves S []) S p' last gone' life' ∧ Inv top S p' last gone' r' ∧
        ∀ c ∈ r.checks S (p.lower facts).1, c.authorized = true ∧ c.conflictsOrdered = true := by
  induction facts with
  | nil =>
    intro pastMoves past p d last gone r life inv sim _ _ all ok _ _
    cases ok
    simp only [Phases.lower, List.append_nil] at all
    subst all
    exact ⟨life, p, gone, r, rfl, sim, inv, by simp [Phases.lower, Replay.checks]⟩
  | cons f rest ih =>
    intro pastMoves past p d last gone r life inv sim allM noAbove all ok closed low
    obtain ⟨next, stepped, ran⟩ := mon_cons ok
    have low' : ∀ g, .create g ∈ rest → g ≤ top := fun g h => low g (List.mem_cons_of_mem _ h)
    have here : ∀ g, f = .create g → g ≤ top := fun g h => low g (by simp [h])
    have inv' := inv_step (next := rest.head?) inv stepped here
    simp only [Phases.lower] at all allM
    rw [← List.append_assoc] at all allM
    have sub : ∀ x ∈ past ++ (p.step f rest.head?).2.2, x ∈ S := fun x h => by
      rw [all]; exact List.mem_append_left _ h
    -- A phase that has ended, has been written, returned, or is worker-owned is shared no more.
    have settled : ∀ i, Shut top (p.step f rest.head?).1 next i → ∀ b, (i, b) ∈ S →
        (i, b) ∈ past ++ (p.step f rest.head?).2.2 := fun i shut b h => by
      rw [all] at h
      rcases List.mem_append.mp h with h | h
      · exact h
      · exact absurd h (shut_shares rest shut ran low' b)
    have over : ∀ i ∈ ended gone (p.step f rest.head?).2.1,
        Shut top (p.step f rest.head?).1 next i := fun i h => by
      obtain ⟨t, ht⟩ := inv'.gonePast i h
      exact ⟨(inv'.bound i t ht).1, (inv'.bound i t ht).2,
        fun g live same => absurd (same ▸ h) (inv'.open_ g live)⟩
    have retSync : ∀ c g, f = .moveBack c g → rest.head? = some (.join c) := by
      rintro c g rfl
      have hret : next.returning = some c := (step_parts stepped).2.2.2.2.2
      have hcs := inv'.mon.retSpawned c hret
      cases rest with
      | nil =>
        cases ran
        simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at closed
        exact absurd (closed.1 c hcs.1) hcs.2
      | cons f' rest' =>
        obtain ⟨_, stepped', _⟩ := mon_cons ran
        have g' := (step_parts stepped').2.1
        simp only [Mon.guard, hret, Bool.and_eq_true, decide_eq_true_eq] at g'
        simp [g'.1]
    have oNew : ∀ i t, (p.step f rest.head?).2.2 = (i, t) :: ((p.step f rest.head?).2.2).tail →
        (∀ s, (i, s) ∉ past) →
        (i, openedHolder f t) ∈ firstCustody allMoves S [] := by
      intro i t hhead hpast
      have hmem := firstCustody_append_fresh allMoves past
        (((p.step f rest.head?).2.2).tail ++ ((p.step f rest.head?).1.lower rest).2)
        i t [] (by simp) hpast
      have hS : S = past ++ (i, t) :: (((p.step f rest.head?).2.2).tail ++
          ((p.step f rest.head?).1.lower rest).2) := by
        rw [all, List.append_assoc, hhead]; rfl
      rw [← hS] at hmem
      cases f
      case move c g =>
        simp only [Phases.step, List.cons.injEq, Prod.mk.injEq] at hhead
        obtain ⟨⟨rfl, rfl⟩, _⟩ := hhead
        have cne : c ≠ 0 := by
          have g' := (step_parts stepped).2.1
          simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at g'
          exact g'.2.1.1
        have htr : .transfer 0 c (p.last + 1) (decide (p.creating = some c)) ∈ allMoves := by
          rw [allM]
          exact List.mem_append_left _ (List.mem_append_right _ (by simp [Phases.step]))
        simpa [openedHolder, movedPhase_mem cne htr] using hmem
      case workerCreate t' g =>
        have tne : t' ≠ 0 := by
          have g' := (step_parts stepped).2.1
          simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at g'
          exact g'.2.1
        simp only [Phases.step, tne, ite_false, List.cons.injEq, Prod.mk.injEq] at hhead
        obtain ⟨⟨rfl, rfl⟩, _⟩ := hhead
        have hmp : movedPhase allMoves (p.last + 1) = false := by
          rw [allM, movedPhase_append, movedPhase_append, Bool.or_eq_false_iff, Bool.or_eq_false_iff]
          refine ⟨⟨noAbove (p.last + 1) (by omega), by simp [Phases.step, tne, movedPhase]⟩,
            movedPhase_lower_le rest _ (by simp [Phases.step, tne])⟩
        simpa [openedHolder, hmp] using hmem
      case lend b g =>
        simp only [Phases.step] at hhead
        split at hhead
        · simp only [List.cons.injEq, Prod.mk.injEq] at hhead
          obtain ⟨⟨_, rfl⟩, _⟩ := hhead
          simpa [openedHolder] using hmem
        · rename_i cond
          simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at cond
          simp only [List.cons.injEq, Prod.mk.injEq] at hhead
          have g' := (step_parts stepped).2.1
          simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at g'
          exact absurd (hhead.1.1 ▸ inv.rootOwn g g'.2.2 cond.1) (hpast 0)
      all_goals
        cases hzero : t with
        | zero => rw [hzero] at hmem; simpa [openedHolder] using hmem
        | succ k =>
          rw [hzero] at hhead
          simp only [Phases.step] at hhead
          all_goals try split at hhead
          all_goals try split at hhead
          all_goals simp only [List.cons.injEq, Prod.mk.injEq, reduceCtorEq] at hhead
          all_goals cases hhead.1.2
    have quietOf : ∀ t i, .destroy t i ∈ (p.step f rest.head?).2.1 →
        ∀ b, (i, b) ∈ S → b = t ∨ b ∈ d.scan.joined := by
      intro t i hmem b hb
      have hgone : i ∈ ended gone (p.step f rest.head?).2.1 := by
        have h : ∀ (moves : List Move) (g0 : List Nat),
            .destroy t i ∈ moves → i ∈ ended g0 moves := by
          intro moves
          induction moves with
          | nil => intro _ h; cases h
          | cons m ms ih =>
            intro g0 h
            rcases List.mem_cons.mp h with rfl | h'
            · simp only [ended]
              have keep : ∀ (l : List Move) (g1 : List Nat), i ∈ g1 → i ∈ ended g1 l := by
                intro l; induction l with
                | nil => intro _ h; exact h
                | cons x xs ihx =>
                  intro g1 hg1; cases x <;> simp only [ended] <;>
                    first | exact ihx _ hg1 | exact ihx _ (List.mem_cons_of_mem _ hg1)
              exact keep ms _ (by simp)
            · cases m <;> simp only [ended] <;> exact ih _ h'
        exact h _ gone hmem
      have hboth := settled i (over i hgone) b hb
      have hg : ∃ g, Live d g ∧ (p.current g).id = i ∧ (g, t) ∈ d.custody ∧
          (∀ b', (g, b') ∈ d.scan.lent → b' ∈ d.scan.joined) ∧
          d.returning = none ∧ ∀ u, (i, u) ∉ (p.step f rest.head?).2.2 := by
        obtain ⟨sc, gr, b_, m_, c_, r_⟩ := step_parts stepped
        clear b_ m_ c_ r_
        simp only [Mon.guard, Bool.and_eq_true] at gr
        obtain ⟨w_, gr⟩ := gr
        have rnone : (∀ c, f ≠ .join c) → d.returning = none := fun ne => by
          cases hr : d.returning with
          | none => rfl
          | some c => rw [hr] at w_; exact absurd (decide_eq_true_eq.mp w_) (ne c)
        clear w_
        cases f
        case create _ | spawn _ | join _ | moveBack _ _ => simp [Phases.step] at hmem
        case workerCreate _ _ | workerWrite _ _ =>
          simp only [Phases.step] at hmem; split at hmem <;> simp at hmem
        case giveBack b' g =>
          simp only [Phases.step] at hmem
          split at hmem
          · rename_i hret
            simp only [List.mem_cons, List.not_mem_nil, or_false, Move.destroy.injEq,
              reduceCtorEq] at hmem
            obtain ⟨rfl, rfl⟩ := hmem
            simp only [scanStep] at sc; split at sc; · cases sc
            rename_i made
            simp only [decide_eq_true_eq] at gr
            have l : Live d g := ⟨Decidable.not_not.mp made, gr.1⟩
            refine ⟨g, l, rfl, gr.2, (inv.returnedPhase g gr.2 hret).2.2.2,
              (rnone fun _ h => by cases h), fun u hu => ?_⟩
            simp only [Phases.step, hret, ite_true, List.mem_singleton, Prod.mk.injEq] at hu
            obtain ⟨s, hs⟩ := inv_hasShare inv l; have := (inv.bound _ _ hs).1; omega
          · simp at hmem
        case access t' g =>
          simp only [Phases.step] at hmem
          split at hmem
          · rename_i tz; subst tz
            split at hmem
            · rename_i hret
              simp only [List.mem_cons, List.not_mem_nil, or_false, Move.destroy.injEq,
                reduceCtorEq] at hmem
              obtain ⟨rfl, rfl⟩ := hmem
              simp only [scanStep] at sc; split at sc; · cases sc
              rename_i made
              simp only [decide_eq_true_eq] at gr
              have l : Live d g := ⟨Decidable.not_not.mp made, gr.1⟩
              have hc0 : (g, 0) ∈ d.custody := by
                rcases gr.2 with ⟨_, h⟩ | h
                · exact h
                · exact absurd h.1 inv.mon.root
              refine ⟨g, l, rfl, hc0, (inv.returnedPhase g hc0 hret).2.2.2,
                (rnone fun _ h => by cases h), fun u hu => ?_⟩
              simp only [Phases.step, hret, ite_true, List.mem_singleton, Prod.mk.injEq] at hu
              obtain ⟨s, hs⟩ := inv_hasShare inv l; have := (inv.bound _ _ hs).1; omega
            · simp at hmem
          · simp at hmem
        case write g =>
          simp only [Phases.step] at hmem
          split at hmem
          · rename_i cond
            simp only [List.mem_cons, List.not_mem_nil, or_false, Move.destroy.injEq,
              reduceCtorEq] at hmem
            obtain ⟨rfl, rfl⟩ := hmem
            simp only [scanStep] at sc; split at sc; · cases sc
            rename_i made
            simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at gr
            have l : Live d g := ⟨Decidable.not_not.mp made, gr.1.1⟩
            refine ⟨g, l, rfl, gr.1.2, gr.2, (rnone fun _ h => by cases h), fun u hu => ?_⟩
            simp only [Phases.step, cond, ite_true, List.mem_singleton, Prod.mk.injEq] at hu
            obtain ⟨s, hs⟩ := inv_hasShare inv l; have := (inv.bound _ _ hs).1; omega
          · simp at hmem
        case move c g =>
          simp only [Phases.step, List.mem_cons, List.not_mem_nil, or_false, Move.destroy.injEq,
            reduceCtorEq] at hmem
          obtain ⟨rfl, rfl⟩ := hmem
          simp only [scanStep] at sc; split at sc; · cases sc
          rename_i made
          simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at gr
          have l : Live d g := ⟨Decidable.not_not.mp made, gr.1.2.2.2.1⟩
          refine ⟨g, l, rfl, gr.1.2.2.2.2.1, gr.2, (rnone fun _ h => by cases h), fun u hu => ?_⟩
          simp only [Phases.step, List.mem_singleton, Prod.mk.injEq] at hu
          obtain ⟨s, hs⟩ := inv_hasShare inv l; have := (inv.bound _ _ hs).1; omega
        case lend b' g =>
          simp only [Phases.step] at hmem
          split at hmem
          · rename_i cond
            simp only [List.mem_cons, List.not_mem_nil, or_false, Move.destroy.injEq,
              reduceCtorEq] at hmem
            obtain ⟨rfl, rfl⟩ := hmem
            simp only [scanStep] at sc; split at sc; · cases sc
            rename_i made
            simp only [decide_eq_true_eq] at gr
            have l : Live d g := ⟨Decidable.not_not.mp made, gr.1⟩
            have hb' : ∀ b0, (g, b0) ∈ d.scan.lent → b0 ∈ d.scan.joined := by
              rcases Bool.or_eq_true_iff.mp cond with hret | hwr
              · exact (inv.returnedPhase g gr.2 hret).2.2.2
              · by_cases hret : (p.current g).returned = true
                · exact (inv.returnedPhase g gr.2 hret).2.2.2
                · exact (inv.rootWritten g gr.2 (by simpa using hret) hwr).2
            refine ⟨g, l, rfl, gr.2, hb', (rnone fun _ h => by cases h), fun u hu => ?_⟩
            simp only [Phases.step, cond, ite_true, List.mem_cons, List.not_mem_nil, or_false,
              Prod.mk.injEq] at hu
            obtain ⟨s, hs⟩ := inv_hasShare inv l; have := (inv.bound _ _ hs).1
            rcases hu with hu | hu <;> omega
          · simp at hmem
        case destroy t' g =>
          simp only [Phases.step, List.mem_singleton, Move.destroy.injEq] at hmem
          obtain ⟨rfl, rfl⟩ := hmem
          simp only [scanStep] at sc; split at sc; · cases sc
          rename_i made
          simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at gr
          have l : Live d g := ⟨Decidable.not_not.mp made, gr.1.2.1⟩
          refine ⟨g, l, rfl, gr.1.2.2, gr.2, (rnone fun _ h => by cases h), by simp [Phases.step]⟩
      obtain ⟨g, _, hid, hct, hback, rnone, hnot⟩ := hg
      have hpast : (i, b) ∈ past := (List.mem_append.mp hboth).resolve_right (hnot b)
      by_cases tz : t = 0
      · subst tz
        cases hret : (p.current g).returned with
        | false => exact (inv.rootBorrowers g b hct hret (hid ▸ hpast)).imp id (hback b)
        | true =>
          obtain ⟨_, _, ⟨w, _, _, hu, hj⟩, _⟩ := inv_ret_joined inv rnone hct hret
          exact .inr (hu b (hid ▸ hpast) ▸ hj)
      · exact .inl ((inv.workerPhase g t hct tz).2.2.2.2.1 b (hid ▸ hpast))
    obtain ⟨life', took, sim'⟩ := life_step inv stepped sim here
      (fun i a b ha hb => firstCustody_unique ha hb) oNew retSync quietOf
    have noAbove' : ∀ i, (p.step f rest.head?).1.last < i →
        movedPhase (pastMoves ++ (p.step f rest.head?).2.1) i = false := fun i hi => by
      rw [movedPhase_append, Bool.or_eq_false_iff]
      exact ⟨noAbove i (Nat.lt_of_le_of_lt (step_last_ge p f rest.head?) hi),
        movedPhase_step_gt p f rest.head? hi⟩
    obtain ⟨final, p', gone', r', done, simEnd, invEnd, rest'⟩ := ih inv' sim' allM noAbove' all ran closed low'
    refine ⟨final, p', gone', r', ?_, simEnd, invEnd, ?_⟩
    · simp only [Phases.lower, events_append, life_append, took, Option.bind_some, done]
    · intro c h
      simp only [Phases.lower, checks_append, List.mem_append] at h
      rcases h with h | h
      · refine checks_hold _ r (fun i t w seen => sub _ (inv'.seen i t w seen)) ?_ c h
        intro i t seen b share
        obtain ⟨sole, dirty⟩ := inv'.wrote i t seen
        have mine := inv'.bound i t (inv'.seen i t true seen)
        exact sole b (settled i ⟨mine.1, mine.2, dirty⟩ b share)
      · exact rest' c h

private theorem below_ceiling {facts : List Fact} {g : Nat} (h : .create g ∈ facts) :
    g ≤ ceiling facts := by
  induction facts with
  | nil => cases h
  | cons f rest ih =>
    rcases List.mem_cons.mp h with rfl | h
    · exact Nat.le_max_left _ _
    · have := ih h
      cases f <;> simp only [ceiling] <;> omega

private theorem inv_start (top : Nat) : Inv top [] (Phases.start top) {} [] {} := by
  constructor
  · constructor <;> simp [Live]
  all_goals simp [Phases.start, Live]

/-- A task the program creates and does not join. -/
private theorem spawned_moves {facts : List Fact} {c : Nat} :
    ∀ {p : Phases}, (.spawn c ∈ (p.lower facts).1 ↔ .spawn c ∈ facts) ∧
      (.join c ∈ (p.lower facts).1 ↔ .join c ∈ facts) := by
  induction facts with
  | nil => intro p; simp [Phases.lower]
  | cons f rest ih =>
    intro p
    simp only [Phases.lower, List.mem_append, List.mem_cons, ih]
    cases f <;> simp only [Phases.step]
    all_goals try split
    all_goals try split
    all_goals simp

/-- What a scan records of the tasks, beside what it started with. -/
theorem scanned_tasks {s last : Scan} {facts : List Fact} {c : Nat}
    (ok : scan s facts = .ok last) :
    (c ∈ last.spawned ↔ c ∈ s.spawned ∨ .spawn c ∈ facts) ∧
      (c ∈ last.joined ↔ c ∈ s.joined ∨ .join c ∈ facts) := by
  induction facts generalizing s with
  | nil => cases ok; simp
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      rw [(ih ok).1, (ih ok).2]
      cases f <;> simp only [scanStep] at stepped
      all_goals repeat' split at stepped
      all_goals cases stepped
      all_goals simp
      all_goals grind

private theorem sim_start (facts : List Fact) :
    Sim (program facts).shares (program facts).opened [] (Phases.start (ceiling facts)) {} []
      (program facts).initial := by
  constructor <;> simp [Program.initial, Program.opened, Live]

/-- **Every fact list `decideFacts` admits is a program the checker certifies**,
phases, moves, and worker creations included: its accesses are authorized by
shares fixed for the whole program, no two of them conflict unordered, every
task is joined, every phase is destroyed once and only when quiescent, and
`Lifetime.run` takes every event. -/
theorem admitted_program_is_certified {facts : List Fact}
    (ok : decideFacts facts = .admitted) :
    ∃ certificate, check (program facts).state = some certificate ∧
      certificate.checked = (program facts).state ∧
      certificate.premises = [.initialAuthorityAndUniqueLifetimeIds] := by
  have monitored' := monitored_iff_admitted.mpr ok
  simp only [monitored] at monitored'
  split at monitored'
  · cases monitored'
  rename_i d ran
  have closed := monitored'
  simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at monitored'
  obtain ⟨life, p', gone, r', took, sim, inv, checks⟩ := replay facts (pastMoves := [])
    (inv_start (ceiling facts)) (sim_start facts) (by simp [program])
    (by intro _ _; simp [movedPhase]) (by simp [program]) ran closed fun g h => below_ceiling h
  have took' : Lifetime.run (program facts).initial (program facts).events = some life := took
  have empty : life.custody = [] := by
    refine List.eq_nil_iff_forall_not_mem.mpr ?_
    rintro ⟨i, t⟩ h
    obtain ⟨open_, ⟨g, live, _, _⟩ | ⟨np, ho⟩⟩ := (sim.custody i t).mp h
    · exact live.2 (monitored'.2 g live.1)
    · obtain ⟨s, hs⟩ := firstCustody_mem_shares ho
      exact np s hs
  have scanned := run_scans ran
  have valid : (program facts).state.Valid := by
    refine ⟨?_, ?_, by simp [Program.state], (firstCustody_nodup _ _ _).1, ?_, ?_, ?_⟩
    · simp only [List.all_eq_true]; exact fun c h => (checks c h).1
    · simp only [List.all_eq_true]; exact fun c h => (checks c h).2
    · simp only [Program.state, List.filterMap_eq_nil_iff]
      intro move member
      cases move <;> simp only
      rename_i c
      have spawned := (scanned_tasks (c := c) scanned).1.mpr
        (.inr ((spawned_moves (p := Phases.start (ceiling facts))).1.mp member))
      have joined := ((scanned_tasks scanned).2.mp (monitored'.1 c spawned)).resolve_left
        (by simp)
      have there : .join c ∈ (program facts).moves := spawned_moves.2.mpr joined
      simp [there]
    · simp [Program.state, took', empty]
    · simp [Program.state, took']
  exact ⟨⟨(program facts).state, .trustedExplicitTrace, assumptions (program facts).state⟩,
    by simp [check, valid], rfl, by simp [assumptions, Program.state]⟩

/-! ## The converse, under the windows -/

/-- A share `(i, t)` added by `p.lower rest` for an already-opened phase `i`
can only come from a `lend t g` in `rest`, whose borrower `t` has not yet acted
and is spawned. -/
private theorem later_share_is_lend {top : Nat} (rest : List Fact) :
    ∀ {p : Phases} {s s' : Scan} {i t : Nat},
      top ≤ p.last → i ≤ p.last → (i ≤ top → i ∈ s.created) →
      scan s rest = .ok s' → (∀ g, .create g ∈ rest → g ≤ top) →
      (i, t) ∈ (p.lower rest).2 →
      t ∉ s.acted ∧ (t ∈ s.spawned ∨ .spawn t ∈ rest) := by
  induction rest with
  | nil => intro p s s' i t _ _ _ _ _ h; simp [Phases.lower] at h
  | cons f rest ih =>
    intro p s s' i t hfloor hi htop scanned low hmem
    simp only [scan] at scanned
    split at scanned
    · cases scanned
    rename_i s1 one
    simp only [Phases.lower, List.mem_append] at hmem
    rcases hmem with here | later
    · cases f
      case create g =>
        simp only [Phases.step, List.mem_singleton, Prod.mk.injEq] at here
        simp only [scanStep] at one
        split at one
        · cases one
        rename_i fresh
        exact absurd (here.1 ▸ htop (here.1.symm ▸ low g (by simp))) fresh
      case lend b g =>
        simp only [Phases.step] at here
        split at here
        · simp only [List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at here
          rcases here with h | h <;> omega
        · simp only [List.mem_singleton, Prod.mk.injEq] at here
          simp only [scanStep] at one
          split at one
          · cases one
          split at one
          rotate_left
          · cases one
          rename_i win
          rw [here.2]
          exact ⟨win.2.2.1, .inl win.1⟩
      all_goals
        simp only [Phases.step] at here
        all_goals try split at here
        all_goals try split at here
        all_goals simp only [List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at here
        all_goals omega
    · have hge := step_last_ge p f rest.head?
      have hgrows := scanStep_grows one
      have htop1 : i ≤ top → i ∈ s1.created := fun h =>
        (scanStep_creates one).1.mpr (.inl (htop h))
      obtain ⟨hact, hsp⟩ := ih (Nat.le_trans hfloor hge) (Nat.le_trans hi hge) htop1 scanned
        (fun g h => low g (List.mem_cons_of_mem _ h)) later
      refine ⟨fun ha => hact (hgrows.2.1 t ha), ?_⟩
      rcases hsp with hsp | hsp
      · have h1 : scan s [f] = .ok s1 := by simp [scan, one]
        rcases scan_spawned_origin h1 hsp with old | now
        · exact .inl old
        · exact .inr (by simp at now; exact List.mem_cons_self .. |> fun h => now ▸ h)
      · exact .inr (List.mem_cons_of_mem _ hsp)

/-- `Lifetime.run` preserves `0 ∈ knownTasks` and therefore never takes `.spawn 0`. -/
private theorem run_no_spawn_zero {moves : List Move} {r : Replay} {life final : Lifetime.State}
    (h0 : 0 ∈ life.knownTasks) (ran : Lifetime.run life (r.events moves) = some final) :
    .spawn 0 ∉ moves := by
  induction moves generalizing r life with
  | nil => simp
  | cons m rest ih =>
    simp only [Replay.events, Lifetime.run] at ran
    cases hstep : Lifetime.step life (r.event m) with
    | none => simp [hstep] at ran
    | some life' =>
      simp only [hstep, Option.bind_some] at ran
      have h0' : 0 ∈ life'.knownTasks := by
        cases m <;> simp only [Replay.event, Lifetime.step] at hstep <;>
          split at hstep <;> first | contradiction | (cases Option.some.inj hstep; simp [h0])
      intro mem
      rcases List.mem_cons.mp mem with rfl | mem
      · simp only [Replay.event, Lifetime.step] at hstep
        split at hstep
        · rename_i h; exact h.2 h0
        · cases hstep
      · exact ih h0' ran mem

/-- `Lifetime.run` never takes `.join 0` when `(0, 0) ∉ parents`. -/
private theorem run_no_join_zero {moves : List Move} {r : Replay} {life final : Lifetime.State}
    (hp : (0, 0) ∉ life.parents)
    (ran : Lifetime.run life (r.events moves) = some final) :
    moves.head? ≠ some (.join 0) := by
  cases moves with
  | nil => simp
  | cons m rest =>
    intro eq
    simp only [List.head?_cons, Option.some.injEq] at eq
    subst eq
    simp only [Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    · rename_i h; exact hp h.2.2.1
    · simp at ran

/-- What else holds of the phases that a program has already left. -/
structure Aged (p : Phases) (d : Mon) (gone : List Nat) : Prop where
  deadPhase : ∀ g ∈ d.dead, (p.current g).id ∈ gone
  readerPhase : ∀ g b i, p.reader b g = some i → i ∈ gone ∨ i = (p.current g).id
  rested : ∀ g, (g, 0) ∈ d.custody → (p.current g).returned = false →
    (p.current g).lent = false → ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined

private theorem aged_step {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {next : Option Fact}
    (inv : Inv top past p d gone r) (aged : Aged p d gone) (stepped : d.step f = some d') :
    Aged (p.step f next).1 d' (ended gone (p.step f next).2.1) := by
  obtain ⟨scanned, guarded, buried, moved, c_, r_⟩ := step_parts stepped
  clear c_ r_
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait_, guarded⟩ := guarded
  clear wait_
  have deadMade := inv.mon.made
  have lentMade := inv.mon.lentMade
  have readerLent := inv.readerLent
  have retPhase := inv.returnedPhase
  have wrPhase := inv.workerPhase
  have custSingle := inv.mon.custSingle
  clear inv stepped
  obtain ⟨deadPhase, readerPhase, rested⟩ := aged
  cases f
  case spawn c =>
    simp only [scanStep, Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step, ended]
    exact ⟨by simpa [buried] using deadPhase, readerPhase, by simpa [← scanned, moved] using rested⟩
  case join c =>
    simp only [scanStep, Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step, ended]
    refine ⟨by simpa [buried] using deadPhase, readerPhase, fun g hc hret hunl b hlb => ?_⟩
    rw [← scanned] at hlb ⊢
    exact List.mem_cons_of_mem _ (rested g (moved ▸ hc) hret hunl b hlb)
  case create g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step, ended, Phases.put]
    refine ⟨fun g' hg => ?_, fun g' b i hr => ?_, fun g' hc hret hunl b hlb => ?_⟩
    · rw [buried] at hg
      have ne : g' ≠ g := fun eq => fresh (eq ▸ deadMade g' hg)
      simp [ne, deadPhase g' hg]
    · rcases readerPhase g' b i hr with h | h
      · exact .inl h
      · have ne : g' ≠ g := fun eq => fresh (eq ▸ lentMade g' b (readerLent g' b i hr))
        exact .inr (by simp [ne, h])
    · rw [← scanned] at hlb ⊢
      have ne : g' ≠ g := fun eq => fresh (eq ▸ lentMade g' b hlb)
      simp only [ne, ite_false] at hret hunl
      rw [moved] at hc
      exact rested g' ((List.mem_cons.mp hc).resolve_left (by simp [ne])) hret hunl b hlb
  case workerCreate t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [decide_eq_true_eq] at guarded
    have tne : t ≠ 0 := guarded.1
    simp only [Phases.step, tne, ite_false, ended, Phases.put]
    refine ⟨fun g' hg => ?_, fun g' b i hr => ?_, fun g' hc hret hunl b hlb => ?_⟩
    · rw [buried] at hg
      have ne : g' ≠ g := fun eq => fresh (eq ▸ deadMade g' hg)
      simp [ne, deadPhase g' hg]
    · rcases readerPhase g' b i hr with h | h
      · exact .inl h
      · have ne : g' ≠ g := fun eq => fresh (eq ▸ lentMade g' b (readerLent g' b i hr))
        exact .inr (by simp [ne, h])
    · rw [← scanned] at hlb ⊢
      have ne : g' ≠ g := fun eq => fresh (eq ▸ lentMade g' b hlb)
      simp only [ne, ite_false] at hret hunl
      rw [moved] at hc
      exact rested g' ((List.mem_cons.mp hc).resolve_left (by simp [ne])) hret hunl b hlb
  case giveBack b g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [decide_eq_true_eq] at guarded
    simp only [Phases.step]
    split
    · rename_i hret
      simp only [ended, Phases.advance, Phases.put]
      refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
      · rw [buried] at hg
        have ne : g' ≠ g := fun eq => guarded.1 (eq ▸ hg)
        simp only [ne, ite_false]; exact List.mem_cons_of_mem _ (deadPhase g' hg)
      · rcases readerPhase g' b' i hr with h | h
        · exact .inl (List.mem_cons_of_mem _ h)
        · by_cases eq : g' = g
          · subst eq; exact .inl (by simp [h])
          · exact .inr (by simp [eq, h])
      · rw [← scanned] at hlb ⊢; rw [moved] at hc
        by_cases eq : g' = g
        · subst eq; exact (retPhase g' hc hret).2.2.2 b' hlb
        · simp only [eq, ite_false] at hret' hunl
          exact rested g' hc hret' hunl b' hlb
    · simp only [ended]
      exact ⟨by simpa [buried] using deadPhase, readerPhase, by simpa [← scanned, moved] using rested⟩
  case access t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [decide_eq_true_eq] at guarded
    simp only [Phases.step]
    split
    · rename_i zero; subst zero
      split
      · rename_i hret
        simp only [ended, Phases.advance, Phases.put]
        refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
        · rw [buried] at hg
          have ne : g' ≠ g := fun eq => guarded.1 (eq ▸ hg)
          simp only [ne, ite_false]; exact List.mem_cons_of_mem _ (deadPhase g' hg)
        · rcases readerPhase g' b' i hr with h | h
          · exact .inl (List.mem_cons_of_mem _ h)
          · by_cases eq : g' = g
            · subst eq; exact .inl (by simp [h])
            · exact .inr (by simp [eq, h])
        · rw [← scanned] at hlb ⊢; rw [moved] at hc
          by_cases eq : g' = g
          · subst eq; exact (retPhase g' hc hret).2.2.2 b' hlb
          · simp only [eq, ite_false] at hret' hunl
            exact rested g' hc hret' hunl b' hlb
      · simp only [ended]
        exact ⟨by simpa [buried] using deadPhase, readerPhase, by simpa [← scanned, moved] using rested⟩
    · simp only [ended]
      exact ⟨by simpa [buried] using deadPhase, readerPhase, by simpa [← scanned, moved] using rested⟩
  case workerWrite t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [decide_eq_true_eq] at guarded
    have tne : t ≠ 0 := guarded.1
    simp only [Phases.step, tne, ite_false, ended]
    exact ⟨by simpa [buried] using deadPhase, readerPhase, by simpa [← scanned, moved] using rested⟩
  case write g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    simp only [Phases.step]
    split
    · simp only [ended, Phases.advance, Phases.put]
      refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
      · rw [buried] at hg
        have ne : g' ≠ g := fun eq => guarded.1.1 (eq ▸ hg)
        simp only [ne, ite_false]; exact List.mem_cons_of_mem _ (deadPhase g' hg)
      · rcases readerPhase g' b' i hr with h | h
        · exact .inl (List.mem_cons_of_mem _ h)
        · by_cases eq : g' = g
          · subst eq; exact .inl (by simp [h])
          · exact .inr (by simp [eq, h])
      · rw [← scanned] at hlb ⊢; rw [moved] at hc
        by_cases eq : g' = g
        · subst eq; exact guarded.2 b' hlb
        · simp only [eq, ite_false] at hret' hunl
          exact rested g' hc hret' hunl b' hlb
    · simp only [ended, Phases.put]
      refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
      · rw [buried] at hg
        by_cases eq : g' = g
        · subst eq; simp [deadPhase g' hg]
        · simp [eq, deadPhase g' hg]
      · rcases readerPhase g' b' i hr with h | h
        · exact .inl h
        · by_cases eq : g' = g
          · subst eq; exact .inr (by simp [h])
          · exact .inr (by simp [eq, h])
      · rw [← scanned] at hlb ⊢; rw [moved] at hc
        by_cases eq : g' = g
        · subst eq; exact guarded.2 b' hlb
        · simp only [eq, ite_false] at hret' hunl
          exact rested g' hc hret' hunl b' hlb
  case move c g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    simp only [Phases.step, ended, Phases.advance, Phases.put]
    refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
    · rw [buried] at hg
      have ne : g' ≠ g := fun eq => guarded.1.2.2.2.1 (eq ▸ hg)
      simp only [ne, ite_false]; exact List.mem_cons_of_mem _ (deadPhase g' hg)
    · rcases readerPhase g' b' i hr with h | h
      · exact .inl (List.mem_cons_of_mem _ h)
      · by_cases eq : g' = g
        · subst eq; exact .inl (by simp [h])
        · exact .inr (by simp [eq, h])
    · rw [← scanned] at hlb ⊢; rw [moved] at hc
      have ne : g' ≠ g := fun eq => by
        rcases List.mem_cons.mp hc with hc | hc
        · simp only [Prod.mk.injEq] at hc; exact guarded.1.1 hc.2.symm
        · simp only [List.mem_filter, decide_eq_true_eq] at hc; exact hc.2 eq
      simp only [ne, ite_false] at hret' hunl
      have hc' : (g', 0) ∈ d.custody := by
        rcases List.mem_cons.mp hc with hc | hc
        · simp only [Prod.mk.injEq] at hc; exact absurd hc.1 ne
        · exact (List.mem_filter.mp hc).1
      exact rested g' hc' hret' hunl b' hlb
  case moveBack c g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [decide_eq_true_eq] at guarded
    simp only [Phases.step, ended, Phases.put]
    refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
    · rw [buried] at hg
      by_cases eq : g' = g
      · subst eq; simp [deadPhase g' hg]
      · simp [eq, deadPhase g' hg]
    · rcases readerPhase g' b' i hr with h | h
      · exact .inl h
      · by_cases eq : g' = g
        · subst eq; exact .inr (by simp [h])
        · exact .inr (by simp [eq, h])
    · rw [← scanned] at hlb ⊢; rw [moved] at hc
      by_cases eq : g' = g
      · subst eq; simp at hret'
      · simp only [eq, ite_false] at hret' hunl
        have hc' : (g', 0) ∈ d.custody := by
          rcases List.mem_cons.mp hc with hc | hc
          · simp only [Prod.mk.injEq] at hc; exact absurd hc.1 eq
          · exact (List.mem_filter.mp hc).1
        exact rested g' hc' hret' hunl b' hlb
  case lend b g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [decide_eq_true_eq] at guarded
    simp only [Phases.step]
    split
    · simp only [ended, Phases.serve, Phases.advance, Phases.put]
      refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
      · rw [buried] at hg
        have ne : g' ≠ g := fun eq => guarded.1 (eq ▸ hg)
        simp only [ne, ite_false]; exact List.mem_cons_of_mem _ (deadPhase g' hg)
      · dsimp only at hr
        split at hr
        · rename_i heq; cases hr; exact .inr (by simp [heq.2])
        · rcases readerPhase g' b' i hr with h | h
          · exact .inl (List.mem_cons_of_mem _ h)
          · by_cases eq : g' = g
            · subst eq; exact .inl (by simp [h])
            · exact .inr (by simp [eq, h])
      · rw [← scanned] at hlb ⊢; rw [moved] at hc
        by_cases eq : g' = g
        · subst eq; simp at hunl
        · simp only [eq, ite_false] at hret' hunl
          rcases List.mem_cons.mp hlb with hlb | hlb
          · simp only [Prod.mk.injEq] at hlb; exact absurd hlb.1 eq
          · exact rested g' hc hret' hunl b' hlb
    · simp only [ended, Phases.serve, Phases.put]
      refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
      · rw [buried] at hg
        by_cases eq : g' = g
        · subst eq; simp [deadPhase g' hg]
        · simp [eq, deadPhase g' hg]
      · dsimp only at hr
        split at hr
        · rename_i heq; cases hr; exact .inr (by simp [heq.2])
        · rcases readerPhase g' b' i hr with h | h
          · exact .inl h
          · by_cases eq : g' = g
            · subst eq; exact .inr (by simp [h])
            · exact .inr (by simp [eq, h])
      · rw [← scanned] at hlb ⊢; rw [moved] at hc
        by_cases eq : g' = g
        · subst eq; simp at hunl
        · simp only [eq, ite_false] at hret' hunl
          rcases List.mem_cons.mp hlb with hlb | hlb
          · simp only [Prod.mk.injEq] at hlb; exact absurd hlb.1 eq
          · exact rested g' hc hret' hunl b' hlb
  case destroy t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried; simp only [transfer] at moved
    simp only [Phases.step, ended]
    refine ⟨fun g' hg => ?_, fun g' b' i hr => ?_, fun g' hc hret' hunl b' hlb => ?_⟩
    · rw [buried] at hg
      rcases List.mem_cons.mp hg with rfl | hg
      · exact List.mem_cons_self ..
      · exact List.mem_cons_of_mem _ (deadPhase g' hg)
    · rcases readerPhase g' b' i hr with h | h
      · exact .inl (List.mem_cons_of_mem _ h)
      · exact .inr h
    · rw [← scanned] at hlb ⊢; rw [moved] at hc
      exact rested g' (List.mem_filter.mp hc).1 hret' hunl b' hlb

private theorem guard_of_life {top : Nat} {past S O : List (Nat × Nat)} {p : Phases} {d : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {next : Option Fact} {life life' : Lifetime.State}
    {s : Scan} (inv : Inv top past p d gone r) (aged : Aged p d gone)
    (sim : Sim S O past p d gone life) (sub : ∀ x ∈ past, x ∈ S)
    (noZeroLater : ∀ i, i ≤ (p.step f next).1.last → (i ≤ top → i ∈ d.scan.created) →
      (i, 0) ∈ S → (i, 0) ∈ past ++ (p.step f next).2.2)
    (noActedLater : ∀ i t, i ≤ p.last → (i ≤ top → i ∈ d.scan.created) → t ∈ s.acted →
      (i, t) ∈ S → (i, t) ∈ past ++ (p.step f next).2.2)
    (retWait : ∀ c, d.returning = some c → f = .join c)
    (noJoinZero : next ≠ some (.join 0))
    (scanned : scanStep d.scan f = .ok s)
    (ran : Lifetime.run life (r.events (p.step f next).2.1) = some life')
    (chk : ∀ c ∈ r.checks S (p.step f next).2.1, c.authorized = true) :
    d.guard f = true := by
  have waitOk : (match d.returning with | none => true | some c => decide (f = .join c)) = true := by
    cases hr : d.returning with
    | none => rfl
    | some c => simp [retWait c hr]
  have retNone : (∀ c, f ≠ .join c) → d.returning = none := fun ne => by
    cases hr : d.returning with
    | none => rfl
    | some c => exact absurd (retWait c hr) (ne c)
  have live {t i : Nat} {rest : List Lifetime.Event}
      (ok : Lifetime.run life (.access t i :: rest) = some life') :
      life.Active t ∧ i ∉ gone := by
    simp only [Lifetime.run, Lifetime.step] at ok
    split at ok
    · rename_i h; exact ⟨h.1, by simpa [Lifetime.State.Live, sim.dead] using h.2⟩
    · simp at ok
  have ends {t i : Nat} {o : Bool} {rest : List Lifetime.Event}
      (ok : Lifetime.run life (.destroy t i o :: rest) = some life') :
      life.Active t ∧ i ∉ gone ∧ (i, t) ∈ life.custody ∧
        ∀ b, (i, b) ∈ S → b = t ∨ b ∈ d.scan.joined := by
    simp only [Lifetime.run, Lifetime.step] at ok
    split at ok
    · rename_i h
      refine ⟨h.1, by simpa [Lifetime.State.Live, sim.dead] using h.2.1, h.2.2.1, fun b held => ?_⟩
      have quiet := h.2.2.2.1.1
      simp only [List.all_eq_true, decide_eq_true_eq, sim.holders, sim.terminal] at quiet
      simpa using quiet (i, b) held
    · simp at ok
  have alive {g : Nat} (h : (p.current g).id ∉ gone) : g ∉ d.dead := fun h' =>
    h (aged.deadPhase g h')
  have custOf {g t : Nat} (l : Live d g) (hc : ((p.current g).id, t) ∈ life.custody) :
      (g, t) ∈ d.custody := by
    obtain ⟨_, ⟨g', l', hid, hc'⟩ | ⟨np, _⟩⟩ := (sim.custody _ _).mp hc
    · exact inv.one g' g l' l hid ▸ hc'
    · obtain ⟨u, hu⟩ := inv_hasShare inv l
      exact absurd hu (np u)
  have back {g : Nat} (made : g ∈ d.scan.created) (open' : (p.current g).id ∉ gone)
      (quiet : ∀ b, ((p.current g).id, b) ∈ S → b = 0 ∨ b ∈ d.scan.joined) :
      ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined := by
    intro b lent
    by_cases done : b ∈ d.scan.joined
    · exact done
    · have held := (inv.reader g b ⟨made, alive open'⟩ lent done).2.2.2
      rcases quiet b (sub _ held) with rfl | h
      · exact absurd (inv.mon.lentSpawned g 0 lent) inv.mon.root
      · exact h
  have rootCustOfShare {g : Nat} (l : Live d g) (h0 : ((p.current g).id, 0) ∈ past) :
      (g, 0) ∈ d.custody := by
    obtain ⟨c, hc⟩ := inv.mon.liveHasCust g l
    by_cases cz : c = 0
    · exact cz ▸ hc
    · exact absurd ((inv.workerPhase g c hc cz).2.2.2.2.1 0 h0).symm cz
  have authHead {t i : Nat} {w : Bool} {rest : List Move}
      (h : (p.step f next).2.1 = .access t i w :: rest) :
      (i, t) ∈ S ∧ (w = true → ∀ b, (i, b) ∈ S → b = t) := by
    rw [h] at chk
    have c0 := chk ⟨decide ((i, t) ∈ S) && (!w || S.all fun s => decide (s.1 ≠ i ∨ s.2 = t)),
      r.seen.all fun a => decide (a.1 ≠ i ∨ a.2.1 = t ∨ (a.2.2 = false ∧ w = false))⟩
      (by simp [Replay.checks, Replay.check])
    simp only [Bool.and_eq_true, decide_eq_true_eq] at c0
    refine ⟨c0.1, fun hw b hb => ?_⟩
    have := c0.2
    rw [hw] at this
    simp only [Bool.not_true, Bool.false_or, List.all_eq_true, decide_eq_true_eq] at this
    exact (this (i, b) hb).resolve_left (by simp)
  have madeOf : ∀ g, f.uses = some g → g ∈ d.scan.created := fun g hu => by
    cases f <;> simp only [Fact.uses, Option.some.injEq, reduceCtorEq] at hu
    all_goals subst hu
    all_goals simp only [scanStep] at scanned
    all_goals split at scanned
    all_goals first | contradiction | (rename_i h; exact Decidable.not_not.mp h)
  simp only [Mon.guard, Bool.and_eq_true]
  refine ⟨waitOk, ?_⟩
  cases f <;> simp only [decide_eq_true_eq, Bool.and_eq_true, back_iff]
  case workerCreate t g =>
    by_cases tz : t = 0
    · subst tz
      have hsh : (p.step (.workerCreate 0 g) next).2.2 = [] := by simp [Phases.step]
      have hmov : (p.step (.workerCreate 0 g) next).2.1 = [.access 0 (p.last + 1) true] := by
        simp [Phases.step]
      have hmem := (authHead hmov).1
      have hle : p.last + 1 ≤ (p.step (.workerCreate 0 g) next).1.last := by simp [Phases.step]
      have hpast := noZeroLater (p.last + 1) hle (fun h => by have := inv.floor; omega) hmem
      rw [hsh, List.append_nil] at hpast
      have := (inv.bound _ _ hpast).1; omega
    · simp only [Phases.step, tz, ite_false, Replay.events, Replay.event] at ran
      have act := (live ran).1
      simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
        List.mem_singleton] at act
      exact ⟨tz, act.1.resolve_right tz, act.2⟩
  case spawn c =>
    simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    · rename_i h
      have fresh := h.2
      simp only [sim.known, List.mem_append, List.mem_singleton, not_or] at fresh
      exact ⟨fresh.2, fresh.1⟩
    · simp at ran
  case join c =>
    simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    · rename_i h
      have active := h.2.1.2
      have parent := h.2.2.1
      simp only [sim.terminal] at active
      simp only [sim.parents, List.mem_map, Prod.mk.injEq, and_true, exists_eq_right] at parent
      exact ⟨parent, active⟩
    · simp at ran
  case giveBack b g =>
    have made := madeOf g rfl
    by_cases hret : (p.current g).returned = true
    · simp only [Phases.step, hret, ite_true, Replay.events] at ran
      obtain ⟨_, open', hc, _⟩ := ends ran
      exact ⟨alive open', custOf ⟨made, alive open'⟩ hc⟩
    · have hmov : (p.step (.giveBack b g) next).2.1 = [.access 0 (p.current g).id false] := by
        simp [Phases.step, hret]
      have hsh : (p.step (.giveBack b g) next).2.2 = [] := by simp [Phases.step, hret]
      rw [hmov] at ran
      have open' := (live ran).2
      have l : Live d g := ⟨made, alive open'⟩
      obtain ⟨u, hu⟩ := inv_hasShare inv l
      have hmem := (authHead hmov).1
      have hpast := noZeroLater (p.current g).id
        (Nat.le_trans (inv.bound _ _ hu).1 (step_last_ge p _ next))
        (inv.bound _ _ hu).2 hmem
      rw [hsh, List.append_nil] at hpast
      exact ⟨l.2, rootCustOfShare l hpast⟩
  case access t g =>
    have made := madeOf g rfl
    have none' := retNone fun _ h => by cases h
    by_cases tz : t = 0
    · subst tz
      by_cases hret : (p.current g).returned = true
      · simp only [Phases.step, hret, ite_true, Replay.events] at ran
        obtain ⟨_, open', hc, _⟩ := ends ran
        exact ⟨alive open', .inl ⟨rfl, custOf ⟨made, alive open'⟩ hc⟩⟩
      · have hmov : (p.step (.access 0 g) next).2.1 = [.access 0 (p.current g).id false] := by
          simp [Phases.step, hret]
        have hsh : (p.step (.access 0 g) next).2.2 = [] := by simp [Phases.step, hret]
        rw [hmov] at ran
        have open' := (live ran).2
        have l : Live d g := ⟨made, alive open'⟩
        obtain ⟨u, hu⟩ := inv_hasShare inv l
        have hmem := (authHead hmov).1
        have hpast := noZeroLater (p.current g).id
          (Nat.le_trans (inv.bound _ _ hu).1 (step_last_ge p _ next))
          (inv.bound _ _ hu).2 hmem
        rw [hsh, List.append_nil] at hpast
        exact ⟨l.2, .inl ⟨rfl, rootCustOfShare l hpast⟩⟩
    · have hmov : (p.step (.access t g) next).2.1 =
          [.access t ((p.reader t g).getD (p.current g).id) false] := by
        simp [Phases.step, tz]
      have hsh : (p.step (.access t g) next).2.2 = [] := by simp [Phases.step, tz]
      rw [hmov] at ran
      obtain ⟨act, open'⟩ := live ran
      simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
        List.mem_singleton] at act
      have hsp : t ∈ d.scan.spawned := act.1.resolve_right tz
      have hnj : t ∉ d.scan.joined := act.2
      have halive : g ∉ d.dead := fun dead => by
        cases hr : p.reader t g with
        | none => rw [hr] at open'; exact open' (aged.deadPhase g dead)
        | some i =>
          rw [hr] at open'
          rcases aged.readerPhase g t i hr with h | h
          · exact open' h
          · exact open' (by simpa [h] using aged.deadPhase g dead)
      have l : Live d g := ⟨made, halive⟩
      refine ⟨halive, .inr ⟨hsp, hnj, ?_⟩⟩
      cases hr : p.reader t g with
      | some i => exact .inr (inv.readerLent g t i hr)
      | none =>
        rw [hr, Option.getD_none] at hmov
        have hmem := (authHead hmov).1
        obtain ⟨u, hu⟩ := inv_hasShare inv l
        have htact : t ∈ s.acted := by
          simp only [scanStep] at scanned
          split at scanned
          · cases scanned
          cases scanned; simp
        have hpast := noActedLater (p.current g).id t (inv.bound _ _ hu).1
          (inv.bound _ _ hu).2 htact hmem
        rw [hsh, List.append_nil] at hpast
        obtain ⟨c, hc⟩ := inv.mon.liveHasCust g l
        by_cases cz : c = 0
        · subst cz
          cases hret : (p.current g).returned with
          | false => exact .inr ((inv.rootBorrowers g t hc hret hpast).resolve_left tz)
          | true =>
            obtain ⟨_, _, ⟨w, _, _, huw, hj⟩, _⟩ := inv_ret_joined inv none' hc hret
            exact absurd (huw t hpast ▸ hj) hnj
        · have := (inv.workerPhase g c hc cz).2.2.2.2.1 t hpast
          exact .inl (this ▸ hc)
  case workerWrite t g =>
    have made := madeOf g rfl
    have none' := retNone fun _ h => by cases h
    by_cases tz : t = 0
    · subst tz
      have hsh : (p.step (.workerWrite 0 g) next).2.2 = [] := by simp [Phases.step]
      have hmov : (p.step (.workerWrite 0 g) next).2.1 = [.access 0 (p.last + 1) true] := by
        simp [Phases.step]
      have hmem := (authHead hmov).1
      have hle : p.last + 1 ≤ (p.step (.workerWrite 0 g) next).1.last := by simp [Phases.step]
      have hpast := noZeroLater (p.last + 1) hle (fun h => by have := inv.floor; omega) hmem
      rw [hsh, List.append_nil] at hpast
      have := (inv.bound _ _ hpast).1; omega
    · have hmov : (p.step (.workerWrite t g) next).2.1 =
          [.access t ((p.reader t g).getD (p.current g).id) true] := by
        simp [Phases.step, tz]
      have hsh : (p.step (.workerWrite t g) next).2.2 = [] := by simp [Phases.step, tz]
      rw [hmov] at ran
      obtain ⟨act, open'⟩ := live ran
      simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
        List.mem_singleton] at act
      have hsp : t ∈ d.scan.spawned := act.1.resolve_right tz
      have hnj : t ∉ d.scan.joined := act.2
      have halive : g ∉ d.dead := fun dead => by
        cases hr : p.reader t g with
        | none => rw [hr] at open'; exact open' (aged.deadPhase g dead)
        | some i =>
          rw [hr] at open'
          rcases aged.readerPhase g t i hr with h | h
          · exact open' h
          · exact open' (by simpa [h] using aged.deadPhase g dead)
      have l : Live d g := ⟨made, halive⟩
      refine ⟨tz, hsp, hnj, halive, ?_⟩
      cases hr : p.reader t g with
      | some i =>
        rw [hr, Option.getD_some] at hmov open'
        have sole := (authHead hmov).2 rfl
        have hlent := inv.readerLent g t i hr
        obtain ⟨hc0, hret, hri, _⟩ := inv.reader g t l hlent hnj
        rw [hr] at hri; cases hri
        exact absurd (sole 0 (sub _ (inv.rootOwn g hc0 hret))).symm tz
      | none =>
        rw [hr, Option.getD_none] at hmov
        obtain ⟨hmem, sole⟩ := authHead hmov
        obtain ⟨u, hu⟩ := inv_hasShare inv l
        have htact : t ∈ s.acted := by
          simp only [scanStep] at scanned
          split at scanned
          · cases scanned
          cases scanned; simp
        have hpast := noActedLater (p.current g).id t (inv.bound _ _ hu).1
          (inv.bound _ _ hu).2 htact hmem
        rw [hsh, List.append_nil] at hpast
        obtain ⟨c, hc⟩ := inv.mon.liveHasCust g l
        by_cases cz : c = 0
        · subst cz
          cases hret : (p.current g).returned with
          | false => exact absurd (sole rfl 0 (sub _ (inv.rootOwn g hc hret))).symm tz
          | true =>
            obtain ⟨_, _, ⟨w, _, _, huw, hj⟩, _⟩ := inv_ret_joined inv none' hc hret
            exact absurd (huw t hpast ▸ hj) hnj
        · have := (inv.workerPhase g c hc cz).2.2.2.2.1 t hpast
          exact this ▸ hc
  case lend b g =>
    have made := madeOf g rfl
    by_cases cond : ((p.current g).returned || (p.current g).written) = true
    · simp only [Phases.step, cond, ite_true, Replay.events] at ran
      obtain ⟨_, open', hc, _⟩ := ends ran
      exact ⟨alive open', custOf ⟨made, alive open'⟩ hc⟩
    · have hmov : (p.step (.lend b g) next).2.1 = [.access 0 (p.current g).id false] := by
        simp [Phases.step, cond]
      have hsh : (p.step (.lend b g) next).2.2 = [((p.current g).id, b)] := by
        simp [Phases.step, cond]
      have bne : b ≠ 0 := by
        simp only [scanStep] at scanned
        split at scanned
        · cases scanned
        split at scanned
        rotate_left
        · cases scanned
        rename_i win
        exact fun h => inv.mon.root (h ▸ win.1)
      rw [hmov] at ran
      have open' := (live ran).2
      have l : Live d g := ⟨made, alive open'⟩
      obtain ⟨u, hu⟩ := inv_hasShare inv l
      have hmem := (authHead hmov).1
      have hpast := noZeroLater (p.current g).id
        (Nat.le_trans (inv.bound _ _ hu).1 (step_last_ge p _ next))
        (inv.bound _ _ hu).2 hmem
      rw [hsh] at hpast
      have hpast' : ((p.current g).id, 0) ∈ past := by
        rcases List.mem_append.mp hpast with h | h
        · exact h
        · simp only [List.mem_singleton, Prod.mk.injEq] at h; exact absurd h.2.symm bne
      exact ⟨l.2, rootCustOfShare l hpast'⟩
  case write g =>
    have made := madeOf g rfl
    by_cases cond : ((p.current g).returned || (p.current g).lent) = true
    · simp only [Phases.step, cond, ite_true, Replay.events] at ran
      obtain ⟨_, open', hc, quiet⟩ := ends ran
      have l : Live d g := ⟨made, alive open'⟩
      exact ⟨⟨l.2, custOf l hc⟩, back made open' quiet⟩
    · have cond' : (p.current g).returned = false ∧ (p.current g).lent = false := by
        simpa [Bool.or_eq_true, not_or] using cond
      have hmov : (p.step (.write g) next).2.1 = [.access 0 (p.current g).id true] := by
        simp [Phases.step, cond]
      have hsh : (p.step (.write g) next).2.2 = [] := by simp [Phases.step, cond]
      rw [hmov] at ran
      have open' := (live ran).2
      have l : Live d g := ⟨made, alive open'⟩
      obtain ⟨u, hu⟩ := inv_hasShare inv l
      have hmem := (authHead hmov).1
      have hpast := noZeroLater (p.current g).id
        (Nat.le_trans (inv.bound _ _ hu).1 (step_last_ge p _ next))
        (inv.bound _ _ hu).2 hmem
      rw [hsh, List.append_nil] at hpast
      have hc0 := rootCustOfShare l hpast
      exact ⟨⟨l.2, hc0⟩, aged.rested g hc0 cond'.1 cond'.2⟩
  case move c g =>
    have made := madeOf g rfl
    simp only [Phases.step, Replay.events] at ran
    obtain ⟨_, open', hc, quiet⟩ := ends ran
    have l : Live d g := ⟨made, alive open'⟩
    have hc0 := custOf l hc
    simp only [Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    rotate_left
    · simp at ran
    simp only [Option.bind_some] at ran
    split at ran
    rotate_left
    · simp at ran
    rename_i htr
    have hsync : p.creating = some c := decide_eq_true_eq.mp htr.2.2.2.2
    have hdcr : d.creating = some c := inv.creating ▸ hsync
    have cne : c ≠ 0 := inv.mon.creatingChild c hdcr
    have actC := htr.2.1
    simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
      List.mem_singleton] at actC
    exact ⟨⟨cne, actC.1.resolve_right cne, actC.2, l.2, hc0, hdcr⟩, back made open' quiet⟩
  case moveBack c g =>
    have made := madeOf g rfl
    simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    rotate_left
    · simp at ran
    rename_i htr
    have hsync : next = some (.join c) := decide_eq_true_eq.mp htr.2.2.2.2
    have cne : c ≠ 0 := fun cz => noJoinZero (cz ▸ hsync)
    have open' : (p.current g).id ∉ gone := by simpa [Lifetime.State.Live, sim.dead] using htr.2.2.1
    have l : Live d g := ⟨made, alive open'⟩
    have hcc := custOf l htr.2.2.2.1
    have actC := htr.1
    simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
      List.mem_singleton] at actC
    exact ⟨cne, actC.1.resolve_right cne, actC.2, l.2, hcc⟩
  case destroy t g =>
    have made := madeOf g rfl
    simp only [Phases.step, Replay.events] at ran
    obtain ⟨act, open', hc, quiet⟩ := ends ran
    have l : Live d g := ⟨made, alive open'⟩
    have hct := custOf l hc
    simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
      List.mem_singleton] at act
    by_cases tz : t = 0
    · subst tz
      exact ⟨⟨.inl rfl, l.2, hct⟩, back made open' quiet⟩
    · exact ⟨⟨.inr ⟨act.1.resolve_right tz, act.2⟩, l.2, hct⟩,
        (inv.workerPhase g t hct tz).2.2.2.2.2⟩

/-- The checker's state follows its events, whatever the rest of the program shares. -/
private theorem sim_follows {top : Nat} {past S O : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {next : Option Fact} {life life' : Lifetime.State}
    (inv : Inv top past p d gone r) (stepped : d.step f = some d')
    (sim : Sim S O past p d gone life)
    (low : ∀ g, f = .create g → g ≤ top)
    (oUniq : ∀ i a b, (i, a) ∈ O → (i, b) ∈ O → a = b)
    (oNew : ∀ i t, (p.step f next).2.2 = (i, t) :: ((p.step f next).2.2).tail →
      (∀ s, (i, s) ∉ past) → (i, openedHolder f t) ∈ O)
    (ran : Lifetime.run life (r.events (p.step f next).2.1) = some life') :
    Sim S O (past ++ (p.step f next).2.2) (p.step f next).1 d'
      (ended gone (p.step f next).2.1) life' := by
  have retSync : ∀ c g, f = .moveBack c g → next = some (.join c) := by
    rintro c g rfl
    simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    · rename_i h; exact decide_eq_true_eq.mp h.2.2.2.2
    · simp at ran
  have quiet : ∀ t i, .destroy t i ∈ (p.step f next).2.1 →
      ∀ b, (i, b) ∈ S → b = t ∨ b ∈ d.scan.joined := by
    intro t i hmem b hb
    -- Every `.destroy t i` emitted by `Phases.step` is the first move in `(p.step f next).2.1`.
    have hhead : ∃ rest, (p.step f next).2.1 = .destroy t i :: rest := by
      cases f with
      | create _ | spawn _ | join _ | moveBack _ _ => simp [Phases.step] at hmem
      | move _ _ | destroy _ _ =>
        simp only [Phases.step, List.mem_cons, List.not_mem_nil, or_false, Move.destroy.injEq,
          reduceCtorEq] at hmem
        obtain ⟨rfl, rfl⟩ := hmem
        exact ⟨_, by simp [Phases.step] <;> rfl⟩
      | lend _ g =>
        by_cases hc : ((p.current g).returned || (p.current g).written) = true
        · simp only [Phases.step, hc, ite_true, List.mem_cons, List.not_mem_nil, or_false,
            Move.destroy.injEq, reduceCtorEq] at hmem
          obtain ⟨rfl, rfl⟩ := hmem
          exact ⟨[.access 0 (p.last + 1) false], by simp [Phases.step, hc]⟩
        · simp [Phases.step, hc] at hmem
      | access t' g =>
        by_cases tz : t' = 0
        · by_cases hr : (p.current g).returned = true
          · simp only [Phases.step, tz, hr, ite_true, List.mem_cons, List.not_mem_nil, or_false,
              Move.destroy.injEq, reduceCtorEq] at hmem
            obtain ⟨rfl, rfl⟩ := hmem
            exact ⟨[.access 0 (p.last + 1) false], by simp [Phases.step, tz, hr]⟩
          · simp [Phases.step, tz, hr] at hmem
        · simp [Phases.step, tz] at hmem
      | write g =>
        by_cases hc : ((p.current g).returned || (p.current g).lent) = true
        · simp only [Phases.step, hc, ite_true, List.mem_cons, List.not_mem_nil, or_false,
            Move.destroy.injEq, reduceCtorEq] at hmem
          obtain ⟨rfl, rfl⟩ := hmem
          exact ⟨[.access 0 (p.last + 1) true], by simp [Phases.step, hc]⟩
        · simp [Phases.step, hc] at hmem
      | workerCreate t' _ | workerWrite t' _ =>
        by_cases tz : t' = 0 <;> simp [Phases.step, tz] at hmem
      | giveBack _ g =>
        by_cases hr : (p.current g).returned = true
        · simp only [Phases.step, hr, ite_true, List.mem_cons, List.not_mem_nil, or_false,
            Move.destroy.injEq, reduceCtorEq] at hmem
          obtain ⟨rfl, rfl⟩ := hmem
          exact ⟨[.access 0 (p.last + 1) false], by simp [Phases.step, hr]⟩
        · simp [Phases.step, hr] at hmem
    obtain ⟨rest, hrest⟩ := hhead
    rw [hrest] at ran
    simp only [Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
    split at ran
    · rename_i h
      have q := h.2.2.2.1.1
      simp only [List.all_eq_true, decide_eq_true_eq, sim.holders, sim.terminal] at q
      simpa using q (i, b) hb
    · simp at ran
  obtain ⟨life'', ran'', sim''⟩ := life_step inv stepped sim low oUniq oNew retSync quiet
  rw [ran''] at ran
  cases Option.some.inj ran
  exact sim''

private theorem replay_back {top : Nat} {allMoves : List Move} {S : List (Nat × Nat)}
    (facts : List Fact) :
    ∀ {pastMoves : List Move} {past : List (Nat × Nat)} {p : Phases} {d : Mon}
      {gone : List Nat} {r : Replay} {life final : Lifetime.State} {s : Scan},
      Inv top past p d gone r → Aged p d gone →
      Sim S (firstCustody allMoves S []) past p d gone life →
      allMoves = pastMoves ++ (p.lower facts).1 →
      (∀ i, p.last < i → movedPhase pastMoves i = false) →
      S = past ++ (p.lower facts).2 →
      Lifetime.run life (r.events (p.lower facts).1) = some final →
      (∀ c ∈ r.checks S (p.lower facts).1, c.authorized = true) →
      scan d.scan facts = .ok s →
      (∀ c, d.returning = some c → facts.head? = some (.join c)) →
      (∀ g, .create g ∈ facts → g ≤ top) →
      ∃ last p' gone' r', d.run facts = some last ∧
        Sim S (firstCustody allMoves S []) S p' last gone' final ∧
        Inv top S p' last gone' r' := by
  induction facts with
  | nil =>
    intro pastMoves past p d gone r life final s inv _ sim _ _ all ran _ _ _ _
    simp only [Phases.lower, List.append_nil] at all
    subst all
    cases ran
    exact ⟨d, p, gone, r, rfl, sim, inv⟩
  | cons f rest ih =>
    intro pastMoves past p d gone r life final s inv aged sim allM noAbove all ran chk
      scanned retHead low
    simp only [Phases.lower, events_append, life_append] at ran
    cases here : Lifetime.run life (r.events (p.step f rest.head?).2.1) with
    | none => simp [here] at ran
    | some life' =>
      simp only [here, Option.bind_some] at ran
      simp only [scan] at scanned
      split at scanned
      · cases scanned
      rename_i s' one
      have low' : ∀ g, .create g ∈ rest → g ≤ top := fun g h => low g (List.mem_cons_of_mem _ h)
      have lowHere : ∀ g, f = .create g → g ≤ top := fun g h => low g (by simp [h])
      simp only [Phases.lower] at all allM
      rw [← List.append_assoc] at all allM
      have chkHere : ∀ c ∈ r.checks S (p.step f rest.head?).2.1, c.authorized = true := fun c h =>
        chk c (by simp only [Phases.lower, checks_append, List.mem_append]; exact .inl h)
      have chkRest : ∀ c ∈ (r.after (p.step f rest.head?).2.1).checks S
          ((p.step f rest.head?).1.lower rest).1, c.authorized = true := fun c h =>
        chk c (by simp only [Phases.lower, checks_append, List.mem_append]; exact .inr h)
      have h0life : 0 ∈ life.knownTasks := by rw [sim.known]; simp
      have h0life' : 0 ∈ life'.knownTasks := by
        have h : ∀ (es : List Lifetime.Event) (st st' : Lifetime.State),
            0 ∈ st.knownTasks → Lifetime.run st es = some st' → 0 ∈ st'.knownTasks := by
          intro es; induction es with
          | nil => intro st st' h0 hr; cases hr; exact h0
          | cons e es ihe =>
            intro st st' h0 hr
            simp only [Lifetime.run] at hr
            cases hs : Lifetime.step st e with
            | none => simp [hs] at hr
            | some st1 =>
              simp only [hs, Option.bind_some] at hr
              have h01 : 0 ∈ st1.knownTasks := by
                cases e <;> simp only [Lifetime.step] at hs <;> split at hs <;>
                  first | contradiction | (cases Option.some.inj hs; simp [h0])
              exact ihe st1 st' h01 hr
        exact h _ life life' h0life here
      have noSpawn0 : .spawn 0 ∉ rest := fun mem =>
        run_no_spawn_zero h0life' ran (spawned_moves.1.mpr mem)
      have noZeroLater : ∀ i, i ≤ (p.step f rest.head?).1.last → (i ≤ top → i ∈ d.scan.created) →
          (i, 0) ∈ S → (i, 0) ∈ past ++ (p.step f rest.head?).2.2 := by
        intro i hi htop hmem
        rw [all] at hmem
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact hmem
        · have htop' : i ≤ top → i ∈ s'.created := fun h =>
            (scanStep_creates one).1.mpr (.inl (htop h))
          obtain ⟨_, hsp⟩ := later_share_is_lend rest
            (Nat.le_trans inv.floor (step_last_ge p f rest.head?)) hi htop' scanned low' hmem
          rcases hsp with hsp | hsp
          · have h1 : scan d.scan [f] = .ok s' := by simp [scan, one]
            rcases scan_spawned_origin h1 hsp with old | now
            · exact absurd old inv.mon.root
            · simp only [List.mem_singleton] at now
              subst now
              have h0' : .spawn 0 ∈ (p.step (.spawn 0) rest.head?).2.1 := by simp [Phases.step]
              exact absurd h0' (run_no_spawn_zero h0life here)
          · exact absurd hsp noSpawn0
      have noActedLater : ∀ i t, i ≤ p.last → (i ≤ top → i ∈ d.scan.created) → t ∈ s'.acted →
          (i, t) ∈ S → (i, t) ∈ past ++ (p.step f rest.head?).2.2 := by
        intro i t hi htop hact hmem
        rw [all] at hmem
        rcases List.mem_append.mp hmem with hmem | hmem
        · exact hmem
        · have htop' : i ≤ top → i ∈ s'.created := fun h =>
            (scanStep_creates one).1.mpr (.inl (htop h))
          obtain ⟨hna, _⟩ := later_share_is_lend rest
            (Nat.le_trans inv.floor (step_last_ge p f rest.head?))
            (Nat.le_trans hi (step_last_ge p f rest.head?)) htop' scanned low' hmem
          exact absurd hact hna
      have retWait : ∀ c, d.returning = some c → f = .join c := fun c h => by
        have := retHead c h; simp at this; exact this
      have noJoin0 : rest.head? ≠ some (.join 0) := by
        intro hq
        cases rest with
        | nil => simp at hq
        | cons f1 rest1 =>
          simp only [List.head?_cons, Option.some.injEq] at hq
          subst hq
          have hp0 : (0, 0) ∉ life'.parents := by
            have h0p : (0, 0) ∉ life.parents := by
              simp only [sim.parents, List.mem_map, Prod.mk.injEq, and_true, not_exists]
              rintro c ⟨hc, eq⟩; exact inv.mon.root (eq ▸ hc)
            have h : ∀ (ms : List Move) (r0 : Replay) (st st' : Lifetime.State),
                0 ∈ st.knownTasks → (0, 0) ∉ st.parents →
                Lifetime.run st (r0.events ms) = some st' → (0, 0) ∉ st'.parents := by
              intro ms; induction ms with
              | nil => intro _ st st' _ hp hr; cases hr; exact hp
              | cons m ms ihm =>
                intro r0 st st' h0 hp hr
                simp only [Replay.events, Lifetime.run] at hr
                cases hs : Lifetime.step st (r0.event m) with
                | none => simp [hs] at hr
                | some st1 =>
                  simp only [hs, Option.bind_some] at hr
                  have h01 : 0 ∈ st1.knownTasks ∧ (0, 0) ∉ st1.parents := by
                    cases m
                    case spawn c =>
                      simp only [Replay.event, Lifetime.step] at hs
                      split at hs
                      · rename_i hsp; cases Option.some.inj hs
                        exact ⟨by simp [h0], by
                          simp only [List.mem_cons, Prod.mk.injEq, and_true, not_or]
                          exact ⟨fun eq => hsp.2 (eq ▸ h0), hp⟩⟩
                      · cases hs
                    all_goals
                      simp only [Replay.event, Lifetime.step] at hs
                      split at hs
                      · cases Option.some.inj hs; exact ⟨by simp [h0], by simp [hp]⟩
                      · cases hs
                  exact ihm _ st1 st' h01.1 h01.2 hr
            exact h _ r life life' h0life h0p here
          have hm : (((p.step f (some (.join 0))).1.lower (.join 0 :: rest1)).1).head? =
              some (.join 0) := by simp [Phases.lower, Phases.step]
          exact run_no_join_zero hp0 ran hm
      have guarded := guard_of_life inv aged sim
        (fun x h => by rw [all]; exact List.mem_append_left _ (List.mem_append_left _ h))
        noZeroLater noActedLater retWait noJoin0 one here chkHere
      let d' : Mon := ⟨s', bury d.dead f, transfer d.custody f, d.create f, f.returns⟩
      have stepped : d.step f = some d' := by simp [Mon.step, one, guarded, d']
      have inv' := inv_step (next := rest.head?) inv stepped lowHere
      have oNew : ∀ i t, (p.step f rest.head?).2.2 = (i, t) :: ((p.step f rest.head?).2.2).tail →
          (∀ s, (i, s) ∉ past) →
          (i, openedHolder f t) ∈ firstCustody allMoves S [] := by
        intro i t hhead hpast
        have hmem := firstCustody_append_fresh allMoves past
          (((p.step f rest.head?).2.2).tail ++ ((p.step f rest.head?).1.lower rest).2)
          i t [] (by simp) hpast
        have hS : S = past ++ (i, t) :: (((p.step f rest.head?).2.2).tail ++
            ((p.step f rest.head?).1.lower rest).2) := by
          rw [all, List.append_assoc, hhead]; rfl
        rw [← hS] at hmem
        cases f
        case move c g =>
          simp only [Phases.step, List.cons.injEq, Prod.mk.injEq] at hhead
          obtain ⟨⟨rfl, rfl⟩, _⟩ := hhead
          have cne : c ≠ 0 := by
            simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at guarded
            exact guarded.2.1.1
          have htr : .transfer 0 c (p.last + 1) (decide (p.creating = some c)) ∈ allMoves := by
            rw [allM]
            exact List.mem_append_left _ (List.mem_append_right _ (by simp [Phases.step]))
          simpa [openedHolder, movedPhase_mem cne htr] using hmem
        case workerCreate t' g =>
          have tne : t' ≠ 0 := by
            simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at guarded
            exact guarded.2.1
          simp only [Phases.step, tne, ite_false, List.cons.injEq, Prod.mk.injEq] at hhead
          obtain ⟨⟨rfl, rfl⟩, _⟩ := hhead
          have hmp : movedPhase allMoves (p.last + 1) = false := by
            rw [allM, movedPhase_append, movedPhase_append, Bool.or_eq_false_iff, Bool.or_eq_false_iff]
            refine ⟨⟨noAbove (p.last + 1) (by omega), by simp [Phases.step, tne, movedPhase]⟩,
              movedPhase_lower_le rest _ (by simp [Phases.step, tne])⟩
          simpa [openedHolder, hmp] using hmem
        case lend b g =>
          simp only [Phases.step] at hhead
          split at hhead
          · simp only [List.cons.injEq, Prod.mk.injEq] at hhead
            obtain ⟨⟨_, rfl⟩, _⟩ := hhead
            simpa [openedHolder] using hmem
          · rename_i cond
            simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at cond
            simp only [List.cons.injEq, Prod.mk.injEq] at hhead
            simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at guarded
            exact absurd (hhead.1.1 ▸ inv.rootOwn g guarded.2.2 cond.1) (hpast 0)
        all_goals
          cases hzero : t with
          | zero => rw [hzero] at hmem; simpa [openedHolder] using hmem
          | succ k =>
            rw [hzero] at hhead
            simp only [Phases.step] at hhead
            all_goals try split at hhead
            all_goals try split at hhead
            all_goals simp only [List.cons.injEq, Prod.mk.injEq, reduceCtorEq] at hhead
            all_goals cases hhead.1.2
      have sim' := sim_follows inv stepped sim lowHere
        (fun i a b ha hb => firstCustody_unique ha hb) oNew here
      have noAbove' : ∀ i, (p.step f rest.head?).1.last < i →
          movedPhase (pastMoves ++ (p.step f rest.head?).2.1) i = false := fun i hi => by
        rw [movedPhase_append, Bool.or_eq_false_iff]
        exact ⟨noAbove i (Nat.lt_of_le_of_lt (step_last_ge p f rest.head?) hi),
          movedPhase_step_gt p f rest.head? hi⟩
      have retHead' : ∀ c, d'.returning = some c → rest.head? = some (.join c) := by
        intro c hret
        cases f <;> simp only [d', Fact.returns, reduceCtorEq, Option.some.injEq] at hret
        subst hret
        simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step] at here
        split at here
        · rename_i h; exact decide_eq_true_eq.mp h.2.2.2.2
        · simp at here
      obtain ⟨last, p', gone', r', done, simEnd, invEnd⟩ :=
        ih inv' (aged_step inv aged stepped) sim' allM noAbove' all ran chkRest scanned retHead' low'
      exact ⟨last, p', gone', r', by simp [Mon.run, stepped, done], simEnd, invEnd⟩

/-- **What `decideFacts` admits is exactly what the phase program passes**, for
every fact list inside the windows, moved Buffers and worker-created Buffers
included. This is the Rust decision, `check_windows` and then `check_concurrent`
on the phases with every phase destroyed, against the model's one resource per
generation. -/
theorem admitted_iff_scanned_and_certified {facts : List Fact} :
    decideFacts facts = .admitted ↔ (∃ s, scan {} facts = .ok s) ∧
      (check (program facts).state).isSome = true := by
  constructor
  · intro ok
    obtain ⟨scanned, _, _⟩ := admitted_facts ok
    obtain ⟨c, checked, _⟩ := admitted_program_is_certified ok
    exact ⟨scanned, by simp [checked]⟩
  · rintro ⟨⟨s, scanned⟩, checked⟩
    have valid : (program facts).state.Valid := by
      unfold check at checked
      split at checked
      · assumption
      · cases checked
    obtain ⟨auth, _, _, _, tasks, quiescent, _⟩ := valid
    simp only [Program.state] at auth tasks quiescent
    split at quiescent
    rotate_left
    · cases quiescent
    rename_i final ran
    obtain ⟨last, p', gone, r', done, sim, inv⟩ := replay_back facts (pastMoves := [])
      (inv_start (ceiling facts)) (by constructor <;> simp [Phases.start])
      (sim_start facts) (by simp [program]) (by intro _ _; simp [movedPhase])
      (by simp [program]) ran (List.all_eq_true.mp auth) scanned (by simp)
      fun g h => below_ceiling h
    refine monitored_iff_admitted.mp ?_
    simp only [monitored, done, Mon.closed, Bool.and_eq_true, List.all_eq_true,
      decide_eq_true_eq]
    have seen := run_scans done
    constructor
    · intro c spawned
      have there := ((scanned_tasks seen).1.mp spawned).resolve_left (by simp)
      have event : .spawn c ∈ (program facts).moves := spawned_moves.1.mpr there
      have joined := List.filterMap_eq_nil_iff.mp tasks _ event
      simp only [ite_eq_left_iff, reduceCtorEq, imp_false, Decidable.not_not] at joined
      exact (scanned_tasks seen).2.mpr (.inr (spawned_moves.2.mp joined))
    · intro g created
      by_cases dead : g ∈ last.dead
      · exact dead
      · obtain ⟨t, ht⟩ := inv.mon.liveHasCust g ⟨created, dead⟩
        have held := (sim.custody (p'.current g).id t).mpr
          ⟨inv.open_ g ⟨created, dead⟩, .inl ⟨g, ⟨created, dead⟩, rfl, ht⟩⟩
        rw [List.isEmpty_iff.mp quiescent] at held
        cases held

/-- The same equivalence stated with `authorized facts = true`, matching the
earlier signature without `Plain`. -/
theorem admitted_iff_certified {facts : List Fact} :
    decideFacts facts = .admitted ↔ (∃ s, scan {} facts = .ok s) ∧ authorized facts = true ∧
      (check (program facts).state).isSome = true := by
  constructor
  · intro ok
    obtain ⟨scanned, allowed, _⟩ := admitted_facts ok
    exact ⟨scanned, allowed, (admitted_iff_scanned_and_certified.mp ok).2⟩
  · rintro ⟨scanned, _, checked⟩
    exact admitted_iff_scanned_and_certified.mpr ⟨scanned, checked⟩

/-- The lifetime half on its own: the phase events of an admitted list replay. -/
theorem admitted_program_replays {facts : List Fact}
    (ok : decideFacts facts = .admitted) :
    (Lifetime.run (program facts).initial (program facts).events).isSome = true := by
  obtain ⟨_, checked, _⟩ := admitted_program_is_certified ok
  exact accepted_lifetimes_replay checked

/-- The converse is false: `check` alone does not imply `decideFacts`. Here a
task is created before the generation it borrows. The windows refuse the list,
as the Rust route does before it calls the checker; the checker takes it. -/
theorem windows_are_not_implied :
    let facts : List Fact := [.spawn 1, .create 1, .lend 1 1, .access 1 1, .join 1,
      .giveBack 1 1, .destroy 0 1]
    decideFacts facts = .lendOutsideWindow ∧ (check (program facts).state).isSome = true := by
  decide

end QCore.LivenessPhases

