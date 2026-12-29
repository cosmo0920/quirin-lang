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

import QCore.TaskMutexDiscipline

/-! # Every order of a disciplined path is admitted (card TASK-MUTEX-CONCURRENT-EMISSION-REACH)

`admits` models `check_task_mutex_share`: the custody kernel (`krun`), the
part of the scoped-task ledger that kernel leaves out (`ledgerStep`), the
mutex model (`QCore.Concurrency.MutexInvariant.run`) and the vector clocks of
`check_mutex_invariant_program` (`orderStep`), each run to an end with nothing
outstanding.

* `everyOrderOfADisciplinedPathIsAdmitted`: `disciplined path` implies that
  every interleaving is admitted, happens-before included, for a path of any
  size.
* `oneAdmittedOrderIsNotEnough`: the shorter claim, that one admitted order of
  a program with no nested section, no unguarded reach and every join before
  the release implies every order, is false. A child that locks a generation
  its creation did not declare is the counterexample.
* `eachPremiseIsNeeded`: a reach outside its guard, a release before the join
  and a guard of another generation each fail the discipline and have a
  refused order.

## Not proved here

This is a statement about event orders, not a refinement theorem about C. That
the Rust checkers are these models is bound by decision vectors, not proved.
What `QCore.TaskMutexInterleaving` lists stays outside too. -/

namespace QCore.TaskMutexAdmission

open QCore.Concurrency.MutexInvariant
open QCore.TaskMutexShare
open QCore.TaskMutexShareSource
open QCore.TaskMutexEmission
open QCore.TaskMutexInterleaving
open QCore.TaskMutexDiscipline

/-! ### 1. The checkers -/

/-- A checker's run over a trace: refused as soon as one event is. -/
def runWith {σ : Type} (step : σ → CEvent → Option σ) (s : σ) : List CEvent → Option σ
  | [] => some s
  | e :: rest => (step s e).bind (fun next => runWith step next rest)

/-! #### The scoped-task ledger -/

inductive TaskStatus where
  | active
  | completed
  | joined
  deriving DecidableEq, Repr

/-- The part of `ScopedTaskLedger` that `check_task_mutex_share` uses and the
custody kernel leaves out: identities, scopes, handles and completion, and the
rule that one creation declares a Buffer's share once. -/
structure Ledger where
  tasks : TaskId → Option TaskStatus := fun t => if t = 0 then some .active else none
  acquired : List ResourceId := []
  entered : List Nat := []
  /-- Open scopes, innermost first, each with its owner. -/
  opened : List (Nat × TaskId) := []
  /-- Handles not consumed: child, creator, scope. -/
  handles : List (TaskId × TaskId × Nat) := []

/-- The innermost open scope of a task. -/
def Ledger.innermost (l : Ledger) (t : TaskId) : Option (Nat × TaskId) :=
  l.opened.find? (fun p => p.2 == t)

def ledgerStep (l : Ledger) (e : CEvent) : Option Ledger :=
  if l.tasks (actor e) != some .active then none
  else match e with
    | .acquire b =>
        if l.acquired.contains b then none else some { l with acquired := b :: l.acquired }
    | .enterScope t sc =>
        if l.entered.contains sc then none
        else some { l with entered := sc :: l.entered, opened := (sc, t) :: l.opened }
    | .exitScope t sc =>
        if l.innermost t == some (sc, t) && l.handles.all (fun h => h.2.2 != sc) then
          some { l with opened := l.opened.erase (sc, t) }
        else none
    | .spawn p sc c shares =>
        if l.innermost p == some (sc, p) && (l.tasks c).isNone &&
            decide (shares.map Share.buffer).Nodup then
          some { l with tasks := assign l.tasks c (some .active), handles := (c, p, sc) :: l.handles }
        else none
    | .complete c =>
        if c != 0 && l.opened.all (fun p => p.2 != c) && l.handles.all (fun h => h.2.1 != c) then
          some { l with tasks := assign l.tasks c (some .completed) }
        else none
    | .join p c =>
        if l.handles.any (fun h => h.1 == c && h.2.1 == p && l.opened.contains (h.2.2, p)) &&
            l.tasks c == some .completed then
          some { l with tasks := assign l.tasks c (some .joined)
                        handles := l.handles.filter (fun h => h.1 != c) }
        else none
    | _ => some l

/-! #### Happens-before -/

abbrev Clock := TaskId → Nat

def tick (clock : TaskId → Clock) (t : TaskId) : TaskId → Clock :=
  assign clock t (assign (clock t) t (clock t t + 1))

def merge (a b : Clock) : Clock := fun t => max (a t) (b t)

/-- `RecordedAccess`. -/
structure Reach where
  task : TaskId
  buffer : ResourceId
  write : Bool
  clock : Clock

/-- The vector clocks of `check_mutex_invariant_program`. A clock's missing
entry is zero, as `happens_before` reads it. -/
structure Order where
  clock : TaskId → Clock := fun _ _ => 0
  /-- The clock the last release of each generation published. -/
  release : MutexId → Clock := fun _ _ => 0
  /-- Every task a clock can name. -/
  known : List TaskId := [0]
  guards : List (GuardId × MutexId) := []
  gens : List (MutexId × ResourceId) := []
  reaches : List Reach := []

/-- `happens_before`. -/
def Order.before (o : Order) (a b : Clock) : Bool := o.known.all (fun t => a t ≤ b t)

/-- One event of the race check and of the two quiescence checks: an access
must come after every conflicting access of another task, and a destruction
after every access to what it destroys. -/
def orderStep (o : Order) : CEvent → Option Order
  | .protect t m b _ =>
      some { o with clock := tick o.clock t, release := assign o.release m (fun _ => 0)
                    gens := (m, b) :: o.gens }
  | .spawn p _ c _ =>
      some { o with clock := assign (tick o.clock p) c (tick o.clock p p), known := c :: o.known }
  | .lock t m g =>
      some { o with clock := tick (assign o.clock t (merge (o.clock t) (o.release m))) t
                    guards := (g, m) :: o.guards }
  | .openInvariant t _ | .closeInvariant t _ _ | .closeUnwritten t _ =>
      some { o with clock := tick o.clock t }
  | .unlock t g =>
      match o.guards.find? (fun p => p.1 == g) with
      | some (_, m) =>
          some { o with clock := tick o.clock t, release := assign o.release m (tick o.clock t t)
                        guards := o.guards.filter (fun p => p.1 != g) }
      | none => none
  | .access t b a _ =>
      if o.reaches.all (fun p => p.task == t || p.buffer != b || (!p.write && a == .read) ||
          o.before p.clock (tick o.clock t t)) then
        some { o with clock := tick o.clock t
                      reaches := ⟨t, b, a == .write, tick o.clock t t⟩ :: o.reaches }
      else none
  | .join p c =>
      some { o with clock := tick (assign o.clock p (merge (o.clock p) (o.clock c))) p }
  | .unprotect t m =>
      if o.reaches.all (fun p => !o.gens.contains (m, p.buffer) || o.before p.clock (o.clock t)) then
        some { o with clock := tick o.clock t, gens := o.gens.filter (fun p => p.1 != m) }
      else none
  | .drop t b =>
      if o.reaches.all (fun p => p.buffer != b || o.before p.clock (o.clock t)) then
        some { o with clock := tick o.clock t }
      else none
  | _ => some o

/-! #### Together -/

/-- The buffers a trace allocates. -/
def acquired : CEvent → Option ResourceId
  | .acquire b => some b
  | _ => none

/-- `project_mutex_program`'s initial authority: the creator's, over every
Buffer the trace allocates. -/
def authority (buffers : List ResourceId) : State :=
  { holdings := buffers.map (fun b => ⟨.task 0, payload b, fullAccess⟩)
    custody := buffers.map (fun b => (b, 0)) }

/-- **`check_task_mutex_share`**, as the four models of its parts: the custody
kernel, the scoped-task ledger, the mutex model and the clocks. Each must
admit every event and end with nothing outstanding. -/
def admits (tr : List CEvent) : Bool :=
  (krun ⟨[], [], []⟩ tr).any
      (fun k => k.custody.isEmpty && k.generations.isEmpty && k.shares.isEmpty) &&
    (runWith ledgerStep {} tr).any (fun l => l.opened.isEmpty && l.handles.isEmpty) &&
    (run (authority (tr.filterMap acquired)) (projectTrace tr)).any
      (fun s => s.mutexes.isEmpty && s.guards.isEmpty &&
        s.parents.all (fun p => s.terminalTasks.contains p.1)) &&
    (runWith orderStep {} tr).isSome

/-! ### 2. Each checker admits each event -/

/-- The custody kernel's state is the creator's progress. -/
def custodyOf (w : World) : KState :=
  { custody := w.r.custody.map (fun b => (b, 0))
    generations := w.r.gens.map (fun n => (n.mutex, n.buffer))
    shares := w.r.shares }

/-- The generation a section's event names is one its task may lock. -/
theorem guarded_reach {env : List Gen} {sec s' : Option Sect} {t : TaskId} {b : ResourceId}
    {a : BufferAccess} {g : Option GuardId}
    (step : sectionStep env sec (.access t b a g) = some s') :
    ∃ s, sec = some s ∧ g = some s.guard ∧ (a = .read ∨ s.opened = true) ∧
      s' = some { s with wrote := s.wrote || a == .write } ∧
      ∃ n ∈ env, n.mutex = s.mutex ∧ n.buffer = b := by
  cases sec with
  | none => cases g <;> simp [sectionStep] at step
  | some s =>
    cases g with
    | none => simp [sectionStep] at step
    | some g =>
      simp only [sectionStep] at step
      split at step
      · rename_i ok
        simp only [Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq, List.any_eq_true] at ok
        simp only [Option.some.injEq] at step
        grind
      · cases step

theorem kernel_act {body : TaskId → List CEvent} {w w' : World} {e : CEvent}
    (inv : Inv body w) (act : Act body w e w') :
    kstep (custodyOf w) e = some (custodyOf w') := by
  cases act with
  | sect env rest left allowed known active step _ _ =>
    cases e with
    | access t b a g =>
      obtain ⟨s, _, _, _, _, n, mem, _, hb⟩ := guarded_reach step
      have : reachGate ((custodyOf w).custodian t b) ((custodyOf w).declared t b) ≠
          .undeclared := by
        have facts := known n mem
        have cust := (inv.gen n facts.1).1
        rw [hb] at facts cust
        rw [Ne, reachGate_undeclared_iff]
        rintro ⟨h1, h2⟩
        simp only [custodyOf, KState.custodian, KState.declared, decide_eq_false_iff_not,
          List.mem_map, List.any_eq_false, actor] at *
        grind
      simp only [kstep, beq_iff_eq, this, ite_false]
      rfl
    | _ => first
      | rfl
      | (simp [sectionStep] at step)
  | complete => rfl
  | creator rest left allowed zero calm step _ =>
    have share := inv.share
    have gen := inv.gen
    rcases creatorStep_cases step with ⟨b, rfl, h1, rfl⟩ | ⟨t, sc, rfl, h1, rfl⟩ |
      ⟨t, sc, tl, rfl, h1, h2, rfl⟩ | ⟨t, m, b, i, rfl, h1, h2, h3, rfl⟩ |
      ⟨p, sc, c, shares, tl, rfl, h1, h2, h3, h4, h5, h6, rfl⟩ | ⟨t, b, a, rfl, h1, h2, rfl⟩ |
      ⟨p, c, sc, rfl, h1, rfl⟩ | ⟨t, m, rfl, h1, h2, rfl⟩ | ⟨t, b, rfl, h1, h2, rfl⟩
    all_goals simp only [actor] at zero
    all_goals try subst zero
    · rfl
    · rfl
    · rfl
    · have : (custodyOf w).custodian 0 b = true ∧ (custodyOf w).live m = false := by
        simp only [custodyOf, KState.custodian, KState.live, decide_eq_true_eq, List.mem_map,
          List.any_eq_false]
        grind
      simp only [kstep, this]
      simp [custodyOf]
    · have : (custodyOf w).admitsShares 0 shares = true := by
        simp only [KState.admitsShares, List.all_eq_true, beq_iff_eq, shareGate_admit_iff]
        intro sh mem
        simp only [custodyOf, KState.custodian, KState.live, KState.protects, decide_eq_true_eq,
          List.mem_map, List.any_eq_true, beq_iff_eq]
        grind
      simp only [kstep, this]
      simp [custodyOf]
    · have : (custodyOf w).custodian 0 b = true := by
        simp only [custodyOf, KState.custodian, decide_eq_true_eq, List.mem_map]
        grind
      simp only [kstep, reachGate, this, ite_true]
      rfl
    · simp [kstep, custodyOf]
    · have : (custodyOf w).mutexShared m = false := by
        simp only [custodyOf, KState.mutexShared, List.any_eq_false]
        grind
      simp only [kstep, this, releaseGate]
      simp [custodyOf, List.filter_map, Function.comp_def]
    · have : (custodyOf w).custodian 0 b = true ∧ (custodyOf w).bufferShared b = false := by
        simp only [custodyOf, KState.custodian, KState.bufferShared, decide_eq_true_eq,
          List.mem_map, List.any_eq_false]
        grind
      simp only [kstep, this, releaseGate]
      simp [custodyOf, List.filter_map, Function.comp_def]

/-- What the ledger records of the world. -/
structure LedgerOf (w : World) (l : Ledger) : Prop where
  creator : l.tasks 0 = some .active
  unborn : ∀ c, c ≠ 0 → c ∉ w.r.spawned → l.tasks c = none
  running : ∀ c, w.isLive c → c ∉ w.y.completed → l.tasks c = some .active
  completed : ∀ c, w.isLive c → c ∈ w.y.completed → l.tasks c = some .completed
  acquired : l.acquired = w.r.acquired
  entered : l.entered = w.r.entered
  opened : l.opened = w.r.scopes.map (fun sc => (sc, 0))
  handles : l.handles = w.r.live.map (fun p => (p.1, 0, p.2))

theorem ledger_act {body : TaskId → List CEvent} {w w' : World} {e : CEvent} {l : Ledger}
    (inv : Inv body w) (act : Act body w e w') (rel : LedgerOf w l) :
    ∃ l', ledgerStep l e = some l' ∧ LedgerOf w' l' := by
  have live := inv.live
  cases act with
  | sect env rest left allowed known active step _ _ =>
    have now : l.tasks (actor e) = some .active := by
      rcases active with zero | ⟨lives, running⟩
      · rw [zero]; exact rel.creator
      · exact rel.running _ lives running
    have same : (w.y.advance e).completed = w.y.completed := by
      rcases sectionStep_cases step with ⟨t, m, g, rfl, _⟩ | ⟨_, _, _, _, _, _, same, _⟩ |
        ⟨t, s, rfl, _⟩
      · rfl
      · rw [same]
      · rfl
    refine ⟨l, ?_, ⟨rel.creator, rel.unborn, fun c lives running => rel.running c lives ?_,
      fun c lives done => rel.completed c lives ?_, rel.acquired, rel.entered, rel.opened,
      rel.handles⟩⟩
    · simp only [ledgerStep, now]
      cases e <;> first
        | rfl
        | (simp [sectionStep] at step)
    · simpa only [same] using running
    · simpa only [same] using done
  | @complete c left active calm =>
    have now := rel.running c active.1 active.2
    obtain ⟨⟨sc, mem⟩, running⟩ := active
    have facts := live c sc mem
    refine ⟨{ l with tasks := assign l.tasks c (some .completed) }, ?_, ?_⟩
    · have h1 : l.opened.all (fun p => p.2 != c) = true := by
        simp only [rel.opened, List.all_eq_true, List.mem_map]; grind
      have h2 : l.handles.all (fun h => h.2.1 != c) = true := by
        simp only [rel.handles, List.all_eq_true, List.mem_map]; grind
      simp [ledgerStep, actor, now, h1, h2, facts.1]
    · obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8⟩ := rel
      constructor <;> simp only [World.isLive, assign, Sync.advance] at * <;> grind
  | creator rest left allowed zero calm step _ =>
    have now := rel.creator
    simp only [ledgerStep, zero, now, bne_self_eq_false, Bool.false_eq_true, ite_false]
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8⟩ := rel
    rcases creatorStep_cases step with ⟨b, rfl, h1, rfl⟩ | ⟨t, sc, rfl, h1, rfl⟩ |
      ⟨t, sc, tl, rfl, h1, h2, rfl⟩ | ⟨t, m, b, i, rfl, h1, h2, h3, rfl⟩ |
      ⟨p, sc, c, shares, tl, rfl, h1, h2, h3, h4, h5, h6, rfl⟩ | ⟨t, b, a, rfl, h1, h2, rfl⟩ |
      ⟨p, c, sc, rfl, h1, rfl⟩ | ⟨t, m, rfl, h1, h2, rfl⟩ | ⟨t, b, rfl, h1, h2, rfl⟩
    all_goals simp only [actor] at zero
    all_goals try subst zero
    · refine ⟨_, by simp [r5, h1]; rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> grind
    · refine ⟨_, by simp [r6, h1]; rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> grind
    · have i1 : l.innermost 0 = some (sc, 0) := by simp [Ledger.innermost, r7, h1]
      have i2 : l.handles.all (fun h => h.2.2 != sc) = true := by
        simp only [r8, List.all_eq_true, List.mem_map]; grind
      refine ⟨_, by simp only [i1, i2, beq_self_eq_true, Bool.and_true, ite_true]; rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> first
        | grind
        | simp [r7, h1]
    · refine ⟨_, rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> grind
    · have i1 : l.innermost 0 = some (sc, 0) := by simp [Ledger.innermost, r7, h3]
      refine ⟨_, by
        simp only [i1, r2 c h1 h2, h4, Option.isNone_none, beq_self_eq_true, Bool.and_true,
          decide_true, ite_true]
        rfl, ?_⟩
      have done := inv.completed c
      constructor <;> simp only [World.isLive, Sync.advance, assign] at * <;> grind
    · refine ⟨_, rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> grind
    · have done : c ∈ w.y.completed := by simp_all [Sync.enabled]
      have i1 : l.handles.any (fun h => h.1 == c && h.2.1 == 0 && l.opened.contains (h.2.2, 0))
          = true := by
        simp only [r7, r8, List.any_eq_true, List.mem_map]
        refine ⟨(c, 0, sc), ⟨_, h1, rfl⟩, ?_⟩
        simp [(live c sc h1).2.2]
      refine ⟨_, by
        simp only [i1, r4 c ⟨sc, h1⟩ done, beq_self_eq_true, Bool.and_true, ite_true]
        rfl, ?_⟩
      have facts := live c sc h1
      constructor <;> simp only [World.isLive, Sync.advance, assign] at * <;> first
        | grind
        | simp [r8, List.filter_map, Function.comp_def]
    · refine ⟨_, rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> grind
    · refine ⟨_, rfl, ?_⟩
      constructor <;> simp only [World.isLive, Sync.advance] at * <;> grind

/-! #### The clocks -/

/-- `a` is at or before `b`. -/
def Le (a b : Clock) : Prop := ∀ t, a t ≤ b t

theorem Le.refl (a : Clock) : Le a a := fun _ => Nat.le_refl _

theorem Le.trans {a b c : Clock} (h : Le a b) (k : Le b c) : Le a c :=
  fun t => Nat.le_trans (h t) (k t)

theorem le_zero (a : Clock) : Le (fun _ => 0) a := fun _ => Nat.zero_le _

theorem le_tick (clock : TaskId → Clock) (t u : TaskId) : Le (clock u) (tick clock t u) := by
  intro v
  simp only [tick, assign]
  split
  · rename_i same
    subst same
    by_cases same : v = u
    · simp [assign, same]
    · simp [assign, same]
  · exact Nat.le_refl _

theorem le_merge_left (a b : Clock) : Le a (merge a b) := fun _ => Nat.le_max_left _ _

theorem le_merge_right (a b : Clock) : Le b (merge a b) := fun _ => Nat.le_max_right _ _

theorem before_of_le {o : Order} {a b : Clock} (h : Le a b) : o.before a b = true := by
  simp only [Order.before, List.all_eq_true, decide_eq_true_eq]
  exact fun t _ => h t

/-- Whether `t` may reach `b` at this point. -/
def mayReach (w : World) (t : TaskId) (b : ResourceId) : Prop :=
  (t = 0 ∧ b ∈ w.r.custody) ∨ ∃ m, (t, Share.mk b m) ∈ w.r.shares

/-- What the clocks record of the world. The last field is the reason no two
tasks race: whoever may reach a Buffer has either seen each earlier reach of
it, or will see it at the acquisition its own next reach needs. -/
structure OrderOf (w : World) (o : Order) : Prop where
  guards : ∀ t s, w.sec t = some s → (s.guard, s.mutex) ∈ o.guards
  sections : ∀ g m, (g, m) ∈ o.guards → ∃ t s, w.sec t = some s ∧ s.guard = g ∧ s.mutex = m
  gens : ∀ m b, (m, b) ∈ o.gens ↔ ∃ n ∈ w.r.gens, n.mutex = m ∧ n.buffer = b
  acquired : ∀ a ∈ o.reaches, a.buffer ∈ w.r.acquired
  owner : ∀ a ∈ o.reaches, a.task = 0 ∨ a.task ∈ w.r.spawned ∧
    (w.isLive a.task → ∃ m, (a.task, Share.mk a.buffer m) ∈ w.r.shares)
  own : ∀ a ∈ o.reaches, Le a.clock (o.clock a.task)
  joined : ∀ c ∈ w.r.spawned, ¬ w.isLive c → Le (o.clock c) (o.clock 0)
  holder : ∀ t s, w.sec t = some s → Le (o.release s.mutex) (o.clock t)
  reach : ∀ a ∈ o.reaches, ∀ t, mayReach w t a.buffer →
    Le a.clock (o.clock t) ∨ ∃ n ∈ w.r.gens, n.buffer = a.buffer ∧
      (Le a.clock (o.release n.mutex) ∨
        ∃ t' s, w.sec t' = some s ∧ s.mutex = n.mutex ∧ Le a.clock (o.clock t'))

/-- Every reach of a Buffer that is about to be released is behind the
creator: its task is the creator, or was joined. -/
theorem settled {w : World} {o : Order} (rel : OrderOf w o) {b : ResourceId}
    (unshared : ∀ c m, (c, Share.mk b m) ∉ w.r.shares) :
    ∀ a ∈ o.reaches, a.buffer = b → Le a.clock (o.clock 0) := by
  intro a mem same
  have own := rel.own a mem
  rcases rel.owner a mem with zero | ⟨born, shares⟩
  · rwa [zero] at own
  · by_cases lives : w.isLive a.task
    · obtain ⟨m, share⟩ := shares lives
      exact absurd (same ▸ share) (unshared _ m)
    · exact own.trans (rel.joined _ born lives)

/-- One event that adds no reach and moves no share: clocks only grow. -/
theorem order_grow {w w' : World} {o o' : Order} (rel : OrderOf w o)
    (r : w'.r = w.r) (sec : w'.sec = w.sec) (guards : o'.guards = o.guards)
    (gens : o'.gens = o.gens) (reaches : o'.reaches = o.reaches)
    (release : o'.release = o.release) (clock : ∀ t, Le (o.clock t) (o'.clock t))
    (joined : ∀ c ∈ w.r.spawned, ¬ w.isLive c → Le (o'.clock c) (o'.clock 0)) :
    OrderOf w' o' := by
  obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
  constructor <;> simp only [World.isLive, mayReach, r, sec, guards, gens, reaches, release]
    at *
  case guards => exact r1
  case sections => exact r2
  case gens => exact r3
  case acquired => exact r4
  case owner => exact r5
  case own => exact fun a mem => (r6 a mem).trans (clock _)
  case joined => exact joined
  case holder => exact fun t s at' => (r8 t s at').trans (clock _)
  case reach =>
    intro a mem t may
    rcases r9 a mem t may with le | ⟨n, gen, same, le | ⟨t', s, at', m, le⟩⟩
    · exact Or.inl (le.trans (clock _))
    · exact Or.inr ⟨n, gen, same, Or.inl le⟩
    · exact Or.inr ⟨n, gen, same, Or.inr ⟨t', s, at', m, le.trans (clock _)⟩⟩

/-- A task that was joined is not the one that acts. -/
theorem joined_grow {o : Order} {w : World} {t : TaskId} {clock : TaskId → Clock}
    (joined : ∀ c ∈ w.r.spawned, ¬ w.isLive c → Le (o.clock c) (o.clock 0))
    (active : t = 0 ∨ w.isLive t) (grow : ∀ u, Le (o.clock u) (clock u))
    (others : ∀ u, u ≠ t → clock u = o.clock u) (spawned : ∀ c ∈ w.r.spawned, c ≠ 0) :
    ∀ c ∈ w.r.spawned, ¬ w.isLive c → Le (clock c) (clock 0) := by
  intro c born dead
  have : c ≠ t := by
    rintro rfl
    exact active.elim (spawned c born) dead
  rw [others c this]
  exact (joined c born dead).trans (grow 0)

theorem tick_other (clock : TaskId → Clock) {t u : TaskId} (h : u ≠ t) :
    tick clock t u = clock u := by simp [tick, assign, h]

theorem spawned_nonzero {body : TaskId → List CEvent} {w : World} (inv : Inv body w) :
    ∀ c ∈ w.r.spawned, c ≠ 0 := by
  intro c born
  rcases inv.joined c born with ⟨sc, mem⟩ | done
  · exact (inv.live c sc mem).1
  · exact (inv.completed c done).1

theorem order_sect {body : TaskId → List CEvent} {w : World} (inv : Inv body w)
    {e : CEvent} {s' : Option Sect} {env : List Gen} {o : Order} (rest : List CEvent)
    (known : ∀ n ∈ env, n ∈ w.r.gens ∧
      (actor e = 0 ∨ (actor e, Share.mk n.buffer n.mutex) ∈ w.r.shares))
    (active : actor e = 0 ∨ w.isLive (actor e) ∧ actor e ∉ w.y.completed)
    (allowed : w.y.enabled e = true)
    (step : sectionStep env (w.sec (actor e)) e = some s') (rel : OrderOf w o) :
    ∃ o', orderStep o e = some o' ∧ OrderOf { w with
        sec := assign w.sec (actor e) s'
        y := w.y.advance e
        minted := (lockGuard e).toList ++ w.minted
        rem := assign w.rem (actor e) rest } o' := by
  have born := spawned_nonzero inv
  have active' : actor e = 0 ∨ w.isLive (actor e) := active.imp id And.left
  have ticks := joined_grow rel.joined active' (le_tick o.clock _)
    (fun u h => tick_other o.clock h) born
  -- An event inside a section that keeps the section's identity.
  have stays : ∀ {s s2 : Sect}, w.sec (actor e) = some s → s' = some s2 →
      s2.guard = s.guard → s2.mutex = s.mutex → OrderOf { w with
        sec := assign w.sec (actor e) s'
        y := w.y.advance e
        minted := (lockGuard e).toList ++ w.minted
        rem := assign w.rem (actor e) rest } { o with clock := tick o.clock (actor e) } := by
    intro s s2 was now hg hm
    have grown := order_grow (w' := w) (o' := { o with clock := tick o.clock (actor e) }) rel
      rfl rfl rfl rfl rfl rfl (le_tick o.clock _) ticks
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := grown
    subst now
    generalize actor e = a at *
    constructor <;> simp only [World.isLive, mayReach, assign] at *
    case guards => grind
    case sections =>
      intro g m mem
      obtain ⟨t, x, at', h1, h2⟩ := r2 g m mem
      by_cases same : t = a
      · exact ⟨a, s2, by simp, by grind, by grind⟩
      · exact ⟨t, x, by simp [same, at'], h1, h2⟩
    case gens => exact r3
    case acquired => exact r4
    case owner => exact r5
    case own => exact r6
    case joined => exact r7
    case holder =>
      intro t x at'
      by_cases same : t = a
      · subst same
        simp only [ite_true, Option.some.injEq] at at'
        subst at'
        rw [hm]
        exact r8 t s was
      · simp only [same, ite_false] at at'
        exact r8 t x at'
    case reach =>
      intro x mem t may
      rcases r9 x mem t may with le | ⟨n, gen, same, le | ⟨t', s3, at', m, le⟩⟩
      · exact Or.inl le
      · exact Or.inr ⟨n, gen, same, Or.inl le⟩
      · refine Or.inr ⟨n, gen, same, Or.inr ?_⟩
        by_cases here : t' = a
        · exact ⟨a, s2, by simp, by grind, here ▸ le⟩
        · exact ⟨t', s3, by simp [here, at'], m, le⟩
  cases e with
  | lock t m g =>
    simp only [actor] at *
    obtain ⟨was, now, n, mem, hn⟩ : w.sec t = none ∧ s' = some ⟨g, m, false, false⟩ ∧
        ∃ n ∈ env, n.mutex = m := by
      rcases sectionStep_cases step with ⟨t, m, g, h, h1, h2, h3⟩ | ⟨_, _, _, _, _, _, _, h⟩ |
        ⟨t, s, h, _⟩
      · cases h; exact ⟨h1, h2, h3⟩
      · cases h
      · cases h
    subst now
    refine ⟨_, rfl, ?_⟩
    have grow : ∀ u, Le (o.clock u)
        (tick (assign o.clock t (merge (o.clock t) (o.release m))) t u) := by
      intro u
      refine Le.trans ?_ (le_tick _ _ _)
      by_cases h : u = t
      · subst h; simp only [assign, ite_true]; exact le_merge_left _ _
      · simp only [assign, h, ite_false]; exact Le.refl _
    have joined := joined_grow rel.joined active' grow
      (fun u h => by rw [tick_other _ h]; simp [assign, h]) born
    have seen : Le (o.release m)
        (tick (assign o.clock t (merge (o.clock t) (o.release m))) t t) := by
      refine Le.trans ?_ (le_tick _ _ _)
      simp only [assign, ite_true]
      exact le_merge_right _ _
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
    generalize tick (assign o.clock t (merge (o.clock t) (o.release m))) t = clock at *
    constructor <;> simp only [World.isLive, mayReach, assign] at *
    case guards => grind
    case sections =>
      intro g' m' mem
      rcases List.mem_cons.mp mem with h | mem
      · cases h; exact ⟨t, _, by simp; rfl, rfl, rfl⟩
      · obtain ⟨t', x, at', h1, h2⟩ := r2 g' m' mem
        exact ⟨t', x, by grind, h1, h2⟩
    case gens => exact r3
    case acquired => exact r4
    case owner => exact r5
    case own => exact fun a mem => (r6 a mem).trans (grow _)
    case joined => exact joined
    case holder =>
      intro t' x at'
      by_cases same : t' = t
      · subst same
        simp only [ite_true, Option.some.injEq] at at'
        subst at'
        exact seen
      · simp only [same, ite_false] at at'
        exact (r8 t' x at').trans (grow _)
    case reach =>
      intro a mem u may
      rcases r9 a mem u may with le | ⟨n, gen, same, le | ⟨t', s3, at', m, le⟩⟩
      · exact Or.inl (le.trans (grow _))
      · exact Or.inr ⟨n, gen, same, Or.inl le⟩
      · exact Or.inr ⟨n, gen, same, Or.inr ⟨t', s3, by grind, m, le.trans (grow _)⟩⟩
  | unlock t g =>
    simp only [actor] at *
    obtain ⟨s, was, rfl, now⟩ : ∃ s, w.sec t = some s ∧ g = s.guard ∧ s' = none := by
      rcases sectionStep_cases step with ⟨t, m, g, h, _⟩ | ⟨s, s2, h1, h2, _, _, h, _⟩ |
        ⟨t, s, h, h1, _, h2⟩
      · cases h
      · have := h ⟨[(0, g)], [], []⟩
        simp [Sync.advance] at this
      · cases h; exact ⟨s, h1, rfl, h2⟩
    subst now
    have found : o.guards.find? (fun p => p.1 == s.guard) = some (s.guard, s.mutex) := by
      cases h : o.guards.find? (fun p => p.1 == s.guard) with
      | none =>
        have := List.find?_eq_none.mp h _ (rel.guards t s was)
        simp at this
      | some p =>
        obtain ⟨g', m'⟩ := p
        have eq : g' = s.guard := by simpa using List.find?_some h
        obtain ⟨t', x, at', h1, h2⟩ := rel.sections g' m' (List.mem_of_find?_eq_some h)
        have := inv.secUnique t s t' x was at' (Or.inr (by rw [h1, eq]))
        subst this
        rw [was] at at'
        cases at'
        rw [eq, h2]
    refine ⟨_, by simp only [orderStep, found]; rfl, ?_⟩
    have grow := le_tick o.clock t
    have unique := inv.secUnique
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
    have seen := (r8 t s was).trans (grow t)
    generalize tick o.clock t = clock at *
    constructor <;> simp only [World.isLive, mayReach, assign] at *
    case guards =>
      intro t' x at'
      simp only [List.mem_filter, bne_iff_ne]
      grind
    case sections =>
      intro g' m' mem
      simp only [List.mem_filter, bne_iff_ne] at mem
      obtain ⟨t', x, at', h1, h2⟩ := r2 g' m' mem.1
      exact ⟨t', x, by grind, h1, h2⟩
    case gens => exact r3
    case acquired => exact r4
    case owner => exact r5
    case own => exact fun a mem => (r6 a mem).trans (grow _)
    case joined => exact ticks
    case holder =>
      intro t' x at'
      have other : t' ≠ t := by grind
      simp only [other, ite_false] at at'
      have : x.mutex ≠ s.mutex := fun h => other (unique t' x t s at' was (Or.inl h))
      simp only [this, ite_false]
      exact (r8 t' x at').trans (grow _)
    case reach =>
      intro a mem u may
      rcases r9 a mem u may with le | ⟨n, gen, same, le | ⟨t', s3, at', m, le⟩⟩
      · exact Or.inl (le.trans (grow _))
      · refine Or.inr ⟨n, gen, same, Or.inl ?_⟩
        by_cases h : n.mutex = s.mutex
        · simp only [h, ite_true]; rw [h] at le; exact le.trans seen
        · simp only [h, ite_false]; exact le
      · refine Or.inr ⟨n, gen, same, ?_⟩
        by_cases here : t' = t
        · subst here
          rw [was] at at'
          cases at'
          exact Or.inl (by simp only [m, ite_true]; exact le.trans (grow _))
        · exact Or.inr ⟨t', s3, by simp [here, at'], m, le.trans (grow _)⟩
  | access t b a g =>
    obtain ⟨s, was, _, _, now, n, mem, hm, hb⟩ := guarded_reach step
    have facts := known n mem
    simp only [actor] at *
    -- Every earlier reach of the Buffer is behind this one.
    have behind : ∀ p ∈ o.reaches, p.buffer = b → Le p.clock (tick o.clock t t) := by
      intro p hp same
      have may : mayReach w t p.buffer := by
        rw [same, ← hb]
        rcases facts.2 with zero | share
        · exact Or.inl ⟨zero, (inv.gen n facts.1).1⟩
        · exact Or.inr ⟨_, share⟩
      refine Le.trans ?_ (le_tick o.clock t t)
      rcases rel.reach p hp t may with le | ⟨n', gen, hn, le⟩
      · exact le
      · have : n' = n := inv.genUnique n' gen n facts.1 (Or.inr (by rw [hn, same, hb]))
        subst this
        rcases le with le | ⟨t', x, at', hx, le⟩
        · exact le.trans (hm ▸ rel.holder t s was)
        · have := inv.secUnique t' x t s at' was (Or.inl (by rw [hx, hm]))
          exact this ▸ le
    have ok : o.reaches.all (fun p => p.task == t || p.buffer != b ||
        (!p.write && a == .read) || o.before p.clock (tick o.clock t t)) = true := by
      simp only [List.all_eq_true]
      intro p hp
      by_cases same : p.buffer = b
      · simp [before_of_le (behind p hp same)]
      · simp [same]
    refine ⟨_, by simp only [orderStep, ok, ite_true]; rfl, ?_⟩
    have old := stays was now rfl rfl
    subst now
    have now' : assign w.sec t (some { s with wrote := s.wrote || a == .write }) t =
      some { s with wrote := s.wrote || a == .write } := by simp [assign]
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := old
    refine ⟨r1, r2, r3, ?_, ?_, ?_, r7, r8, ?_⟩
    · intro p hp
      rcases List.mem_cons.mp hp with rfl | hp
      · exact inv.custody _ (hb ▸ (inv.gen n facts.1).1)
      · exact r4 p hp
    · intro p hp
      rcases List.mem_cons.mp hp with rfl | hp
      · rcases facts.2 with zero | share
        · exact Or.inl zero
        · have lives := (inv.share _ _ share).1
          obtain ⟨sc, live⟩ := lives
          exact Or.inr ⟨(inv.live _ _ live).2.1, fun _ => ⟨n.mutex, hb ▸ share⟩⟩
      · exact r5 p hp
    · intro p hp
      rcases List.mem_cons.mp hp with rfl | hp
      · exact Le.refl _
      · exact r6 p hp
    · intro p hp u may
      rcases List.mem_cons.mp hp with rfl | hp
      · exact Or.inr ⟨n, facts.1, hb, Or.inr ⟨t, _, now', hm.symm, Le.refl _⟩⟩
      · exact r9 p hp u may
  | openInvariant t g | closeInvariant t g i | closeUnwritten t g =>
    rcases sectionStep_cases step with ⟨t, m, g, h, _⟩ | ⟨s, s2, h1, h2, hg, hm, _, _⟩ |
      ⟨t, s, h, _⟩
    · cases h
    · exact ⟨_, rfl, stays h1 h2 hg hm⟩
    · cases h
  | _ => simp [sectionStep] at step

theorem order_act {body : TaskId → List CEvent} {w w' : World} {e : CEvent} {o : Order}
    (inv : Inv body w) (act : Act body w e w') (rel : OrderOf w o) :
    ∃ o', orderStep o e = some o' ∧ OrderOf w' o' := by
  have born := spawned_nonzero inv
  cases act with
  | sect env rest left allowed known active step _ _ =>
    exact order_sect inv rest known active allowed step rel
  | complete left active calm =>
    exact ⟨o, rfl, order_grow rel rfl rfl rfl rfl rfl rfl (fun _ => Le.refl _) rel.joined⟩
  | creator rest left allowed zero calm step _ =>
    have grow := le_tick o.clock 0
    have ticks := joined_grow rel.joined (Or.inl rfl) grow
      (fun u h => tick_other o.clock h) born
    have share := inv.share
    have custody := inv.custody
    have gen := inv.gen
    rcases creatorStep_cases step with ⟨b, rfl, h1, rfl⟩ | ⟨t, sc, rfl, h1, rfl⟩ |
      ⟨t, sc, tl, rfl, h1, h2, rfl⟩ | ⟨t, m, b, i, rfl, h1, h2, h3, rfl⟩ |
      ⟨p, sc, c, shares, tl, rfl, h1, h2, h3, h4, h5, h6, rfl⟩ | ⟨t, b, a, rfl, h1, h2, rfl⟩ |
      ⟨p, c, sc, rfl, h1, rfl⟩ | ⟨t, m, rfl, h1, h2, rfl⟩ | ⟨t, b, rfl, h1, h2, rfl⟩
    all_goals simp only [actor] at zero
    all_goals try subst zero
    · -- acquire
      refine ⟨o, rfl, ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
      refine ⟨r1, r2, r3, fun a mem => List.mem_cons_of_mem _ (r4 a mem), r5, r6, r7, r8, ?_⟩
      intro a mem t may
      refine r9 a mem t ?_
      have := r4 a mem
      simp only [mayReach] at may ⊢
      grind
    · exact ⟨o, rfl, ⟨rel.1, rel.2, rel.3, rel.4, rel.5, rel.6, rel.7, rel.8, rel.9⟩⟩
    · exact ⟨o, rfl, ⟨rel.1, rel.2, rel.3, rel.4, rel.5, rel.6, rel.7, rel.8, rel.9⟩⟩
    · -- protect
      refine ⟨_, rfl, ?_⟩
      have quiet := settled rel (b := b) (by
        intro c m' mem
        obtain ⟨_, n, gen, _, hb⟩ := share _ _ mem
        exact h3 n gen hb)
      have secGen := inv.secGen
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
      generalize tick o.clock 0 = clock at *
      constructor <;> simp only [World.isLive, mayReach, assign] at *
      case guards => exact r1
      case sections => exact r2
      case gens =>
        intro m' b'
        have := r3 m' b'
        simp only [List.mem_cons, Prod.mk.injEq, this]
        constructor
        · rintro (⟨rfl, rfl⟩ | ⟨n, hn, h⟩)
          · exact ⟨_, Or.inl rfl, rfl, rfl⟩
          · exact ⟨n, Or.inr hn, h⟩
        · rintro ⟨n, rfl | hn, h⟩
          · exact Or.inl ⟨h.1.symm, h.2.symm⟩
          · exact Or.inr ⟨n, hn, h⟩
      case acquired => exact r4
      case owner => exact r5
      case own => exact fun a mem => (r6 a mem).trans (grow _)
      case joined => exact ticks
      case holder =>
        intro t s at'
        obtain ⟨n, hn, hm, _⟩ := secGen t s at'
        have : s.mutex ≠ m := by rintro rfl; exact h2 (hm ▸ (gen n hn).2)
        simp only [this, ite_false]
        exact (r8 t s at').trans (grow _)
      case reach =>
        intro a mem t may
        rcases r9 a mem t may with le | ⟨n, hn, same, le | ⟨t', s, at', hm, le⟩⟩
        · exact Or.inl (le.trans (grow _))
        · refine Or.inr ⟨n, List.mem_cons_of_mem _ hn, same, Or.inl ?_⟩
          have : n.mutex ≠ m := by rintro rfl; exact h2 (gen n hn).2
          simpa only [this, ite_false] using le
        · exact Or.inr ⟨n, List.mem_cons_of_mem _ hn, same,
            Or.inr ⟨t', s, at', hm, le.trans (grow _)⟩⟩
    · -- spawn
      refine ⟨_, rfl, ?_⟩
      have unborn := (inv.unborn c h1 h2).2
      have live := inv.live
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
      have grow' : ∀ t, t ≠ c → Le (o.clock t)
          (assign (tick o.clock 0) c (tick o.clock 0 0) t) := by
        intro t h; simp only [assign, h, ite_false]; exact grow t
      have child : assign (tick o.clock 0) c (tick o.clock 0 0) c = tick o.clock 0 0 := by
        simp [assign]
      have root : assign (tick o.clock 0) c (tick o.clock 0 0) 0 = tick o.clock 0 0 := by
        simp [assign, Ne.symm h1]
      have others : ∀ t, t ≠ c → assign (tick o.clock 0) c (tick o.clock 0 0) t =
          tick o.clock 0 t := by intro t h; simp [assign, h]
      generalize assign (tick o.clock 0) c (tick o.clock 0 0) = clock at *
      generalize tick o.clock 0 = ticked at *
      have was : ∀ a ∈ o.reaches, ∀ t, mayReach w t a.buffer → t ≠ c →
          Le a.clock (clock t) ∨ ∃ n ∈ w.r.gens, n.buffer = a.buffer ∧
            (Le a.clock (o.release n.mutex) ∨
              ∃ t' s, w.sec t' = some s ∧ s.mutex = n.mutex ∧ Le a.clock (clock t')) := by
        intro a mem t may other
        rcases r9 a mem t may with le | ⟨n, hn, same, le | ⟨t', s, at', hm, le⟩⟩
        · exact Or.inl (le.trans (grow' _ other))
        · exact Or.inr ⟨n, hn, same, Or.inl le⟩
        · have : t' ≠ c := by rintro rfl; rw [unborn] at at'; cases at'
          exact Or.inr ⟨n, hn, same, Or.inr ⟨t', s, at', hm, le.trans (grow' _ this)⟩⟩
      constructor <;> dsimp only
      case guards => exact r1
      case sections => exact r2
      case gens => exact r3
      case acquired => exact r4
      case owner =>
        intro a mem
        rcases r5 a mem with zero | ⟨was', shared⟩
        · exact Or.inl zero
        · refine Or.inr ⟨List.mem_cons_of_mem _ was', ?_⟩
          rintro ⟨sc', lives⟩
          rcases List.mem_cons.mp lives with h | lives
          · cases h; exact absurd was' h2
          · obtain ⟨m, mem'⟩ := shared ⟨sc', lives⟩
            exact ⟨m, List.mem_append_right _ mem'⟩
      case own =>
        intro a mem
        have : a.task ≠ c := by rcases r5 a mem with h | h <;> grind
        exact (r6 a mem).trans (grow' _ this)
      case joined =>
        intro c' mem dead
        simp only [World.isLive] at *
        have : c' ≠ c := by rintro rfl; exact dead ⟨sc, List.mem_cons_self⟩
        rw [others c' this, root]
        exact ticks c' (by grind) (by grind)
      case holder =>
        intro t s at'
        have : t ≠ c := by rintro rfl; rw [unborn] at at'; cases at'
        exact (r8 t s at').trans (grow' _ this)
      case reach =>
        intro a mem t may
        by_cases other : t = c
        · subst other
          have zero : mayReach w 0 a.buffer := by
            simp only [mayReach] at may ⊢
            grind
          have := was a mem 0 zero (Ne.symm h1)
          rwa [child, ← root]
        · refine was a mem t ?_ other
          simp only [mayReach] at may ⊢
          grind
    · -- an unguarded reach
      have unshared : ∀ c m, (c, Share.mk b m) ∉ w.r.shares := by
        intro c m' mem
        obtain ⟨_, n, gen, _, hb⟩ := share _ _ mem
        exact h2 n gen hb
      have quiet := settled rel unshared
      have ok : o.reaches.all (fun p => p.task == 0 || p.buffer != b ||
          (!p.write && a == .read) || o.before p.clock (tick o.clock 0 0)) = true := by
        simp only [List.all_eq_true]
        intro p hp
        by_cases same : p.buffer = b
        · simp [before_of_le ((quiet p hp same).trans (grow 0))]
        · simp [same]
      refine ⟨_, by simp only [orderStep, ok, ite_true]; rfl, ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := order_grow (w' := w)
        (o' := { o with clock := tick o.clock 0 }) rel rfl rfl rfl rfl rfl rfl grow ticks
      refine ⟨r1, r2, r3, ?_, ?_, ?_, r7, r8, ?_⟩
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · exact custody b h1
        · exact r4 p hp
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · exact Or.inl rfl
        · exact r5 p hp
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · exact Le.refl _
        · exact r6 p hp
      · intro p hp t may
        rcases List.mem_cons.mp hp with rfl | hp
        · rcases may with ⟨rfl, _⟩ | ⟨m, mem⟩
          · exact Or.inl (Le.refl _)
          · exact absurd mem (unshared t m)
        · exact r9 p hp t may
    · -- join
      refine ⟨_, rfl, ?_⟩
      have facts := inv.live c sc h1
      have grow' : ∀ u, Le (o.clock u)
          (tick (assign o.clock 0 (merge (o.clock 0) (o.clock c))) 0 u) := by
        intro u
        refine Le.trans ?_ (le_tick _ _ _)
        by_cases h : u = 0
        · subst h; simp only [assign, ite_true]; exact le_merge_left _ _
        · simp only [assign, h, ite_false]; exact Le.refl _
      have others : ∀ u, u ≠ 0 →
          tick (assign o.clock 0 (merge (o.clock 0) (o.clock c))) 0 u = o.clock u := by
        intro u h; rw [tick_other _ h]; simp [assign, h]
      have seen : Le (o.clock c)
          (tick (assign o.clock 0 (merge (o.clock 0) (o.clock c))) 0 0) := by
        refine Le.trans ?_ (le_tick _ _ _)
        simp only [assign, ite_true]
        exact le_merge_right _ _
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
      generalize tick (assign o.clock 0 (merge (o.clock 0) (o.clock c))) 0 = clock at *
      constructor <;> dsimp only
      case guards => exact r1
      case sections => exact r2
      case gens => exact r3
      case acquired => exact r4
      case owner =>
        intro a mem
        rcases r5 a mem with zero | ⟨was', shared⟩
        · exact Or.inl zero
        · refine Or.inr ⟨was', ?_⟩
          rintro ⟨sc', lives⟩
          obtain ⟨lives, other⟩ := List.mem_filter.mp lives
          obtain ⟨m, mem'⟩ := shared ⟨sc', lives⟩
          exact ⟨m, List.mem_filter.mpr ⟨mem', other⟩⟩
      case own => exact fun a mem => (r6 a mem).trans (grow' _)
      case joined =>
        intro c' mem dead
        rw [others c' (born c' mem)]
        by_cases same : c' = c
        · rw [same]; exact seen
        · refine (r7 c' mem ?_).trans (grow' 0)
          simp only [World.isLive] at *
          grind
      case holder => exact fun t s at' => (r8 t s at').trans (grow' _)
      case reach =>
        intro a mem t may
        have may' : mayReach w t a.buffer := by
          simp only [mayReach] at may ⊢
          grind
        rcases r9 a mem t may' with le | ⟨n, hn, same, le | ⟨t', s, at', hm, le⟩⟩
        · exact Or.inl (le.trans (grow' _))
        · exact Or.inr ⟨n, hn, same, Or.inl le⟩
        · exact Or.inr ⟨n, hn, same, Or.inr ⟨t', s, at', hm, le.trans (grow' _)⟩⟩
    · -- unprotect
      obtain ⟨n0, hn0, rfl⟩ := h1
      have quiet := settled rel (b := n0.buffer) (by
        intro c m' mem
        obtain ⟨_, n, gen, hm, hb⟩ := share _ _ mem
        have := inv.genUnique n gen n0 hn0 (Or.inr hb)
        subst this
        exact h2 c _ mem hm.symm)
      have ok : o.reaches.all (fun p => !o.gens.contains (n0.mutex, p.buffer) ||
          o.before p.clock (o.clock 0)) = true := by
        simp only [List.all_eq_true]
        intro p hp
        by_cases there : (n0.mutex, p.buffer) ∈ o.gens
        · obtain ⟨n, hn, hm, hb⟩ := (rel.gens _ _).mp there
          have := inv.genUnique n hn n0 hn0 (Or.inl hm)
          subst this
          simp [before_of_le (quiet p hp hb.symm)]
        · simp [there]
      refine ⟨_, by simp only [orderStep, ok, ite_true]; rfl, ?_⟩
      have unique := inv.genUnique
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := rel
      generalize tick o.clock 0 = clock at *
      constructor <;> dsimp only
      case guards => exact r1
      case sections => exact r2
      case gens =>
        intro m b
        have := r3 m b
        simp only [List.mem_filter, bne_iff_ne]
        grind
      case acquired => exact r4
      case owner => exact r5
      case own => exact fun a mem => (r6 a mem).trans (grow _)
      case joined => exact ticks
      case holder => exact fun t s at' => (r8 t s at').trans (grow _)
      case reach =>
        intro a mem t may
        by_cases here : a.buffer = n0.buffer
        · rcases may with ⟨rfl, _⟩ | ⟨m, mem'⟩
          · exact Or.inl ((quiet a mem here).trans (grow 0))
          · obtain ⟨_, n, gen, hm, hb⟩ := share _ _ mem'
            have := unique n gen n0 hn0 (Or.inr (hb.trans here))
            subst this
            exact absurd hm.symm (h2 _ _ mem')
        · have keep : ∀ n ∈ w.r.gens, n.buffer = a.buffer →
              n ∈ w.r.gens.filter (fun n => n.mutex != n0.mutex) := by
            intro n hn hb
            simp only [List.mem_filter, bne_iff_ne]
            refine ⟨hn, fun same => here ?_⟩
            rw [← hb, unique n hn n0 hn0 (Or.inl same)]
          rcases r9 a mem t may with le | ⟨n, hn, same, le | ⟨t', s, at', hm, le⟩⟩
          · exact Or.inl (le.trans (grow _))
          · exact Or.inr ⟨n, keep n hn same, same, Or.inl le⟩
          · exact Or.inr ⟨n, keep n hn same, same, Or.inr ⟨t', s, at', hm, le.trans (grow _)⟩⟩
    · -- drop
      have quiet := settled rel (b := b) (by
        intro c m' mem
        obtain ⟨_, n, gen, _, hb⟩ := share _ _ mem
        exact h2 n gen hb)
      have ok : o.reaches.all (fun p => p.buffer != b || o.before p.clock (o.clock 0)) = true := by
        simp only [List.all_eq_true]
        intro p hp
        by_cases same : p.buffer = b
        · simp [before_of_le (quiet p hp same)]
        · simp [same]
      refine ⟨_, by simp only [orderStep, ok, ite_true]; rfl, ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9⟩ := order_grow (w' := w)
        (o' := { o with clock := tick o.clock 0 }) rel rfl rfl rfl rfl rfl rfl grow ticks
      refine ⟨r1, r2, r3, r4, r5, r6, r7, r8, ?_⟩
      intro a mem t may
      refine r9 a mem t ?_
      simp only [mayReach] at may ⊢
      grind

/-! #### The mutex model -/

/-- The mutex model's record of a task's section, with the writes it lists. -/
def record (t : TaskId) (s : Sect) (written : List Footprint) : GuardRecord :=
  { id := s.guard, mutex := s.mutex, holder := t
    phase := if s.opened then .opened else .closed
    borrows := [], facts := [], written := written }

/-- `g` records the section: it lists a write exactly when the section wrote. -/
def Records (t : TaskId) (s : Sect) (g : GuardRecord) : Prop :=
  ∃ written, g = record t s written ∧ written.isEmpty = !s.wrote

/-- The guards are one record of each task's section, and nothing else. -/
structure Sections (sec : TaskId → Option Sect) (guards : List GuardRecord) : Prop where
  sound : ∀ g ∈ guards, ∃ t y, sec t = some y ∧ Records t y g
  complete : ∀ t y, sec t = some y → ∃ g ∈ guards, Records t y g

/-- Who holds the authority over a Buffer: its generation, or the creator. -/
def keeper (gens : List Gen) (b : ResourceId) : Custodian :=
  match gens.find? (fun n => n.buffer == b) with
  | some n => .mutex n.mutex
  | none => .task 0

/-- What the mutex model records of the world. `buffers` are the path's. -/
structure MutexOf (buffers : List ResourceId) (w : World) (s : State) : Prop where
  active : ∀ t, s.act t = true ↔ t = 0 ∨ w.isLive t
  seen : ∀ t, t ∈ s.activeTasks ∨ t ∈ s.terminalTasks → t = 0 ∨ t ∈ w.r.spawned
  parents : ∀ c, w.isLive c → (c, 0) ∈ s.parents
  children : ∀ p ∈ s.parents, w.isLive p.1 ∨ p.1 ∈ s.terminalTasks
  records : ∀ x ∈ s.mutexes, ∃ n ∈ w.r.gens, x.id = n.mutex ∧ x.protects = [payload n.buffer] ∧
    x.invariant = n.invariant ∧ x.creator = 0 ∧ x.waiters = [] ∧
    (x.holder = none ∨ ∃ t y, w.sec t = some y ∧ y.mutex = x.id ∧ x.holder = some y.guard)
  covers : ∀ n ∈ w.r.gens, ∃ x ∈ s.mutexes, x.id = n.mutex
  minted : ∀ m ∈ s.mintedMutexes, m ∈ w.r.minted
  destroyed : ∀ m ∈ s.destroyedMutexes, m ∈ w.r.minted ∧ ∀ n ∈ w.r.gens, n.mutex ≠ m
  guards : Sections w.sec s.guards
  mintedGuards : ∀ g ∈ s.mintedGuards, g ∈ w.minted
  holdings : s.holdings = buffers.map (fun b => ⟨keeper w.r.gens b, payload b, fullAccess⟩)
  covered : ∀ b, b ∈ w.r.acquired ∨ .acquire b ∈ w.rem 0 → b ∈ buffers
  custody : ∀ b ∈ buffers, b ∉ s.destroyedResources → (b, 0) ∈ s.custody
  dead : ∀ b ∈ s.destroyedResources, b ∈ w.r.acquired ∧ b ∉ w.r.custody

theorem payload_overlaps (a b : ResourceId) :
    (payload a).overlaps (payload b) = (a == b) := by
  simp [payload, payloadExtent, Footprint.overlaps]

theorem payload_contains (a b : ResourceId) :
    (payload a).contains (payload b) = (a == b) := by
  simp [payload, payloadExtent, Footprint.contains]

theorem payload_inj {a b : ResourceId} (h : payload a = payload b) : a = b := by
  simpa [payload] using h

section Lookup

variable {body : TaskId → List CEvent} {w : World} {buffers : List ResourceId} {s : State}

/-- The record of a live generation. -/
theorem mutex_of (inv : Inv body w) (rel : MutexOf buffers w s) {n : Gen}
    (mem : n ∈ w.r.gens) :
    ∃ x, s.mutexOf n.mutex = some x ∧ x ∈ s.mutexes ∧ x.id = n.mutex ∧
      x.protects = [payload n.buffer] ∧ x.invariant = n.invariant ∧ x.creator = 0 ∧
      x.waiters = [] ∧
      (x.holder = none ∨ ∃ t y, w.sec t = some y ∧ y.mutex = x.id ∧ x.holder = some y.guard) := by
  obtain ⟨x, hx, id⟩ := rel.covers n mem
  cases found : s.mutexOf n.mutex with
  | none =>
    have := List.find?_eq_none.mp found x hx
    simp [id] at this
  | some y =>
    have hy := List.mem_of_find?_eq_some found
    have idy : y.id = n.mutex := by simpa using List.find?_some found
    obtain ⟨n', mem', h1, h2, h3, h4, h5, h6⟩ := rel.records y hy
    have := inv.genUnique n' mem' n mem (Or.inl (by rw [← h1, idy]))
    subst this
    exact ⟨y, rfl, hy, h1, h2, h3, h4, h5, h6⟩

/-- The record of the section a task is inside. -/
theorem guard_of (inv : Inv body w) (rel : MutexOf buffers w s) {t : TaskId} {y : Sect}
    (at' : w.sec t = some y) :
    ∃ written, s.guardOf y.guard = some (record t y written) ∧ written.isEmpty = !y.wrote := by
  cases found : s.guardOf y.guard with
  | none =>
    obtain ⟨_, there, _, rfl, _⟩ := rel.guards.complete t y at'
    have := List.find?_eq_none.mp found _ there
    simp [record] at this
  | some g =>
    obtain ⟨t', y', at'', written, rfl, wrote⟩ :=
      rel.guards.sound g (List.mem_of_find?_eq_some found)
    have id : y'.guard = y.guard := by simpa [record] using List.find?_some found
    have := inv.secUnique t' y' t y at'' at' (Or.inr id)
    subst this
    rw [at'] at at''
    cases at''
    exact ⟨written, rfl, wrote⟩

theorem protector_of (inv : Inv body w) (rel : MutexOf buffers w s) {n : Gen}
    (mem : n ∈ w.r.gens) : s.protectorOf (payload n.buffer) = some n.mutex := by
  unfold State.protectorOf
  obtain ⟨x, _, hx, id, protects, _⟩ := mutex_of inv rel mem
  cases found : s.mutexes.find? (fun record =>
      record.protects.any (fun declared => declared.overlaps (payload n.buffer))) with
  | none =>
    have := List.find?_eq_none.mp found x hx
    simp [protects, payload_overlaps] at this
  | some y =>
    obtain ⟨n', mem', h1, h2, _⟩ := rel.records y (List.mem_of_find?_eq_some found)
    have := List.find?_some found
    simp only [h2, List.any_cons, List.any_nil, Bool.or_false, payload_overlaps,
      beq_iff_eq] at this
    have := inv.genUnique n' mem' n mem (Or.inr this)
    subst this
    simp [h1]

theorem unprotected (rel : MutexOf buffers w s) {b : ResourceId}
    (free : ∀ n ∈ w.r.gens, n.buffer ≠ b) : s.protectorOf (payload b) = none := by
  unfold State.protectorOf
  simp only [Option.map_eq_none_iff, List.find?_eq_none]
  intro x hx
  obtain ⟨n, mem, _, h2, _⟩ := rel.records x hx
  simp [h2, payload_overlaps, free n mem]

theorem keeper_free {gens : List Gen} {b : ResourceId} (free : ∀ n ∈ gens, n.buffer ≠ b) :
    keeper gens b = .task 0 := by
  have : gens.find? (fun n => n.buffer == b) = none := by
    simp only [List.find?_eq_none, beq_iff_eq]; exact free
  simp [keeper, this]

theorem keeper_mutex {gens : List Gen} {b : ResourceId} {m : MutexId}
    (h : keeper gens b = .mutex m) : ∃ n ∈ gens, n.buffer = b ∧ n.mutex = m := by
  unfold keeper at h
  split at h
  · rename_i n found
    cases h
    exact ⟨n, List.mem_of_find?_eq_some found, by simpa using List.find?_some found, rfl⟩
  · cases h

theorem keeper_task {gens : List Gen} {b : ResourceId} {t : TaskId}
    (h : keeper gens b = .task t) : t = 0 ∧ ∀ n ∈ gens, n.buffer ≠ b := by
  unfold keeper at h
  split at h
  · cases h
  · rename_i found
    cases h
    refine ⟨rfl, ?_⟩
    simpa using found

/-- The creator's authority over an unprotected Buffer is the whole of it. -/
theorem share_of (distinct : buffers.Nodup) (rel : MutexOf buffers w s) {b : ResourceId}
    (mem : b ∈ buffers) (free : ∀ n ∈ w.r.gens, n.buffer ≠ b) :
    s.taskShare 0 (payload b) = fullAccess := by
  unfold State.taskShare
  rw [rel.holdings, List.filter_map, List.map_map]
  have one : ∀ bs : List ResourceId, bs.Nodup → b ∈ bs →
      bs.filter ((fun h : Holding => h.custodian == .task 0 && h.footprint.contains (payload b)) ∘
        fun b => ⟨keeper w.r.gens b, payload b, fullAccess⟩) = [b] := by
    intro bs
    induction bs with
    | nil => intro _ h; cases h
    | cons x bs ih =>
      intro nodup h
      obtain ⟨fresh, nodup⟩ := List.nodup_cons.mp nodup
      by_cases same : x = b
      · subst same
        have rest : bs.filter ((fun h : Holding => h.custodian == .task 0 &&
            h.footprint.contains (payload x)) ∘
              fun b => ⟨keeper w.r.gens b, payload b, fullAccess⟩) = [] := by
          rw [List.filter_eq_nil_iff]
          intro y hy
          have : y ≠ x := by rintro rfl; exact fresh hy
          simp [payload_contains, this]
        rw [List.filter_cons, rest]
        simp [payload_contains, keeper_free free]
      · have := ih nodup ((List.mem_cons.mp h).resolve_left (Ne.symm same))
        rw [List.filter_cons, this]
        simp [payload_contains, same]
  rw [one buffers distinct mem]
  simp

end Lookup

/-- Replacing one section's record replaces one guard. -/
theorem guards_replace {w : World} {guards : List GuardRecord} {t : TaskId} {y y' : Sect}
    {change : GuardRecord → GuardRecord} (old : Sections w.sec guards)
    (at' : w.sec t = some y)
    (unique : ∀ t' x, w.sec t' = some x → x.guard = y.guard → t' = t)
    (changed : ∀ g, Records t y g → Records t y' (change g)) :
    Sections (assign w.sec t (some y'))
      (guards.map (fun g => if g.id == y.guard then change g else g)) := by
  constructor
  · intro _ mem
    obtain ⟨g, there, rfl⟩ := List.mem_map.mp mem
    obtain ⟨t', x, hx, records⟩ := old.sound g there
    have id : g.id = x.guard := by obtain ⟨_, rfl, _⟩ := records; rfl
    by_cases same : t' = t
    · subst same
      rw [at'] at hx
      cases hx
      exact ⟨t', y', by simp [assign], by simpa [id] using changed g records⟩
    · have : x.guard ≠ y.guard := fun h => same (unique t' x hx h)
      exact ⟨t', x, by simp [assign, same, hx], by simpa [id, this] using records⟩
  · intro t' x hx
    by_cases same : t' = t
    · subst same
      simp only [assign, ite_true, Option.some.injEq] at hx
      subst hx
      obtain ⟨g, there, records⟩ := old.complete t' y at'
      have id : g.id = y.guard := by obtain ⟨_, rfl, _⟩ := records; rfl
      exact ⟨_, List.mem_map.mpr ⟨g, there, rfl⟩, by simpa [id] using changed g records⟩
    · simp only [assign, same, ite_false] at hx
      have : x.guard ≠ y.guard := fun h => same (unique t' x hx h)
      obtain ⟨g, there, records⟩ := old.complete t' x hx
      have id : g.id = x.guard := by obtain ⟨_, rfl, _⟩ := records; rfl
      exact ⟨_, List.mem_map.mpr ⟨g, there, rfl⟩, by simpa [id, this] using records⟩

theorem mutex_sect {body : TaskId → List CEvent} {w : World} (inv : Inv body w)
    {buffers : List ResourceId} {e : CEvent} {s' : Option Sect} {env : List Gen} {s : State}
    (rest : List CEvent) (left : w.rem (actor e) = e :: rest) (allowed : w.y.enabled e = true)
    (known : ∀ n ∈ env, n ∈ w.r.gens ∧
      (actor e = 0 ∨ (actor e, Share.mk n.buffer n.mutex) ∈ w.r.shares))
    (active : actor e = 0 ∨ w.isLive (actor e) ∧ actor e ∉ w.y.completed)
    (step : sectionStep env (w.sec (actor e)) e = some s') (rel : MutexOf buffers w s) :
    ∃ next, run s (projectEvent e) = some next ∧ MutexOf buffers { w with
        sec := assign w.sec (actor e) s'
        y := w.y.advance e
        minted := (lockGuard e).toList ++ w.minted
        rem := assign w.rem (actor e) rest } next := by
  have acts : s.act (actor e) = true := (rel.active _).mpr (active.imp id And.left)
  have coming : ∀ b, b ∈ w.r.acquired ∨ .acquire b ∈ assign w.rem (actor e) rest 0 →
      b ∈ buffers := by
    intro b h
    refine rel.covered b (h.imp id fun mem => ?_)
    simp only [assign] at mem
    split at mem
    · rename_i zero; rw [zero, left]; exact List.mem_cons_of_mem _ mem
    · exact mem
  -- An event that keeps the section's identity changes one guard record.
  have stays : ∀ {y y2 : Sect} {change : GuardRecord → GuardRecord},
      w.sec (actor e) = some y → s' = some y2 → y2.guard = y.guard → y2.mutex = y.mutex →
      (∀ g, Records (actor e) y g → Records (actor e) y2 (change g)) →
      MutexOf buffers { w with
        sec := assign w.sec (actor e) s'
        y := w.y.advance e
        minted := (lockGuard e).toList ++ w.minted
        rem := assign w.rem (actor e) rest }
        { s with guards := s.guards.map (fun g => if g.id == y.guard then change g else g) } := by
    intro y y2 change was now hg hm changed
    subst now
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
    refine ⟨r1, r2, r3, r4, ?_, r6, r7, r8, ?_, ?_, r11, coming, r13, r14⟩
    · intro x hx
      obtain ⟨n, mem, h1, h2, h3, h4, h5, h6⟩ := r5 x hx
      refine ⟨n, mem, h1, h2, h3, h4, h5, h6.imp id ?_⟩
      rintro ⟨t, z, hz, hz1, hz2⟩
      by_cases same : t = actor e
      · subst same
        rw [was] at hz
        cases hz
        exact ⟨actor e, y2, by simp [assign], by rw [hm, hz1], by rw [hg, hz2]⟩
      · exact ⟨t, z, by simp [assign, same, hz], hz1, hz2⟩
    · exact guards_replace r9 was
        (fun t' x hx same => inv.secUnique t' x _ y hx was (Or.inr same)) changed
    · intro g mem
      exact List.mem_append_right _ (r10 g mem)
  cases e with
  | lock t m g =>
    simp only [actor] at *
    obtain ⟨was, now, n, mem, hn⟩ : w.sec t = none ∧ s' = some ⟨g, m, false, false⟩ ∧
        ∃ n ∈ env, n.mutex = m := by
      rcases sectionStep_cases step with ⟨t, m, g, h, h1, h2, h3⟩ | ⟨_, _, _, _, _, _, _, h⟩ |
        ⟨t, s, h, _⟩
      · cases h; exact ⟨h1, h2, h3⟩
      · cases h
      · cases h
    subst now
    have gen := (known n mem).1
    obtain ⟨x, found, hx, named, _, _, _, _, holder⟩ := mutex_of inv rel gen
    have free : ∀ t' y, w.sec t' = some y → y.mutex ≠ m := by
      intro t' y hy same
      have held := (inv.secHeld t' y hy).1
      simp only [Sync.enabled, Bool.and_eq_true, Bool.not_eq_true', List.any_eq_false] at allowed
      have := allowed.2 _ held
      simp [same] at this
    have idle : x.holder = none := by
      rcases holder with h | ⟨t', y, hy, hm, _⟩
      · exact h
      · exact absurd (by rw [hm, named, hn]) (free t' y hy)
    have fresh : g ∉ s.mintedGuards := by
      intro old
      exact inv.fresh t g (by rw [left]; simp [guardsOf, lockGuard]) (rel.mintedGuards g old)
    have alive : m ∉ s.destroyedMutexes := fun dead => (rel.destroyed m dead).2 n gen hn
    have ok : canLock s t m g = true := by
      rw [hn] at found
      simp [canLock, acts, alive, State.mutexSat, found, idle, fresh]
    refine ⟨_, by simp only [projectEvent, run, Concurrency.MutexInvariant.step, ok, ite_true]; rfl, ?_⟩
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
    refine ⟨r1, r2, r3, r4, ?_, ?_, r7, r8, ?_, ?_, r11, coming, r13, r14⟩
    · intro z hz
      simp only [lockEffect, List.mem_map] at hz
      obtain ⟨x', hx', rfl⟩ := hz
      obtain ⟨n', mem', h1, h2, h3, h4, h5, h6⟩ := r5 x' hx'
      by_cases same : x'.id = m
      · simp only [same, beq_self_eq_true, ite_true]
        exact ⟨n', mem', by rw [← h1, same], h2, h3, h4, by simp [h5],
          Or.inr ⟨t, ⟨g, m, false, false⟩, by simp [assign], rfl, rfl⟩⟩
      · simp only [beq_iff_eq, same, ite_false]
        refine ⟨n', mem', h1, h2, h3, h4, h5, h6.imp id ?_⟩
        rintro ⟨t', y, hy, h⟩
        have : t' ≠ t := by rintro rfl; rw [was] at hy; cases hy
        exact ⟨t', y, by simp [assign, this, hy], h⟩
    · intro n' mem'
      obtain ⟨z, hz, hid⟩ := r6 n' mem'
      refine ⟨_, List.mem_map.mpr ⟨z, hz, rfl⟩, ?_⟩
      split <;> exact hid
    · constructor
      · intro z hz
        rcases List.mem_cons.mp hz with rfl | hz
        · exact ⟨t, ⟨g, m, false, false⟩, by simp [assign], [], rfl, rfl⟩
        · obtain ⟨t', y, hy, records⟩ := r9.sound z hz
          have : t' ≠ t := by rintro rfl; rw [was] at hy; cases hy
          exact ⟨t', y, by simp [assign, this, hy], records⟩
      · intro t' y hy
        by_cases same : t' = t
        · subst same
          simp only [assign, ite_true, Option.some.injEq] at hy
          subst hy
          exact ⟨_, List.mem_cons_self, [], rfl, rfl⟩
        · simp only [assign, same, ite_false] at hy
          obtain ⟨z, hz, records⟩ := r9.complete t' y hy
          exact ⟨z, List.mem_cons_of_mem _ hz, records⟩
    · intro g' mem'
      simp only [lockEffect, List.mem_cons] at mem'
      simp only [lockGuard, Option.toList, List.cons_append, List.nil_append, List.mem_cons]
      exact mem'.imp id (r10 g')
  | unlock t g =>
    simp only [actor] at *
    obtain ⟨y, was, rfl, closed, now⟩ :
        ∃ y, w.sec t = some y ∧ g = y.guard ∧ y.opened = false ∧ s' = none := by
      rcases sectionStep_cases step with ⟨t, m, g, h, _⟩ | ⟨y, y2, h1, h2, _, _, h, _⟩ |
        ⟨t, y, h, h1, h3, h2⟩
      · cases h
      · have := h ⟨[(0, g)], [], []⟩
        simp [Sync.advance] at this
      · cases h; exact ⟨y, h1, rfl, h3, h2⟩
    subst now
    obtain ⟨written, at', _⟩ := guard_of inv rel was
    have ok : canRelease s t y.guard = true := by
      simp [canRelease, acts, State.guardSat, at', record, closed]
    refine ⟨_, by simp only [projectEvent, run, Concurrency.MutexInvariant.step, ok, ite_true]; rfl, ?_⟩
    have unique := inv.secUnique
    obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
    refine ⟨r1, r2, r3, r4, ?_, ?_, r7, r8, ?_, ?_, r11, coming, r13, r14⟩
    · intro z hz
      simp only [releaseEffect, List.mem_map] at hz
      obtain ⟨x', hx', rfl⟩ := hz
      obtain ⟨n', mem', h1, h2, h3, h4, h5, h6⟩ := r5 x' hx'
      by_cases same : x'.holder = some y.guard
      · simp only [same, beq_self_eq_true, ite_true]
        exact ⟨n', mem', h1, h2, h3, h4, h5, Or.inl (by trivial)⟩
      · simp only [beq_iff_eq, same, ite_false]
        refine ⟨n', mem', h1, h2, h3, h4, h5, h6.imp id ?_⟩
        rintro ⟨t', y', hy, hm, hg⟩
        have : t' ≠ t := by
          rintro rfl; rw [was] at hy; cases hy; exact same hg
        exact ⟨t', y', by simp [assign, this, hy], hm, hg⟩
    · intro n' mem'
      obtain ⟨z, hz, hid⟩ := r6 n' mem'
      refine ⟨_, List.mem_map.mpr ⟨z, hz, rfl⟩, ?_⟩
      split <;> exact hid
    · constructor
      · intro z hz
        obtain ⟨hz, other⟩ := List.mem_filter.mp hz
        obtain ⟨t', y', hy, written, rfl, wrote⟩ := r9.sound z hz
        have : t' ≠ t := by
          rintro rfl; rw [was] at hy; cases hy; simp [record] at other
        exact ⟨t', y', by simp [assign, this, hy], written, rfl, wrote⟩
      · intro t' y' hy
        by_cases same : t' = t
        · simp [assign, same] at hy
        · simp only [assign, same, ite_false] at hy
          obtain ⟨_, hz, written, rfl, wrote⟩ := r9.complete t' y' hy
          exact ⟨_, List.mem_filter.mpr ⟨hz, by
            simpa [record] using fun h => same (unique t' y' t y hy was (Or.inr h))⟩,
            written, rfl, wrote⟩
    · intro g' mem'
      exact r10 g' mem'
  | access t b a g =>
    obtain ⟨y, was, rfl, may, now, n, mem, hm, rfl⟩ := guarded_reach step
    have gen := (known n mem).1
    simp only [actor] at *
    have alive : n.buffer ∉ s.destroyedResources :=
      fun dead => (rel.dead _ dead).2 (inv.gen n gen).1
    obtain ⟨x, found, _, _, protects, _⟩ := mutex_of inv rel gen
    obtain ⟨written, at', wrote⟩ := guard_of inv rel was
    have ok : canAccessGuarded s t (payload n.buffer) a.kind y.guard = true := by
      rw [hm] at found
      have valid : (payload n.buffer).valid = true := by
        simp [payload, payloadExtent, Footprint.valid]
      have res : (payload n.buffer).resource = n.buffer := rfl
      have kind : (a.kind == .read || (record t y written).phase == .opened) = true := by
        rcases may with rfl | h
        · rfl
        · simp [record, h]
      simp only [canAccessGuarded, acts, res, valid, State.guardSat, at',
        protector_of inv rel gen, Option.elim, kind, State.mutexSat]
      simp [record, hm, found, protects, payload_contains, alive]
    refine ⟨_, by simp only [projectEvent, run, Concurrency.MutexInvariant.step, ok, ite_true]; rfl, ?_⟩
    cases a with
    | read =>
      refine stays (change := id) was now rfl rfl ?_
      rintro _ ⟨written, rfl, wrote⟩
      exact ⟨written, rfl, by rw [wrote]; cases y.wrote <;> rfl⟩
    | write =>
      refine stays (change := fun g =>
        { g with written := payload n.buffer :: g.written
                 facts := untouched [payload n.buffer] g.facts }) was now rfl rfl ?_
      rintro _ ⟨written, rfl, _⟩
      exact ⟨payload n.buffer :: written, rfl, by simp⟩
  | openInvariant t g =>
    simp only [actor] at *
    cases was : w.sec t with
    | none => rw [was] at step; simp [sectionStep] at step
    | some y =>
      rw [was] at step
      simp only [sectionStep] at step
      split at step
      · rename_i cond
        simp only [Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true'] at cond
        obtain ⟨rfl, closed⟩ := cond
        simp only [Option.some.injEq] at step
        obtain ⟨written, at', _⟩ := guard_of inv rel was
        have ok : canOpen s t y.guard = true := by
          simp [canOpen, acts, State.guardSat, at', record, closed]
        refine ⟨_, by simp only [projectEvent, run, Concurrency.MutexInvariant.step, ok, ite_true]; rfl, ?_⟩
        refine stays (change := fun g => { g with phase := .opened }) was step.symm rfl rfl ?_
        rintro _ ⟨written, rfl, wrote⟩
        exact ⟨written, rfl, wrote⟩
      · cases step
  | closeUnwritten t g =>
    simp only [actor] at *
    cases was : w.sec t with
    | none => rw [was] at step; simp [sectionStep] at step
    | some y =>
      rw [was] at step
      simp only [sectionStep] at step
      split at step
      · rename_i cond
        simp only [Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true'] at cond
        obtain ⟨⟨rfl, opened⟩, unwritten⟩ := cond
        simp only [Option.some.injEq] at step
        obtain ⟨written, at', wrote⟩ := guard_of inv rel was
        have ok : canCloseUnwritten s t y.guard = true := by
          simp [canCloseUnwritten, acts, State.guardSat, at', record, opened,
            GuardRecord.wroteWhileOpen, wrote, unwritten]
        refine ⟨_, by simp only [projectEvent, run, Concurrency.MutexInvariant.step, ok, ite_true]; rfl, ?_⟩
        refine stays (change := fun g =>
          { g with phase := .closed, written := [], facts := untouched g.written g.facts })
          was step.symm rfl rfl ?_
        rintro _ ⟨written, rfl, _⟩
        exact ⟨[], rfl, rfl⟩
      · cases step
  | closeInvariant t g i =>
    simp only [actor] at *
    cases was : w.sec t with
    | none => rw [was] at step; simp [sectionStep] at step
    | some y =>
      rw [was] at step
      simp only [sectionStep] at step
      split at step
      · rename_i cond
        simp only [Bool.and_eq_true, beq_iff_eq, List.any_eq_true] at cond
        obtain ⟨⟨rfl, opened⟩, n, mem, hm, hi⟩ := cond
        simp only [Option.some.injEq] at step
        obtain ⟨x, found, _, _, _, invariant, _⟩ := mutex_of inv rel (known n mem).1
        rw [hm] at found
        obtain ⟨written, at', _⟩ := guard_of inv rel was
        have ok : canClose s t y.guard i = true := by
          simp [canClose, acts, State.guardSat, at', record, opened,
            State.mutexSat, found, invariant, hi]
        refine ⟨_, by simp only [projectEvent, run, Concurrency.MutexInvariant.step, ok, ite_true]; rfl, ?_⟩
        refine stays (change := fun g =>
          { g with phase := .closed, written := [], facts := untouched g.written g.facts })
          was step.symm rfl rfl ?_
        rintro _ ⟨written, rfl, _⟩
        exact ⟨[], rfl, rfl⟩
      · cases step
  | _ => simp [sectionStep] at step

theorem mem_filtered {α : Type} {p : α → Bool} {x : α} {l : List α} (h : x ∈ l.filter p) :
    x ∈ l := (List.mem_filter.mp h).1

theorem keeper_of {gens : List Gen} {n : Gen} (mem : n ∈ gens)
    (unique : ∀ n' ∈ gens, n'.buffer = n.buffer → n' = n) :
    keeper gens n.buffer = .mutex n.mutex := by
  unfold keeper
  cases found : gens.find? (fun x => x.buffer == n.buffer) with
  | none =>
    have := List.find?_eq_none.mp found n mem
    simp at this
  | some x =>
    have := unique x (List.mem_of_find?_eq_some found) (by simpa using List.find?_some found)
    simp [this]

/-- Releasing a generation returns its Buffer to the creator and moves no
other authority. -/
theorem keeper_release {gens : List Gen} {m : MutexId}
    (unique : ∀ n ∈ gens, ∀ n' ∈ gens, n.mutex = n'.mutex ∨ n.buffer = n'.buffer → n = n')
    (b : ResourceId) :
    keeper (gens.filter (fun n => n.mutex != m)) b =
      if keeper gens b = .mutex m then .task 0 else keeper gens b := by
  cases h : keeper gens b with
  | task t =>
    obtain ⟨rfl, free⟩ := keeper_task h
    rw [keeper_free fun n mem => free n (mem_filtered mem)]
    simp
  | mutex m' =>
    obtain ⟨n, mem, rfl, rfl⟩ := keeper_mutex h
    by_cases same : n.mutex = m
    · rw [keeper_free]
      · simp [same]
      · intro n' mem' over
        obtain ⟨mem', other⟩ := List.mem_filter.mp mem'
        have := unique n' mem' n mem (Or.inr over)
        subst this
        simp [same] at other
    · rw [keeper_of (List.mem_filter.mpr ⟨mem, by simpa using same⟩)
        (fun n' mem' over => unique n' (mem_filtered mem') n mem (Or.inr over))]
      simp [same]

theorem run_single {s next : State} {e : Event} (h : step s e = some next) :
    run s [e] = some next := by simp [run, h]

theorem mutex_act {body : TaskId → List CEvent} {w w' : World} {e : CEvent}
    {buffers : List ResourceId} {s : State} (distinct : buffers.Nodup)
    (inv : Inv body w) (act : Act body w e w') (rel : MutexOf buffers w s) :
    ∃ next, run s (projectEvent e) = some next ∧ MutexOf buffers w' next := by
  cases act with
  | sect env rest left allowed known active step' _ _ =>
    exact mutex_sect inv rest left allowed known active step' rel
  | complete left active calm =>
    have zero := (inv.live _ _ active.1.choose_spec).1
    refine ⟨s, rfl, ⟨rel.active, rel.seen, rel.parents, rel.children, rel.records, rel.covers,
      rel.minted, rel.destroyed, rel.guards, rel.mintedGuards, rel.holdings, ?_, rel.custody,
      rel.dead⟩⟩
    intro b h
    refine rel.covered b (h.imp id fun mem => ?_)
    simpa only [assign, Ne.symm zero, ite_false] using mem
  | creator rest left allowed zero calm step' _ =>
    have acts : s.act 0 = true := (rel.active 0).mpr (Or.inl rfl)
    have live := inv.live
    have gen := inv.gen
    have unique := inv.genUnique
    have custody := inv.custody
    have later : ∀ b, .acquire b ∈ assign w.rem 0 rest 0 → .acquire b ∈ w.rem 0 := by
      intro b mem
      rw [left]
      exact List.mem_cons_of_mem _ (by simpa [assign] using mem)
    have coming : ∀ b, b ∈ w.r.acquired ∨ .acquire b ∈ assign w.rem 0 rest 0 → b ∈ buffers :=
      fun b h => rel.covered b (h.imp id (later b))
    rcases creatorStep_cases step' with ⟨b, rfl, h1, rfl⟩ | ⟨t, sc, rfl, h1, rfl⟩ |
      ⟨t, sc, tl, rfl, h1, h2, rfl⟩ | ⟨t, m, b, i, rfl, h1, h2, h3, rfl⟩ |
      ⟨p, sc, c, shares, tl, rfl, h1, h2, h3, h4, h5, h6, rfl⟩ | ⟨t, b, a, rfl, h1, h2, rfl⟩ |
      ⟨p, c, sc, rfl, h1, rfl⟩ | ⟨t, m, rfl, h1, h2, rfl⟩ | ⟨t, b, rfl, h1, h2, rfl⟩
    all_goals simp only [actor] at zero
    all_goals try subst zero
    · -- acquire
      refine ⟨s, rfl, ?_⟩
      have here : b ∈ buffers := rel.covered b (Or.inr (by rw [left]; exact List.mem_cons_self))
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      refine ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, ?_, r13, ?_⟩
      · intro x h
        rcases h with h | h
        · rcases List.mem_cons.mp h with rfl | h
          · exact here
          · exact coming x (Or.inl h)
        · exact coming x (Or.inr h)
      · intro x mem
        obtain ⟨old, gone⟩ := r14 x mem
        refine ⟨List.mem_cons_of_mem _ old, fun h => ?_⟩
        rcases List.mem_cons.mp h with rfl | h
        · exact h1 old
        · exact gone h
    · obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      exact ⟨s, rfl, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, coming, r13, r14⟩
    · obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      exact ⟨s, rfl, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, coming, r13, r14⟩
    · -- protect
      have here : b ∈ buffers := coming b (Or.inl (custody b h1))
      have fresh : m ∉ s.mintedMutexes := fun old => h2 (rel.minted m old)
      have free := keeper_free h3
      have ok : canCreateMutex s 0 m [payload b] = true := by
        have parked : s.parkedOver (payload b) = false := by
          simp only [State.parkedOver, rel.holdings, List.any_eq_false, List.mem_map]
          rintro _ ⟨b', _, rfl⟩
          dsimp only
          split
          · simp
          · rename_i m' h
            obtain ⟨n, mem, rfl, _⟩ := keeper_mutex h
            simp [payload_overlaps, h3 n mem]
        have full : s.holdsFull 0 (payload b) = true := by
          simp only [State.holdsFull, rel.holdings, List.any_eq_true, List.mem_map]
          exact ⟨_, ⟨b, here, rfl⟩, by simp [free]⟩
        have valid : (payload b).valid = true := by simp [payload, payloadExtent, Footprint.valid]
        simp [canCreateMutex, acts, fresh, parked, full, valid]
      refine ⟨_, run_single (by simp only [step, ok, ite_true]; rfl), ?_⟩
      have secGen := inv.secGen
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      refine ⟨r1, r2, r3, r4, ?_, ?_, ?_, ?_, r9, r10, ?_, coming, r13, r14⟩
      · intro x mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact ⟨⟨m, b, i⟩, List.mem_cons_self, rfl, rfl, rfl, rfl, rfl, Or.inl rfl⟩
        · obtain ⟨n, hn, h⟩ := r5 x mem
          exact ⟨n, List.mem_cons_of_mem _ hn, h⟩
      · intro n mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact ⟨_, List.mem_cons_self, rfl⟩
        · obtain ⟨x, hx, h⟩ := r6 n mem
          exact ⟨x, List.mem_cons_of_mem _ hx, h⟩
      · intro m' mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact List.mem_cons_self
        · exact List.mem_cons_of_mem _ (r7 m' mem)
      · intro m' mem
        obtain ⟨old, gone⟩ := r8 m' mem
        refine ⟨List.mem_cons_of_mem _ old, fun n hn => ?_⟩
        rcases List.mem_cons.mp hn with rfl | hn
        · rintro rfl; exact h2 old
        · exact gone n hn
      · simp only [createMutexEffect, r11, List.map_map]
        apply List.map_congr_left
        intro b' _
        by_cases same : b' = b
        · subst same
          simp [free]
          simp [keeper]
        · have : payload b' ≠ payload b := fun h => same (payload_inj h)
          simp [this, keeper, Ne.symm same]
    · -- spawn
      have unseen : c ∉ s.activeTasks ∧ c ∉ s.terminalTasks := by
        constructor <;> intro mem
        · exact (rel.seen c (Or.inl mem)).elim h1 h2
        · exact (rel.seen c (Or.inr mem)).elim h1 h2
      have ok : canSpawn s 0 c = true := by simp [canSpawn, acts, unseen]
      refine ⟨_, run_single (by simp only [step, ok, ite_true]; rfl), ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      refine ⟨?_, ?_, ?_, ?_, r5, r6, r7, r8, r9, r10, r11, coming, r13, r14⟩
      · intro t
        have := r1 t
        simp only [State.act, spawnEffect, World.isLive, Bool.and_eq_true, List.contains_iff_mem,
          Bool.not_eq_true', List.mem_cons, Prod.mk.injEq] at *
        by_cases same : t = c
        · subst same
          simp [unseen.2]
        · simp only [same, false_or, false_and] at *
          exact this
      · intro t h
        simp only [spawnEffect, List.mem_cons] at h ⊢
        rcases h with (rfl | h) | h
        · exact Or.inr (Or.inl rfl)
        · exact (r2 t (Or.inl h)).imp id Or.inr
        · exact (r2 t (Or.inr h)).imp id Or.inr
      · rintro c' ⟨sc', mem⟩
        rcases List.mem_cons.mp mem with h | mem
        · cases h; exact List.mem_cons_self
        · exact List.mem_cons_of_mem _ (r3 c' ⟨sc', mem⟩)
      · intro p mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact Or.inl ⟨sc, List.mem_cons_self⟩
        · exact (r4 p mem).imp (fun ⟨sc', h⟩ => ⟨sc', List.mem_cons_of_mem _ h⟩) id
    · -- an unguarded reach
      have here : b ∈ buffers := coming b (Or.inl (custody b h1))
      have alive : b ∉ s.destroyedResources := fun dead => (rel.dead b dead).2 h1
      have ok : canAccessUnguarded s 0 (payload b) a.kind = true := by
        have valid : (payload b).valid = true := by simp [payload, payloadExtent, Footprint.valid]
        have res : (payload b).resource = b := rfl
        simp only [canAccessUnguarded, acts, res, valid, unprotected rel h2, share_of distinct rel here h2]
        cases a <;> simp [alive, BufferAccess.kind, fullAccess]
      refine ⟨_, run_single (by simp only [step, ok, ite_true]; rfl), ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      exact ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, coming, r13, r14⟩
    · -- join
      have quiet : w.sec 0 = none := by simpa [unguarded] using calm
      have done : c ∈ w.y.completed := by simp_all [Sync.enabled]
      have child := (inv.completed c done).2.2.2
      have facts := live c sc h1
      have ok : canJoin s 0 c = true := by
        have parent := rel.parents c ⟨sc, h1⟩
        have running := (rel.active c).mpr (Or.inr ⟨sc, h1⟩)
        have idle : s.guards.all (fun g => g.holder != 0 && g.holder != c) = true := by
          simp only [List.all_eq_true]
          intro g mem
          obtain ⟨t, y, hy, _, rfl, _⟩ := rel.guards.sound g mem
          have : t ≠ 0 ∧ t ≠ c := by
            constructor <;> rintro rfl
            · rw [quiet] at hy; cases hy
            · rw [child] at hy; cases hy
          simp [record, this]
        simp [canJoin, acts, running, parent, idle]
      refine ⟨_, run_single (by simp only [step, ok, ite_true]; rfl), ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      refine ⟨?_, ?_, ?_, ?_, r5, r6, r7, r8, r9, r10, r11, coming, r13, r14⟩
      · intro t
        have := r1 t
        simp only [State.act, joinEffect, World.isLive, Bool.and_eq_true, List.contains_iff_mem,
          Bool.not_eq_true', List.mem_filter, bne_iff_ne] at *
        by_cases same : t = c
        · subst same
          simp [facts.1]
        · simp only [List.mem_erase_of_ne same, List.contains_cons, same, ne_eq,
            not_false_eq_true, and_true, Bool.or_eq_false_iff, beq_eq_false_iff_ne, true_and]
          exact this
      · intro t h
        simp only [joinEffect, List.mem_cons] at h
        rcases h with h | rfl | h
        · exact r2 t (Or.inl (List.mem_of_mem_erase h))
        · exact Or.inr facts.2.1
        · exact r2 t (Or.inr h)
      · rintro c' ⟨sc', mem⟩
        exact r3 c' ⟨sc', mem_filtered mem⟩
      · intro p mem
        by_cases same : p.1 = c
        · exact Or.inr (by simp [joinEffect, same])
        · rcases r4 p mem with ⟨sc', h⟩ | h
          · exact Or.inl ⟨sc', List.mem_filter.mpr ⟨h, by simpa using same⟩⟩
          · exact Or.inr (List.mem_cons_of_mem _ h)
    · -- unprotect
      obtain ⟨n0, hn0, rfl⟩ := h1
      have quiet : w.sec 0 = none := by simpa [unguarded] using calm
      have unheld : ∀ t y, w.sec t = some y → y.mutex ≠ n0.mutex := by
        intro t y hy same
        obtain ⟨n, hn, hm, h⟩ := inv.secGen t y hy
        rcases h with rfl | h
        · rw [quiet] at hy; cases hy
        · exact h2 t _ h (by simp [hm, same])
      obtain ⟨x, found, _, named, _, _, creator, waiters, holder⟩ := mutex_of inv rel hn0
      have idle : x.holder = none := by
        rcases holder with h | ⟨t, y, hy, hm, _⟩
        · exact h
        · exact absurd (by rw [hm, named]) (unheld t y hy)
      have alive : n0.mutex ∉ s.destroyedMutexes := fun dead => (rel.destroyed _ dead).2 n0 hn0 rfl
      have ok : canDestroyMutex s 0 n0.mutex = true := by
        have : s.guards.all (fun g => g.mutex != n0.mutex) = true := by
          simp only [List.all_eq_true]
          intro g mem
          obtain ⟨t, y, hy, _, rfl, _⟩ := rel.guards.sound g mem
          simp [record, unheld t y hy]
        simp [canDestroyMutex, acts, alive, State.mutexSat, found, idle, waiters, creator, this]
      refine ⟨_, run_single (by simp only [step, ok, ite_true]; rfl), ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      refine ⟨r1, r2, r3, r4, ?_, ?_, r7, ?_, r9, r10, ?_, coming, r13, r14⟩
      · intro z mem
        obtain ⟨mem, other⟩ := List.mem_filter.mp mem
        obtain ⟨n, hn, h1, h⟩ := r5 z mem
        exact ⟨n, List.mem_filter.mpr ⟨hn, by rw [← h1]; exact other⟩, h1, h⟩
      · intro n mem
        obtain ⟨mem, other⟩ := List.mem_filter.mp mem
        obtain ⟨z, hz, h⟩ := r6 n mem
        exact ⟨z, List.mem_filter.mpr ⟨hz, by rw [h]; exact other⟩, h⟩
      · intro m mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact ⟨(gen n0 hn0).2, fun n hn => by simpa using (List.mem_filter.mp hn).2⟩
        · obtain ⟨old, gone⟩ := r8 m mem
          exact ⟨old, fun n hn => gone n (mem_filtered hn)⟩
      · simp only [destroyMutexEffect, r11, List.map_map]
        apply List.map_congr_left
        intro b _
        simp only [Function.comp_apply, keeper_release unique, beq_iff_eq]
        split <;> rfl
    · -- drop
      have here : b ∈ buffers := coming b (Or.inl (custody b h1))
      have alive : b ∉ s.destroyedResources := fun dead => (rel.dead b dead).2 h1
      have ok : canDestroy s 0 b = true := by
        have owned := rel.custody b here alive
        have unlocked : s.mutexes.any (fun m => m.protects.any (fun f => f.resource == b))
            = false := by
          simp only [List.any_eq_false]
          intro x hx
          obtain ⟨n, hn, _, hp, _⟩ := rel.records x hx
          simp [hp, payload, h2 n hn]
        have settled : s.holdings.any (outstandingOver 0 b) = false := by
          simp only [rel.holdings, List.any_eq_false, List.mem_map]
          rintro _ ⟨b', _, rfl⟩
          by_cases same : b' = b
          · subst same
            simp [outstandingOver, keeper_free h2]
          · simp [outstandingOver, payload, same]
        simp [canDestroy, acts, alive, owned, unlocked, settled]
      refine ⟨_, run_single (by simp only [step, ok, ite_true]; rfl), ?_⟩
      obtain ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12, r13, r14⟩ := rel
      refine ⟨r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, coming, ?_, ?_⟩
      · intro x mem kept
        simp only [destroyEffect, List.mem_cons, not_or] at kept
        exact List.mem_filter.mpr ⟨r13 x mem kept.2, by simpa using kept.1⟩
      · intro x mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact ⟨custody _ h1, by simp⟩
        · obtain ⟨old, gone⟩ := r14 x mem
          exact ⟨old, fun h => gone (mem_filtered h)⟩

/-! ### 3. Every order is admitted -/

theorem act_rem {body : TaskId → List CEvent} {w w' : World} {e : CEvent}
    (act : Act body w e w') :
    ∃ rest, w.rem (actor e) = e :: rest ∧ w'.rem = assign w.rem (actor e) rest := by
  cases act with
  | sect env rest left allowed known active step _ _ => exact ⟨rest, left, rfl⟩
  | complete left active calm => exact ⟨[], left, rfl⟩
  | creator rest left allowed zero calm step _ =>
    exact ⟨rest, by rw [zero]; exact left, by rw [zero]⟩

/-- Every order allocates the creator's Buffers, in the creator's order. -/
theorem acquires_act {body : TaskId → List CEvent} {w w' : World} {e : CEvent}
    (act : Act body w e w') :
    (w.rem 0).filterMap acquired = (acquired e).toList ++ (w'.rem 0).filterMap acquired := by
  obtain ⟨rest, left, after⟩ := act_rem act
  rw [after]
  by_cases zero : actor e = 0
  · rw [zero] at left ⊢
    rw [left]
    cases h : acquired e <;> simp [assign, h]
  · have : acquired e = none := by
      cases e <;> first
        | rfl
        | (simp [actor] at zero)
    simp [assign, Ne.symm zero, this]

/-- The creator allocates no identity twice. -/
theorem acquires_distinct {body : TaskId → List CEvent} :
    ∀ (rest : List CEvent) (r : Creator) (sec : Option Sect), creatorOk body r sec rest = true →
      (rest.filterMap acquired).Nodup ∧ ∀ b ∈ rest.filterMap acquired, b ∉ r.acquired := by
  intro rest
  induction rest with
  | nil => intro r sec _; simp
  | cons e rest ih =>
    intro r sec ok
    simp only [creatorOk] at ok
    split at ok
    · rename_i s' step
      have none' : acquired e = none := by
        cases e <;> first
          | rfl
          | (cases sec <;> simp [sectionStep] at step)
      simpa [none'] using ih r s' ok
    · split at ok
      · split at ok
        · rename_i r' step
          obtain ⟨nodup, fresh⟩ := ih r' sec ok
          rcases creatorStep_cases step with ⟨b, rfl, h1, rfl⟩ | ⟨t, sc, rfl, h1, rfl⟩ |
            ⟨t, sc, tl, rfl, h1, h2, rfl⟩ | ⟨t, m, b, i, rfl, h1, h2, h3, rfl⟩ |
            ⟨p, sc, c, shares, tl, rfl, h1, h2, h3, h4, h5, h6, rfl⟩ |
            ⟨t, b, a, rfl, h1, h2, rfl⟩ | ⟨p, c, sc, rfl, h1, rfl⟩ | ⟨t, m, rfl, h1, h2, rfl⟩ |
            ⟨t, b, rfl, h1, h2, rfl⟩
          · simp only [List.filterMap_cons, acquired, List.nodup_cons, List.mem_cons]
            refine ⟨⟨fun mem => fresh b mem List.mem_cons_self, nodup⟩, ?_⟩
            rintro x (rfl | mem)
            · exact h1
            · exact fun old => fresh x mem (List.mem_cons_of_mem _ old)
          all_goals exact ⟨nodup, fresh⟩
        · cases ok
      · cases ok

/-- What the four checkers record of the world. -/
structure Admitted (buffers : List ResourceId) (w : World) (l : Ledger) (s : State)
    (o : Order) : Prop where
  ledger : LedgerOf w l
  mutex : MutexOf buffers w s
  order : OrderOf w o

theorem admitted_run {body : TaskId → List CEvent} {buffers : List ResourceId}
    (distinct : buffers.Nodup) {y : Sync} {ts : Threads} {tr : List CEvent}
    (runs : Runs y ts tr) : ∀ {w : World} {l : Ledger} {s : State} {o : Order},
      Inv body w → Tracks y ts w → Admitted buffers w l s o →
      ∃ w' l' s' o', Inv body w' ∧ (∀ t, w'.rem t = []) ∧ Admitted buffers w' l' s' o' ∧
        krun (custodyOf w) tr = some (custodyOf w') ∧ runWith ledgerStep l tr = some l' ∧
        run s (projectTrace tr) = some s' ∧ runWith orderStep o tr = some o' ∧
        tr.filterMap acquired = (w.rem 0).filterMap acquired := by
  induction runs with
  | done finished =>
    intro w l s o inv tracks rel
    have none' : ∀ t, w.rem t = [] := fun t => by rw [tracks.rem, remOf_of_finished finished]
    exact ⟨w, l, s, o, inv, none', rel, rfl, rfl, rfl, rfl, by simp [none' 0]⟩
  | @step y before after e rest tr allowed _ ih =>
    intro w l s o inv tracks rel
    obtain ⟨w1, act, tracks1⟩ := act_of_step inv tracks allowed
    obtain ⟨l1, hl, rl⟩ := ledger_act inv act rel.ledger
    obtain ⟨s1, hs, rs⟩ := mutex_act distinct inv act rel.mutex
    obtain ⟨o1, ho, ro⟩ := order_act inv act rel.order
    obtain ⟨w', l', s', o', inv', none', rel', h1, h2, h3, h4, h5⟩ :=
      ih (inv_act inv act) tracks1 ⟨rl, rs, ro⟩
    refine ⟨w', l', s', o', inv', none', rel', ?_, ?_, ?_, ?_, ?_⟩
    · simp [krun, kernel_act inv act, h1]
    · simp [runWith, hl, h2]
    · have : projectTrace (e :: tr) = projectEvent e ++ projectTrace tr := by simp [projectTrace]
      rw [this, run_append, hs]
      simpa using h3
    · simp [runWith, ho, h4]
    · rw [acquires_act act, ← h5]
      cases h : acquired e <;> simp [h]

/-- **A disciplined path is admitted in every order**: by the custody kernel,
the scoped-task ledger, the mutex model and the happens-before check, each to
its end with nothing outstanding, for a path of any size. The premise is a
check of the path alone; no order is enumerated. -/
theorem everyOrderOfADisciplinedPathIsAdmitted {path tr : List CEvent}
    (ok : disciplined path = true) (interleaved : Interleaving path tr) : admits tr = true := by
  have inv := inv_start ok
  have distinct := (acquires_distinct _ _ _ inv.creator).1
  have start : Admitted (((World.start path).rem 0).filterMap acquired) (World.start path) {}
      (authority (((World.start path).rem 0).filterMap acquired)) {} := by
    refine ⟨?_, ?_, ?_⟩
    · constructor <;> simp [World.start, World.isLive]
    · constructor <;> simp [World.start, World.isLive, authority, State.act, keeper]
      case guards => exact ⟨fun _ h => (nomatch h), fun _ _ h => (nomatch h)⟩
      intro b mem; exact ⟨_, mem, rfl⟩
    · constructor <;> simp [World.start, World.isLive, mayReach]
  obtain ⟨w, l, s, o, inv', none', ⟨rl, rs, _⟩, h1, h2, h3, h4, h5⟩ :=
    admitted_run distinct interleaved inv (tracks_start path) start
  have ended := inv'.creator
  rw [none' 0] at ended
  simp only [creatorOk, Creator.finished, Bool.and_eq_true, List.isEmpty_iff] at ended
  obtain ⟨_, ⟨⟨custody, gens⟩, scopes⟩, live⟩ := ended
  have nobody : ∀ t, ¬ w.isLive t := by rintro t ⟨sc, mem⟩; rw [live] at mem; cases mem
  have shares : w.r.shares = [] := by
    rw [List.eq_nil_iff_forall_not_mem]
    rintro ⟨c, sh⟩ mem
    exact nobody c (inv'.share c sh mem).1
  have mutexes : s.mutexes = [] := by
    rw [List.eq_nil_iff_forall_not_mem]
    intro x mem
    obtain ⟨n, hn, _⟩ := rs.records x mem
    rw [gens] at hn; cases hn
  have guards : s.guards = [] := by
    rw [List.eq_nil_iff_forall_not_mem]
    intro g mem
    obtain ⟨t, y, hy, _⟩ := rs.guards.sound g mem
    obtain ⟨n, hn, _⟩ := inv'.secGen t y hy
    rw [gens] at hn; cases hn
  have parents : s.parents.all (fun p => s.terminalTasks.contains p.1) = true := by
    simp only [List.all_eq_true, List.contains_iff_mem]
    exact fun p mem => (rs.children p mem).resolve_left (nobody _)
  have k : krun ⟨[], [], []⟩ tr = some (custodyOf w) := h1
  simp only [admits, k, h2, h5, h3, h4]
  simp only [Option.any, custodyOf, custody, gens, shares, rl.opened, rl.handles, scopes, live,
    mutexes, guards, parents]
  rfl

/-- Both CT46 paths, of the enumeration's own theorem, are disciplined: the
same result without the ten orders. -/
theorem ct46IsDisciplined :
    disciplined ct46TaskBufferTrace = true ∧ disciplined ct46SpawnFailsTrace = true := by
  decide +kernel

/-! ### 4. A program no enumeration reaches -/

/-- A child that performs `n` sections over the Buffer 1, each a read and a
write under an unchanged invariant. -/
def worker (c n : Nat) : List CEvent :=
  (List.range n).flatMap (fun k =>
    let g := 100 * c + k
    [.lock c 1 g, .openInvariant c g, .access c 1 .read (some g), .closeUnwritten c g,
      .unlock c g]) ++ [.complete c]

/-- `width` children of `n` sections each, all joined before the release. -/
def fan (width n : Nat) : List CEvent :=
  let children := (List.range width).map (· + 1)
  [.acquire 1, .protect 0 1 1 1, .enterScope 0 1] ++
    children.map (fun c => .spawn 0 1 c [⟨1, 1⟩]) ++ children.flatMap (worker · n) ++
    children.map (.join 0) ++ [.exitScope 0 1, .unprotect 0 1, .drop 0 1]

/-- Eight tasks of four sections: `32! / (4!)^8`, more than `10^24`, orders of
the sections alone, each of them admitted. -/
theorem aWideFanIsAdmittedInEveryOrder :
    ∀ tr, Interleaving (fan 8 4) tr → admits tr = true :=
  fun _ => everyOrderOfADisciplinedPathIsAdmitted (by decide +kernel)

/-! ### 5. The premises are needed

Each path below fails the discipline and has an order the checkers refuse. -/

/-- A child locks a generation its creation declared no share of, and is
created before the generation is. Its sections are not nested, it reaches
nothing outside a guard, and it is joined before the release. -/
def undeclaredLock : List CEvent :=
  [.acquire 1, .enterScope 0 1, .spawn 0 1 1 [], .protect 0 1 1 1, .lock 1 1 1, .unlock 1 1,
    .complete 1, .join 0 1, .unprotect 0 1, .exitScope 0 1, .drop 0 1]

/-- The same events, with the child's section before the protection. -/
def undeclaredLockEarly : List CEvent :=
  [.acquire 1, .enterScope 0 1, .spawn 0 1 1 [], .lock 1 1 1, .unlock 1 1, .protect 0 1 1 1,
    .complete 1, .join 0 1, .unprotect 0 1, .exitScope 0 1, .drop 0 1]

/-- **One admitted order does not admit every order**, even without nested
sections, with every reach under a guard of its generation and with every join
before the release. The missing premise is that a child locks only what its
creation declares. -/
theorem oneAdmittedOrderIsNotEnough :
    admits undeclaredLock = true ∧ undeclaredLockEarly ∈ interleavings undeclaredLock ∧
      admits undeclaredLockEarly = false ∧ disciplined undeclaredLock = false := by
  decide +kernel

/-- Whether some order of a path is refused. -/
def someOrderRefused (path : List CEvent) : Bool := (interleavings path).any (fun tr => !admits tr)

/-- A child's reach outside its guard, while the creator reaches under one. -/
def reachOutsideItsGuard : List CEvent :=
  [.acquire 1, .protect 0 1 1 1, .enterScope 0 1, .spawn 0 1 1 [⟨1, 1⟩], .access 1 1 .read none,
    .complete 1, .join 0 1, .exitScope 0 1, .unprotect 0 1, .drop 0 1]

/-- The generation is released before the child that shares it is joined. -/
def releaseBeforeTheJoin : List CEvent :=
  [.acquire 1, .protect 0 1 1 1, .enterScope 0 1, .spawn 0 1 1 [⟨1, 1⟩], .lock 1 1 1,
    .unlock 1 1, .complete 1, .unprotect 0 1, .join 0 1, .exitScope 0 1, .drop 0 1]

/-- A reach of Buffer 2 under a guard of Buffer 1's generation. -/
def guardOfAnotherGeneration : List CEvent :=
  [.acquire 1, .acquire 2, .protect 0 1 1 1, .protect 0 2 2 2, .enterScope 0 1,
    .spawn 0 1 1 [⟨1, 1⟩, ⟨2, 2⟩], .lock 1 1 1, .access 1 2 .read (some 1), .unlock 1 1,
    .complete 1, .join 0 1, .exitScope 0 1, .unprotect 0 2, .unprotect 0 1, .drop 0 2, .drop 0 1]

theorem eachPremiseIsNeeded :
    (disciplined reachOutsideItsGuard = false ∧ someOrderRefused reachOutsideItsGuard = true) ∧
      (disciplined releaseBeforeTheJoin = false ∧
        someOrderRefused releaseBeforeTheJoin = true) ∧
      (disciplined guardOfAnotherGeneration = false ∧
        someOrderRefused guardOfAnotherGeneration = true) := by
  decide +kernel

/-- The two decisions `task_mutex_discipline.vectors.json` binds to
`check_discipline` and `check_task_mutex_share`. -/
def decisions (path : List CEvent) : Bool × Bool := (disciplined path, admits path)

end QCore.TaskMutexAdmission
