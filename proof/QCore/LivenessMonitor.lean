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

/-! Cards LIVENESS-SOURCE-TRACE-FRAGMENT and LIVENESS-PHASES-CUSTODY-PROOF:
a prefix reading of `QCore.GenerationLiveness.decideFacts`.

`decideFacts` decides a whole fact list: the checker's starting authority and
custody are read from the entire list, later facts included. `Mon` decides the
same lists one fact at a time, from the facts before it only, including moved
Buffers (`move`, `workerWrite`, `moveBack`) and worker-created Buffers
(`workerCreate`). `monitored_iff_admitted` proves the two agree on every fact
list. -/

namespace QCore.LivenessMonitor

open QCore.Concurrency QCore.GenerationLiveness

/-! ## The prefix monitor -/

structure Mon where
  scan : Scan := {}
  dead : List Nat := []
  custody : List (Nat × Nat) := []
  creating : Option Nat := none
  returning : Option Nat := none
  deriving DecidableEq, Repr

/-- Every task the generation was lent to so far is joined. -/
def Mon.back (d : Mon) (g : Nat) : Bool :=
  d.scan.lent.all fun r => decide (r.1 ≠ g ∨ r.2 ∈ d.scan.joined)

/-- What a fact may assume about the facts before it, beside the windows. -/
def Mon.guard (d : Mon) (f : Fact) : Bool :=
  (match d.returning with | none => true | some c => decide (f = .join c)) &&
    match f with
    | .create _ => true
    | .workerCreate t _ => decide (t ≠ 0 ∧ t ∈ d.scan.spawned ∧ t ∉ d.scan.joined)
    | .spawn c => decide (c ≠ 0 ∧ c ∉ d.scan.spawned)
    | .lend _ g => decide (g ∉ d.dead ∧ (g, 0) ∈ d.custody)
    | .giveBack _ g => decide (g ∉ d.dead ∧ (g, 0) ∈ d.custody)
    | .access t g =>
        decide (g ∉ d.dead ∧
          ((t = 0 ∧ (g, 0) ∈ d.custody) ∨
            (t ∈ d.scan.spawned ∧ t ∉ d.scan.joined ∧
              ((g, t) ∈ d.custody ∨ (g, t) ∈ d.scan.lent))))
    | .write g => decide (g ∉ d.dead ∧ (g, 0) ∈ d.custody) && d.back g
    | .workerWrite t g =>
        decide (t ≠ 0 ∧ t ∈ d.scan.spawned ∧ t ∉ d.scan.joined ∧ g ∉ d.dead ∧ (g, t) ∈ d.custody)
    | .move c g =>
        decide (c ≠ 0 ∧ c ∈ d.scan.spawned ∧ c ∉ d.scan.joined ∧ g ∉ d.dead ∧
          (g, 0) ∈ d.custody ∧ d.creating = some c) && d.back g
    | .moveBack c g =>
        decide (c ≠ 0 ∧ c ∈ d.scan.spawned ∧ c ∉ d.scan.joined ∧ g ∉ d.dead ∧ (g, c) ∈ d.custody)
    | .join c => decide (c ∈ d.scan.spawned ∧ c ∉ d.scan.joined)
    | .destroy t g =>
        decide ((t = 0 ∨ (t ∈ d.scan.spawned ∧ t ∉ d.scan.joined)) ∧
          g ∉ d.dead ∧ (g, t) ∈ d.custody) && d.back g

/-- No generation is moved into a worker or created by one. Kept for the
narrower source fragment (`QCore.SourceLivenessTrace.path_is_plain`). -/
def Plain (facts : List Fact) : Prop :=
  ∀ f ∈ facts, match f with
    | .move _ _ | .workerWrite _ _ | .moveBack _ _ | .workerCreate _ _ => False
    | _ => True

theorem Plain.rooted {facts : List Fact} (plain : Plain facts) (t g : Nat) :
    .workerCreate t g ∉ facts := fun member => plain _ member

def bury (dead : List Nat) : Fact → List Nat
  | .destroy _ g => g :: dead
  | _ => dead

def transfer (cust : List (Nat × Nat)) : Fact → List (Nat × Nat)
  | .create g => (g, 0) :: cust
  | .workerCreate t g => (g, t) :: cust
  | .move c g => (g, c) :: cust.filter (fun e => decide (e.1 ≠ g))
  | .moveBack _ g => (g, 0) :: cust.filter (fun e => decide (e.1 ≠ g))
  | .destroy _ g => cust.filter (fun e => decide (e.1 ≠ g))
  | _ => cust

def Mon.create (d : Mon) : Fact → Option Nat
  | .spawn c => some c
  | .move _ _ => d.creating
  | _ => none

def Mon.step (d : Mon) (f : Fact) : Option Mon :=
  match scanStep d.scan f with
  | .error _ => none
  | .ok s =>
      if d.guard f = true then
        some ⟨s, bury d.dead f, transfer d.custody f, d.create f, f.returns⟩
      else none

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
    scanStep d.scan f = .ok d'.scan ∧ d.guard f = true ∧ d'.dead = bury d.dead f ∧
      d'.custody = transfer d.custody f ∧ d'.creating = d.create f ∧
      d'.returning = f.returns := by
  unfold Mon.step at ok
  split at ok
  · cases ok
  · rename_i s scanned
    split at ok
    · rename_i guarded
      cases ok
      exact ⟨scanned, guarded, rfl, rfl, rfl, rfl⟩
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
  creating : m.creating = d.creating
  returning : m.returning = d.returning
  custodyLive : ∀ g t, g ∈ d.scan.created → ((g, t) ∈ m.life.custody ↔ (g, t) ∈ d.custody)
  custodyFresh : ∀ g t, g ∉ d.scan.created → ((g, t) ∈ m.life.custody ↔ (g, t) ∈ custody facts)
  custodySingle : ∀ g a b, (g, a) ∈ d.custody → (g, b) ∈ d.custody → a = b
  custodyCreated : ∀ g t, (g, t) ∈ d.custody → g ∈ d.scan.created ∧ g ∉ d.dead
  custodyOrigin : ∀ g t, (g, t) ∈ d.custody → t ≠ 0 → .move t g ∈ facts ∨ .workerCreate t g ∈ facts
  custodyWhole : ∀ g c, (g, c) ∈ d.custody → c ≠ 0 → ∀ b, (g, b) ∈ d.scan.lent → b ∈ d.scan.joined
  lent : m.lent = d.scan.lent
  readers : ∀ g r, (g, r) ∈ m.readers →
    g ∈ d.dead ∨ r ∈ d.scan.joined ∨ (g, r) ∈ d.custody ∨ d.returning = some r ∨
      (g, r) ∈ d.scan.lent
  root : 0 ∉ d.scan.spawned
  joined : ∀ c ∈ d.scan.joined, c ∈ d.scan.spawned
  created : ∀ g ∈ d.scan.created, .create g ∈ facts ∨ ∃ t, .workerCreate t g ∈ facts
  deadCreated : ∀ g ∈ d.dead, g ∈ d.scan.created
  lends : ∀ g b, (g, b) ∈ d.scan.lent → .lend b g ∈ facts
  lentCreated : ∀ g b, (g, b) ∈ d.scan.lent → g ∈ d.scan.created
  spawned : ∀ g b, (g, b) ∈ d.scan.lent → b ∈ d.scan.spawned
  singleInitial : ∀ g a b, (g, a) ∈ custody facts → (g, b) ∈ custody facts → a = b
  creatingChild : ∀ c, d.creating = some c → c ≠ 0

theorem mem_custody {facts : List Fact} {g t : Nat} :
    (g, t) ∈ custody facts ↔ (t = 0 ∧ .create g ∈ facts) ∨ .workerCreate t g ∈ facts := by
  simp only [custody, List.mem_filterMap]
  constructor
  · rintro ⟨f, member, holds⟩
    cases f <;> simp only [Option.some.injEq, Prod.mk.injEq, reduceCtorEq] at holds
    · obtain ⟨rfl, rfl⟩ := holds
      exact .inl ⟨rfl, member⟩
    · obtain ⟨rfl, rfl⟩ := holds
      exact .inr member
  · rintro (⟨rfl, member⟩ | member)
    · exact ⟨.create g, member, rfl⟩
    · exact ⟨.workerCreate t g, member, rfl⟩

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

set_option maxHeartbeats 2000000 in
/-- What `scanStep` checks and records, one fact at a time. -/
private theorem rel_step {facts : List Fact} {d d' : Mon} {m m' : Machine} {f : Fact}
    (rel : Rel facts d m) (here : f ∈ facts) (monitor : d.step f = some d')
    (checker : step m f = some m') : Rel facts d' m' := by
  obtain ⟨scanned, guarded, buried, moved, created', ret'⟩ := step_parts monitor
  obtain ⟨known, terminal, parents, dead, guards, holds, creating, returning,
    custodyLive, custodyFresh, custodySingle, custodyCreated, custodyOrigin, custodyWhole,
    lent, readers, root, joined, created, deadCreated, lends, lentCreated, spawned,
    singleInitial, creatingChild⟩ := rel
  obtain ⟨_, life, rfl, taken⟩ := step_shape checker
  clear checker monitor
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait_, guarded'⟩ := guarded
  have wait : ∀ c, d.returning = some c → f = .join c := by
    intro c h
    rw [h] at wait_
    exact decide_eq_true_eq.mp wait_
  clear wait_
  cases f <;> simp only [scanStep] at scanned <;>
    simp only [bury] at buried <;>
    simp only [transfer] at moved <;>
    simp only [Mon.create] at created' <;>
    simp only [Fact.returns] at ret' <;>
    simp only [decide_eq_true_eq, Bool.and_eq_true, back_iff] at guarded' <;>
    simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and, false_or,
      exists_eq_left', true_and, or_false, exists_false] at taken
  case create =>
    subst taken
    split at scanned
    · cases scanned
    · rename_i fresh
      have same := (Except.ok.inj scanned).symm
      have init := mem_custody.mpr (.inl ⟨rfl, here⟩)
      constructor <;>
        (try simp only [same, buried, moved, created', ret', Machine.next, Machine.read,
          Machine.lend, Machine.create, Fact.returns]) <;>
        first | assumption | grind
  all_goals simp only [Lifetime.step] at taken
  all_goals split at taken
  all_goals first | contradiction | skip
  all_goals cases Option.some.inj taken
  all_goals repeat' split at scanned
  all_goals first | contradiction | skip
  all_goals have same := (Except.ok.inj scanned).symm
  case workerCreate =>
    have init := mem_custody.mpr (.inr here)
    constructor <;>
      (try simp only [same, buried, moved, created', ret', Machine.next, Machine.read,
        Machine.lend, Machine.create, Fact.returns]) <;>
      first | assumption | grind
  all_goals constructor <;>
    (try simp only [same, buried, moved, created', ret', Machine.next, Machine.read,
      Machine.lend, Machine.create, Fact.returns]) <;>
    first | assumption | grind

/-- A fact the monitor takes is one the checker takes. `later` is the only
place where the rest of the list matters: a destroyed generation is lent no
more. -/
private theorem checker_follows {facts : List Fact} {d d' : Mon} {m : Machine} {f : Fact}
    (rel : Rel facts d m) (monitor : d.step f = some d')
    (later : ∀ t g b, f = .destroy t g → .lend b g ∈ facts → (g, b) ∈ d.scan.lent) :
    ∃ m', step m f = some m' := by
  obtain ⟨scanned, guarded, -⟩ := step_parts monitor
  simp only [Mon.guard, Bool.and_eq_true] at guarded
  obtain ⟨wait, guarded⟩ := guarded
  have active0 : m.life.Active 0 := by
    simp only [Lifetime.State.Active, rel.known, rel.terminal]
    exact ⟨by simp, fun h => rel.root (rel.joined 0 h)⟩
  have activeOf {t : Nat} (h : t ∈ d.scan.spawned ∧ t ∉ d.scan.joined) : m.life.Active t := by
    simp only [Lifetime.State.Active, rel.known, rel.terminal]
    exact ⟨by simp [h.1], h.2⟩
  have live {g : Nat} (h : g ∉ d.dead) : m.life.Live g := by
    simpa only [Lifetime.State.Live, rel.dead] using h
  have idle : (match m.returning with | none => true | some c => decide (f = .join c)) = true := by
    rw [rel.returning]; exact wait
  have retNone : (∀ c, f ≠ .join c) → d.returning = none := by
    intro ne
    cases h : d.returning with
    | none => rfl
    | some c =>
      rw [h] at wait
      exact absurd (decide_eq_true_eq.mp wait) (ne c)
  have mRetNone : (∀ c, f ≠ .join c) → m.returning = none := fun ne => by
    rw [rel.returning]; exact retNone ne
  have ordered {t g : Nat} (alive : g ∉ d.dead) (held : (g, t) ∈ d.custody)
      (back : d.back g = true) (none' : d.returning = none) : m.ordered t g = true := by
    simp only [Machine.ordered, List.all_eq_true, decide_eq_true_eq, rel.terminal]
    rintro ⟨g', r⟩ read
    by_cases same : g' = g
    · subst same
      rcases rel.readers g' r read with dead | done | own | ret | lent
      · exact absurd dead alive
      · exact .inr (.inr done)
      · exact .inr (.inl (rel.custodySingle g' r t own held))
      · rw [none'] at ret; cases ret
      · exact .inr (.inr (back_iff.mp back r lent))
    · exact .inl same
  have keeps {g t : Nat} (held : (g, t) ∈ d.custody) : (g, t) ∈ m.life.custody :=
    (rel.custodyLive g t (rel.custodyCreated g t held).1).mpr held
  cases f <;> simp only [decide_eq_true_eq, Bool.and_eq_true] at guarded
  case create g =>
    have mIdle := mRetNone fun _ h => by cases h
    simp [step, Machine.event, Machine.permits, mIdle]
  case workerCreate t g =>
    have mIdle := mRetNone fun _ h => by cases h
    have fresh : g ∉ d.scan.created := by
      simp only [scanStep] at scanned
      split at scanned
      · cases scanned
      · assumption
    have alive : g ∉ d.dead := fun h => fresh (rel.deadCreated g h)
    simp [step, Machine.event, Machine.permits, Lifetime.step, activeOf ⟨guarded.2.1, guarded.2.2⟩,
      live alive, mIdle, guarded.1]
  case spawn c =>
    have mIdle := mRetNone fun _ h => by cases h
    have fresh : c ∉ m.life.knownTasks := by simpa [rel.known, guarded.2] using guarded.1
    simp [step, Machine.event, Machine.permits, Lifetime.step, active0, fresh, mIdle]
  case lend b g =>
    have mIdle := mRetNone fun _ h => by cases h
    simp [step, Machine.event, Machine.permits, Lifetime.step, active0, live guarded.1, mIdle,
      Machine.keeps, keeps guarded.2]
  case giveBack b g =>
    have mIdle := mRetNone fun _ h => by cases h
    simp [step, Machine.event, Machine.permits, Lifetime.step, active0, live guarded.1, mIdle,
      Machine.keeps, keeps guarded.2]
  case access t g =>
    have mIdle := mRetNone fun _ h => by cases h
    have acting : m.life.Active t := by
      rcases guarded.2 with ⟨rfl, _⟩ | h
      · exact active0
      · exact activeOf ⟨h.1, h.2.1⟩
    have held : (g, t) ∈ m.life.custody ∨ ¬t = 0 ∧ (g, t) ∈ m.lent := by
      rcases guarded.2 with ⟨rfl, h⟩ | h
      · exact .inl (keeps h)
      · rcases h.2.2 with own | lent
        · exact .inl (keeps own)
        · exact .inr ⟨fun zero => rel.root (zero ▸ h.1), rel.lent ▸ lent⟩
    simp [step, Machine.event, Machine.permits, Lifetime.step, acting, live guarded.1, mIdle,
      Machine.keeps, held]
  case join c =>
    have child := activeOf guarded
    have parent : (c, 0) ∈ m.life.parents := by simpa [rel.parents] using guarded.1
    have quiet : m.life.ChildQuiescent c := by
      refine ⟨by simp [rel.guards], ?_⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.parents, List.mem_map]
      rintro _ ⟨c', _, rfl⟩
      refine .inl fun h => rel.root ?_
      have h' : 0 = c := h
      rw [h']; exact guarded.1
    cases hr : m.returning with
    | none =>
      simp [step, Machine.event, Machine.permits, Lifetime.step, active0, child, parent, quiet,
        rel.guards, hr]
    | some c' =>
      rw [hr] at idle
      have eq : c = c' := by simpa using idle
      subst eq
      simp [step, Machine.event, Machine.permits, Lifetime.step, active0, child, parent, quiet,
        rel.guards, hr]
  case write g =>
    have none' := retNone fun _ h => by cases h
    have mIdle := mRetNone fun _ h => by cases h
    have whole : m.exclusive g = true := by
      simp only [Machine.exclusive, Bool.and_eq_true]
      refine ⟨?_, ordered guarded.1.1 guarded.1.2 guarded.2 none'⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.terminal, rel.lent]
      rintro ⟨g', b⟩ lent
      by_cases same : g' = g
      · subst same; exact .inr (back_iff.mp guarded.2 _ lent)
      · exact .inl same
    simp [step, Machine.event, Machine.permits, Lifetime.step, active0, live guarded.1.1, whole,
      mIdle, Machine.keeps, keeps guarded.1.2]
  case workerWrite t g =>
    have mIdle := mRetNone fun _ h => by cases h
    simp [step, Machine.event, Machine.permits, Lifetime.step,
      activeOf ⟨guarded.2.1, guarded.2.2.1⟩, live guarded.2.2.2.1, mIdle, guarded.1,
      Machine.keeps, keeps guarded.2.2.2.2]
  case move c g =>
    have none' := retNone fun _ h => by cases h
    have mIdle := mRetNone fun _ h => by cases h
    have whole : m.exclusive g = true := by
      simp only [Machine.exclusive, Bool.and_eq_true]
      refine ⟨?_, ordered guarded.1.2.2.2.1 guarded.1.2.2.2.2.1 guarded.2 none'⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.terminal, rel.lent]
      rintro ⟨g', b⟩ lent
      by_cases same : g' = g
      · subst same; exact .inr (back_iff.mp guarded.2 _ lent)
      · exact .inl same
    simp [step, Machine.event, Machine.permits, Lifetime.step, active0,
      activeOf ⟨guarded.1.2.1, guarded.1.2.2.1⟩, live guarded.1.2.2.2.1,
      keeps guarded.1.2.2.2.2.1, whole, mIdle, rel.creating, guarded.1.2.2.2.2.2]
  case moveBack c g =>
    have mIdle := mRetNone fun _ h => by cases h
    simp [step, Machine.event, Machine.permits, Lifetime.step, active0,
      activeOf ⟨guarded.2.1, guarded.2.2.1⟩, live guarded.2.2.2.1,
      keeps guarded.2.2.2.2, mIdle, guarded.1]
  case destroy t g =>
    have none' := retNone fun _ h => by cases h
    have mIdle := mRetNone fun _ h => by cases h
    obtain ⟨⟨who, alive, held⟩, back⟩ := guarded
    have acting : m.life.Active t := by
      rcases who with rfl | h
      · exact active0
      · exact activeOf h
    have quiet : m.life.OtherAuthorityQuiescent t g := by
      refine ⟨?_, by simp [rel.guards]⟩
      simp only [List.all_eq_true, decide_eq_true_eq, rel.holders, rel.terminal]
      rintro ⟨g', b⟩ held'
      by_cases same : g' = g
      · subst same
        exact .inr (.inr (back_iff.mp back _ (later t g' b rfl (mem_holders.mp held'))))
      · exact .inl same
    simp [step, Machine.event, Machine.permits, Lifetime.step, acting, live alive, keeps held,
      quiet, ordered alive held back none', mIdle]

/-- A fact the windows and the checker take is one the monitor takes. -/
private theorem monitor_follows {facts : List Fact} {d : Mon} {m m' : Machine} {f : Fact}
    {s : Scan} (rel : Rel facts d m) (scanned : scanStep d.scan f = .ok s)
    (checker : step m f = some m') :
    d.step f = some ⟨s, bury d.dead f, transfer d.custody f, d.create f, f.returns⟩ := by
  suffices guarded : d.guard f = true by simp [Mon.step, scanned, guarded]
  have made {g : Nat} (used : f.uses = some g) : g ∈ d.scan.created := by
    cases f <;> simp only [Fact.uses, Option.some.injEq, reduceCtorEq] at used
    all_goals subst used
    all_goals simp only [scanStep] at scanned
    all_goals split at scanned
    all_goals first | contradiction | (rename_i h; exact Decidable.not_not.mp h)
  obtain ⟨allowed, life, -, taken⟩ := step_shape checker
  clear checker
  simp only [Machine.permits, Bool.and_eq_true] at allowed
  obtain ⟨wait, allowed⟩ := allowed
  simp only [Mon.guard, Bool.and_eq_true]
  refine ⟨by rw [← rel.returning]; exact wait, ?_⟩
  cases f <;>
    simp only [Machine.event, reduceCtorEq, Option.some.injEq, false_and, false_or,
      exists_eq_left', Lifetime.step] at taken <;>
    simp only [decide_eq_true_eq, Bool.and_eq_true]
  case workerCreate t g =>
    split at taken
    · rename_i h
      simp only [decide_eq_true_eq] at allowed
      have active := h.1
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      exact ⟨allowed, active.1.resolve_right allowed, active.2⟩
    · cases taken
  case spawn c =>
    split at taken
    · rename_i h
      have fresh := h.2
      simp only [rel.known, List.mem_append, List.mem_singleton, not_or] at fresh
      exact ⟨fresh.2, fresh.1⟩
    · cases taken
  case lend b g =>
    split at taken
    · rename_i h
      simp only [Machine.keeps, decide_eq_true_eq] at allowed
      exact ⟨by simpa only [Lifetime.State.Live, rel.dead] using h.2,
        (rel.custodyLive g 0 (made rfl)).mp allowed⟩
    · cases taken
  case giveBack b g =>
    split at taken
    · rename_i h
      simp only [Machine.keeps, decide_eq_true_eq] at allowed
      exact ⟨by simpa only [Lifetime.State.Live, rel.dead] using h.2,
        (rel.custodyLive g 0 (made rfl)).mp allowed⟩
    · cases taken
  case access t g =>
    split at taken
    · rename_i h
      have live := h.2
      have active := h.1
      simp only [Lifetime.State.Live, rel.dead] at live
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      simp only [Machine.keeps, Bool.or_eq_true, decide_eq_true_eq] at allowed
      refine ⟨live, ?_⟩
      by_cases zero : t = 0
      · subst zero
        refine .inl ⟨rfl, ?_⟩
        rcases allowed with own | ⟨ne, _⟩
        · exact (rel.custodyLive g 0 (made rfl)).mp own
        · exact absurd rfl ne
      · refine .inr ⟨active.1.resolve_right zero, active.2, ?_⟩
        rcases allowed with own | ⟨_, lent⟩
        · exact .inl ((rel.custodyLive g t (made rfl)).mp own)
        · exact .inr (rel.lent ▸ lent)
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
      simp only [Machine.keeps, Machine.exclusive, Bool.and_eq_true, decide_eq_true_eq] at allowed
      refine ⟨⟨by simpa only [Lifetime.State.Live, rel.dead] using h.2,
        (rel.custodyLive g 0 (made rfl)).mp allowed.1⟩, back_iff.mpr ?_⟩
      intro b lent
      have back := List.all_eq_true.mp allowed.2.1 (g, b) (rel.lent ▸ lent)
      simpa [rel.terminal] using back
    · cases taken
  case workerWrite t g =>
    split at taken
    · rename_i h
      simp only [Machine.keeps, Bool.and_eq_true, decide_eq_true_eq] at allowed
      have active := h.1
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      exact ⟨allowed.1, active.1.resolve_right allowed.1, active.2,
        by simpa only [Lifetime.State.Live, rel.dead] using h.2,
        (rel.custodyLive g t (made rfl)).mp allowed.2⟩
    · cases taken
  case move c g =>
    split at taken
    · rename_i h
      obtain ⟨_, active, live, owner, sync⟩ := h
      simp only [Machine.exclusive, Bool.and_eq_true] at allowed
      simp only [decide_eq_true_eq, rel.creating] at sync
      have worker := rel.creatingChild c sync
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      refine ⟨⟨worker, active.1.resolve_right worker, active.2,
        by simpa only [Lifetime.State.Live, rel.dead] using live,
        (rel.custodyLive g 0 (made rfl)).mp owner, sync⟩, back_iff.mpr ?_⟩
      intro b lent
      have back := List.all_eq_true.mp allowed.1 (g, b) (rel.lent ▸ lent)
      simpa [rel.terminal] using back
    · cases taken
  case moveBack c g =>
    split at taken
    · rename_i h
      obtain ⟨active, _, live, owner, _⟩ := h
      simp only [decide_eq_true_eq] at allowed
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      exact ⟨allowed, active.1.resolve_right allowed, active.2,
        by simpa only [Lifetime.State.Live, rel.dead] using live,
        (rel.custodyLive g c (made rfl)).mp owner⟩
    · cases taken
  case destroy t g =>
    split at taken
    · rename_i h
      obtain ⟨active, live, owner, quiet, _⟩ := h
      have held := (rel.custodyLive g t (made rfl)).mp owner
      simp only [Lifetime.State.Active, rel.known, rel.terminal, List.mem_append,
        List.mem_singleton] at active
      have who : t = 0 ∨ t ∈ d.scan.spawned ∧ t ∉ d.scan.joined := by
        by_cases zero : t = 0
        · exact .inl zero
        · exact .inr ⟨active.1.resolve_right zero, active.2⟩
      refine ⟨⟨who, by simpa only [Lifetime.State.Live, rel.dead] using live, held⟩,
        back_iff.mpr fun b lent => ?_⟩
      by_cases zero : t = 0
      · subst zero
        have held' : (g, b) ∈ m.life.permissionHolders := by
          rw [rel.holders]; exact mem_holders.mpr (rel.lends g b lent)
        have gone := List.all_eq_true.mp quiet.1 _ held'
        simp only [ne_eq, not_true_eq_false, false_or, decide_eq_true_eq, rel.terminal] at gone
        rcases gone with rfl | done
        · exact absurd (rel.spawned g 0 lent) rel.root
        · exact done
      · exact rel.custodyWhole g t held zero b lent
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
    rw [(step_parts stepped).2.2.1]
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
    · rw [(step_parts stepped).2.2.1] at h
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
    obtain ⟨_, guarded, buried, _⟩ := step_parts stepped
    intro member
    rcases List.mem_cons.mp member with rfl | member
    · simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at guarded
      exact guarded.2.1 gone
    · refine ih ?_ ran member
      rw [buried]
      cases f <;> simp [bury, gone]

/-- What a scan records, beside what it started with. -/
theorem scanned_created {s last : Scan} {facts : List Fact} {g : Nat}
    (ok : scan s facts = .ok last) :
    g ∈ last.created ↔ g ∈ s.created ∨ .create g ∈ facts ∨ ∃ t, .workerCreate t g ∈ facts := by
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
      all_goals grind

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
        ∀ t g, .access t g ∈ post →
          t = 0 ∨ .lend t g ∈ facts ∨ .move t g ∈ facts ∨ .workerCreate t g ∈ facts := by
  induction post with
  | nil =>
    intro d last m rel ok _ _
    cases ok
    exact ⟨m, rfl, rel, by simp⟩
  | cons f rest ih =>
    intro d last m rel ok inside lent
    obtain ⟨next, stepped, ran⟩ := run_cons_some ok
    obtain ⟨scanned, guarded, buried, _⟩ := step_parts stepped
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
    · simp only [Mon.guard, Bool.and_eq_true, decide_eq_true_eq] at guarded
      rcases guarded.2.2 with ⟨rfl, _⟩ | h
      · exact .inl rfl
      · rcases h.2.2 with own | lent'
        · have ne : t ≠ 0 := fun zero => rel.root (zero ▸ h.1)
          rcases rel.custodyOrigin g t own ne with mv | wc
          · exact .inr (.inr (.inl mv))
          · exact .inr (.inr (.inr wc))
        · exact .inr (.inl (rel.lends g t lent'))
    · exact shares t g member

private theorem backward {facts : List Fact} (post : List Fact) :
    ∀ {d : Mon} {m last : Machine} {s : Scan}, Rel facts d m → run m post = some last →
      scan d.scan post = .ok s → (∀ f ∈ post, f ∈ facts) →
      ∃ d', d.run post = some d' ∧ Rel facts d' last := by
  induction post with
  | nil =>
    intro d m last s rel ok _ _
    cases ok
    exact ⟨d, rfl, rel⟩
  | cons f rest ih =>
    intro d m last s rel ok scanned inside
    simp only [run] at ok
    cases taken : step m f with
    | none => simp [taken] at ok
    | some m' =>
      simp only [taken, Option.bind_some] at ok
      simp only [scan] at scanned
      split at scanned
      · cases scanned
      · rename_i s' one
        have stepped := monitor_follows rel one taken
        have rel' := rel_step rel (inside f (by simp)) stepped taken
        obtain ⟨d', ran, rel''⟩ := ih rel' ok scanned
          (fun f h => inside f (List.mem_cons_of_mem _ h))
        exact ⟨d', by simp [Mon.run, stepped, ran], rel''⟩

private theorem rel_start {facts : List Fact} {s : Scan} (scanned : scan {} facts = .ok s) :
    Rel facts {} { life := initial facts } := by
  constructor
  case singleInitial =>
    intro g a b ha hb
    exact scan_custody_is_single scanned ha hb
  all_goals simp [initial]

/-- **The prefix monitor decides what `decideFacts` decides**, for every fact
list, moved Buffers and worker-created Buffers included: it needs no look at
the facts still to come. -/
theorem monitored_iff_admitted {facts : List Fact} :
    monitored facts = true ↔ decideFacts facts = .admitted := by
  constructor
  · intro ok
    simp only [monitored] at ok
    split at ok
    · cases ok
    · rename_i d ran
      simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at ok
      have scanned := run_scans ran
      obtain ⟨m, checked, rel, shares⟩ := forward facts (rel_start scanned) ran
        (fun _ h => h) (fun _ _ h => .inr h)
      have allowed : authorized facts = true := by
        simp only [authorized, List.all_eq_true]
        intro f member
        cases f <;> simp only [decide_eq_true_eq]
        rcases shares _ _ member with h | h | h | h
        · exact .inl h
        · exact .inr (.inl (mem_holders.mpr h))
        · exact .inr (.inr (.inl h))
        · exact .inr (.inr (.inr h))
      have joined : allJoined m = true := by
        simp only [allJoined, List.all_eq_true, rel.parents, rel.terminal, List.mem_map,
          decide_eq_true_eq]
        rintro _ ⟨c, member, rfl⟩
        exact ok.1 c member
      have gone : allDestroyed facts m = true := by
        simp only [allDestroyed, List.all_eq_true, rel.dead, decide_eq_true_eq]
        rintro ⟨g, t⟩ member
        rcases mem_custody.mp member with ⟨_, h⟩ | h
        · exact ok.2 g ((scanned_created scanned).mpr (.inr (.inl h)))
        · exact ok.2 g ((scanned_created scanned).mpr (.inr (.inr ⟨t, h⟩)))
      have scanned' : scan {} facts = .ok d.scan := scanned
      simp [decideFacts, scanned', checked, allowed, joined, gone]
  · intro ok
    obtain ⟨⟨s, scanned⟩, _, m, checked, joined, gone⟩ := admitted_facts ok
    obtain ⟨d, ran, rel⟩ := backward facts (rel_start scanned) checked scanned (fun _ h => h)
    simp only [monitored, ran, Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq]
    constructor
    · intro c member
      have := List.all_eq_true.mp joined (c, 0)
        (by rw [rel.parents]; exact List.mem_map_of_mem member)
      simpa [rel.terminal] using this
    · intro g member
      rcases rel.created g member with made | ⟨t, made⟩
      · have := List.all_eq_true.mp gone (g, 0) (mem_custody.mpr (.inl ⟨rfl, made⟩))
        simpa [rel.dead] using this
      · have := List.all_eq_true.mp gone (g, t) (mem_custody.mpr (.inr made))
        simpa [rel.dead] using this

theorem admitted_generation_has_its_destroy {facts : List Fact} {g : Nat}
    (ok : decideFacts facts = .admitted) (made : .create g ∈ facts) :
    ∃ t, .destroy t g ∈ facts := by
  have closed := monitored_iff_admitted.mpr ok
  simp only [monitored] at closed
  split at closed
  · cases closed
  rename_i d ran
  simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at closed
  have gone := closed.2 g ((scanned_created (run_scans ran)).mpr (.inr (.inl made)))
  exact (run_dead_was_destroyed ran gone).resolve_left (by simp)

theorem admitted_worker_generation_has_its_destroy {facts : List Fact} {c g : Nat}
    (ok : decideFacts facts = .admitted) (made : .workerCreate c g ∈ facts) :
    ∃ t, .destroy t g ∈ facts := by
  have closed := monitored_iff_admitted.mpr ok
  simp only [monitored] at closed
  split at closed
  · cases closed
  rename_i d ran
  simp only [Mon.closed, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at closed
  have gone := closed.2 g ((scanned_created (run_scans ran)).mpr (.inr (.inr ⟨c, made⟩)))
  exact (run_dead_was_destroyed ran gone).resolve_left (by simp)

end QCore.LivenessMonitor
