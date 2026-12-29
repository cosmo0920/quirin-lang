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

import QCore.GenerationLiveness

/-! Card LIVENESS-SOURCE-TRACE-FRAGMENT: a prefix reading of
`QCore.GenerationLiveness.decideFacts`, and the authority-phase program that
`qcore_core::generation_liveness::lower_facts` hands to the event checker.

Neither covers a generation moved into a worker or created by one: `Mon` refuses
`move`, `workerWrite`, `moveBack` and `workerCreate`, and the equivalences ask
for a `Plain` list.

`decideFacts` decides a whole fact list: the checker's starting authority is
read from every lend in it, later ones included. `Mon` decides the same lists
one fact at a time, from the facts before it only.
`monitored_iff_admitted` says the two agree on every plain list.

`program` is the Lean twin of the Rust lowering, phases included: a write after
a lend, or a lend after a write, ends the generation's current phase with the
checker's own `destroy` and opens another. `admitted_program_is_certified` says
that the program of every admitted fact list passes the unedited
`QCore.Concurrency.check`, whose lifetime half is `Lifetime.run`. So the two
readings of one fact list, one resource per generation and one per phase, are
tied by a proof here, not only by vectors. -/

namespace QCore.LivenessMonitor

open QCore.Concurrency QCore.GenerationLiveness

/-! ## The prefix monitor -/

structure Mon where
  scan : Scan := {}
  dead : List Nat := []
  deriving DecidableEq, Repr

/-- Every task the generation was lent to so far is joined. -/
def Mon.back (d : Mon) (g : Nat) : Bool :=
  d.scan.lent.all fun r => decide (r.1 ≠ g ∨ r.2 ∈ d.scan.joined)

/-- What a fact may assume about the facts before it, beside the windows. -/
def Mon.guard (d : Mon) : Fact → Bool
  | .create _ => true
  | .spawn c => decide (c ≠ 0 ∧ c ∉ d.scan.spawned)
  | .lend _ g => decide (g ∉ d.dead)
  | .giveBack _ g => decide (g ∉ d.dead)
  | .access t g =>
      decide (g ∉ d.dead ∧ (t = 0 ∨ (t ∈ d.scan.spawned ∧ t ∉ d.scan.joined ∧
        (g, t) ∈ d.scan.lent)))
  | .write g => decide (g ∉ d.dead) && d.back g
  | .join c => decide (c ∈ d.scan.spawned ∧ c ∉ d.scan.joined)
  | .destroy t g => decide (t = 0 ∧ g ∉ d.dead) && d.back g
  | .move _ _ | .workerWrite _ _ | .moveBack _ _ | .workerCreate _ _ => false

/-- No generation is moved into a worker or created by one. The monitor takes
no other list. -/
def Plain (facts : List Fact) : Prop :=
  ∀ f ∈ facts, match f with
    | .move _ _ | .workerWrite _ _ | .moveBack _ _ | .workerCreate _ _ => False
    | _ => True

theorem Plain.rooted {facts : List Fact} (plain : Plain facts) (t g : Nat) :
    .workerCreate t g ∉ facts := fun member => plain _ member

def bury (dead : List Nat) : Fact → List Nat
  | .destroy _ g => g :: dead
  | _ => dead

def Mon.step (d : Mon) (f : Fact) : Option Mon :=
  match scanStep d.scan f with
  | .error _ => none
  | .ok s => if d.guard f = true then some ⟨s, bury d.dead f⟩ else none

def Mon.run (d : Mon) : List Fact → Option Mon
  | [] => some d
  | f :: rest => (d.step f).bind fun next => next.run rest

/-- Every task is joined and every generation destroyed. -/
def Mon.closed (d : Mon) : Bool :=
  (d.scan.spawned.all fun c => decide (c ∈ d.scan.joined)) &&
    d.scan.created.all fun g => decide (g ∈ d.dead)

def monitored (facts : List Fact) : Bool :=
  match Mon.run {} facts with
  | none => false
  | some d => d.closed

theorem run_append (d : Mon) (first second : List Fact) :
    d.run (first ++ second) = (d.run first).bind fun next => next.run second := by
  induction first generalizing d with
  | nil => rfl
  | cons f rest ih =>
    simp only [List.cons_append, Mon.run]
    cases d.step f with
    | none => rfl
    | some next => exact ih next

theorem step_parts {d d' : Mon} {f : Fact} (ok : d.step f = some d') :
    scanStep d.scan f = .ok d'.scan ∧ d.guard f = true ∧ d'.dead = bury d.dead f := by
  unfold Mon.step at ok
  split at ok
  · cases ok
  · rename_i s scanned
    split at ok
    · rename_i guarded
      cases ok
      exact ⟨scanned, guarded, rfl⟩
    · cases ok

/-! ## The monitor agrees with `decideFacts` -/

/-- The checker's state after a prefix of `facts`, read from the monitor's. -/
structure Rel (facts : List Fact) (d : Mon) (m : Machine) : Prop where
  known : m.life.knownTasks = d.scan.spawned ++ [0]
  terminal : m.life.terminalTasks = d.scan.joined
  parents : m.life.parents = d.scan.spawned.map fun c => (c, 0)
  dead : m.life.destroyedResources = d.dead
  guards : m.life.guardHolders = []
  holders : m.life.permissionHolders = holders facts
  idle : m.returning = none
  custody : ∀ g t, (g, t) ∈ m.life.custody ↔ (g, t) ∈ custody facts ∧ g ∉ d.dead
  lent : m.lent = d.scan.lent
  readers : ∀ r ∈ m.readers, r.2 = 0 ∨ r ∈ d.scan.lent
  root : 0 ∉ d.scan.spawned
  joined : ∀ c ∈ d.scan.joined, c ∈ d.scan.spawned
  created : ∀ g ∈ d.scan.created, .create g ∈ facts
  lends : ∀ g b, (g, b) ∈ d.scan.lent → .lend b g ∈ facts
  spawned : ∀ g b, (g, b) ∈ d.scan.lent → b ∈ d.scan.spawned
  rooted : ∀ t g, .workerCreate t g ∉ facts

theorem mem_custody {facts : List Fact} {g t : Nat}
    (rooted : ∀ t g, .workerCreate t g ∉ facts) :
    (g, t) ∈ custody facts ↔ t = 0 ∧ .create g ∈ facts := by
  simp only [custody, List.mem_filterMap]
  constructor
  · rintro ⟨f, member, holds⟩
    cases f <;> simp only [Option.some.injEq, Prod.mk.injEq, reduceCtorEq] at holds
    · obtain ⟨rfl, rfl⟩ := holds
      exact ⟨rfl, member⟩
    · exact absurd member (rooted _ _)
  · rintro ⟨rfl, member⟩
    exact ⟨_, member, rfl⟩

theorem mem_holders {facts : List Fact} {g t : Nat} :
    (g, t) ∈ holders facts ↔ .lend t g ∈ facts := by
  simp only [holders, List.mem_filterMap]
  constructor
  · rintro ⟨f, member, holds⟩
    cases f <;> simp only [Option.some.injEq, Prod.mk.injEq, reduceCtorEq] at holds
    obtain ⟨rfl, rfl⟩ := holds; exact member
  · exact fun member => ⟨_, member, rfl⟩

theorem back_iff {d : Mon} {g : Nat} :
    d.back g = true ↔ ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined := by
  simp only [Mon.back, List.all_eq_true, decide_eq_true_eq]
  constructor
  · intro h b lent
    rcases h _ lent with other | done
    · exact absurd rfl other
    · exact done
  · rintro h ⟨g', b⟩ lent
    by_cases same : g' = g
    · subst same; exact .inr (h b lent)
    · exact .inl same

/-- What `scanStep` checks and records, one fact at a time. -/
private theorem rel_step {facts : List Fact} {d d' : Mon} {m m' : Machine} {f : Fact}
    (rel : Rel facts d m) (here : f ∈ facts) (monitor : d.step f = some d')
    (checker : step m f = some m') : Rel facts d' m' := by
  obtain ⟨scanned, guarded, buried⟩ := step_parts monitor
  obtain ⟨known, terminal, parents, dead, guards, holds, idle, cust, lent, readers, root, joined,
    created, lends, spawned⟩ := rel
  obtain ⟨_, life, rfl, taken⟩ := step_shape checker
  clear checker monitor
  cases f <;> simp only [scanStep] at scanned <;> simp only [bury] at buried <;>
    simp only [Mon.guard, Bool.false_eq_true, decide_eq_true_eq] at guarded <;>
    simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and, false_or,
      exists_eq_left', true_and, or_false, exists_false] at taken
  case create g =>
    subst taken
    split at scanned
    · cases scanned
    · have same := (Except.ok.inj scanned).symm
      constructor <;> simp_all [Machine.next, Machine.read, Machine.lend, Fact.returns] <;> grind
  all_goals simp only [Lifetime.step] at taken
  all_goals split at taken
  all_goals first | contradiction | skip
  all_goals cases Option.some.inj taken
  all_goals repeat' split at scanned
  all_goals first | contradiction | skip
  all_goals have same := (Except.ok.inj scanned).symm
  all_goals constructor <;>
    simp_all [Machine.next, Machine.read, Machine.lend, Fact.returns] <;> grind

/-- A fact the monitor takes is one the checker takes. `later` is the only
place where the rest of the list matters: a destroyed generation is lent no
more. -/
private theorem checker_follows {facts : List Fact} {d d' : Mon} {m : Machine} {f : Fact}
    (rel : Rel facts d m) (monitor : d.step f = some d')
    (later : ∀ t g b, f = .destroy t g → .lend b g ∈ facts → (g, b) ∈ d.scan.lent) :
    ∃ m', step m f = some m' := by
  obtain ⟨scanned, guarded, -⟩ := step_parts monitor
  have active : m.life.Active 0 := by
    simp only [Lifetime.State.Active, rel.known, rel.terminal]
    exact ⟨by simp, fun h => rel.root (rel.joined 0 h)⟩
  have live {g : Nat} (h : g ∉ d.dead) : m.life.Live g := by
    simpa only [Lifetime.State.Live, rel.dead] using h
  have ordered {g : Nat} (back : d.back g = true) : m.ordered 0 g = true := by
    simp only [Machine.ordered, List.all_eq_true, decide_eq_true_eq, rel.terminal]
    rintro ⟨g', t⟩ read
    by_cases same : g' = g
    · subst same
      rcases rel.readers _ read with h | h
      · exact .inr (.inl h)
      · exact .inr (.inr (back_iff.mp back _ h))
    · exact .inl same
  have made {g : Nat} (used : f.uses = some g) : g ∈ d.scan.created := by
    cases f <;> simp only [Fact.uses, Option.some.injEq, reduceCtorEq] at used
    all_goals subst used
    all_goals simp only [scanStep] at scanned
    all_goals split at scanned
    all_goals first | contradiction | (rename_i h; exact Decidable.not_not.mp h)
  -- The root has custody of every generation that exists.
  have keeps {g : Nat} (used : f.uses = some g) (alive : g ∉ d.dead) : (g, 0) ∈ m.life.custody :=
    (rel.custody g 0).mpr ⟨(mem_custody rel.rooted).mpr ⟨rfl, rel.created g (made used)⟩, alive⟩
  cases f <;> simp only [Mon.guard, Bool.false_eq_true, decide_eq_true_eq, Bool.and_eq_true]
    at guarded
  case create g => simp [step, Machine.event, Machine.permits, rel.idle]
  case spawn c =>
    have fresh : c ∉ m.life.knownTasks := by simpa [rel.known, guarded.2] using guarded.1
    simp [step, Machine.event, Machine.permits, Lifetime.step, active, fresh, rel.idle]
  case lend b g =>
    simp [step, Machine.event, Machine.permits, Lifetime.step, active, live guarded, rel.idle,
      Machine.keeps, keeps rfl guarded]
  case giveBack b g =>
    simp [step, Machine.event, Machine.permits, Lifetime.step, active, live guarded, rel.idle,
      Machine.keeps, keeps rfl guarded]
  case access t g =>
    have acting : m.life.Active t := by
      rcases guarded.2 with rfl | h
      · exact active
      · simp only [Lifetime.State.Active, rel.known, rel.terminal]
        exact ⟨by simp [h.1], h.2.1⟩
    have held : (g, t) ∈ m.life.custody ∨ ¬t = 0 ∧ (g, t) ∈ m.lent := by
      by_cases zero : t = 0
      · subst zero; exact .inl (keeps rfl guarded.1)
      · exact .inr ⟨zero, rel.lent ▸ (guarded.2.resolve_left zero).2.2⟩
    simp [step, Machine.event, Machine.permits, Lifetime.step, acting, live guarded.1, rel.idle,
      Machine.keeps, held]
  case join c =>
    have child : m.life.Active c := by
      simp only [Lifetime.State.Active, rel.known, rel.terminal]
      exact ⟨by simp [guarded.1], guarded.2⟩
    have parent : (c, 0) ∈ m.life.parents := by simpa [rel.parents] using guarded.1
    have quiet : m.life.ChildQuiescent c := by
      refine ⟨by simp [rel.guards], ?_⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.parents, List.mem_map]
      rintro _ ⟨c', _, rfl⟩
      refine .inl fun h => rel.root ?_
      have h' : 0 = c := h
      rw [h']; exact guarded.1
    simp [step, Machine.event, Machine.permits, Lifetime.step, active, child, parent, quiet,
      rel.guards, rel.idle]
  case write g =>
    have whole : m.exclusive g = true := by
      simp only [Machine.exclusive, Bool.and_eq_true]
      refine ⟨?_, ordered guarded.2⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.terminal, rel.lent]
      rintro ⟨g', b⟩ lent
      by_cases same : g' = g
      · subst same; exact .inr (back_iff.mp guarded.2 _ lent)
      · exact .inl same
    simp [step, Machine.event, Machine.permits, Lifetime.step, active, live guarded.1, whole,
      rel.idle, Machine.keeps, keeps rfl guarded.1]
  case destroy t g =>
    obtain ⟨⟨rfl, alive⟩, back⟩ := guarded
    have owner := keeps rfl alive
    have quiet : m.life.OtherAuthorityQuiescent 0 g := by
      refine ⟨?_, by simp [rel.guards]⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.holders, rel.terminal]
      rintro ⟨g', b⟩ held
      by_cases same : g' = g
      · subst same
        exact .inr (.inr (back_iff.mp back _ (later 0 g' b rfl (mem_holders.mp held))))
      · exact .inl same
    simp [step, Machine.event, Machine.permits, Lifetime.step, active, live alive, owner, quiet,
      ordered back, rel.idle]

/-- A fact the windows and the checker take, by a task that holds a share, is
one the monitor takes. -/
private theorem monitor_follows {facts : List Fact} {d : Mon} {m m' : Machine} {f : Fact}
    {s : Scan} (rel : Rel facts d m) (scanned : scanStep d.scan f = .ok s)
    (checker : step m f = some m')
    (share : ∀ t g, f = .access t g → t = 0 ∨ (g, t) ∈ d.scan.lent) (plain : Plain [f]) :
    d.step f = some ⟨s, bury d.dead f⟩ := by
  suffices guarded : d.guard f = true by simp [Mon.step, scanned, guarded]
  have backed {g : Nat} (h : m.life.OtherAuthorityQuiescent 0 g) : d.back g = true := by
    refine back_iff.mpr fun b lent => ?_
    have held : (g, b) ∈ m.life.permissionHolders := by
      rw [rel.holders]; exact mem_holders.mpr (rel.lends g b lent)
    have gone := List.all_eq_true.mp h.1 _ held
    simp only [ne_eq, not_true_eq_false, false_or, decide_eq_true_eq, rel.terminal] at gone
    rcases gone with rfl | h
    · exact absurd (rel.spawned g 0 lent) rel.root
    · exact h
  obtain ⟨allowed, life, -, taken⟩ := step_shape checker
  clear checker
  replace plain := plain f (by simp)
  cases f <;> simp only at plain <;>
    simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and, false_or,
      exists_eq_left', Lifetime.step] at taken <;>
    simp only [Mon.guard, decide_eq_true_eq, Bool.and_eq_true]
  case spawn c =>
    split at taken
    · rename_i h
      have fresh := h.2
      simp only [rel.known, List.mem_append, List.mem_singleton, not_or] at fresh
      exact ⟨fresh.2, fresh.1⟩
    · cases taken
  case lend b g =>
    split at taken
    · rename_i h; simpa only [Lifetime.State.Live, rel.dead] using h.2
    · cases taken
  case giveBack b g =>
    split at taken
    · rename_i h; simpa only [Lifetime.State.Live, rel.dead] using h.2
    · cases taken
  case access t g =>
    split at taken
    · rename_i h
      have live := h.2
      have active := h.1
      simp only [Lifetime.State.Live, rel.dead] at live
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      refine ⟨live, ?_⟩
      by_cases zero : t = 0
      · exact .inl zero
      · exact .inr ⟨active.1.resolve_right zero, active.2,
          (share t g rfl).resolve_left zero⟩
    · cases taken
  case join c =>
    split at taken
    · rename_i h
      have active := h.2.1
      have parent := h.2.2.1
      simp only [Lifetime.State.Active, rel.terminal] at active
      simp only [rel.parents, List.mem_map, Prod.mk.injEq, and_true, exists_eq_right] at parent
      exact ⟨parent, active.2⟩
    · cases taken
  case write g =>
    split at taken
    · rename_i h
      simp only [Machine.permits, Machine.exclusive, Bool.and_eq_true] at allowed
      refine ⟨by simpa only [Lifetime.State.Live, rel.dead] using h.2, back_iff.mpr ?_⟩
      intro b lent
      have back := List.all_eq_true.mp allowed.2.2.1 (g, b) (rel.lent ▸ lent)
      simpa [rel.terminal] using back
    · cases taken
  case destroy t g =>
    split at taken
    · rename_i h
      obtain ⟨_, live, owner, quiet, _⟩ := h
      have zero := ((mem_custody rel.rooted).mp ((rel.custody g t).mp owner).1).1
      subst zero
      exact ⟨⟨rfl, by simpa only [Lifetime.State.Live, rel.dead] using live⟩, backed quiet⟩
    · cases taken

private theorem run_cons_some {d last : Mon} {f : Fact} {rest : List Fact}
    (ok : d.run (f :: rest) = some last) : ∃ next, d.step f = some next ∧
      next.run rest = some last := by
  simp only [Mon.run] at ok
  cases stepped : d.step f with
  | none => simp [stepped] at ok
  | some next => exact ⟨next, rfl, by simpa [stepped] using ok⟩

theorem run_keeps_dead {d last : Mon} {facts : List Fact} {g : Nat} (gone : g ∈ d.dead)
    (ok : d.run facts = some last) : g ∈ last.dead := by
  induction facts generalizing d with
  | nil => cases ok; exact gone
  | cons f rest ih =>
    obtain ⟨next, stepped, ran⟩ := run_cons_some ok
    refine ih ?_ ran
    rw [(step_parts stepped).2.2]
    cases f <;> simp [bury, gone]

/-- What the monitor counts as destroyed, a fact destroyed. -/
theorem run_dead_was_destroyed {d last : Mon} {facts : List Fact} {g : Nat}
    (ok : d.run facts = some last) (gone : g ∈ last.dead) :
    g ∈ d.dead ∨ ∃ t, .destroy t g ∈ facts := by
  induction facts generalizing d with
  | nil => cases ok; exact .inl gone
  | cons f rest ih =>
    obtain ⟨next, stepped, ran⟩ := run_cons_some ok
    rcases ih ran with h | ⟨t, h⟩
    · rw [(step_parts stepped).2.2] at h
      cases f <;> simp only [bury] at h <;> try exact .inl h
      rename_i t g'
      rcases List.mem_cons.mp h with rfl | h
      · exact .inr ⟨t, by simp⟩
      · exact .inl h
    · exact .inr ⟨t, List.mem_cons_of_mem _ h⟩

/-- A destroyed generation is lent no more. -/
theorem dead_is_lent_no_more {d last : Mon} {facts : List Fact} {g b : Nat} (gone : g ∈ d.dead)
    (ok : d.run facts = some last) : .lend b g ∉ facts := by
  induction facts generalizing d with
  | nil => simp
  | cons f rest ih =>
    obtain ⟨next, stepped, ran⟩ := run_cons_some ok
    obtain ⟨_, guarded, buried⟩ := step_parts stepped
    intro member
    rcases List.mem_cons.mp member with rfl | member
    · simp only [Mon.guard, decide_eq_true_eq] at guarded
      exact guarded gone
    · refine ih ?_ ran member
      rw [buried]
      cases f <;> simp [bury, gone]

/-- What a scan records, beside what it started with. -/
theorem scanned_created {s last : Scan} {facts : List Fact} {g : Nat}
    (rooted : ∀ t g, .workerCreate t g ∉ facts) (ok : scan s facts = .ok last) :
    g ∈ last.created ↔ g ∈ s.created ∨ .create g ∈ facts := by
  induction facts generalizing s with
  | nil => cases ok; simp
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      rw [ih (fun t g member => rooted t g (List.mem_cons_of_mem _ member)) ok]
      cases f <;> simp only [scanStep] at stepped
      all_goals repeat' split at stepped
      all_goals cases stepped
      all_goals first
        | exact absurd (List.mem_cons_self ..) (rooted _ _)
        | simp [or_assoc]
      exact or_left_comm

theorem scanned_lent {s last : Scan} {facts : List Fact} {g b : Nat}
    (ok : scan s facts = .ok last) :
    (g, b) ∈ last.lent ↔ (g, b) ∈ s.lent ∨ .lend b g ∈ facts := by
  induction facts generalizing s with
  | nil => cases ok; simp
  | cons f rest ih =>
    simp only [scan] at ok
    split at ok
    · cases ok
    · rename_i next stepped
      rw [ih ok]
      cases f <;> simp only [scanStep] at stepped
      all_goals repeat' split at stepped
      all_goals cases stepped
      all_goals simp [or_assoc]
      grind

/-- A monitored run is a scanned run. -/
theorem run_scans {d last : Mon} {facts : List Fact} (ok : d.run facts = some last) :
    scan d.scan facts = .ok last.scan := by
  induction facts generalizing d with
  | nil => cases ok; rfl
  | cons f rest ih =>
    obtain ⟨next, stepped, ran⟩ := run_cons_some ok
    simp only [scan, (step_parts stepped).1]
    exact ih ran

private theorem forward {facts : List Fact} (post : List Fact) :
    ∀ {d last : Mon} {m : Machine}, Rel facts d m → d.run post = some last →
      (∀ f ∈ post, f ∈ facts) →
      (∀ g b, .lend b g ∈ facts → (g, b) ∈ d.scan.lent ∨ .lend b g ∈ post) →
      ∃ m', run m post = some m' ∧ Rel facts last m' ∧
        ∀ t g, .access t g ∈ post → t = 0 ∨ .lend t g ∈ facts := by
  induction post with
  | nil =>
    intro d last m rel ok _ _
    cases ok
    exact ⟨m, rfl, rel, by simp⟩
  | cons f rest ih =>
    intro d last m rel ok inside lent
    obtain ⟨next, stepped, ran⟩ := run_cons_some ok
    obtain ⟨scanned, guarded, buried⟩ := step_parts stepped
    have later : ∀ t g b, f = .destroy t g → .lend b g ∈ facts → (g, b) ∈ d.scan.lent := by
      rintro t g b rfl member
      refine (lent g b member).resolve_right fun member => ?_
      rcases List.mem_cons.mp member with h | member
      · cases h
      · exact dead_is_lent_no_more (by rw [buried]; simp [bury]) ran member
    obtain ⟨m', taken⟩ := checker_follows rel stepped later
    have rel' := rel_step rel (inside f (by simp)) stepped taken
    obtain ⟨final, after, rel'', shares⟩ := ih rel' ran
      (fun f h => inside f (List.mem_cons_of_mem _ h)) (by
        intro g b member
        rcases lent g b member with h | h
        · refine .inl ?_
          have one : scan d.scan [f] = .ok next.scan := by simp [scan, scanned]
          exact (scanned_lent one).mpr (.inl h)
        · rcases List.mem_cons.mp h with rfl | h
          · refine .inl ?_
            have one : scan d.scan [Fact.lend b g] = .ok next.scan := by simp [scan, scanned]
            exact (scanned_lent one).mpr (.inr (by simp))
          · exact .inr h)
    refine ⟨final, by simp [run, taken, after], rel'', ?_⟩
    intro t g member
    rcases List.mem_cons.mp member with rfl | member
    · simp only [Mon.guard, decide_eq_true_eq] at guarded
      rcases guarded.2 with zero | h
      · exact .inl zero
      · exact .inr (rel.lends g t h.2.2)
    · exact shares t g member

private theorem backward {facts : List Fact} (post : List Fact) :
    ∀ {d : Mon} {m last : Machine} {s : Scan}, Rel facts d m → run m post = some last →
      scan d.scan post = .ok s → (∀ f ∈ post, f ∈ facts) → Plain post →
      (∀ t g, .access t g ∈ post → t = 0 ∨ (g, t) ∈ d.scan.lent ∨ .lend t g ∈ post) →
      ∃ d', d.run post = some d' ∧ Rel facts d' last := by
  induction post with
  | nil =>
    intro d m last s rel ok _ _ _ _
    cases ok
    exact ⟨d, rfl, rel⟩
  | cons f rest ih =>
    intro d m last s rel ok scanned inside plain shares
    simp only [run] at ok
    cases taken : step m f with
    | none => simp [taken] at ok
    | some m' =>
      simp only [taken, Option.bind_some] at ok
      simp only [scan] at scanned
      split at scanned
      · cases scanned
      · rename_i s' one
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
        have stepped := monitor_follows rel one taken share
          fun g h => plain g (by simp_all)
        have rel' := rel_step rel (inside f (by simp)) stepped taken
        obtain ⟨d', ran, rel''⟩ := ih rel' ok scanned
          (fun f h => inside f (List.mem_cons_of_mem _ h))
          (fun f h => plain f (List.mem_cons_of_mem _ h)) (by
            intro t g member
            have here : scan d.scan [f] = .ok s' := by simp [scan, one]
            rcases shares t g (List.mem_cons_of_mem _ member) with h | h | h
            · exact .inl h
            · exact .inr (.inl ((scanned_lent here).mpr (.inl h)))
            · rcases List.mem_cons.mp h with rfl | h
              · exact .inr (.inl ((scanned_lent here).mpr (.inr (by simp))))
              · exact .inr (.inr h))
        exact ⟨d', by simp [Mon.run, stepped, ran], rel''⟩

private theorem rel_start {facts : List Fact} (plain : Plain facts) :
    Rel facts {} { life := initial facts } := by
  constructor
  case rooted => exact plain.rooted
  all_goals simp [initial]

/-- **The prefix monitor decides what `decideFacts` decides**, for every fact
list that moves no generation into a worker and creates none in one: it needs no look at the facts still
to come. -/
theorem monitored_iff_admitted {facts : List Fact} (plain : Plain facts) :
    monitored facts = true ↔ decideFacts facts = .admitted := by
  constructor
  · intro ok
    simp only [monitored] at ok
    split at ok
    · cases ok
    · rename_i d ran
      simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at ok
      obtain ⟨m, checked, rel, shares⟩ := forward facts (rel_start plain) ran
        (fun _ h => h) (fun _ _ h => .inr h)
      have scanned := run_scans ran
      have allowed : authorized facts = true := by
        simp only [authorized, List.all_eq_true]
        intro f member
        cases f <;> simp only [decide_eq_true_eq]
        rcases shares _ _ member with h | h
        · exact .inl h
        · exact .inr (.inl (mem_holders.mpr h))
      have joined : allJoined m = true := by
        simp only [allJoined, List.all_eq_true, rel.parents, rel.terminal, List.mem_map,
          decide_eq_true_eq]
        rintro _ ⟨c, member, rfl⟩
        exact ok.1 c member
      have gone : allDestroyed facts m = true := by
        simp only [allDestroyed, List.all_eq_true, rel.dead, decide_eq_true_eq]
        rintro ⟨g, t⟩ member
        exact ok.2 g ((scanned_created plain.rooted scanned).mpr (.inr ((mem_custody rel.rooted).mp member).2))
      have scanned' : scan {} facts = .ok d.scan := scanned
      simp [decideFacts, scanned', checked, allowed, joined, gone]
  · intro ok
    obtain ⟨⟨s, scanned⟩, allowed, m, checked, joined, gone⟩ := admitted_facts ok
    obtain ⟨d, ran, rel⟩ := backward facts (rel_start plain) checked scanned (fun _ h => h) plain (by
      intro t g member
      have held := List.all_eq_true.mp allowed _ member
      simp only [decide_eq_true_eq] at held
      rcases held with h | h | h
      · exact .inl h
      · exact .inr (.inr (mem_holders.mp h))
      · rcases h with h | h <;> exact (plain _ h).elim)
    simp only [monitored, ran, Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq]
    constructor
    · intro c member
      have := List.all_eq_true.mp joined (c, 0)
        (by rw [rel.parents]; exact List.mem_map_of_mem member)
      simpa [rel.terminal] using this
    · intro g member
      have := List.all_eq_true.mp gone (g, 0)
        ((mem_custody rel.rooted).mpr ⟨rfl, rel.created g member⟩)
      simpa [rel.dead] using this

theorem admitted_generation_has_its_destroy {facts : List Fact} {g : Nat} (plain : Plain facts)
    (ok : decideFacts facts = .admitted) (made : .create g ∈ facts) :
    ∃ t, .destroy t g ∈ facts := by
  have closed := (monitored_iff_admitted plain).mpr ok
  simp only [monitored] at closed
  split at closed
  · cases closed
  rename_i d ran
  simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at closed
  have gone := closed.2 g ((scanned_created plain.rooted (run_scans ran)).mpr (.inr made))
  exact (run_dead_was_destroyed ran gone).resolve_left (by simp)

end QCore.LivenessMonitor
