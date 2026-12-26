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

import QCore.TaskMutexEmission

/-! # Every interleaving of a task-mutex path (card MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION)

`qcore_core::task_mutex_interleaving` emits `source.task-mutex.v1`'s program
without the turn protocol only after it has checked every interleaving the
program allows. This module models that enumeration.

An interleaving (`Runs`) is a merge of the tasks' own event sequences in which
a child performs nothing before its spawn, a lock is performed only while the
generation is free, and a join only after the child's completion.

* `everyInterleavingIsExplored`: the enumeration misses none.
* `everyInterleavingIsAdmitted`: so a check that admits every enumerated order
  admits every interleaving.
* `aReachablePointIsNotStuck`: when the enumeration found no dead end, every
  point an interleaving can reach is its end or allows a next event.
* `acquisitionsAreSeparatedByARelease`: in every interleaving, two
  acquisitions of one generation have the first one's release between them.
* CT46's five orders, each admitted by the custody kernel and by the mutex
  model, and a reachable point at which its two tasks contend.

## Not proved here

This is a statement about event orders, not a refinement theorem about C. That
the emitted C performs only these orders rests on C11's guarantee for programs
without data races, on each statement performing the event it is rendered from,
and on the Rust enumeration being this one; review and the controls keep these
(constraint 28). A waiting task performs no event, so waiting time and fairness
are outside the model. `aReachablePointIsNotStuck` is about one finite set of
orders and not a deadlock-freedom result for the language. -/

namespace QCore.TaskMutexInterleaving

open QCore.Concurrency.MutexInvariant
open QCore.TaskMutexShare
open QCore.TaskMutexShareSource
open QCore.TaskMutexEmission

/-! ### 1. Synchronization and interleavings -/

/-- What orders the tasks: `task_mutex_interleaving::Sync`. -/
structure Sync where
  held : List (MutexId × GuardId)
  started : List TaskId
  completed : List TaskId
  deriving DecidableEq, Repr

/-- Only the creator has started. -/
def Sync.initial : Sync := ⟨[], [0], []⟩

/-- `Sync::enabled`: whether the event's task can perform it now. -/
def Sync.enabled (y : Sync) (e : CEvent) : Bool :=
  y.started.contains (actor e) &&
    match e with
    | .lock _ m _ => !y.held.any (fun h => h.1 == m)
    | .join _ c => y.completed.contains c
    | _ => true

/-- `Sync::waits`: a started task's next event is the acquisition of a held
generation. -/
def Sync.waits (y : Sync) (e : CEvent) : Bool :=
  y.started.contains (actor e) &&
    match e with
    | .lock _ m _ => y.held.any (fun h => h.1 == m)
    | _ => false

/-- `Sync::advance`. -/
def Sync.advance (y : Sync) : CEvent → Sync
  | .lock _ m g => { y with held := (m, g) :: y.held }
  | .unlock _ g => { y with held := y.held.filter (fun h => h.2 != g) }
  | .spawn _ _ c _ => { y with started := c :: y.started }
  | .complete c => { y with completed := c :: y.completed }
  | _ => y

/-- Each task's remaining events, in its own order. -/
abbrev Threads := List (List CEvent)

/-- One interleaving of `ts` from `y`: some task whose next event is enabled
performs it, until no event remains. -/
inductive Runs : Sync → Threads → List CEvent → Prop where
  | done {y : Sync} {ts : Threads} (finished : ∀ t ∈ ts, t = []) : Runs y ts []
  | step {y : Sync} {before after : Threads} {e : CEvent} {rest tr : List CEvent}
      (allowed : y.enabled e = true)
      (next : Runs (y.advance e) (before ++ rest :: after) tr) :
      Runs y (before ++ (e :: rest) :: after) (e :: tr)

/-- A point some interleaving reaches, with the events performed so far. -/
inductive Reaches : Sync → Threads → List CEvent → Sync → Threads → Prop where
  | here {y : Sync} {ts : Threads} : Reaches y ts [] y ts
  | step {y y' : Sync} {before after ts' : Threads} {e : CEvent} {rest tr : List CEvent}
      (allowed : y.enabled e = true)
      (next : Reaches (y.advance e) (before ++ rest :: after) tr y' ts') :
      Reaches y (before ++ (e :: rest) :: after) (e :: tr) y' ts'

/-! ### 2. The enumeration -/

/-- Every task's next event, with what remains after it. -/
def heads : Threads → List (CEvent × Threads)
  | [] => []
  | [] :: ts => (heads ts).map (fun p => (p.1, [] :: p.2))
  | (e :: rest) :: ts =>
      (e, rest :: ts) :: (heads ts).map (fun p => (p.1, (e :: rest) :: p.2))

def moves (y : Sync) (ts : Threads) : List (CEvent × Threads) :=
  (heads ts).filter (fun p => y.enabled p.1)

def size (ts : Threads) : Nat := (ts.map List.length).sum

/-- `Explorer::explore`, by the number of events that remain. -/
def explore : Nat → Sync → Threads → List (List CEvent)
  | 0, _, _ => [[]]
  | n + 1, y, ts =>
      (moves y ts).flatMap (fun p => (explore n (y.advance p.1) p.2).map (p.1 :: ·))

/-- No order reaches a point at which events remain and none is enabled. -/
def neverStuck : Nat → Sync → Threads → Bool
  | 0, _, _ => true
  | n + 1, y, ts =>
      !(moves y ts).isEmpty &&
        (moves y ts).all (fun p => neverStuck n (y.advance p.1) p.2)

theorem mem_heads {ts : Threads} {p : CEvent × Threads} :
    p ∈ heads ts ↔ ∃ before rest after,
      ts = before ++ (p.1 :: rest) :: after ∧ p.2 = before ++ rest :: after := by
  induction ts generalizing p with
  | nil => simp [heads]
  | cons t ts ih =>
    have tail : ∀ q, (q ∈ (heads ts).map (fun p => (p.1, t :: p.2))) ↔
        ∃ before rest after, t :: ts = (t :: before) ++ (q.1 :: rest) :: after ∧
          q.2 = (t :: before) ++ rest :: after := by
      intro q
      simp only [List.mem_map]
      constructor
      · rintro ⟨r, mem, rfl⟩
        obtain ⟨before, rest, after, split, left⟩ := ih.mp mem
        exact ⟨before, rest, after, by simp [← split], by simp [left]⟩
      · rintro ⟨before, rest, after, split, left⟩
        refine ⟨(q.1, before ++ rest :: after), ih.mpr ⟨before, rest, after, ?_, rfl⟩, ?_⟩
        · simpa using split
        · exact Prod.ext rfl (by simp [left])
    cases t with
    | nil =>
      simp only [heads]
      rw [tail]
      constructor
      · rintro ⟨before, rest, after, h⟩
        exact ⟨[] :: before, rest, after, h⟩
      · rintro ⟨before, rest, after, split, left⟩
        cases before with
        | nil => simp at split
        | cons b before =>
          simp only [List.cons_append, List.cons.injEq] at split
          obtain ⟨rfl, split⟩ := split
          exact ⟨before, rest, after, by simp [split], left⟩
    | cons e own =>
      simp only [heads, List.mem_cons]
      rw [tail]
      constructor
      · rintro (rfl | ⟨before, rest, after, h⟩)
        · exact ⟨[], own, ts, rfl, rfl⟩
        · exact ⟨(e :: own) :: before, rest, after, h⟩
      · rintro ⟨before, rest, after, split, left⟩
        cases before with
        | nil =>
          simp only [List.nil_append, List.cons.injEq] at split
          obtain ⟨⟨first, rfl⟩, rfl⟩ := split
          exact Or.inl (Prod.ext first.symm left)
        | cons b before =>
          simp only [List.cons_append, List.cons.injEq] at split
          obtain ⟨rfl, split⟩ := split
          exact Or.inr ⟨before, rest, after, by simp [split], left⟩

private theorem size_split (before after : Threads) (e : CEvent) (rest : List CEvent) :
    size (before ++ (e :: rest) :: after) = size (before ++ rest :: after) + 1 := by
  simp [size]
  omega

private theorem size_zero {ts : Threads} (finished : ∀ t ∈ ts, t = []) : size ts = 0 := by
  induction ts with
  | nil => rfl
  | cons t ts ih =>
    have own := finished t List.mem_cons_self
    have others := ih (fun u mem => finished u (List.mem_cons_of_mem _ mem))
    subst own
    simpa [size] using others

private theorem finished_of_size {ts : Threads} (none : size ts = 0) : ∀ t ∈ ts, t = [] := by
  induction ts with
  | nil => intro t mem; cases mem
  | cons u ts ih =>
    simp only [size, List.map_cons, List.sum_cons] at none
    intro t mem
    rcases List.mem_cons.mp mem with rfl | mem
    · exact List.length_eq_zero_iff.mp (by omega)
    · exact ih (by simp only [size]; omega) t mem

/-- **The enumeration is exactly the interleavings.** -/
theorem explored_iff_runs : ∀ (n : Nat) (y : Sync) (ts : Threads) (tr : List CEvent),
    size ts = n → (tr ∈ explore n y ts ↔ Runs y ts tr) := by
  intro n
  induction n with
  | zero =>
    intro y ts tr none
    simp only [explore, List.mem_singleton]
    constructor
    · rintro rfl
      exact .done (finished_of_size none)
    · intro run
      cases run with
      | done _ => rfl
      | step _ _ => rw [size_split] at none; omega
  | succ n ih =>
    intro y ts tr count
    simp only [explore, moves, List.mem_flatMap, List.mem_filter, List.mem_map]
    constructor
    · rintro ⟨p, ⟨mem, allowed⟩, rest, explored, rfl⟩
      obtain ⟨before, own, after, split, left⟩ := mem_heads.mp mem
      subst split
      rw [size_split] at count
      rw [left] at explored
      exact .step allowed
        ((ih (y.advance p.1) (before ++ own :: after) rest (by omega)).mp explored)
    · intro run
      cases run with
      | done finished => rw [size_zero finished] at count; omega
      | @step _ before after e rest tr allowed next =>
        rw [size_split] at count
        exact ⟨(e, before ++ rest :: after),
          ⟨mem_heads.mpr ⟨before, rest, after, rfl, rfl⟩, allowed⟩, tr,
          (ih (y.advance e) (before ++ rest :: after) tr (by omega)).mpr next, rfl⟩

/-! ### 3. One checked path -/

/-- The tasks of a path, in the order they first act. -/
def tasksOf : List CEvent → List TaskId
  | [] => []
  | e :: rest => actor e :: (tasksOf rest).filter (fun t => t != actor e)

/-- `threads`: each task's own events. -/
def threadsOf (path : List CEvent) : Threads :=
  (tasksOf path).map (fun t => path.filter (fun e => actor e == t))

/-- `tr` is an interleaving of the path's tasks. -/
def Interleaving (path tr : List CEvent) : Prop :=
  Runs Sync.initial (threadsOf path) tr

/-- `interleavings`. -/
def interleavings (path : List CEvent) : List (List CEvent) :=
  explore (size (threadsOf path)) Sync.initial (threadsOf path)

/-- **No interleaving is missed.** -/
theorem everyInterleavingIsExplored {path tr : List CEvent} (run : Interleaving path tr) :
    tr ∈ interleavings path :=
  (explored_iff_runs _ _ _ _ rfl).mpr run

/-- And nothing else is enumerated. -/
theorem everyExploredOrderIsAnInterleaving {path tr : List CEvent}
    (mem : tr ∈ interleavings path) : Interleaving path tr :=
  (explored_iff_runs _ _ _ _ rfl).mp mem

/-- **Every interleaving is admitted**, by whatever check admitted each
enumerated one. In Rust the check is `check_task_mutex_share`. -/
theorem everyInterleavingIsAdmitted (admits : List CEvent → Bool) {path : List CEvent}
    (checked : (interleavings path).all admits = true) :
    ∀ tr, Interleaving path tr → admits tr = true :=
  fun tr run => List.all_eq_true.mp checked tr (everyInterleavingIsExplored run)

private theorem not_stuck {y y' : Sync} {ts ts' : Threads} {tr : List CEvent}
    (reached : Reaches y ts tr y' ts') :
    neverStuck (size ts) y ts = true →
      (∀ t ∈ ts', t = []) ∨ ∃ e next, (e, next) ∈ moves y' ts' := by
  induction reached with
  | @here y ts =>
    intro ok
    cases count : size ts with
    | zero => exact Or.inl (finished_of_size count)
    | succ n =>
      rw [count] at ok
      simp only [neverStuck, Bool.and_eq_true, Bool.not_eq_true',
        List.isEmpty_eq_false_iff_exists_mem] at ok
      obtain ⟨⟨e, next⟩, mem⟩ := ok.1
      exact Or.inr ⟨e, next, mem⟩
  | @step y _ before after _ e rest _ allowed _ ih =>
    intro ok
    rw [size_split] at ok
    simp only [neverStuck, Bool.and_eq_true] at ok
    exact ih (List.all_eq_true.mp ok.2 (e, before ++ rest :: after)
      (List.mem_filter.mpr ⟨mem_heads.mpr ⟨before, rest, after, rfl, rfl⟩, allowed⟩))

/-- **No reachable point is stuck**, when the enumeration found none that is:
the interleaving is over, or some task can perform its next event. -/
theorem aReachablePointIsNotStuck {path tr : List CEvent} {y : Sync} {ts : Threads}
    (ok : neverStuck (size (threadsOf path)) Sync.initial (threadsOf path) = true)
    (reached : Reaches Sync.initial (threadsOf path) tr y ts) :
    (∀ t ∈ ts, t = []) ∨ ∃ e next, (e, next) ∈ moves y ts :=
  not_stuck reached ok

/-! ### 4. What orders two critical sections -/

private theorem held_until_released {m : MutexId} {g : GuardId} {t : TaskId} {g' : GuardId}
    {post : List CEvent} :
    ∀ (mid : List CEvent) (y : Sync) (ts : Threads), (m, g) ∈ y.held →
      Runs y ts (mid ++ .lock t m g' :: post) → ∃ t', .unlock t' g ∈ mid
  | [], y, ts, held, run => by
      generalize shape : ([] ++ CEvent.lock t m g' :: post) = whole at run
      cases run with
      | done _ => simp at shape
      | step allowed _ =>
        simp only [List.nil_append, List.cons.injEq] at shape
        obtain ⟨rfl, _⟩ := shape
        simp only [Sync.enabled, Bool.and_eq_true, Bool.not_eq_true',
          List.any_eq_false] at allowed
        exact absurd (by simp) (allowed.2 (m, g) held)
  | e :: mid, y, ts, held, run => by
      generalize shape : (e :: mid ++ CEvent.lock t m g' :: post) = whole at run
      cases run with
      | done _ => simp at shape
      | step allowed next =>
        simp only [List.cons_append, List.cons.injEq] at shape
        obtain ⟨rfl, rfl⟩ := shape
        by_cases released : ∃ t', e = .unlock t' g
        · obtain ⟨t', rfl⟩ := released
          exact ⟨t', List.mem_cons_self⟩
        · have still : (m, g) ∈ (y.advance e).held := by
            cases e <;> simp only [Sync.advance] <;> try exact held
            · exact List.mem_cons_of_mem _ held
            · rename_i u g''
              refine List.mem_filter.mpr ⟨held, ?_⟩
              simp only [bne_iff_ne, ne_eq]
              rintro rfl
              exact released ⟨u, rfl⟩
          obtain ⟨t', mem⟩ := held_until_released mid _ _ still next
          exact ⟨t', List.mem_cons_of_mem _ mem⟩

/-- **Two acquisitions of one generation are separated by a release.** In every
interleaving, the first section's own release comes before the second
acquisition. That release and that acquisition are the synchronization that
orders the two sections in C. -/
theorem acquisitionsAreSeparatedByARelease {t t' : TaskId} {m : MutexId} {g g' : GuardId}
    {mid post : List CEvent} :
    ∀ (pre : List CEvent) {y : Sync} {ts : Threads},
      Runs y ts (pre ++ .lock t m g :: (mid ++ .lock t' m g' :: post)) →
        ∃ u, .unlock u g ∈ mid
  | [], y, ts, run => by
      generalize shape :
        ([] ++ CEvent.lock t m g :: (mid ++ .lock t' m g' :: post)) = whole at run
      cases run with
      | done _ => simp at shape
      | step _ next =>
        simp only [List.nil_append, List.cons.injEq] at shape
        obtain ⟨rfl, rfl⟩ := shape
        exact held_until_released mid _ _ (by simp [Sync.advance]) next
  | e :: pre, y, ts, run => by
      generalize shape :
        (e :: pre ++ CEvent.lock t m g :: (mid ++ .lock t' m g' :: post)) = whole at run
      cases run with
      | done _ => simp at shape
      | step _ next =>
        simp only [List.cons_append, List.cons.injEq] at shape
        obtain ⟨rfl, rfl⟩ := shape
        exact acquisitionsAreSeparatedByARelease pre next

/-! ### 5. CT46 -/

/-- Which task performs each event, in each of CT46's interleavings. Within a
task the order is fixed, so this names the interleaving. -/
def ct46Orders : List (List TaskId) :=
  -- BEGIN ct46Orders
  [
  [0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
  [0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0],
  [0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0],
  [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0]
  ]
  -- END ct46Orders

/-- CT46's normal path has exactly these interleavings.
`compiler/tests/task_mutex_contention.rs` requires the Rust enumeration of the
lowered path to equal the literal. -/
theorem ct46InterleavingOrders :
    (interleavings ct46TaskBufferTrace).map (fun tr => tr.map actor) = ct46Orders := by
  decide +kernel

/-- The mutex model's initial state for one Buffer: its creator holds its
custody and full authority over it. -/
def oneBuffer : State :=
  { holdings := [⟨.task 0, payload 1, fullAccess⟩], custody := [(1, 0)] }

/-- The custody kernel and the mutex model both admit the order. -/
def bothAdmit (tr : List CEvent) : Bool :=
  (krun ⟨[], [], []⟩ tr).isSome && (run oneBuffer (projectTrace tr)).isSome

/-- **Every interleaving of CT46's normal path, and of the path on which its
spawn fails, is admitted by the custody kernel and by the mutex model.** -/
theorem ct46EveryInterleavingIsAdmitted :
    (∀ tr, Interleaving ct46TaskBufferTrace tr → bothAdmit tr = true) ∧
      ∀ tr, Interleaving ct46SpawnFailsTrace tr → bothAdmit tr = true :=
  ⟨everyInterleavingIsAdmitted bothAdmit (by decide +kernel),
    everyInterleavingIsAdmitted bothAdmit (by decide +kernel)⟩

/-- No point of CT46's normal path is stuck. -/
theorem ct46IsNeverStuck :
    neverStuck (size (threadsOf ct46TaskBufferTrace)) Sync.initial
      (threadsOf ct46TaskBufferTrace) = true := by
  decide +kernel

/-- Whether some order reaches a point at which one task holds a generation
that another, started, task is about to acquire. -/
def contends : Nat → Sync → Threads → Bool
  | 0, _, _ => false
  | n + 1, y, ts =>
      (heads ts).any (fun p => y.waits p.1) ||
        (moves y ts).any (fun p => contends n (y.advance p.1) p.2)

private theorem contends_reaches : ∀ (n : Nat) (y : Sync) (ts : Threads),
    contends n y ts = true →
      ∃ tr y' ts', Reaches y ts tr y' ts' ∧ ∃ p ∈ heads ts', y'.waits p.1 = true := by
  intro n
  induction n with
  | zero => intro y ts h; simp [contends] at h
  | succ n ih =>
    intro y ts h
    simp only [contends, Bool.or_eq_true, List.any_eq_true] at h
    rcases h with waiting | ⟨p, mem, later⟩
    · exact ⟨[], y, ts, .here, waiting⟩
    · obtain ⟨mem, allowed⟩ := List.mem_filter.mp mem
      obtain ⟨before, rest, after, split, left⟩ := mem_heads.mp mem
      obtain ⟨tr, y', ts', reached, waiting⟩ := ih _ _ later
      subst split
      rw [left] at reached
      exact ⟨p.1 :: tr, y', ts', .step allowed reached, waiting⟩

/-- **The covered interleavings include contention**: CT46 reaches a point at
which one of its tasks holds the generation and the other is about to acquire
it. The serial program reaches none (`TaskMutexEmission.aRunningChildIsAlone`). -/
theorem ct46TasksContend :
    ∃ tr y ts, Reaches Sync.initial (threadsOf ct46TaskBufferTrace) tr y ts ∧
      ∃ p ∈ heads ts, y.waits p.1 = true :=
  contends_reaches (size (threadsOf ct46TaskBufferTrace)) _ _ (by decide +kernel)

end QCore.TaskMutexInterleaving
