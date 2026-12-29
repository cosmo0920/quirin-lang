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

/-! Card LIVENESS-SOURCE-TRACE-FRAGMENT: the authority phases of
`qcore_core::generation_liveness::lower_facts`, and the proof that they pass the
unedited checker model.

The Rust checker never sees a generation. It sees *phases*: a write after a
lend, or a lend after a write, ends the generation's current phase with the
checker's own `Destroy` and opens another, because the checker's shares are
fixed for a whole program. `QCore.GenerationLiveness` keeps one resource per
generation instead and states what such a `Destroy` decides. Until now only
vectors tied the two.

`program` is the phase lowering, event for event. `state` is what
`QCore.Concurrency.check` is given for it: the lifetime events, whether each
access is authorized by the fixed shares, and whether two accesses conflict.
`admitted_program_is_certified` proves, for every fact list that moves no
generation into a worker and creates none in one (`Plain`), that a list `decideFacts` admits passes that
check, and `admitted_iff_certified` that, inside the structural windows, no
other list does. The phases of a moved generation, and of one a worker created,
are tied to the model by the decision vectors only. -/

namespace QCore.LivenessPhases

open QCore.Concurrency QCore.GenerationLiveness QCore.LivenessMonitor

/-! ## The lowering -/

structure Phase where
  id : Nat
  written : Bool := false
  lent : Bool := false
  deriving DecidableEq, Repr

structure Phases where
  /-- Each generation's current phase. -/
  current : Nat → Phase
  /-- Task, generation: the phase that task was lent. -/
  reader : Nat → Nat → Option Nat
  /-- The last identity given to a phase after a generation's first. -/
  last : Nat

def Phases.put (p : Phases) (g : Nat) (phase : Phase) : Phases :=
  { p with current := fun g' => if g' = g then phase else p.current g' }

def Phases.serve (p : Phases) (t g i : Nat) : Phases :=
  { p with reader := fun t' g' => if t' = t ∧ g' = g then some i else p.reader t' g' }

/-- End the current phase and open the next as `phase`. -/
def Phases.advance (p : Phases) (g : Nat) (written lent : Bool) : Phases :=
  { p.put g ⟨p.last + 1, written, lent⟩ with last := p.last + 1 }

/-- One event of the lowered program. A resource is a phase. -/
inductive Move where
  | access (task phase : Nat) (write : Bool)
  | spawn (child : Nat)
  | join (child : Nat)
  | destroy (task phase : Nat)
  deriving DecidableEq, Repr

/-- The next phases, the events of one fact, and the shares it adds. The phases
of a generation moved into a worker or created by one are not lowered here: every theorem below
that speaks of `program` asks for a `Plain` list, or for a monitored one. -/
def Phases.step (p : Phases) : Fact → Phases × List Move × List (Nat × Nat)
  | .create g => (p.put g ⟨g, false, false⟩, [], [(g, 0)])
  | .spawn c => (p, [.spawn c], [])
  | .join c => (p, [.join c], [])
  | .write g =>
      if (p.current g).lent then
        (p.advance g true false,
          [.destroy 0 (p.current g).id, .access 0 (p.last + 1) true], [(p.last + 1, 0)])
      else
        (p.put g ⟨(p.current g).id, true, false⟩, [.access 0 (p.current g).id true], [])
  | .lend b g =>
      if (p.current g).written then
        ((p.advance g false true).serve b g (p.last + 1),
          [.destroy 0 (p.current g).id, .access 0 (p.last + 1) false],
          [(p.last + 1, 0), (p.last + 1, b)])
      else
        ((p.put g ⟨(p.current g).id, false, true⟩).serve b g (p.current g).id,
          [.access 0 (p.current g).id false], [((p.current g).id, b)])
  | .giveBack _ g => (p, [.access 0 (p.current g).id false], [])
  | .access t g => (p, [.access t ((p.reader t g).getD (p.current g).id) false], [])
  | .destroy t g => (p, [.destroy t (p.current g).id], [])
  | .move _ _ | .workerWrite _ _ | .moveBack _ _ | .workerCreate _ _ => (p, [], [])

def Phases.lower (p : Phases) : List Fact → List Move × List (Nat × Nat)
  | [] => ([], [])
  | f :: rest =>
      ((p.step f).2.1 ++ ((p.step f).1.lower rest).1,
        (p.step f).2.2 ++ ((p.step f).1.lower rest).2)

/-- Phase identities after a generation's first start above every generation. -/
def ceiling : List Fact → Nat
  | [] => 0
  | .create g :: rest => max g (ceiling rest)
  | _ :: rest => ceiling rest

def Phases.start (last : Nat) : Phases := ⟨fun g => ⟨g, false, false⟩, fun _ _ => none, last⟩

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

def owners (shares : List (Nat × Nat)) : List Nat :=
  (shares.filter fun s => decide (s.2 = 0)).map Prod.fst

def Program.initial (p : Program) : Lifetime.State :=
  { permissionHolders := p.shares, custody := p.shares.filter fun s => decide (s.2 = 0) }

def Program.events (p : Program) : List Lifetime.Event := Replay.events {} p.moves

/-- `quiescent` says that no phase is left in custody at the end: the Rust
`UndestroyedGeneration` test. -/
def Program.state (p : Program) : ConcurrentState :=
  { accesses := Replay.checks {} p.shares p.moves
    lockCapabilities := []
    destructionCustody := owners p.shares
    outstandingTasks := p.moves.filterMap fun
      | .spawn c => if .join c ∈ p.moves then none else some c
      | _ => none
    quiescent := match Lifetime.run p.initial p.events with
      | some final => final.custody.isEmpty
      | none => false
    lifetimeInitial := p.initial
    lifetimeEvents := p.events }

/-! ## The invariant -/

/-- The generation exists and is not destroyed. -/
def Live (d : Mon) (g : Nat) : Prop := g ∈ d.scan.created ∧ g ∉ d.dead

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
  floor : top ≤ p.last
  bound : ∀ i t, (i, t) ∈ past → i ≤ p.last ∧ (i ≤ top → i ∈ d.scan.created)
  gonePast : ∀ i ∈ gone, (i, 0) ∈ past
  own : ∀ g, Live d g → ((p.current g).id, 0) ∈ past
  open_ : ∀ g, Live d g → (p.current g).id ∉ gone
  one : ∀ g g', Live d g → Live d g' → (p.current g).id = (p.current g').id → g = g'
  covered : ∀ i t, (i, t) ∈ past → i ∈ gone ∨ ∃ g, Live d g ∧ (p.current g).id = i
  borrowers : ∀ g b, Live d g → ((p.current g).id, b) ∈ past → b = 0 ∨ (g, b) ∈ d.scan.lent
  unlent : ∀ g b, Live d g → (p.current g).lent = false → ((p.current g).id, b) ∈ past → b = 0
  written : ∀ g, Live d g → (p.current g).written = true →
    (p.current g).lent = false ∧ ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined
  reader : ∀ g b, Live d g → (g, b) ∈ d.scan.lent → b ∉ d.scan.joined →
    p.reader b g = some (p.current g).id ∧ ((p.current g).id, b) ∈ past
  rootReads : ∀ g, p.reader 0 g = none
  root : 0 ∉ d.scan.spawned
  lentSpawned : ∀ g b, (g, b) ∈ d.scan.lent → b ∈ d.scan.spawned
  joinedSpawned : ∀ c ∈ d.scan.joined, c ∈ d.scan.spawned
  seen : ∀ i t w, (i, t, w) ∈ r.seen → (i, t) ∈ past
  wrote : ∀ i t, (i, t, true) ∈ r.seen → (∀ b, (i, b) ∈ past → b = 0) ∧
    ∀ g, Live d g → (p.current g).id = i → (p.current g).written = true
  joins : r.joined = d.scan.joined
  distinct : (owners past).Nodup
  made : ∀ g ∈ d.dead, g ∈ d.scan.created
  lentMade : ∀ g b, (g, b) ∈ d.scan.lent → g ∈ d.scan.created

private theorem owners_append (a b : List (Nat × Nat)) :
    owners (a ++ b) = owners a ++ owners b := by simp [owners]

private theorem mem_owners {shares : List (Nat × Nat)} {i : Nat} :
    i ∈ owners shares ↔ (i, 0) ∈ shares := by
  simp [owners]

set_option maxHeartbeats 2000000 in
/-- The windows a taken fact satisfies, as facts about the scans. -/
private theorem inv_step {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} (inv : Inv top past p d gone r)
    (stepped : d.step f = some d') (low : ∀ g, f = .create g → g ≤ top) :
    Inv top (past ++ (p.step f).2.2) (p.step f).1 d' (ended gone (p.step f).2.1)
      (r.after (p.step f).2.1) := by
  obtain ⟨scanned, guarded, buried⟩ := step_parts stepped
  obtain ⟨floor, bound, gonePast, own, open_, one, covered, borrowers, unlent, written, reader,
    rootReads, root, lentSpawned, joinedSpawned, seen, wrote, joins, distinct,
    deadMade, lentMade⟩ := inv
  cases f
  case move => cases guarded
  case workerWrite => cases guarded
  case moveBack => cases guarded
  case workerCreate => cases guarded
  case spawn c =>
    simp only [scanStep, Except.ok.injEq] at scanned
    simp only [bury] at buried
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    constructor <;> simp only [Live, ← scanned, buried] at * <;> first | assumption | grind
  case join c =>
    simp only [scanStep, Except.ok.injEq] at scanned
    simp only [bury] at buried
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    constructor <;> simp only [Live, ← scanned, buried] at * <;> first | assumption | grind
  case create g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    · rename_i fresh
      simp only [Except.ok.injEq] at scanned
      simp only [bury] at buried
      have le := low g rfl
      have unburied : g ∉ d.dead := fun h => fresh (deadMade g h)
      have new : (g, 0) ∉ past := fun h => fresh ((bound g 0 h).2 le)
      have none' : ∀ b, (g, b) ∉ past := fun b h => fresh ((bound g b h).2 le)
      simp only [Phases.step, ended, Replay.after, Phases.put]
      constructor <;> simp only [Live, ← scanned, buried, owners_append] at *
      case distinct =>
        rw [List.nodup_append]
        refine ⟨distinct, by simp [owners], ?_⟩
        intro i h j h'
        simp only [mem_owners, List.mem_singleton, Prod.mk.injEq, and_true] at h h'
        grind
      all_goals first | assumption | grind
  case giveBack b g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded⟩
    have mine := own g alive
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    constructor <;> simp only [Live, ← scanned, buried] at * <;> first | assumption | grind
  case access t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    have mine := own g alive
    have held : (((p.reader t g).getD (p.current g).id), t) ∈ past := by
      rcases guarded.2 with rfl | h
      · simpa [rootReads] using mine
      · obtain ⟨at_, share⟩ := reader g t alive h.2.2 h.2.1
        simpa [at_] using share
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    generalize (p.reader t g).getD (p.current g).id = i at held
    constructor <;> simp only [Live, ← scanned, buried] at *
    case wrote =>
      intro i' t' h
      exact wrote i' t' (by simpa using h)
    all_goals first | assumption | grind
  case write g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried
    simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    have mine := own g alive
    have fresh : ∀ b, (p.last + 1, b) ∉ past := fun b h => by have := (bound _ _ h).1; omega
    simp only [Phases.step]
    split
    · simp only [ended, Replay.after, Replay.next, Phases.advance, Phases.put]
      constructor <;> simp only [Live, ← scanned, buried, owners_append] at *
      case covered =>
        intro i t h
        rcases List.mem_append.mp h with h | h
        · rcases covered i t h with h | ⟨g', live, rfl⟩
          · exact .inl (List.mem_cons_of_mem _ h)
          · by_cases same : g' = g
            · subst same; exact .inl (by simp)
            · exact .inr ⟨g', live, by simp [same]⟩
        · refine .inr ⟨g, alive, ?_⟩
          simp at h ⊢
          grind
      case wrote =>
        intro i t h
        rcases List.mem_cons.mp h with h | h
        · simp only [Prod.mk.injEq] at h
          obtain ⟨rfl, rfl, _⟩ := h
          refine ⟨by simp [fresh], fun g' live same => ?_⟩
          by_cases eq : g' = g
          · simp [eq]
          · simp only [eq, ite_false] at same
            exact absurd (same ▸ own g' live) (fresh 0)
        · have old := seen i t true h
          have ne : i ≠ p.last + 1 := fun h => fresh t (h ▸ old)
          refine ⟨fun b h' => ?_, fun g' live same => ?_⟩
          · rcases List.mem_append.mp h' with h' | h'
            · exact (wrote i t h).1 b h'
            · simp [ne] at h'
          · by_cases eq : g' = g
            · simp only [eq, ite_true] at same; exact absurd same.symm ne
            · simp only [eq, ite_false] at same ⊢
              exact (wrote i t h).2 g' live same
      case distinct =>
        rw [List.nodup_append]
        refine ⟨distinct, by simp [owners], ?_⟩
        intro i h j h'
        simp only [mem_owners, List.mem_singleton, Prod.mk.injEq, and_true] at h h'
        grind
      all_goals first | assumption | grind
    · rename_i unlent'
      simp only [ended, Replay.after, Replay.next, Phases.put, List.append_nil]
      constructor <;> simp only [Live, ← scanned, buried] at * <;> first | assumption | grind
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
    simp only [bury] at buried
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded⟩
    have mine := own g alive
    have fresh : ∀ b, (p.last + 1, b) ∉ past := fun b h => by have := (bound _ _ h).1; omega
    have child : b ≠ 0 := fun h => root (h ▸ windows.1)
    simp only [Phases.step]
    split
    · simp only [ended, Replay.after, Replay.next, Phases.advance, Phases.put, Phases.serve]
      constructor <;> simp only [Live, ← scanned, buried, owners_append] at *
      case covered =>
        intro i t h
        rcases List.mem_append.mp h with h | h
        · rcases covered i t h with h | ⟨g', live, rfl⟩
          · exact .inl (List.mem_cons_of_mem _ h)
          · by_cases same : g' = g
            · subst same; exact .inl (by simp)
            · exact .inr ⟨g', live, by simp [same]⟩
        · refine .inr ⟨g, alive, ?_⟩
          simp at h ⊢
          grind
      case wrote =>
        intro i t h
        rcases List.mem_cons.mp h with h | h
        · simp at h
        · have old := seen i t true h
          have ne : i ≠ p.last + 1 := fun h => fresh t (h ▸ old)
          refine ⟨fun b h' => ?_, fun g' live same => ?_⟩
          · rcases List.mem_append.mp h' with h' | h'
            · exact (wrote i t h).1 b h'
            · simp [ne] at h'
          · by_cases eq : g' = g
            · simp only [eq, ite_true] at same; exact absurd same.symm ne
            · simp only [eq, ite_false] at same ⊢
              exact (wrote i t h).2 g' live same
      case distinct =>
        rw [List.nodup_append]
        refine ⟨distinct, by simp [owners, child], ?_⟩
        intro i h j h'
        simp only [mem_owners, List.mem_cons, Prod.mk.injEq, List.not_mem_nil] at h h'
        grind
      all_goals first | assumption | grind
    · rename_i clean
      simp only [ended, Replay.after, Replay.next, Phases.put, Phases.serve]
      constructor <;> simp only [Live, ← scanned, buried, owners_append] at *
      case distinct => simpa [owners, child] using distinct
      case wrote =>
        intro i t h
        have h : (i, t, true) ∈ r.seen := by simpa using h
        have ne : (p.current g).id ≠ i := fun same => clean ((wrote i t h).2 g alive same)
        refine ⟨fun b h' => ?_, fun g' live same => ?_⟩
        · rcases List.mem_append.mp h' with h' | h'
          · exact (wrote i t h).1 b h'
          · simp [ne.symm] at h'
        · by_cases eq : g' = g
          · simp only [eq, ite_true] at same; exact absurd same ne
          · simp only [eq, ite_false] at same ⊢
            exact (wrote i t h).2 g' live same
      all_goals first | assumption | grind
  case destroy t g =>
    simp only [scanStep] at scanned
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [bury] at buried
    simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1.2⟩
    have mine := own g alive
    simp only [Phases.step, ended, Replay.after, Replay.next, List.append_nil]
    constructor <;> simp only [Live, ← scanned, buried] at * <;> first | assumption | grind

/-! ## Shares still to come -/

/-- No later fact can share phase `i`: it is behind the counter, and a
generation still using it has written it. -/
structure Shut (top : Nat) (p : Phases) (d : Mon) (i : Nat) : Prop where
  behind : i ≤ p.last
  first : i ≤ top → i ∈ d.scan.created
  dirty : ∀ g, Live d g → (p.current g).id = i → (p.current g).written = true

private theorem shut_step {top : Nat} {p : Phases} {d d' : Mon} {f : Fact} {i : Nat}
    (shut : Shut top p d i) (stepped : d.step f = some d')
    (low : ∀ g, f = .create g → g ≤ top) :
    Shut top (p.step f).1 d' i ∧ ∀ b, (i, b) ∈ (p.step f).2.2 → b = 0 := by
  obtain ⟨scanned, guarded, buried⟩ := step_parts stepped
  obtain ⟨behind, first, dirty⟩ := shut
  cases f <;> simp only [scanStep] at scanned <;> simp only [bury] at buried <;>
    simp only [Phases.step]
  case move => cases guarded
  case workerWrite => cases guarded
  case moveBack => cases guarded
  case workerCreate => cases guarded
  case create g =>
    split at scanned
    · cases scanned
    rename_i fresh
    simp only [Except.ok.injEq] at scanned
    have ne : i ≠ g := fun h => fresh (h ▸ first (h ▸ low g rfl))
    refine ⟨⟨behind, ?_, ?_⟩, by simp⟩
    · intro h; rw [← scanned]; exact List.mem_cons_of_mem _ (first h)
    · intro g' live same
      by_cases eq : g' = g
      · simp [Phases.put, eq] at same; exact absurd same.symm ne
      · simp only [Phases.put, eq, ite_false] at same ⊢
        refine dirty g' ?_ same
        simpa [Live, ← scanned, buried, eq] using live
  case spawn c =>
    simp only [Except.ok.injEq] at scanned
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    simpa [Live, ← scanned, buried] using dirty
  case join c =>
    simp only [Except.ok.injEq] at scanned
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    simpa [Live, ← scanned, buried] using dirty
  case giveBack b g =>
    split at scanned
    · cases scanned
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    simpa [Live, ← scanned, buried] using dirty
  case access t g =>
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    simpa [Live, ← scanned, buried] using dirty
  case destroy t g =>
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
    intro g' live same
    refine dirty g' ?_ same
    simp only [Live, ← scanned, buried, List.mem_cons, not_or] at live
    exact ⟨live.1, live.2.2⟩
  case write g =>
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    have live' : ∀ g', Live d' g' → Live d g' := by simp [Live, ← scanned, buried]
    split
    · refine ⟨⟨Nat.le_succ_of_le behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
      intro g' live same
      by_cases eq : g' = g
      · simp [Phases.advance, Phases.put, eq]
      · simp only [Phases.advance, Phases.put, eq, ite_false] at same ⊢
        exact dirty g' (live' g' live) same
    · refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp⟩
      intro g' live same
      by_cases eq : g' = g
      · simp [Phases.put, eq]
      · simp only [Phases.put, eq, ite_false] at same ⊢
        exact dirty g' (live' g' live) same
  case lend b g =>
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have live' : ∀ g', Live d' g' → Live d g' := by simp [Live, ← scanned, buried]
    split
    · have ne : i ≠ p.last + 1 := by omega
      refine ⟨⟨Nat.le_succ_of_le behind, by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
      intro g' live same
      by_cases eq : g' = g
      · simp [Phases.serve, Phases.advance, Phases.put, eq] at same; omega
      · simp only [Phases.serve, Phases.advance, Phases.put, eq, ite_false] at same ⊢
        exact dirty g' (live' g' live) same
    · rename_i clean
      have ne : i ≠ (p.current g).id := fun h =>
        clean (dirty g ⟨Decidable.not_not.mp made, guarded⟩ h.symm)
      refine ⟨⟨behind, by simpa [← scanned] using first, ?_⟩, by simp [ne]⟩
      intro g' live same
      by_cases eq : g' = g
      · simp [Phases.serve, Phases.put, eq] at same; exact absurd same.symm ne
      · simp only [Phases.serve, Phases.put, eq, ite_false] at same ⊢
        exact dirty g' (live' g' live) same

private theorem mon_cons {d last : Mon} {f : Fact} {rest : List Fact}
    (ok : d.run (f :: rest) = some last) : ∃ next, d.step f = some next ∧
      next.run rest = some last := by
  simp only [Mon.run] at ok
  cases stepped : d.step f with
  | none => simp [stepped] at ok
  | some next => exact ⟨next, rfl, by simpa [stepped] using ok⟩

private theorem shut_shares {top : Nat} (rest : List Fact) :
    ∀ {p : Phases} {d last : Mon} {i : Nat}, Shut top p d i → d.run rest = some last →
      (∀ g, .create g ∈ rest → g ≤ top) → ∀ b, (i, b) ∈ (p.lower rest).2 → b = 0 := by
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
whole program. -/
structure Sim (S : List (Nat × Nat)) (d : Mon) (gone : List Nat) (life : Lifetime.State) :
    Prop where
  known : life.knownTasks = d.scan.spawned ++ [0]
  terminal : life.terminalTasks = d.scan.joined
  parents : life.parents = d.scan.spawned.map fun c => (c, 0)
  dead : life.destroyedResources = gone
  guards : life.guardHolders = []
  holders : life.permissionHolders = S
  custody : ∀ i t, (i, t) ∈ life.custody ↔ t = 0 ∧ (i, 0) ∈ S ∧ i ∉ gone

private theorem sim_destroy {S : List (Nat × Nat)} {d d' : Mon} {gone : List Nat}
    {life : Lifetime.State} {i : Nat} (sim : Sim S d gone life) (active : life.Active 0)
    (fresh : i ∉ gone) (owned : (i, 0) ∈ S)
    (back : ∀ b, (i, b) ∈ S → b = 0 ∨ b ∈ d.scan.joined)
    (same : d'.scan.spawned = d.scan.spawned) (same' : d'.scan.joined = d.scan.joined) :
    ∃ life', Lifetime.step life (.destroy 0 i true) = some life' ∧ Sim S d' (i :: gone) life' := by
  obtain ⟨known, terminal, parents, dead, guards, holds, cust⟩ := sim
  have quiet : life.OtherAuthorityQuiescent 0 i := by
    refine ⟨?_, by simp [guards]⟩
    simp only [List.all_eq_true, decide_eq_true_eq, holds, terminal]
    rintro ⟨i', b⟩ held
    by_cases eq : i' = i
    · subst eq; exact .inr (back b held)
    · exact .inl eq
  have live : life.Live i := by simpa [Lifetime.State.Live, dead] using fresh
  have mine : (i, 0) ∈ life.custody := (cust i 0).mpr ⟨rfl, owned, fresh⟩
  refine ⟨_, by simp only [Lifetime.step, active, live, mine, quiet, and_self, ite_true]; rfl, ?_⟩
  constructor <;> simp_all
  intro i' t
  constructor
  · rintro ⟨h, h'⟩; exact ⟨h.1, h.2.1, h', h.2.2⟩
  · rintro ⟨h, h', h'', hh⟩; exact ⟨⟨h, h', hh⟩, h''⟩

private theorem life_step {top : Nat} {past S : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {life : Lifetime.State}
    (inv : Inv top past p d gone r) (stepped : d.step f = some d') (sim : Sim S d gone life)
    (sub : ∀ x ∈ past ++ (p.step f).2.2, x ∈ S)
    (avoid : ∀ i b, i ∈ ended gone (p.step f).2.1 → (i, b) ∈ S →
      b = 0 ∨ (i, b) ∈ past ++ (p.step f).2.2) :
    ∃ life', Lifetime.run life (r.events (p.step f).2.1) = some life' ∧
      Sim S d' (ended gone (p.step f).2.1) life' := by
  obtain ⟨scanned, guarded, buried⟩ := step_parts stepped
  have known := sim.known
  have terminal := sim.terminal
  have active : life.Active 0 := by
    simp only [Lifetime.State.Active, known, terminal]
    exact ⟨by simp, fun h => inv.root (inv.joinedSpawned 0 h)⟩
  have reach {t i : Nat} (act : life.Active t) (h : i ∉ gone) :
      Lifetime.step life (.access t i) = some life := by
    have live : life.Live i := by simpa [Lifetime.State.Live, sim.dead] using h
    simp [Lifetime.step, act, live]
  -- Ending the current phase of a generation whose borrowers are all joined.
  have finish {g : Nat} (live : Live d g) (back : ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined)
      (here : (p.current g).id ∈ ended gone (p.step f).2.1)
      (other : ∀ b, ((p.current g).id, b) ∈ (p.step f).2.2 → b = 0)
      (same : d'.scan.spawned = d.scan.spawned) (same' : d'.scan.joined = d.scan.joined) :
      ∃ life', Lifetime.step life (r.event (.destroy 0 (p.current g).id)) = some life' ∧
        Sim S d' ((p.current g).id :: gone) life' := by
    have shares : ∀ b, ((p.current g).id, b) ∈ past → b = 0 ∨ b ∈ d.scan.joined := fun b h =>
      (inv.borrowers g b live h).imp id (back b)
    have ordered : (r.seen.all fun a =>
        decide (a.1 ≠ (p.current g).id ∨ a.2.1 = 0 ∨ a.2.1 ∈ r.joined)) = true := by
      simp only [List.all_eq_true, decide_eq_true_eq, inv.joins]
      rintro ⟨i, t, w⟩ h
      by_cases eq : i = (p.current g).id
      · subst eq; exact .inr (shares t (inv.seen _ _ _ h))
      · exact .inl eq
    simp only [Replay.event, ordered]
    refine sim_destroy sim active (inv.open_ g live)
      (sub _ (List.mem_append_left _ (inv.own g live))) (fun b h => ?_) same same'
    rcases avoid _ b here h with zero | h
    · exact .inl zero
    · exact (List.mem_append.mp h).elim (shares b) fun h => .inl (other b h)
  have after {life' : Lifetime.State} {gone' : List Nat} (sim' : Sim S d' gone' life')
      (act : life'.Active 0) {i : Nat} (h : i ∉ gone') :
      Lifetime.step life' (.access 0 i) = some life' := by
    have live : life'.Live i := by simpa [Lifetime.State.Live, sim'.dead] using h
    simp [Lifetime.step, act, live]
  have next : ∀ i ∈ gone, i ≠ p.last + 1 := fun i h => by
    have := (inv.bound i 0 (inv.gonePast i h)).1; omega
  cases f <;> simp only [scanStep] at scanned <;> simp only [bury] at buried
  case move => cases guarded
  case workerWrite => cases guarded
  case moveBack => cases guarded
  case workerCreate => cases guarded
  case create g =>
    split at scanned
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    refine ⟨life, rfl, ?_⟩
    obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
    constructor <;> (try simp only [← scanned, Phases.step, ended]) <;> assumption
  case spawn c =>
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have fresh : c ∉ life.knownTasks := by simpa [known, guarded.1] using guarded.2
    refine ⟨_, by
      simp only [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step, active,
        fresh, not_false_eq_true, and_self, ite_true, Option.bind_some]; rfl, ?_⟩
    obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
    constructor <;> simp only [← scanned, Phases.step, ended] <;> simp_all
  case join c =>
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have child : life.Active c := by
      simp only [Lifetime.State.Active, known, terminal]
      exact ⟨by simp [guarded.1], guarded.2⟩
    have parent : (c, 0) ∈ life.parents := by simpa [sim.parents] using guarded.1
    have quiet : life.ChildQuiescent c := by
      refine ⟨by simp [sim.guards], ?_⟩
      simp only [List.all_eq_true, decide_eq_true_eq, sim.parents, List.mem_map]
      rintro _ ⟨c', _, rfl⟩
      refine .inl fun h => inv.root ?_
      have h' : 0 = c := h
      rw [h']; exact guarded.1
    refine ⟨{ life with terminalTasks := c :: life.terminalTasks }, by
      simp [Phases.step, Replay.events, Replay.event, Lifetime.run, Lifetime.step, active,
        child, parent, quiet, sim.guards], ?_⟩
    obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
    constructor <;> simp only [← scanned, Phases.step, ended] <;> simp_all
  case giveBack b g =>
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded⟩
    refine ⟨life, by
      simp [Phases.step, Replay.events, Replay.event, Lifetime.run,
        reach active (inv.open_ g alive)], ?_⟩
    obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
    constructor <;> (try simp only [← scanned, Phases.step, ended]) <;> assumption
  case access t g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    have acting : life.Active t := by
      rcases guarded.2 with rfl | h
      · exact active
      · simp only [Lifetime.State.Active, known, terminal]
        exact ⟨by simp [h.1], h.2.1⟩
    have at_ : (p.reader t g).getD (p.current g).id = (p.current g).id := by
      rcases guarded.2 with rfl | h
      · simp [inv.rootReads]
      · simp [(inv.reader g t alive h.2.2 h.2.1).1]
    refine ⟨life, by
      simp [Phases.step, Replay.events, Replay.event, Lifetime.run, at_,
        reach acting (inv.open_ g alive)], ?_⟩
    obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
    constructor <;> (try simp only [← scanned, Phases.step, ended]) <;> assumption
  case destroy t g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    obtain ⟨⟨rfl, alive⟩, back⟩ := guarded
    obtain ⟨life', took, sim'⟩ := finish (g := g) ⟨Decidable.not_not.mp made, alive⟩ back
      (by simp [Phases.step, ended]) (by simp [Phases.step]) (by rw [← scanned]) (by rw [← scanned])
    exact ⟨life', by simp [Phases.step, Replay.events, Lifetime.run, took], sim'⟩
  case write g =>
    split at scanned
    · cases scanned
    rename_i made
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq, back_iff] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded.1⟩
    by_cases lent : (p.current g).lent = true
    · obtain ⟨life', took, sim'⟩ := finish alive guarded.2
        (by simp [Phases.step, lent, ended]) (by simp [Phases.step, lent]) (by rw [← scanned]) (by rw [← scanned])
      have act : life'.Active 0 := by
        simp only [Lifetime.State.Active, sim'.known, sim'.terminal, ← scanned]
        exact ⟨by simp, fun h => inv.root (inv.joinedSpawned 0 h)⟩
      refine ⟨life', ?_, by simpa [Phases.step, lent, ended] using sim'⟩
      have read := after sim' act (i := p.last + 1) (by
        simp only [List.mem_cons, not_or]
        refine ⟨?_, fun h => next _ h rfl⟩
        have := (inv.bound _ _ (inv.own g alive)).1; omega)
      simp only [Phases.step, lent, ite_true, Replay.events, Lifetime.run, took,
        Option.bind_some]
      simp only [Replay.event, read, Option.bind_some]
    · refine ⟨life, by
        simp [Phases.step, lent, Replay.events, Replay.event, Lifetime.run,
          reach active (inv.open_ g alive)], ?_⟩
      obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
      constructor <;> (try simp only [← scanned, Phases.step, lent]) <;> assumption
  case lend b g =>
    split at scanned
    · cases scanned
    rename_i made
    split at scanned
    rotate_left
    · cases scanned
    simp only [Except.ok.injEq] at scanned
    simp only [Mon.guard, decide_eq_true_eq] at guarded
    have alive : Live d g := ⟨Decidable.not_not.mp made, guarded⟩
    by_cases dirty : (p.current g).written = true
    · obtain ⟨life', took, sim'⟩ := finish alive (inv.written g alive dirty).2
        (by simp [Phases.step, dirty, ended]) (by
          have := (inv.bound _ _ (inv.own g alive)).1
          intro b' h
          simp only [Phases.step, dirty, ite_true, List.mem_cons, Prod.mk.injEq,
            List.not_mem_nil, or_false] at h
          omega) (by rw [← scanned]) (by rw [← scanned])
      have act : life'.Active 0 := by
        simp only [Lifetime.State.Active, sim'.known, sim'.terminal, ← scanned]
        exact ⟨by simp, fun h => inv.root (inv.joinedSpawned 0 h)⟩
      refine ⟨life', ?_, by simpa [Phases.step, dirty, ended] using sim'⟩
      have read := after sim' act (i := p.last + 1) (by
        simp only [List.mem_cons, not_or]
        refine ⟨?_, fun h => next _ h rfl⟩
        have := (inv.bound _ _ (inv.own g alive)).1; omega)
      simp only [Phases.step, dirty, ite_true, Replay.events, Lifetime.run, took,
        Option.bind_some]
      simp only [Replay.event, read, Option.bind_some]
    · refine ⟨life, by
        simp [Phases.step, dirty, Replay.events, Replay.event, Lifetime.run,
          reach active (inv.open_ g alive)], ?_⟩
      obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := sim
      constructor <;> (try simp only [← scanned, Phases.step, dirty]) <;> assumption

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

private theorem ended_grows (moves : List Move) : ∀ (gone : List Nat), ∀ i ∈ gone,
    i ∈ ended gone moves := by
  induction moves with
  | nil => intro gone i h; exact h
  | cons m rest ih =>
    intro gone i h
    cases m <;> simp only [ended]
    case destroy => exact ih _ i (List.mem_cons_of_mem _ h)
    all_goals exact ih _ i h

private theorem replay {top : Nat} {S : List (Nat × Nat)} (facts : List Fact) :
    ∀ {past : List (Nat × Nat)} {p : Phases} {d last : Mon} {gone : List Nat} {r : Replay}
      {life : Lifetime.State}, Inv top past p d gone r → Sim S d gone life →
      S = past ++ (p.lower facts).2 → d.run facts = some last →
      (∀ g, .create g ∈ facts → g ≤ top) →
      ∃ life' p' gone' r', Lifetime.run life (r.events (p.lower facts).1) = some life' ∧
        Sim S last gone' life' ∧ Inv top S p' last gone' r' ∧
        ∀ c ∈ r.checks S (p.lower facts).1, c.authorized = true ∧ c.conflictsOrdered = true := by
  induction facts with
  | nil =>
    intro past p d last gone r life inv sim all ok _
    cases ok
    simp only [Phases.lower, List.append_nil] at all
    subst all
    exact ⟨life, p, gone, r, rfl, sim, inv, by simp [Phases.lower, Replay.checks]⟩
  | cons f rest ih =>
    intro past p d last gone r life inv sim all ok low
    obtain ⟨next, stepped, ran⟩ := mon_cons ok
    have low' : ∀ g, .create g ∈ rest → g ≤ top := fun g h => low g (List.mem_cons_of_mem _ h)
    have here : ∀ g, f = .create g → g ≤ top := fun g h => low g (by simp [h])
    have inv' := inv_step inv stepped here
    simp only [Phases.lower] at all
    rw [← List.append_assoc] at all
    have sub : ∀ x ∈ past ++ (p.step f).2.2, x ∈ S := fun x h => by
      rw [all]; exact List.mem_append_left _ h
    -- A phase that has ended, or that has been written, is shared no more.
    have settled : ∀ i, Shut top (p.step f).1 next i → ∀ b, (i, b) ∈ S →
        b = 0 ∨ (i, b) ∈ past ++ (p.step f).2.2 := fun i shut b h => by
      rw [all] at h
      rcases List.mem_append.mp h with h | h
      · exact .inr h
      · exact .inl (shut_shares rest shut ran low' b h)
    have over : ∀ i ∈ ended gone (p.step f).2.1, Shut top (p.step f).1 next i := fun i h =>
      ⟨(inv'.bound i 0 (inv'.gonePast i h)).1, (inv'.bound i 0 (inv'.gonePast i h)).2,
        fun g live same => absurd (same ▸ h) (inv'.open_ g live)⟩
    obtain ⟨life', took, sim'⟩ := life_step inv stepped sim sub
      fun i b h => settled i (over i h) b
    obtain ⟨final, p', gone', r', done, simEnd, invEnd, rest'⟩ := ih inv' sim' all ran low'
    refine ⟨final, p', gone', r', ?_, simEnd, invEnd, ?_⟩
    · simp only [Phases.lower, events_append, life_append, took, Option.bind_some, done]
    · intro c h
      simp only [Phases.lower, checks_append, List.mem_append] at h
      rcases h with h | h
      · refine checks_hold _ r (fun i t w seen => sub _ (inv'.seen i t w seen)) ?_ c h
        intro i t seen b share
        obtain ⟨sole, dirty⟩ := inv'.wrote i t seen
        have mine := inv'.bound i t (inv'.seen i t true seen)
        have zero := sole t (inv'.seen i t true seen)
        rcases settled i ⟨mine.1, mine.2, dirty⟩ b share with h | h
        · rw [h, zero]
        · rw [sole b h, zero]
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
  constructor <;> simp [Phases.start, Live, owners]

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
    Sim (program facts).shares {} [] (program facts).initial := by
  constructor <;> simp [Program.initial, and_comm]

/-- **Every fact list `decideFacts` admits is a program the checker certifies**,
phases included: its accesses are authorized by shares fixed for the whole
program, no two of them conflict unordered, every task is joined, every phase is
destroyed once and only when quiescent, and `Lifetime.run` takes every event. -/
theorem admitted_program_is_certified {facts : List Fact} (plain : Plain facts)
    (ok : decideFacts facts = .admitted) :
    ∃ certificate, check (program facts).state = some certificate ∧
      certificate.checked = (program facts).state ∧
      certificate.premises = [.initialAuthorityAndUniqueLifetimeIds] := by
  have monitored' := (monitored_iff_admitted plain).mpr ok
  simp only [monitored] at monitored'
  split at monitored'
  · cases monitored'
  rename_i d ran
  simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at monitored'
  obtain ⟨life, p', gone, r', took, sim, inv, checks⟩ := replay facts
    (inv_start (ceiling facts)) (sim_start facts) (by simp [program]) ran fun g h => below_ceiling h
  have took' : Lifetime.run (program facts).initial (program facts).events = some life := took
  have empty : life.custody = [] := by
    refine List.eq_nil_iff_forall_not_mem.mpr ?_
    rintro ⟨i, t⟩ h
    obtain ⟨_, owned, open_⟩ := (sim.custody i t).mp h
    rcases inv.covered i 0 owned with h | ⟨g, live, _⟩
    · exact open_ h
    · exact live.2 (monitored'.2 g live.1)
  have scanned := run_scans ran
  have valid : (program facts).state.Valid := by
    refine ⟨?_, ?_, by simp [Program.state], inv.distinct, ?_, ?_, ?_⟩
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

/-- What else holds of the phases that a program has already left. -/
structure Aged (p : Phases) (d : Mon) (gone : List Nat) : Prop where
  deadPhase : ∀ g ∈ d.dead, (p.current g).id ∈ gone
  readerPhase : ∀ g b i, p.reader b g = some i → i ∈ gone ∨ i = (p.current g).id
  rested : ∀ g, Live d g → (p.current g).lent = false →
    ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined
  readerMade : ∀ g b i, p.reader b g = some i → g ∈ d.scan.created

private theorem aged_step {top : Nat} {past : List (Nat × Nat)} {p : Phases} {d d' : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} (inv : Inv top past p d gone r)
    (aged : Aged p d gone) (stepped : d.step f = some d') :
    Aged (p.step f).1 d' (ended gone (p.step f).2.1) := by
  obtain ⟨scanned, guarded, buried⟩ := step_parts stepped
  have deadMade := inv.made
  have lentMade := inv.lentMade
  clear inv stepped
  obtain ⟨deadPhase, readerPhase, rested, readerMade⟩ := aged
  obtain ⟨sc, dd⟩ := d'
  simp only at scanned buried
  subst buried
  cases f <;> simp only [scanStep] at scanned
  all_goals repeat' split at scanned
  all_goals cases scanned
  all_goals simp only [Mon.guard, Bool.false_eq_true, decide_eq_true_eq, Bool.and_eq_true,
    back_iff] at guarded
  all_goals simp only [Phases.step]
  all_goals try split
  all_goals simp only [ended, bury, Phases.advance, Phases.put, Phases.serve]
  all_goals constructor <;> simp only [Live] at *
  all_goals first | assumption | grind

private theorem guard_of_life {top : Nat} {past S : List (Nat × Nat)} {p : Phases} {d : Mon}
    {gone : List Nat} {r : Replay} {f : Fact} {life life' : Lifetime.State} {s : Scan}
    (inv : Inv top past p d gone r) (aged : Aged p d gone) (sim : Sim S d gone life) (sub : ∀ x ∈ past, x ∈ S)
    (scanned : scanStep d.scan f = .ok s)
    (share : ∀ t g, f = .access t g → t = 0 ∨ (g, t) ∈ d.scan.lent) (plain : Plain [f])
    (ran : Lifetime.run life (r.events (p.step f).2.1) = some life') : d.guard f = true := by
  have live {t i : Nat} {rest : List Lifetime.Event}
      (ok : Lifetime.run life (.access t i :: rest) = some life') :
      life.Active t ∧ i ∉ gone := by
    simp only [Lifetime.run, Lifetime.step] at ok
    split at ok
    · rename_i h; exact ⟨h.1, by simpa [Lifetime.State.Live, sim.dead] using h.2⟩
    · simp at ok
  have ends {t i : Nat} {o : Bool} {rest : List Lifetime.Event}
      (ok : Lifetime.run life (.destroy t i o :: rest) = some life') :
      t = 0 ∧ i ∉ gone ∧ ∀ b, (i, b) ∈ S → b = 0 ∨ b ∈ d.scan.joined := by
    simp only [Lifetime.run, Lifetime.step] at ok
    split at ok
    · rename_i h
      have zero := ((sim.custody i t).mp h.2.2.1).1
      refine ⟨zero, by simpa [Lifetime.State.Live, sim.dead] using h.2.1, fun b held => ?_⟩
      have quiet := h.2.2.2.1.1
      simp only [List.all_eq_true, decide_eq_true_eq, sim.holders, sim.terminal] at quiet
      simpa [zero] using quiet (i, b) held
    · simp at ok
  have alive {g : Nat} (h : (p.current g).id ∉ gone) : g ∉ d.dead := fun h' =>
    h (aged.deadPhase g h')
  have back {g : Nat} (made : g ∈ d.scan.created) (open' : (p.current g).id ∉ gone)
      (quiet : ∀ b, ((p.current g).id, b) ∈ S → b = 0 ∨ b ∈ d.scan.joined) :
      ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined := by
    intro b lent
    by_cases done : b ∈ d.scan.joined
    · exact done
    · have held := (inv.reader g b ⟨made, alive open'⟩ lent done).2
      rcases quiet b (sub _ held) with rfl | h
      · exact absurd (inv.lentSpawned g 0 lent) inv.root
      · exact h
  replace plain := plain f (by simp)
  cases f <;> simp only at plain <;>
    simp only [Mon.guard, decide_eq_true_eq, Bool.and_eq_true, back_iff]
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
  case giveBack b g => exact alive (live ran).2
  case access t g =>
    simp only [Phases.step, Replay.events, Replay.event] at ran
    obtain ⟨active, open'⟩ := live ran
    simp only [Lifetime.State.Active, sim.known, sim.terminal, List.mem_append,
      List.mem_singleton] at active
    refine ⟨fun dead => ?_, ?_⟩
    · cases at_ : p.reader t g with
      | none => rw [at_] at open'; exact open' (aged.deadPhase g dead)
      | some i =>
        rw [at_] at open'
        rcases aged.readerPhase g t i at_ with h | h
        · exact open' h
        · exact open' (by simpa [h] using aged.deadPhase g dead)
    · by_cases zero : t = 0
      · exact .inl zero
      · exact .inr ⟨active.1.resolve_right zero, active.2, (share t g rfl).resolve_left zero⟩
  case lend b g =>
    simp only [Phases.step] at ran
    split at ran
    · exact alive (ends ran).2.1
    · exact alive (live ran).2
  case write g =>
    have made : g ∈ d.scan.created := by
      simp only [scanStep] at scanned
      split at scanned
      · cases scanned
      · rename_i h; exact Decidable.not_not.mp h
    simp only [Phases.step] at ran
    split at ran
    · obtain ⟨_, open', quiet⟩ := ends ran
      exact ⟨alive open', back made open' quiet⟩
    · rename_i unlent
      have open' := (live ran).2
      exact ⟨alive open', aged.rested g ⟨made, alive open'⟩ (by simpa using unlent)⟩
  case destroy t g =>
    have made : g ∈ d.scan.created := by
      simp only [scanStep] at scanned
      split at scanned
      · cases scanned
      · rename_i h; exact Decidable.not_not.mp h
    obtain ⟨zero, open', quiet⟩ := ends ran
    exact ⟨⟨zero, alive open'⟩, back made open' quiet⟩

/-- The checker's state follows its events, whatever the rest of the program
shares. -/
private theorem sim_follows {S : List (Nat × Nat)} {d d' : Mon} {f : Fact} {p : Phases}
    {gone : List Nat} {r : Replay} {life life' : Lifetime.State} (sim : Sim S d gone life)
    (stepped : d.step f = some d')
    (ran : Lifetime.run life (r.events (p.step f).2.1) = some life') :
    Sim S d' (ended gone (p.step f).2.1) life' := by
  obtain ⟨scanned, guarded, buried⟩ := step_parts stepped
  clear stepped
  obtain ⟨known, terminal, parents, dead, guards, holds, cust⟩ := sim
  obtain ⟨sc, dd⟩ := d'
  simp only at scanned buried
  subst buried
  cases f <;> simp only [scanStep] at scanned
  case move => cases guarded
  case workerWrite => cases guarded
  case moveBack => cases guarded
  case workerCreate => cases guarded
  all_goals simp only [Phases.step] at ran ⊢
  all_goals repeat' split at scanned
  all_goals cases scanned
  all_goals try split at ran
  all_goals simp only [Replay.events, Replay.event, Lifetime.run, Lifetime.step] at ran
  all_goals repeat' split at ran
  all_goals simp only [Option.bind_some, Option.bind_none, reduceCtorEq, Option.some.injEq] at ran
  all_goals repeat' split at ran
  all_goals try simp only [Option.bind_some, Option.bind_none, reduceCtorEq, Option.some.injEq] at ran
  all_goals subst ran
  all_goals constructor <;> simp_all [ended]
  all_goals grind

private theorem replay_back {top : Nat} {S : List (Nat × Nat)} (facts : List Fact) :
    ∀ {past : List (Nat × Nat)} {p : Phases} {d : Mon} {gone : List Nat} {r : Replay}
      {life final : Lifetime.State} {s : Scan}, Inv top past p d gone r → Aged p d gone →
      Sim S d gone life →
      S = past ++ (p.lower facts).2 →
      Lifetime.run life (r.events (p.lower facts).1) = some final →
      scan d.scan facts = .ok s → Plain facts →
      (∀ t g, .access t g ∈ facts → t = 0 ∨ (g, t) ∈ d.scan.lent ∨ .lend t g ∈ facts) →
      (∀ g, .create g ∈ facts → g ≤ top) →
      ∃ last p' gone' r', d.run facts = some last ∧ Sim S last gone' final ∧
        Inv top S p' last gone' r' := by
  induction facts with
  | nil =>
    intro past p d gone r life final s inv _ sim all ran _ _ _ _
    simp only [Phases.lower, List.append_nil] at all
    subst all
    cases ran
    exact ⟨d, p, gone, r, rfl, sim, inv⟩
  | cons f rest ih =>
    intro past p d gone r life final s inv aged sim all ran scanned plain shares low
    simp only [Phases.lower, events_append, life_append] at ran
    cases here : Lifetime.run life (r.events (p.step f).2.1) with
    | none => simp [here] at ran
    | some life' =>
      simp only [here, Option.bind_some] at ran
      simp only [scan] at scanned
      split at scanned
      · cases scanned
      rename_i s' one
      have share : ∀ t g, f = .access t g → t = 0 ∨ (g, t) ∈ d.scan.lent := by
        rintro t g rfl
        rcases shares t g (by simp) with h | h | h
        · exact .inl h
        · exact .inr h
        · rcases List.mem_cons.mp h with h | h
          · cases h
          · obtain ⟨x, y, rfl⟩ := List.append_of_mem h
            obtain ⟨mid, first, second⟩ := scan_split scanned
            refine absurd ((scan_grows first).2.1 t ?_) (scanned_lend second).2.1
            simp only [scanStep] at one
            split at one <;> cases one
            simp
      have guarded := guard_of_life inv aged sim
        (fun x h => by rw [all]; exact List.mem_append_left _ h) one share
        (fun g h => plain g (by simp_all)) here
      have stepped : d.step f = some ⟨s', bury d.dead f⟩ := by simp [Mon.step, one, guarded]
      have inv' := inv_step inv stepped fun g h => low g (by simp [h])
      have sim' := sim_follows sim stepped here
      simp only [Phases.lower] at all
      rw [← List.append_assoc] at all
      obtain ⟨last, p', gone', r', done, simEnd, invEnd⟩ := ih inv' (aged_step inv aged stepped) sim' all ran scanned
        (fun f h => plain f (List.mem_cons_of_mem _ h)) (by
          intro t g member
          have now : scan d.scan [f] = .ok s' := by simp [scan, one]
          rcases shares t g (List.mem_cons_of_mem _ member) with h | h | h
          · exact .inl h
          · exact .inr (.inl ((scanned_lent now).mpr (.inl h)))
          · rcases List.mem_cons.mp h with rfl | h
            · exact .inr (.inl ((scanned_lent now).mpr (.inr (by simp))))
            · exact .inr (.inr h))
        (fun g h => low g (List.mem_cons_of_mem _ h))
      exact ⟨last, p', gone', r', by simp [Mon.run, stepped, done], simEnd, invEnd⟩

/-- **What `decideFacts` admits is exactly what the phase program passes**, for
every plain fact list inside the windows whose reads were lent. This is the Rust
decision, `check_windows` and then `check_concurrent` on the phases with every
phase destroyed, against the model's one resource per generation. A read by a
task that was lent nothing is `authorized`'s to refuse here; the Rust checker
refuses it for want of a share. -/
theorem admitted_iff_certified {facts : List Fact} (plain : Plain facts) :
    decideFacts facts = .admitted ↔ (∃ s, scan {} facts = .ok s) ∧ authorized facts = true ∧
      (check (program facts).state).isSome = true := by
  constructor
  · intro ok
    obtain ⟨scanned, allowed, _⟩ := admitted_facts ok
    obtain ⟨c, checked, _⟩ := admitted_program_is_certified plain ok
    exact ⟨scanned, allowed, by simp [checked]⟩
  · rintro ⟨⟨s, scanned⟩, allowed, checked⟩
    have valid : (program facts).state.Valid := by
      unfold check at checked
      split at checked
      · assumption
      · cases checked
    obtain ⟨_, _, _, _, tasks, quiescent, _⟩ := valid
    simp only [Program.state] at tasks quiescent
    split at quiescent
    rotate_left
    · cases quiescent
    rename_i final ran
    obtain ⟨last, p', gone, r', done, sim, inv⟩ := replay_back facts
      (inv_start (ceiling facts)) (by constructor <;> simp [Phases.start, Live])
      (sim_start facts) (by simp [program]) ran scanned plain (by
        intro t g member
        have held := List.all_eq_true.mp allowed _ member
        simp only [decide_eq_true_eq] at held
        rcases held with h | h | h
        · exact .inl h
        · exact .inr (.inr (mem_holders.mp h))
        · rcases h with h | h <;> exact (plain _ h).elim) fun g h => below_ceiling h
    refine (monitored_iff_admitted plain).mp ?_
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
      · have held := (sim.custody (p'.current g).id 0).mpr
          ⟨rfl, inv.own g ⟨created, dead⟩, inv.open_ g ⟨created, dead⟩⟩
        rw [List.isEmpty_iff.mp quiescent] at held
        cases held

/-- The lifetime half on its own: the phase events of an admitted list replay. -/
theorem admitted_program_replays {facts : List Fact} (plain : Plain facts)
    (ok : decideFacts facts = .admitted) :
    (Lifetime.run (program facts).initial (program facts).events).isSome = true := by
  obtain ⟨_, checked, _⟩ := admitted_program_is_certified plain ok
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
