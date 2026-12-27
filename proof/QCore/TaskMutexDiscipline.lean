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

import QCore.TaskMutexInterleaving

/-! # The task-mutex discipline (card TASK-MUTEX-CONCURRENT-EMISSION-REACH)

`qcore_core::task_mutex_discipline` decides, from one path and without
enumerating an order, whether every interleaving of the path is admitted.
`disciplined` is that gate. It reads each task's own events:

* a child's whole sequence is critical sections, one after the other, over
  generations its creation declared shares of, and then its completion;
* every guarded reach is of the Buffer of the guard's own generation, and a
  write is inside an opened invariant;
* the creator's sections are over live generations, and inside one it does
  nothing else but reach unprotected Buffers;
* the creator joins every child before it releases what the child shares, and
  releases everything;
* no lock names a guard twice, and every task that acts is created.

This module proves what the gate keeps true while the tasks run in any order
(`Inv`, `inv_act`), that each event an order can perform next is an admitted
step (`act_of_step`), and that no reachable point is stuck
(`aDisciplinedPathIsNeverStuck`). `QCore.TaskMutexAdmission` proves that the
checkers admit every order.

## Not proved here

Statements about event orders, not about C (constraint 28), under the limits
`QCore.TaskMutexInterleaving` names. The gate is sufficient, not necessary: a
path it refuses may still be admitted in every order. -/

namespace QCore.TaskMutexDiscipline

open QCore.Concurrency.MutexInvariant
open QCore.TaskMutexShare
open QCore.TaskMutexEmission
open QCore.TaskMutexInterleaving

/-! ### 1. The gate -/

/-- A live generation, the one Buffer it protects and its declared invariant. -/
structure Gen where
  mutex : MutexId
  buffer : ResourceId
  invariant : InvariantId
  deriving DecidableEq, Repr

/-- The one critical section a task is inside. -/
structure Sect where
  guard : GuardId
  mutex : MutexId
  opened : Bool
  wrote : Bool
  deriving DecidableEq, Repr

/-- `section_step`: one event of a critical section, by a task that may lock
the generations `env`. -/
def sectionStep (env : List Gen) : Option Sect → CEvent → Option (Option Sect)
  | none, .lock _ m g =>
      if env.any (fun n => n.mutex == m) then some (some ⟨g, m, false, false⟩) else none
  | some s, .openInvariant _ g =>
      if g == s.guard && !s.opened then some (some { s with opened := true }) else none
  | some s, .closeInvariant _ g i =>
      if g == s.guard && s.opened &&
          env.any (fun n => n.mutex == s.mutex && n.invariant == i) then
        some (some { s with opened := false, wrote := false })
      else none
  | some s, .closeUnwritten _ g =>
      if g == s.guard && s.opened && !s.wrote then
        some (some { s with opened := false, wrote := false })
      else none
  | some s, .access _ b a (some g) =>
      if g == s.guard && env.any (fun n => n.mutex == s.mutex && n.buffer == b) &&
          (a == .read || s.opened) then
        some (some { s with wrote := s.wrote || a == .write })
      else none
  | some s, .unlock _ g => if g == s.guard && !s.opened then some none else none
  | _, _ => none

/-- `child_ok`: sections over `env`, one after the other, then the completion
and nothing else. -/
def childOk (env : List Gen) : Option Sect → List CEvent → Bool
  | _, [] => false
  | sec, .complete _ :: rest => sec.isNone && rest.isEmpty
  | sec, e :: rest =>
      match sectionStep env sec e with
      | some sec' => childOk env sec' rest
      | none => false

/-- What the creator has done so far. -/
structure Creator where
  acquired : List ResourceId := []
  custody : List ResourceId := []
  minted : List MutexId := []
  gens : List Gen := []
  entered : List Nat := []
  scopes : List Nat := []
  spawned : List TaskId := []
  /-- Children not joined, each with the scope it was created in. -/
  live : List (TaskId × Nat) := []
  /-- The declared shares of the children not joined. -/
  shares : List (TaskId × Share) := []
  deriving DecidableEq, Repr

/-- The generations a creation declares shares of. -/
def envOf (gens : List Gen) (shares : List Share) : List Gen :=
  gens.filter (fun n => shares.any (fun sh => sh.mutex == n.mutex && sh.buffer == n.buffer))

/-- `creator_step`: one event of the creator that is not a critical section's.
`body c` is the whole sequence of the child `c`. -/
def creatorStep (body : TaskId → List CEvent) (r : Creator) : CEvent → Option Creator
  | .acquire b =>
      if !r.acquired.contains b then
        some { r with acquired := b :: r.acquired, custody := b :: r.custody }
      else none
  | .enterScope _ sc =>
      if !r.entered.contains sc then
        some { r with entered := sc :: r.entered, scopes := sc :: r.scopes }
      else none
  | .exitScope _ sc =>
      if r.scopes.head? == some sc && r.live.all (fun p => p.2 != sc) then
        some { r with scopes := r.scopes.tail }
      else none
  | .protect _ m b i =>
      if r.custody.contains b && !r.minted.contains m && r.gens.all (fun n => n.buffer != b) then
        some { r with minted := m :: r.minted, gens := ⟨m, b, i⟩ :: r.gens }
      else none
  | .spawn _ sc c shares =>
      if c != 0 && !r.spawned.contains c && r.scopes.head? == some sc &&
          decide (shares.map Share.buffer).Nodup &&
          shares.all (fun sh => r.gens.any (fun n => n.mutex == sh.mutex && n.buffer == sh.buffer)) &&
          childOk (envOf r.gens shares) none (body c) then
        some { r with spawned := c :: r.spawned, live := (c, sc) :: r.live
                      shares := shares.map (fun sh => (c, sh)) ++ r.shares }
      else none
  | .access _ b _ none =>
      if r.custody.contains b && r.gens.all (fun n => n.buffer != b) then some r else none
  | .join _ c =>
      if r.live.any (fun p => p.1 == c) then
        some { r with live := r.live.filter (fun p => p.1 != c)
                      shares := r.shares.filter (fun p => p.1 != c) }
      else none
  | .unprotect _ m =>
      if r.gens.any (fun n => n.mutex == m) && r.shares.all (fun p => p.2.mutex != m) then
        some { r with gens := r.gens.filter (fun n => n.mutex != m) }
      else none
  | .drop _ b =>
      if r.custody.contains b && r.gens.all (fun n => n.buffer != b) then
        some { r with custody := r.custody.filter (fun x => x != b) }
      else none
  | _ => none

/-- An unguarded reach, the one other event the creator may perform inside a
critical section. -/
def unguarded : CEvent → Bool
  | .access _ _ _ none => true
  | _ => false

/-- Nothing is left to release. -/
def Creator.finished (r : Creator) : Bool :=
  r.custody.isEmpty && r.gens.isEmpty && r.scopes.isEmpty && r.live.isEmpty

/-- `creator_ok`. -/
def creatorOk (body : TaskId → List CEvent) : Creator → Option Sect → List CEvent → Bool
  | r, sec, [] => sec.isNone && r.finished
  | r, sec, e :: rest =>
      match sectionStep r.gens sec e with
      | some sec' => creatorOk body r sec' rest
      | none =>
          if sec.isNone || unguarded e then
            match creatorStep body r e with
            | some r' => creatorOk body r' sec rest
            | none => false
          else false

/-- One task's own events. -/
def bodyOf (path : List CEvent) (t : TaskId) : List CEvent :=
  path.filter (fun e => actor e == t)

def lockGuard : CEvent → Option GuardId
  | .lock _ _ g => some g
  | _ => none

/-- Whether the creator creates `t` somewhere in the path. -/
def creates (path : List CEvent) (t : TaskId) : Bool :=
  path.any (fun e => match e with
    | .spawn p _ c _ => p == 0 && c == t
    | _ => false)

/-- **The discipline**, `task_mutex_discipline::check_discipline`: a check of
each task's own events, which enumerates no order. -/
def disciplined (path : List CEvent) : Bool :=
  decide (path.filterMap lockGuard).Nodup &&
    path.all (fun e => actor e == 0 || creates path (actor e)) &&
    creatorOk (bodyOf path) {} none (bodyOf path 0)

/-! ### 2. Tasks' remaining events -/

/-- What `t` still has to perform. -/
def remOf (ts : Threads) (t : TaskId) : List CEvent :=
  ts.flatten.filter (fun e => actor e == t)

/-- Each thread is one task's, and no two are the same task's. -/
def Separate (ts : Threads) : Prop :=
  ts.Pairwise (fun a b => ∀ x ∈ a, ∀ y ∈ b, actor x ≠ actor y) ∧
    ∀ a ∈ ts, ∀ x ∈ a, ∀ y ∈ a, actor x = actor y

theorem separate_step {before after : Threads} {e : CEvent} {rest : List CEvent}
    (sep : Separate (before ++ (e :: rest) :: after)) :
    Separate (before ++ rest :: after) := by
  obtain ⟨apart, own⟩ := sep
  refine ⟨?_, ?_⟩
  · simp only [List.pairwise_append, List.pairwise_cons, List.mem_cons] at apart ⊢
    grind
  · intro a mem x hx y hy
    simp only [List.mem_append, List.mem_cons] at mem own
    grind

theorem remOf_step {before after : Threads} {e : CEvent} {rest : List CEvent}
    (sep : Separate (before ++ (e :: rest) :: after)) :
    remOf (before ++ (e :: rest) :: after) (actor e) =
        e :: remOf (before ++ rest :: after) (actor e) ∧
      ∀ t, t ≠ actor e →
        remOf (before ++ (e :: rest) :: after) t = remOf (before ++ rest :: after) t := by
  have none : before.flatten.filter (fun x => actor x == actor e) = [] := by
    rw [List.filter_eq_nil_iff]
    intro x mem
    obtain ⟨a, ha, hx⟩ := List.mem_flatten.mp mem
    have apart := sep.1
    simp only [List.pairwise_append, List.mem_cons] at apart
    have := apart.2.2 a ha (e :: rest) (Or.inl rfl) x hx e (by simp)
    simpa using this
  constructor
  · simp [remOf, none]
  · intro t other
    simp [remOf, Ne.symm other]

theorem separate_threadsOf (path : List CEvent) : Separate (threadsOf path) := by
  have distinct : ∀ p : List CEvent, (tasksOf p).Nodup := by
    intro p
    induction p with
    | nil => simp [tasksOf]
    | cons e p ih =>
      simp only [tasksOf, List.nodup_cons, List.mem_filter]
      exact ⟨by simp, ih.filter _⟩
  refine ⟨?_, ?_⟩
  · simp only [threadsOf, List.pairwise_map]
    refine (distinct path).imp ?_
    intro a b ne x hx y hy
    simp only [List.mem_filter, beq_iff_eq] at hx hy
    rw [hx.2, hy.2]
    exact ne
  · intro a mem x hx y hy
    simp only [threadsOf, List.mem_map] at mem
    obtain ⟨t, _, rfl⟩ := mem
    simp only [List.mem_filter, beq_iff_eq] at hx hy
    rw [hx.2, hy.2]

private theorem mem_tasksOf {path : List CEvent} {e : CEvent} (mem : e ∈ path) :
    actor e ∈ tasksOf path := by
  induction path with
  | nil => cases mem
  | cons x path ih =>
    simp only [tasksOf, List.mem_cons, List.mem_filter]
    by_cases same : actor e = actor x
    · exact Or.inl same
    · rcases List.mem_cons.mp mem with rfl | mem
      · exact absurd rfl same
      · exact Or.inr ⟨ih mem, by simpa using same⟩

theorem remOf_threadsOf (path : List CEvent) (t : TaskId) :
    remOf (threadsOf path) t = bodyOf path t := by
  have pick : ∀ ts : List TaskId, ts.Nodup →
      ((ts.map (fun u => path.filter (fun e => actor e == u))).flatten).filter
          (fun e => actor e == t) =
        if t ∈ ts then path.filter (fun e => actor e == t) else [] := by
    intro ts
    induction ts with
    | nil => simp
    | cons u ts ih =>
      intro nodup
      obtain ⟨fresh, nodup⟩ := List.nodup_cons.mp nodup
      simp only [List.map_cons, List.flatten_cons, List.filter_append, ih nodup, List.filter_filter]
      by_cases same : t = u
      · subst same
        simp [fresh]
      · have : path.filter (fun e => actor e == t && actor e == u) = [] := by
          rw [List.filter_eq_nil_iff]
          intro x _
          simp only [Bool.and_eq_true, beq_iff_eq, not_and]
          rintro rfl
          exact same
        simp [this, same]
  have distinct : ∀ p : List CEvent, (tasksOf p).Nodup := by
    intro p
    induction p with
    | nil => simp [tasksOf]
    | cons e p ih =>
      simp only [tasksOf, List.nodup_cons, List.mem_filter]
      exact ⟨by simp, ih.filter _⟩
  unfold remOf threadsOf bodyOf
  rw [pick _ (distinct path)]
  split
  · rfl
  · rename_i absent
    symm
    rw [List.filter_eq_nil_iff]
    intro e mem same
    simp only [beq_iff_eq] at same
    exact absent (same ▸ mem_tasksOf mem)

theorem finished_of_remOf {ts : Threads} (none : ∀ t, remOf ts t = []) : ∀ a ∈ ts, a = [] := by
  intro a mem
  cases a with
  | nil => rfl
  | cons e rest =>
    have := none (actor e)
    rw [remOf, List.filter_eq_nil_iff] at this
    exact absurd (by simp) (this e (List.mem_flatten.mpr ⟨_, mem, List.mem_cons_self⟩))

theorem remOf_of_finished {ts : Threads} (finished : ∀ a ∈ ts, a = []) (t : TaskId) :
    remOf ts t = [] := by
  rw [remOf, List.filter_eq_nil_iff]
  intro e mem
  obtain ⟨a, ha, he⟩ := List.mem_flatten.mp mem
  rw [finished a ha] at he
  cases he

/-- The first event a task has left is the head of a thread. -/
theorem head_of_remOf {ts : Threads} {t : TaskId} {e : CEvent} {rest : List CEvent}
    (sep : Separate ts) (left : remOf ts t = e :: rest) :
    ∃ next, (e, next) ∈ heads ts := by
  induction ts with
  | nil => simp [remOf] at left
  | cons a ts ih =>
    have sep' : Separate ts :=
      ⟨(List.pairwise_cons.mp sep.1).2, fun b mem => sep.2 b (List.mem_cons_of_mem _ mem)⟩
    cases a with
    | nil =>
      obtain ⟨next, mem⟩ := ih sep' (by simpa [remOf] using left)
      exact ⟨[] :: next, by simp only [heads, List.mem_map]; exact ⟨_, mem, rfl⟩⟩
    | cons x own =>
      by_cases same : actor x = t
      · have : x = e := by
          simp only [remOf, List.flatten_cons, List.cons_append, List.filter_cons, same,
            beq_self_eq_true, ite_true, List.cons.injEq] at left
          exact left.1
        subst this
        exact ⟨own :: ts, by simp [heads]⟩
      · have : (x :: own).filter (fun e => actor e == t) = [] := by
          rw [List.filter_eq_nil_iff]
          intro y hy
          have := sep.2 (x :: own) List.mem_cons_self y hy x List.mem_cons_self
          simpa [this] using same
        obtain ⟨next, mem⟩ := ih sep' (by
          simpa only [remOf, List.flatten_cons, List.filter_append, this, List.nil_append]
            using left)
        exact ⟨(x :: own) :: next, by
          simp only [heads, List.mem_cons, List.mem_map]
          exact Or.inr ⟨_, mem, rfl⟩⟩

/-! ### 3. The state between two events -/

def assign {α : Type} (f : Nat → α) (a : Nat) (v : α) : Nat → α :=
  fun x => if x = a then v else f x

/-- What the tasks have done and have left, at one point of an interleaving. -/
structure World where
  r : Creator := {}
  sec : TaskId → Option Sect := fun _ => none
  /-- The generations each child may lock. -/
  env : TaskId → List Gen := fun _ => []
  y : Sync := Sync.initial
  minted : List GuardId := []
  rem : TaskId → List CEvent

def World.isLive (w : World) (c : TaskId) : Prop := ∃ sc, (c, sc) ∈ w.r.live

def guardsOf (events : List CEvent) : List GuardId := events.filterMap lockGuard

/-- The environment a creation gives its child. -/
def envAfter (w : World) : CEvent → TaskId → List Gen
  | .spawn _ _ c shares => assign w.env c (envOf w.r.gens shares)
  | _ => w.env

/-- One event of an interleaving, with what admits it. -/
inductive Act (body : TaskId → List CEvent) (w : World) : CEvent → World → Prop where
  | sect {e : CEvent} {s' : Option Sect} (env : List Gen) (rest : List CEvent)
      (left : w.rem (actor e) = e :: rest) (allowed : w.y.enabled e = true)
      (known : ∀ n ∈ env, n ∈ w.r.gens ∧
        (actor e = 0 ∨ (actor e, Share.mk n.buffer n.mutex) ∈ w.r.shares))
      (active : actor e = 0 ∨ w.isLive (actor e) ∧ actor e ∉ w.y.completed)
      (step : sectionStep env (w.sec (actor e)) e = some s')
      (creatorTail : actor e = 0 → creatorOk body w.r s' rest = true)
      (childTail : actor e ≠ 0 → childOk (w.env (actor e)) s' rest = true) :
      Act body w e { w with
        sec := assign w.sec (actor e) s'
        y := w.y.advance e
        minted := (lockGuard e).toList ++ w.minted
        rem := assign w.rem (actor e) rest }
  | creator {e : CEvent} {r' : Creator} (rest : List CEvent)
      (left : w.rem 0 = e :: rest) (allowed : w.y.enabled e = true)
      (zero : actor e = 0) (calm : w.sec 0 = none ∨ unguarded e = true)
      (step : creatorStep body w.r e = some r')
      (tail : creatorOk body r' (w.sec 0) rest = true) :
      Act body w e { w with
        r := r'
        env := envAfter w e
        y := w.y.advance e
        rem := assign w.rem 0 rest }
  | complete {c : TaskId} (left : w.rem c = [.complete c])
      (active : w.isLive c ∧ c ∉ w.y.completed) (calm : w.sec c = none) :
      Act body w (.complete c) { w with
        y := w.y.advance (.complete c)
        rem := assign w.rem c [] }

/-- What holds at every point of every interleaving of a disciplined path. -/
structure Inv (body : TaskId → List CEvent) (w : World) : Prop where
  own : ∀ t, ∀ e ∈ w.rem t, actor e = t
  creator : creatorOk body w.r (w.sec 0) (w.rem 0) = true
  child : ∀ c, w.isLive c → c ∉ w.y.completed → childOk (w.env c) (w.sec c) (w.rem c) = true
  completed : ∀ c ∈ w.y.completed, c ≠ 0 ∧ c ∈ w.r.spawned ∧ w.rem c = [] ∧ w.sec c = none
  joined : ∀ c ∈ w.r.spawned, w.isLive c ∨ c ∈ w.y.completed
  unborn : ∀ c, c ≠ 0 → c ∉ w.r.spawned → w.rem c = body c ∧ w.sec c = none
  promised : ∀ c, c ≠ 0 → c ∉ w.r.spawned → body c ≠ [] →
    ∃ p sc shares, .spawn p sc c shares ∈ w.rem 0
  started : ∀ t, t ∈ w.y.started ↔ t = 0 ∨ t ∈ w.r.spawned
  live : ∀ c sc, (c, sc) ∈ w.r.live → c ≠ 0 ∧ c ∈ w.r.spawned ∧ sc ∈ w.r.scopes
  envShare : ∀ c, w.isLive c → ∀ n ∈ w.env c,
    n ∈ w.r.gens ∧ (c, Share.mk n.buffer n.mutex) ∈ w.r.shares
  share : ∀ c sh, (c, sh) ∈ w.r.shares → w.isLive c ∧
    ∃ n ∈ w.r.gens, n.mutex = sh.mutex ∧ n.buffer = sh.buffer
  gen : ∀ n ∈ w.r.gens, n.buffer ∈ w.r.custody ∧ n.mutex ∈ w.r.minted
  genUnique : ∀ n ∈ w.r.gens, ∀ n' ∈ w.r.gens,
    n.mutex = n'.mutex ∨ n.buffer = n'.buffer → n = n'
  custody : ∀ b ∈ w.r.custody, b ∈ w.r.acquired
  scopes : ∀ sc ∈ w.r.scopes, sc ∈ w.r.entered
  scopesDistinct : w.r.scopes.Nodup
  secHeld : ∀ t s, w.sec t = some s → (s.mutex, s.guard) ∈ w.y.held ∧ s.guard ∈ w.minted
  heldSec : ∀ m g, (m, g) ∈ w.y.held → ∃ t s, w.sec t = some s ∧ s.mutex = m ∧ s.guard = g
  secUnique : ∀ t s t' s', w.sec t = some s → w.sec t' = some s' →
    s.mutex = s'.mutex ∨ s.guard = s'.guard → t = t'
  secGen : ∀ t s, w.sec t = some s → ∃ n ∈ w.r.gens, n.mutex = s.mutex ∧
    (t = 0 ∨ (t, Share.mk n.buffer n.mutex) ∈ w.r.shares)
  fresh : ∀ t, ∀ g ∈ guardsOf (w.rem t), g ∉ w.minted
  distinct : ∀ t, (guardsOf (w.rem t)).Nodup
  apart : ∀ t t', t ≠ t' → ∀ g ∈ guardsOf (w.rem t), g ∉ guardsOf (w.rem t')

/-- The first event of a task that may act is admitted. -/
theorem act_of_enabled {body : TaskId → List CEvent} {w : World} (inv : Inv body w)
    {e : CEvent} {rest : List CEvent} (left : w.rem (actor e) = e :: rest)
    (allowed : w.y.enabled e = true) :
    ∃ w', Act body w e w' ∧ w'.y = w.y.advance e ∧ w'.rem = assign w.rem (actor e) rest := by
  have began : actor e ∈ w.y.started := by
    simp only [Sync.enabled, Bool.and_eq_true, List.contains_iff_mem] at allowed
    exact allowed.1
  by_cases zero : actor e = 0
  · have ok := inv.creator
    rw [zero] at left
    rw [left] at ok
    simp only [creatorOk] at ok
    split at ok
    · rename_i s' step
      exact ⟨_, .sect w.r.gens rest (by rw [zero]; exact left) allowed
        (fun n mem => ⟨mem, Or.inl zero⟩) (Or.inl zero)
        (by rw [zero]; exact step) (fun _ => ok) (fun other => absurd zero other), rfl, rfl⟩
    · split at ok
      · rename_i calm
        split at ok
        · rename_i r' step
          refine ⟨_, .creator rest left allowed zero ?_ step ok, rfl, by rw [zero]⟩
          simpa using calm
        · cases ok
      · cases ok
  · have born : actor e ∈ w.r.spawned := by
      have := (inv.started _).mp began
      grind
    have open' : actor e ∉ w.y.completed := by
      intro done
      have := (inv.completed _ done).2.2.1
      rw [left] at this
      cases this
    have lives : w.isLive (actor e) := (inv.joined _ born).resolve_right open'
    have ok := inv.child _ lives open'
    rw [left] at ok
    cases e with
    | complete c =>
      simp only [childOk, Bool.and_eq_true, Option.isNone_iff_eq_none, List.isEmpty_iff] at ok
      obtain ⟨calm, rfl⟩ := ok
      exact ⟨_, .complete left ⟨lives, open'⟩ calm, rfl, rfl⟩
    | _ =>
      simp only [childOk] at ok
      split at ok
      · rename_i s' step
        exact ⟨_, .sect _ rest left allowed (fun n mem => by
          have := inv.envShare _ lives n mem
          exact ⟨this.1, Or.inr this.2⟩) (Or.inr ⟨lives, open'⟩) step
          (fun z => absurd z zero) (fun _ => ok), rfl, rfl⟩
      · cases ok

/-! ### 4. Every event keeps it -/

theorem sectionStep_cases {env : List Gen} {sec s' : Option Sect} {e : CEvent}
    (step : sectionStep env sec e = some s') :
    (∃ t m g, e = .lock t m g ∧ sec = none ∧ s' = some ⟨g, m, false, false⟩ ∧
      ∃ n ∈ env, n.mutex = m) ∨
    (∃ s s2, sec = some s ∧ s' = some s2 ∧ s2.guard = s.guard ∧ s2.mutex = s.mutex ∧
      (∀ y : Sync, y.advance e = y) ∧ lockGuard e = none) ∨
    (∃ t s, e = .unlock t s.guard ∧ sec = some s ∧ s.opened = false ∧ s' = none) := by
  unfold sectionStep at step
  split at step
  · split at step
    · rename_i t m g found
      simp only [List.any_eq_true, beq_iff_eq] at found
      simp only [Option.some.injEq] at step
      exact Or.inl ⟨t, m, g, rfl, rfl, step.symm, found⟩
    · cases step
  all_goals first
    | (split at step
       · rename_i s _ _ _
         simp only [Option.some.injEq] at step
         subst step
         first
           | exact Or.inr (Or.inl ⟨_, _, rfl, rfl, rfl, rfl, fun _ => rfl, rfl⟩)
           | (rename_i ok
              simp only [Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true'] at ok
              obtain ⟨rfl, closed⟩ := ok
              exact Or.inr (Or.inr ⟨_, _, rfl, rfl, closed, rfl⟩))
       · cases step)
    | cases step

theorem guardsOf_cons (e : CEvent) (rest : List CEvent) :
    guardsOf (e :: rest) = (lockGuard e).toList ++ guardsOf rest := by
  cases h : lockGuard e <;> simp [guardsOf, h]

theorem inv_sect {body : TaskId → List CEvent} {w : World} (inv : Inv body w)
    {e : CEvent} {s' : Option Sect} (env : List Gen) (rest : List CEvent)
    (left : w.rem (actor e) = e :: rest) (allowed : w.y.enabled e = true)
    (known : ∀ n ∈ env, n ∈ w.r.gens ∧
      (actor e = 0 ∨ (actor e, Share.mk n.buffer n.mutex) ∈ w.r.shares))
    (active : actor e = 0 ∨ w.isLive (actor e) ∧ actor e ∉ w.y.completed)
    (step : sectionStep env (w.sec (actor e)) e = some s')
    (creatorTail : actor e = 0 → creatorOk body w.r s' rest = true)
    (childTail : actor e ≠ 0 → childOk (w.env (actor e)) s' rest = true) :
    Inv body { w with
        sec := assign w.sec (actor e) s'
        y := w.y.advance e
        minted := (lockGuard e).toList ++ w.minted
        rem := assign w.rem (actor e) rest } := by
  have ownLeft := inv.own (actor e)
  have freshLeft := inv.fresh (actor e)
  have distinctLeft := inv.distinct (actor e)
  rw [left] at ownLeft freshLeft distinctLeft
  rw [guardsOf_cons] at freshLeft distinctLeft
  have completedSame : (w.y.advance e).completed = w.y.completed ∧
      (w.y.advance e).started = w.y.started := by
    rcases sectionStep_cases step with ⟨t, m, g, rfl, _⟩ | ⟨_, _, _, _, _, _, same, _⟩ |
      ⟨t, s, rfl, _⟩
    · exact ⟨rfl, rfl⟩
    · rw [same]; exact ⟨rfl, rfl⟩
    · exact ⟨rfl, rfl⟩
  constructor
  case own => intro t x mem; have := inv.own t; simp only [assign] at mem; grind
  case creator => have := inv.creator; simp only [assign]; grind
  case child =>
    intro c lives running
    have := inv.child c lives
    simp only [assign]
    have := inv.live
    simp only [World.isLive] at lives
    grind
  case completed =>
    intro c mem
    have := inv.completed c
    have := left
    simp only [assign]
    grind
  case joined => intro c mem; rw [show _ = _ from completedSame.1]; exact inv.joined c mem
  case unborn =>
    intro c nonzero unborn
    have := inv.unborn c nonzero unborn
    have := inv.live
    simp only [assign]
    simp only [World.isLive] at active
    grind
  case promised =>
    intro c nonzero unborn some'
    obtain ⟨p, sc, shares, mem⟩ := inv.promised c nonzero unborn some'
    refine ⟨p, sc, shares, ?_⟩
    have : e ≠ .spawn p sc c shares := by
      rintro rfl
      simp [sectionStep] at step
    simp only [assign]
    grind
  case started => intro t; rw [show _ = _ from completedSame.2]; exact inv.started t
  case live => exact inv.live
  case envShare => exact inv.envShare
  case share => exact inv.share
  case gen => exact inv.gen
  case genUnique => exact inv.genUnique
  case custody => exact inv.custody
  case scopes => exact inv.scopes
  case scopesDistinct => exact inv.scopesDistinct
  case fresh =>
    intro t g mem
    have := inv.fresh t g
    have := inv.apart t (actor e)
    rw [left, guardsOf_cons] at this
    simp only [assign] at mem
    grind
  case distinct =>
    intro t
    have := inv.distinct t
    simp only [assign]
    grind
  case apart =>
    intro t t' ne g mem
    have a := inv.apart t t' ne g
    simp only [assign] at mem ⊢
    by_cases h : t = actor e
    · subst h
      rw [left, guardsOf_cons] at a
      grind
    · by_cases h' : t' = actor e
      · subst h'
        rw [left, guardsOf_cons] at a
        grind
      · grind
  all_goals
    have held := inv.secHeld
    have holders := inv.heldSec
    have unique := inv.secUnique
    have gens := inv.secGen
    rcases sectionStep_cases step with ⟨t, m, g, rfl, was, rfl, n, mem, hn⟩ |
      ⟨s, s2, was, rfl, hg, hm, same, none⟩ | ⟨t, s, rfl, was, _, rfl⟩
  case secHeld.inr.inl =>
    intro t' s'' at'
    simp only [assign] at at'
    simp only [same]
    generalize actor e = a at *
    grind
  case heldSec.inr.inl =>
    intro m' g' at'
    simp only [assign]
    simp only [same] at at'
    generalize actor e = a at *
    grind
  case secUnique.inr.inl =>
    intro t1 s1 t2 s2' h1 h2 same'
    simp only [assign] at h1 h2
    generalize actor e = a at *
    grind
  case secGen.inr.inl =>
    intro t' s'' at'
    simp only [assign] at at'
    generalize actor e = a at *
    grind
  case secHeld.inl | secHeld.inr.inr =>
    intro t' s'' at'
    simp only [assign] at at'
    simp only [actor, Sync.advance, lockGuard] at *
    grind
  case heldSec.inl | heldSec.inr.inr =>
    intro m' g' at'
    simp only [assign]
    simp only [actor, Sync.advance] at *
    grind
  case secUnique.inl | secUnique.inr.inr =>
    intro t1 s1 t2 s2' h1 h2 same'
    simp only [assign] at h1 h2
    simp only [Sync.enabled, Bool.and_eq_true, Bool.not_eq_true', List.any_eq_false] at allowed
    simp only [actor, lockGuard] at *
    grind
  case secGen.inl | secGen.inr.inr =>
    intro t' s'' at'
    simp only [assign] at at'
    simp only [actor] at *
    grind

theorem inv_complete {body : TaskId → List CEvent} {w : World} (inv : Inv body w)
    {c : TaskId} (_left : w.rem c = [.complete c])
    (active : w.isLive c ∧ c ∉ w.y.completed) (calm : w.sec c = none) :
    Inv body { w with y := w.y.advance (.complete c), rem := assign w.rem c [] } := by
  have lives := inv.live
  have done := inv.completed
  obtain ⟨⟨sc, mem⟩, running⟩ := active
  have facts := lives c sc mem
  constructor
  case own => intro t x mem; have := inv.own t; simp only [assign] at mem; grind
  case creator => have := inv.creator; simp only [assign]; grind
  case child =>
    intro c' lives running
    have := inv.child c' lives
    simp only [assign, Sync.advance] at running ⊢
    grind
  case completed => intro c' mem; simp only [Sync.advance, assign] at mem ⊢; grind
  case joined => intro c' mem; have := inv.joined c' mem; simp only [Sync.advance, World.isLive] at *; grind
  case unborn => intro c' nonzero unborn; have := inv.unborn c'; simp only [assign]; grind
  case promised =>
    intro c' nonzero unborn some'
    obtain ⟨p, sc, shares, mem⟩ := inv.promised c' nonzero unborn some'
    refine ⟨p, sc, shares, ?_⟩
    simp only [assign]
    grind
  case started => exact inv.started
  case fresh => intro t g mem; have := inv.fresh t g; simp only [assign] at mem; grind [guardsOf]
  case distinct => intro t; have := inv.distinct t; simp only [assign]; grind [guardsOf]
  case apart =>
    intro t t' ne g mem
    have := inv.apart t t' ne g
    simp only [assign] at mem ⊢
    grind [guardsOf]
  case live => exact lives
  case envShare => exact inv.envShare
  case share => exact inv.share
  case gen => exact inv.gen
  case genUnique => exact inv.genUnique
  case custody => exact inv.custody
  case scopes => exact inv.scopes
  case scopesDistinct => exact inv.scopesDistinct
  case secHeld => exact inv.secHeld
  case heldSec => exact inv.heldSec
  case secUnique => exact inv.secUnique
  case secGen => exact inv.secGen

/-- What each event of the creator requires and does. -/
theorem creatorStep_cases {body : TaskId → List CEvent} {r r' : Creator} {e : CEvent}
    (step : creatorStep body r e = some r') :
    (∃ b, e = .acquire b ∧ b ∉ r.acquired ∧
      r' = { r with acquired := b :: r.acquired, custody := b :: r.custody }) ∨
    (∃ t sc, e = .enterScope t sc ∧ sc ∉ r.entered ∧
      r' = { r with entered := sc :: r.entered, scopes := sc :: r.scopes }) ∨
    (∃ t sc tail, e = .exitScope t sc ∧ r.scopes = sc :: tail ∧
      (∀ c sc', (c, sc') ∈ r.live → sc' ≠ sc) ∧ r' = { r with scopes := tail }) ∨
    (∃ t m b i, e = .protect t m b i ∧ b ∈ r.custody ∧ m ∉ r.minted ∧
      (∀ n ∈ r.gens, n.buffer ≠ b) ∧
      r' = { r with minted := m :: r.minted, gens := ⟨m, b, i⟩ :: r.gens }) ∨
    (∃ p sc c shares tail, e = .spawn p sc c shares ∧ c ≠ 0 ∧ c ∉ r.spawned ∧
      r.scopes = sc :: tail ∧ (shares.map Share.buffer).Nodup ∧
      (∀ sh ∈ shares, ∃ n ∈ r.gens, n.mutex = sh.mutex ∧ n.buffer = sh.buffer) ∧
      childOk (envOf r.gens shares) none (body c) = true ∧
      r' = { r with spawned := c :: r.spawned, live := (c, sc) :: r.live
                    shares := shares.map (fun sh => (c, sh)) ++ r.shares }) ∨
    (∃ t b a, e = .access t b a none ∧ b ∈ r.custody ∧ (∀ n ∈ r.gens, n.buffer ≠ b) ∧
      r' = r) ∨
    (∃ p c sc, e = .join p c ∧ (c, sc) ∈ r.live ∧
      r' = { r with live := r.live.filter (fun p => p.1 != c)
                    shares := r.shares.filter (fun p => p.1 != c) }) ∨
    (∃ t m, e = .unprotect t m ∧ (∃ n ∈ r.gens, n.mutex = m) ∧
      (∀ c sh, (c, sh) ∈ r.shares → sh.mutex ≠ m) ∧
      r' = { r with gens := r.gens.filter (fun n => n.mutex != m) }) ∨
    (∃ t b, e = .drop t b ∧ b ∈ r.custody ∧ (∀ n ∈ r.gens, n.buffer ≠ b) ∧
      r' = { r with custody := r.custody.filter (fun x => x != b) }) := by
  unfold creatorStep at step
  split at step <;> try cases step
  all_goals
    split at step
    · rename_i ok
      simp only [Option.some.injEq] at step
      subst step
      simp only [Bool.and_eq_true, List.all_eq_true, List.any_eq_true, bne_iff_ne, beq_iff_eq,
        Bool.not_eq_true', List.contains_iff_mem, decide_eq_true_eq, ← Bool.not_eq_true,
        ne_eq] at ok
      first
        | exact Or.inl ⟨_, rfl, ok, rfl⟩
        | exact Or.inr (Or.inl ⟨_, _, rfl, ok, rfl⟩)
        | (obtain ⟨head, idle⟩ := ok
           obtain ⟨tail, eq⟩ := List.head?_eq_some_iff.mp head
           exact Or.inr (Or.inr (Or.inl ⟨_, _, tail, rfl, eq,
             fun c sc' mem => idle (c, sc') mem, by simp [eq]⟩)))
        | exact Or.inr (Or.inr (Or.inr (Or.inl
            ⟨_, _, _, _, rfl, ok.1.1, ok.1.2, ok.2, rfl⟩)))
        | (obtain ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩ := ok
           obtain ⟨tail, eq⟩ := List.head?_eq_some_iff.mp h3
           exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
             ⟨_, _, _, _, tail, rfl, h1, h2, eq, h4, h5, h6, rfl⟩)))))
        | exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
            ⟨_, _, _, rfl, ok.1, ok.2, rfl⟩)))))
        | (obtain ⟨⟨c, sc⟩, mem, rfl⟩ := ok
           exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
             ⟨_, _, sc, rfl, mem, rfl⟩)))))))
        | exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
            ⟨_, _, rfl, ok.1, fun c sh mem => ok.2 (c, sh) mem, rfl⟩)))))))
        | exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr
            ⟨_, _, rfl, ok.1, ok.2, rfl⟩)))))))
    · cases step

theorem mem_envOf {gens : List Gen} {shares : List Share} {n : Gen}
    (mem : n ∈ envOf gens shares) : n ∈ gens ∧ Share.mk n.buffer n.mutex ∈ shares := by
  simp only [envOf, List.mem_filter, List.any_eq_true, Bool.and_eq_true, beq_iff_eq] at mem
  obtain ⟨gen, ⟨b, m⟩, sh, rfl, rfl⟩ := mem
  exact ⟨gen, sh⟩

set_option maxHeartbeats 2000000 in
theorem inv_creator {body : TaskId → List CEvent} {w : World} (inv : Inv body w)
    {e : CEvent} {r' : Creator} (rest : List CEvent)
    (left : w.rem 0 = e :: rest) (allowed : w.y.enabled e = true)
    (zero : actor e = 0) (calm : w.sec 0 = none ∨ unguarded e = true)
    (step : creatorStep body w.r e = some r')
    (tail : creatorOk body r' (w.sec 0) rest = true) :
    Inv body { w with
        r := r'
        env := envAfter w e
        y := w.y.advance e
        rem := assign w.rem 0 rest } := by
  have fresh' := inv.fresh 0
  have distinct' := inv.distinct 0
  have own' := inv.own 0
  have unlocked : lockGuard e = none := by
    unfold creatorStep at step
    split at step <;> first | rfl | cases step
  rw [left] at fresh' distinct' own'
  rw [guardsOf_cons, unlocked] at fresh' distinct'
  have live := inv.live
  have share := inv.share
  have gen := inv.gen
  have custody := inv.custody
  have scopes := inv.scopes
  have entered := inv.scopesDistinct
  have genUnique := inv.genUnique
  have completed := inv.completed
  have joined := inv.joined
  have secGen := inv.secGen
  have unborn := inv.unborn
  have envShare := inv.envShare
  have started := inv.started
  have child := inv.child
  constructor
  case own => intro t x mem; have := inv.own t; simp only [assign] at mem; grind
  case creator => simpa [assign] using tail
  case fresh =>
    intro t g mem; have := inv.fresh t g; simp only [assign] at mem; grind
  case distinct => intro t; have := inv.distinct t; simp only [assign]; grind
  case apart =>
    intro t t' ne g mem
    have a := inv.apart t t' ne g
    simp only [assign] at mem ⊢
    by_cases h : t = 0
    · subst h
      rw [left, guardsOf_cons] at a
      grind
    · by_cases h' : t' = 0
      · subst h'
        rw [left, guardsOf_cons] at a
        grind
      · grind
  case secUnique => exact inv.secUnique
  case promised =>
    intro c nonzero unborn' some'
    have grows : ∀ x ∈ w.r.spawned, x ∈ r'.spawned := by
      rcases creatorStep_cases step with h | h | h | h | h | h | h | h | h <;> grind
    obtain ⟨p, sc, shares, mem⟩ :=
      inv.promised c nonzero (fun h => unborn' (grows c h)) some'
    refine ⟨p, sc, shares, ?_⟩
    rw [left] at mem
    rcases List.mem_cons.mp mem with rfl | mem
    · exact absurd (by rcases creatorStep_cases step with h | h | h | h | h | h | h | h | h <;>
        grind) unborn'
    · simpa [assign] using mem
  all_goals
    simp only [World.isLive] at *
    rcases creatorStep_cases step with ⟨b, rfl, h1, rfl⟩ | ⟨t, sc, rfl, h1, rfl⟩ |
      ⟨t, sc, tl, rfl, h1, h2, rfl⟩ | ⟨t, m, b, i, rfl, h1, h2, h3, rfl⟩ |
      ⟨p, sc, c, shares, tl, rfl, h1, h2, h3, h4, h5, h6, rfl⟩ | ⟨t, b, a, rfl, h1, h2, rfl⟩ |
      ⟨p, c, sc, rfl, h1, rfl⟩ | ⟨t, m, rfl, h1, h2, rfl⟩ | ⟨t, b, rfl, h1, h2, rfl⟩
    all_goals
      try simp only [unguarded, Bool.false_eq_true, or_false, or_true] at calm
      try simp only [Sync.enabled, Bool.and_eq_true, List.contains_iff_mem, Bool.and_true] at allowed
      try simp only [Sync.advance, envAfter]
      have := inv.secHeld
      have := inv.heldSec
      have envMem := @mem_envOf
      first
        | assumption
        | ((try simp only [assign]); grind)

/-- **Every event of an interleaving keeps the invariant.** -/
theorem inv_act {body : TaskId → List CEvent} {w w' : World} {e : CEvent}
    (inv : Inv body w) (act : Act body w e w') : Inv body w' := by
  cases act with
  | sect env rest left allowed known active step creatorTail childTail =>
    exact inv_sect inv env rest left allowed known active step creatorTail childTail
  | creator rest left allowed zero calm step tail =>
    exact inv_creator inv rest left allowed zero calm step tail
  | complete left active calm => exact inv_complete inv left active calm

/-- The start of a path. -/
def World.start (path : List CEvent) : World := { rem := bodyOf path }

private theorem same_event {path : List CEvent} (nodup : (guardsOf path).Nodup) :
    ∀ x ∈ path, ∀ y ∈ path, ∀ g, lockGuard x = some g → lockGuard y = some g → x = y := by
  induction path with
  | nil => intro x mem; cases mem
  | cons e path ih =>
    rw [guardsOf_cons] at nodup
    have mem : ∀ x ∈ path, ∀ g, lockGuard x = some g → g ∈ guardsOf path :=
      fun x mem g h => List.mem_filterMap.mpr ⟨x, mem, h⟩
    grind

/-- A disciplined path starts well. -/
theorem inv_start {path : List CEvent} (ok : disciplined path = true) :
    Inv (bodyOf path) (World.start path) := by
  simp only [disciplined, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true,
    Bool.or_eq_true, beq_iff_eq] at ok
  obtain ⟨⟨nodup, created⟩, runs⟩ := ok
  have memBody : ∀ t e, e ∈ bodyOf path t ↔ e ∈ path ∧ actor e = t := by
    intro t e; simp [bodyOf]
  constructor <;> simp only [World.start, World.isLive]
  case own => intro t e mem; exact ((memBody t e).mp mem).2
  case creator => exact runs
  case promised =>
    intro c nonzero _ some'
    obtain ⟨e, mem⟩ := List.exists_mem_of_ne_nil _ some'
    obtain ⟨inPath, rfl⟩ := (memBody c e).mp mem
    have := (created e inPath).resolve_left nonzero
    simp only [creates, List.any_eq_true] at this
    obtain ⟨x, hx, is⟩ := this
    split at is
    · rename_i p sc c shares
      simp only [Bool.and_eq_true, beq_iff_eq] at is
      obtain ⟨rfl, rfl⟩ := is
      exact ⟨_, _, _, (memBody 0 _).mpr ⟨hx, rfl⟩⟩
    · cases is
  case distinct =>
    intro t
    exact nodup.sublist (List.filter_sublist.filterMap _)
  case apart =>
    intro t t' ne g mem mem'
    simp only [guardsOf, List.mem_filterMap] at mem mem'
    obtain ⟨x, hx, gx⟩ := mem
    obtain ⟨y, hy, gy⟩ := mem'
    have hx := (memBody t x).mp hx
    have hy := (memBody t' y).mp hy
    exact ne (hx.2 ▸ hy.2 ▸ congrArg actor (same_event nodup x hx.1 y hy.1 g gx gy))
  all_goals simp [Sync.initial]

/-! ### 5. No order of a disciplined path is stuck -/

/-- **While events remain, some task can perform its next one.** -/
theorem progress {body : TaskId → List CEvent} {w : World} (inv : Inv body w) :
    (∀ t, w.rem t = []) ∨
      ∃ e rest, w.rem (actor e) = e :: rest ∧ w.y.enabled e = true := by
  have started := inv.started
  -- The next event of a task that is inside a section never waits.
  have inside : ∀ {env : List Gen} {s : Sect} {s' : Option Sect} {e : CEvent},
      sectionStep env (some s) e = some s' → actor e ∈ w.y.started →
        w.y.enabled e = true := by
    intro env s s' e step began
    cases e <;> simp_all [sectionStep, Sync.enabled]
  -- With no generation held, a child that has not completed can move.
  have childMoves : ∀ c, w.isLive c → c ∉ w.y.completed →
      (w.sec c = none → w.y.held = []) →
        ∃ e rest, w.rem (actor e) = e :: rest ∧ w.y.enabled e = true := by
    intro c lives running quiet
    have ok := inv.child c lives running
    obtain ⟨sc, mem⟩ := lives
    have born := (inv.live c sc mem).2.1
    cases left : w.rem c with
    | nil => rw [left] at ok; simp [childOk] at ok
    | cons e rest =>
      have who := inv.own c e (by rw [left]; exact List.mem_cons_self)
      have began : actor e ∈ w.y.started := (started _).mpr (Or.inr (who ▸ born))
      refine ⟨e, rest, by rw [who, left], ?_⟩
      rw [left] at ok
      cases at' : w.sec c with
      | none =>
        have quiet := quiet at'
        rw [at'] at ok
        cases e <;> simp_all [childOk, sectionStep, Sync.enabled]
      | some s =>
        rw [at'] at ok
        cases e <;> simp only [childOk] at ok
        case complete => simp at ok
        all_goals
          split at ok
          · rename_i step; exact inside step began
          · cases ok
  have zero : (0 : TaskId) ∈ w.y.started := (started 0).mpr (Or.inl rfl)
  have ok := inv.creator
  by_cases busy : ∃ t s, w.sec t = some s
  · obtain ⟨t, s, at'⟩ := busy
    right
    by_cases creator : t = 0
    · subst creator
      cases left : w.rem 0 with
      | nil => rw [left, at'] at ok; simp [creatorOk] at ok
      | cons e rest =>
        have who := inv.own 0 e (by rw [left]; exact List.mem_cons_self)
        refine ⟨e, rest, by rw [who, left], ?_⟩
        rw [left, at'] at ok
        simp only [creatorOk] at ok
        split at ok
        · rename_i step; exact inside step (who ▸ zero)
        · cases e <;> simp_all [unguarded, Sync.enabled]
    · obtain ⟨n, _, _, declared⟩ := inv.secGen t s at'
      have lives := (inv.share _ _ (declared.resolve_left creator)).1
      refine childMoves t lives ?_ (by rw [at']; exact fun h => by cases h)
      intro done
      have := (inv.completed t done).2.2.2
      rw [at'] at this
      cases this
  · have none' : ∀ t, w.sec t = none := by
      intro t
      cases h : w.sec t with
      | none => rfl
      | some s => exact absurd ⟨t, s, h⟩ busy
    have quiet : w.y.held = [] := by
      cases h : w.y.held with
      | nil => rfl
      | cons p rest =>
        obtain ⟨t, s, at', _⟩ := inv.heldSec p.1 p.2 (by rw [h]; exact List.mem_cons_self)
        exact absurd ⟨t, s, at'⟩ busy
    cases left : w.rem 0 with
    | nil =>
      left
      rw [left, none' 0] at ok
      simp only [creatorOk, Creator.finished, Option.isNone_none, Bool.true_and,
        Bool.and_eq_true, List.isEmpty_iff] at ok
      intro t
      by_cases creator : t = 0
      · rw [creator, left]
      · by_cases born : t ∈ w.r.spawned
        · rcases inv.joined t born with ⟨sc, mem⟩ | done
          · rw [ok.2] at mem; cases mem
          · exact (inv.completed t done).2.2.1
        · rw [(inv.unborn t creator born).1]
          cases h : body t with
          | nil => rfl
          | cons x xs =>
            obtain ⟨_, _, _, mem⟩ := inv.promised t creator born (by rw [h]; simp)
            rw [left] at mem
            cases mem
    | cons e rest =>
      right
      have who := inv.own 0 e (by rw [left]; exact List.mem_cons_self)
      by_cases waits : ∃ p c, e = .join p c ∧ c ∉ w.y.completed
      · obtain ⟨p, c, rfl, running⟩ := waits
        rw [left, none' 0] at ok
        simp only [creatorOk, sectionStep, creatorStep] at ok
        split at ok
        · split at ok
          · rename_i r' step
            split at step
            · rename_i found
              simp only [List.any_eq_true, beq_iff_eq] at found
              obtain ⟨⟨c', sc⟩, mem, rfl⟩ := found
              exact childMoves c' ⟨sc, mem⟩ running (fun _ => quiet)
            · cases step
          · cases ok
        · cases ok
      · refine ⟨e, rest, by rw [who, left], ?_⟩
        cases e <;> simp_all [Sync.enabled]

/-- What an interleaving's own bookkeeping and the world's agree on. -/
structure Tracks (y : Sync) (ts : Threads) (w : World) : Prop where
  sync : w.y = y
  rem : ∀ t, w.rem t = remOf ts t
  separate : Separate ts

theorem tracks_start (path : List CEvent) :
    Tracks Sync.initial (threadsOf path) (World.start path) :=
  ⟨rfl, fun t => (remOf_threadsOf path t).symm, separate_threadsOf path⟩

/-- One event of an interleaving is one admitted event of the world. -/
theorem act_of_step {body : TaskId → List CEvent} {y : Sync} {before after : Threads}
    {e : CEvent} {rest : List CEvent} {w : World} (inv : Inv body w)
    (tracks : Tracks y (before ++ (e :: rest) :: after) w) (allowed : y.enabled e = true) :
    ∃ w', Act body w e w' ∧ Tracks (y.advance e) (before ++ rest :: after) w' := by
  obtain ⟨rfl, rem, separate⟩ := tracks
  obtain ⟨head, others⟩ := remOf_step separate
  obtain ⟨w', act, sync, rem'⟩ :=
    act_of_enabled inv (by rw [rem, head]) allowed
  refine ⟨w', act, sync, ?_, separate_step separate⟩
  intro t
  rw [rem']
  by_cases same : t = actor e
  · simp [assign, same]
  · simp [assign, same, rem, others t same]

/-- **No reachable point of a disciplined path is stuck**, for a path of any
size: the interleaving is over, or some task can perform its next event. -/
theorem aDisciplinedPathIsNeverStuck {path tr : List CEvent} {y : Sync} {ts : Threads}
    (ok : disciplined path = true)
    (reached : Reaches Sync.initial (threadsOf path) tr y ts) :
    (∀ t ∈ ts, t = []) ∨ ∃ e next, (e, next) ∈ moves y ts := by
  have go : ∀ {y y' : Sync} {ts ts' : Threads} {tr : List CEvent} {w : World},
      Reaches y ts tr y' ts' → Inv (bodyOf path) w → Tracks y ts w →
        ∃ w', Inv (bodyOf path) w' ∧ Tracks y' ts' w' := by
    intro y y' ts ts' tr w reached
    induction reached generalizing w with
    | here => exact fun inv tracks => ⟨w, inv, tracks⟩
    | step allowed _ ih =>
      intro inv tracks
      obtain ⟨w', act, tracks'⟩ := act_of_step inv tracks allowed
      exact ih (inv_act inv act) tracks'
  obtain ⟨w, inv, sync, rem, separate⟩ := go reached (inv_start ok) (tracks_start path)
  rcases progress inv with done | ⟨e, rest, left, allowed⟩
  · exact Or.inl (finished_of_remOf (fun t => by rw [← rem, done t]))
  · obtain ⟨next, mem⟩ := head_of_remOf separate (by rw [← rem]; exact left)
    exact Or.inr ⟨e, next, List.mem_filter.mpr ⟨mem, by rw [← sync]; exact allowed⟩⟩

end QCore.TaskMutexDiscipline
