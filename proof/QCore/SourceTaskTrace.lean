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

import QCore.TaskTraceMonitor

/-! Card CONF-SOURCE-TRACE-REFINEMENT, first slice: a lowering from a source
AST of the scoped-task route to its reference trace, and the theorem that every
accepted program's trace satisfies the F02 checks.

The fragment (`Program`) is one entry function whose body is one thread scope
holding a straight line of statements: allocate a `Buffer`, move an owned
`Buffer` into a new child, join a child, read, drop, and a final `i32` return.
Workers are leaf functions over one owned `Buffer` parameter, in the normal
form `Worker`. Programs are unbounded: any number of statements, names, workers
and children.

`lower` is both the acceptance decision (`none` refuses) and the trace of the
all-success run. The failure arms a concrete program must also have (a refused
allocation or creation) are not part of this AST, and their traces are not
described here.

This is a theorem about these Lean definitions. That the Rust frontend, checker
and reference run compute `lower` is measured on shared vectors
(`compiler/tests/source_task_trace_vectors.rs`), not proved, and nothing here is
about the emitted C. -/

namespace QCore.SourceTaskTrace

open QCore.TaskTraceRelation QCore.TaskTraceMonitor

/-! ## The source fragment -/

/-- How a leaf worker disposes of its owned parameter. -/
inductive Finish where
  /-- `return move buffer;` -/
  | keep
  /-- `drop buffer; return;` -/
  | release
  /-- `let v = qcore_buffer_read(buffer); drop buffer; return v;` -/
  | yield
  deriving DecidableEq, BEq, Repr

/-- A leaf worker: `reads` reads of its parameter, then its finish. -/
inductive Worker where
  | leaf (reads : Nat) (finish : Finish)
  deriving DecidableEq, BEq, Repr

/-- One entry statement. Names are the source's own binders. -/
inductive Stmt where
  /-- `let x = qcore_buffer_new(value)`, success arm. -/
  | alloc (x value : Nat)
  /-- `let h = spawn s WORKER(move x)`, success arm. -/
  | spawn (h worker x : Nat)
  /-- `let y = join move h?;` -/
  | join (y h : Nat)
  /-- `let y = qcore_buffer_read(x);` -/
  | read (y x : Nat)
  /-- `drop x;` -/
  | drop (x : Nat)
  deriving DecidableEq, BEq, Repr

/-- The entry's result. -/
inductive Ret where
  | lit (value : Nat)
  | var (x : Nat)
  deriving DecidableEq, BEq, Repr

structure Program where
  workers : List Worker
  body : List Stmt
  result : Ret
  deriving DecidableEq, BEq, Repr

/-! ## The checked lowering -/

/-- What a source name denotes. `spent` is a name whose value was consumed; it
never denotes anything again. -/
inductive Binding where
  | unbound
  | spent
  | unit
  | int (value : Nat)
  | buffer (generation value : Nat)
  | handle (child : Nat) (worker : Worker) (generation value : Nat)
  deriving DecidableEq, BEq, Repr

structure State where
  names : List Nat
  env : Nat → Binding
  nextGeneration : Nat
  nextChild : Nat

def initial : State := ⟨[], fun _ => .unbound, 1, 1⟩

def bind (env : Nat → Binding) (x : Nat) (value : Binding) : Nat → Binding :=
  fun y => if y = x then value else env y

/-- The first `i32` literal a `Buffer` or a result cannot hold. -/
def literalLimit : Nat := 2147483648

/-- A binding that still owes a release or a join. -/
def Binding.live : Binding → Bool
  | .buffer _ _ => true
  | .handle _ _ _ _ => true
  | _ => false

/-- What a join of this worker reports, before the join itself. -/
def workerEvents (worker : Worker) (child generation value : Nat) : List Event :=
  match worker with
  | .leaf reads .keep =>
      List.replicate reads (.read child generation value) ++
        [.completed child (.buffer generation)]
  | .leaf reads .release =>
      List.replicate reads (.read child generation value) ++
        [.dropped child generation, .completed child .unit]
  | .leaf reads .yield =>
      List.replicate (reads + 1) (.read child generation value) ++
        [.dropped child generation, .completed child (.i32 value)]

/-- The value a join of this worker binds. -/
def workerResult (worker : Worker) (generation value : Nat) : Binding :=
  match worker with
  | .leaf _ .keep => .buffer generation value
  | .leaf _ .release => .unit
  | .leaf _ .yield => .int value

def lowerStmt (workers : List Worker) (st : State) : Stmt → Option (State × List Event)
  | .alloc x value =>
      if st.env x = .unbound ∧ value < literalLimit then
        some (⟨x :: st.names, bind st.env x (.buffer st.nextGeneration value),
            st.nextGeneration + 1, st.nextChild⟩,
          [.allocated 0 st.nextGeneration value])
      else none
  | .spawn h worker x =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          if st.env h = .unbound then
            some (⟨h :: st.names,
                bind (bind st.env x .spent) h (.handle st.nextChild code generation value),
                st.nextGeneration, st.nextChild + 1⟩,
              [.spawned st.nextChild worker])
          else none
      | _, _ => none
  | .join y h =>
      match st.env h with
      | .handle child code generation value =>
          if st.env y = .unbound then
            some (⟨y :: st.names,
                bind (bind st.env h .spent) y (workerResult code generation value),
                st.nextGeneration, st.nextChild⟩,
              workerEvents code child generation value ++ [.joined child])
          else none
      | _ => none
  | .read y x =>
      match st.env x with
      | .buffer generation value =>
          if st.env y = .unbound then
            some (⟨y :: st.names, bind st.env y (.int value),
                st.nextGeneration, st.nextChild⟩,
              [.read 0 generation value])
          else none
      | _ => none
  | .drop x =>
      match st.env x with
      | .buffer generation _ =>
          some (⟨st.names, bind st.env x .spent, st.nextGeneration, st.nextChild⟩,
            [.dropped 0 generation])
      | _ => none

def lowerBody (workers : List Worker) (st : State) :
    List Stmt → Option (State × List Event)
  | [] => some (st, [])
  | stmt :: rest =>
      match lowerStmt workers st stmt with
      | none => none
      | some (st', events) =>
          match lowerBody workers st' rest with
          | none => none
          | some (final, more) => some (final, events ++ more)

def resultValue (st : State) : Ret → Option Nat
  | .lit value => if value < literalLimit then some value else none
  | .var x =>
      match st.env x with
      | .int value => some value
      | _ => none

/-- Accept a program and give its all-success trace, or refuse it. At the
return every owned `Buffer` must be released and every child joined. -/
def lower (program : Program) : Option (List Event) :=
  match lowerBody program.workers initial program.body with
  | none => none
  | some (st, events) =>
      if st.names.all (fun x => !(st.env x).live) then
        match resultValue st program.result with
        | none => none
        | some value => some (events ++ [.completed 0 (.i32 value)])
      else none

/-- The F02 reference check on an accepted program's trace: `0` admitted. -/
def lowerClass (program : Program) : Option Nat := (lower program).map declare

/-! ## The invariant: what the source state says about the trace so far -/

/-- The generation a binding owes a release for. -/
def Binding.owes : Binding → Option (Nat × Nat)
  | .buffer generation value => some (generation, value)
  | .handle _ _ generation value => some (generation, value)
  | _ => none

/-- The child a binding owes a join for. -/
def Binding.child : Binding → Option Nat
  | .handle child _ _ _ => some child
  | _ => none

/-- A child whose handle is outstanding: created, not completed, not joined. -/
def Pending (t : List Event) (c : Nat) : Prop :=
  c ≠ 0 ∧ Running t c ∧ ∀ o, Event.completed c o ∉ t

structure Inv (st : State) (t : List Event) : Prop where
  monitored : Monitored t
  rootOpen : ∀ o, Event.completed 0 o ∉ t
  childPositive : st.nextChild ≠ 0
  generationFresh : ∀ b, st.nextGeneration ≤ b → Fresh t b
  childFresh : ∀ c, st.nextChild ≤ c → Unborn t c
  named : ∀ x, st.env x ≠ .unbound → x ∈ st.names
  owedLive : ∀ x b v, (st.env x).owes = some (b, v) → Live t b v
  owedOnce : ∀ x y b v v', (st.env x).owes = some (b, v) →
    (st.env y).owes = some (b, v') → x = y
  childPending : ∀ x c, (st.env x).child = some c → Pending t c
  childOnce : ∀ x y c, (st.env x).child = some c → (st.env y).child = some c → x = y
  releasedOrOwed : ∀ k b v, Event.allocated k b v ∈ t →
    (∃ k', Event.dropped k' b ∈ t) ∨ ∃ x v', (st.env x).owes = some (b, v')
  joinedOrOwed : ∀ c w, Event.spawned c w ∈ t →
    Event.joined c ∈ t ∨ ∃ x, (st.env x).child = some c

/-! ## Facts that survive more events -/

private theorem fresh_append {t es : List Event} {b : Nat} (h : Fresh t b)
    (new : ∀ e ∈ es, bufferOf e ≠ some b) : Fresh (t ++ es) b := by
  intro e he
  rcases List.mem_append.mp he with he | he
  · exact h e he
  · exact new e he

private theorem unborn_append {t es : List Event} {c : Nat} (h : Unborn t c)
    (new : ∀ e ∈ es, subjectOf e ≠ some c) : Unborn (t ++ es) c := by
  intro e he
  rcases List.mem_append.mp he with he | he
  · exact h e he
  · exact new e he

private theorem live_append {t es : List Event} {b v : Nat} (h : Live t b v)
    (new : ∀ k, Event.dropped k b ∉ es) : Live (t ++ es) b v := by
  obtain ⟨⟨k, hk⟩, held⟩ := h
  refine ⟨⟨k, List.mem_append_left _ hk⟩, fun k' hk' => ?_⟩
  rcases List.mem_append.mp hk' with h | h
  · exact held k' h
  · exact new k' h

private theorem running_append {t es : List Event} {c : Nat} (h : Running t c)
    (new : Event.joined c ∉ es) : Running (t ++ es) c := by
  obtain ⟨⟨w, hw⟩, open_⟩ := h
  refine ⟨⟨w, List.mem_append_left _ hw⟩, fun h => ?_⟩
  rcases List.mem_append.mp h with h | h
  · exact open_ h
  · exact new h

private theorem pending_append {t es : List Event} {c : Nat} (h : Pending t c)
    (unjoined : Event.joined c ∉ es) (incomplete : ∀ o, Event.completed c o ∉ es) :
    Pending (t ++ es) c := by
  refine ⟨h.1, running_append h.2.1 unjoined, fun o ho => ?_⟩
  rcases List.mem_append.mp ho with ho | ho
  · exact h.2.2 o ho
  · exact incomplete o ho

/-- A live generation was allocated, so it is below the next one. -/
private theorem live_below {st : State} {t : List Event} (inv : Inv st t) {b v : Nat}
    (h : Live t b v) : b < st.nextGeneration := by
  rcases Nat.lt_or_ge b st.nextGeneration with lt | ge
  · exact lt
  · obtain ⟨⟨k, hk⟩, _⟩ := h
    exact absurd rfl (inv.generationFresh b ge _ hk)

private theorem running_below {st : State} {t : List Event} (inv : Inv st t) {c : Nat}
    (h : Running t c) : c < st.nextChild := by
  rcases Nat.lt_or_ge c st.nextChild with lt | ge
  · exact lt
  · obtain ⟨⟨w, hw⟩, _⟩ := h
    exact absurd rfl (inv.childFresh c ge _ hw)

private theorem root_acts (t : List Event) : Acting t 0 := fun h => absurd rfl h

/-! ## The child's own events -/

private theorem mem_child_events {worker : Worker} {c b v : Nat} {e : Event}
    (h : e ∈ workerEvents worker c b v ++ [.joined c]) :
    e = .read c b v ∨ e = .dropped c b ∨
      (∃ o, e = .completed c o ∧ ∀ b', o = .buffer b' → b' = b) ∨ e = .joined c := by
  obtain ⟨reads, finish⟩ := worker
  cases finish <;>
    simp only [workerEvents, List.mem_append, List.mem_replicate, List.mem_cons,
      List.not_mem_nil, or_false] at h
  · rcases h with (⟨_, h⟩ | h) | h
    · exact Or.inl h
    · exact Or.inr (Or.inr (Or.inl ⟨_, h, fun b' eq => by cases eq; rfl⟩))
    · exact Or.inr (Or.inr (Or.inr h))
  · rcases h with (⟨_, h⟩ | h | h) | h
    · exact Or.inl h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr (Or.inl ⟨_, h, fun b' eq => by cases eq⟩))
    · exact Or.inr (Or.inr (Or.inr h))
  · rcases h with (⟨_, h⟩ | h | h) | h
    · exact Or.inl h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr (Or.inl ⟨_, h, fun b' eq => by cases eq⟩))
    · exact Or.inr (Or.inr (Or.inr h))

private theorem child_events_mention {worker : Worker} {c b v b' : Nat} {e : Event}
    (h : e ∈ workerEvents worker c b v ++ [.joined c]) (mention : bufferOf e = some b') :
    b' = b := by
  rcases mem_child_events h with rfl | rfl | ⟨o, rfl, ho⟩ | rfl
  · simpa [bufferOf] using mention.symm
  · simpa [bufferOf] using mention.symm
  · cases o with
    | buffer g =>
      have : g = b' := by simpa [bufferOf] using mention
      exact this ▸ ho g rfl
    | unit => simp [bufferOf] at mention
    | i32 _ => simp [bufferOf] at mention
  · simp [bufferOf] at mention

private theorem child_events_about {worker : Worker} {c b v c' : Nat} {e : Event}
    (nz : c ≠ 0) (h : e ∈ workerEvents worker c b v ++ [.joined c])
    (about : subjectOf e = some c') : c' = c := by
  rcases mem_child_events h with rfl | rfl | ⟨o, rfl, _⟩ | rfl <;>
    simpa [subjectOf, nz] using about.symm

private theorem reads_monitored {t : List Event} {c b v : Nat} (mon : Monitored t)
    (live : Live t b v) (running : Running t c) :
    ∀ n, Monitored (t ++ List.replicate n (.read c b v)) := by
  intro n
  induction n with
  | zero => simpa using mon
  | succ n ih =>
    rw [List.replicate_succ', ← List.append_assoc]
    refine monitored_snoc ih ⟨live_append live ?_, fun _ => running_append running ?_⟩
    · intro k h
      simp [List.mem_replicate] at h
    · intro h
      simp [List.mem_replicate] at h

/-- Everything a join reports keeps its guard: the child's reads, its release,
its one completion, and the join. -/
private theorem child_events_monitored {t : List Event} {c b v : Nat} {worker : Worker}
    (mon : Monitored t) (live : Live t b v) (pending : Pending t c) :
    Monitored (t ++ (workerEvents worker c b v ++ [.joined c])) := by
  obtain ⟨nz, running, incomplete⟩ := pending
  have afterReads : ∀ n, Pending (t ++ List.replicate n (.read c b v)) c := fun n =>
    pending_append ⟨nz, running, incomplete⟩ (by simp [List.mem_replicate])
      (by simp [List.mem_replicate])
  have liveReads : ∀ n, Live (t ++ List.replicate n (.read c b v)) b v := fun n =>
    live_append live (by simp [List.mem_replicate])
  -- the join, once the child has completed
  have finish : ∀ {t' : List Event} {o : Outcome}, Monitored t' → Pending t' c →
      (∀ b', o = .buffer b' → ∃ v', Live t' b' v') →
      Monitored (t' ++ [.completed c o] ++ [.joined c]) := by
    intro t' o mon' pending' owned
    refine monitored_snoc (monitored_snoc mon' ⟨pending'.2.2, fun _ => pending'.2.1, owned⟩) ?_
    exact ⟨nz, running_append pending'.2.1 (by simp), o, by simp⟩
  -- the release, before the completion
  have releases : ∀ n o, (∀ b', o ≠ .buffer b') →
      Monitored (t ++ List.replicate n (.read c b v) ++ [.dropped c b] ++
        [.completed c o] ++ [.joined c]) := by
    intro n o scalar
    refine finish (monitored_snoc (reads_monitored mon live running n)
      ⟨⟨v, liveReads n⟩, fun _ => (afterReads n).2.1⟩) ?_ ?_
    · exact pending_append (afterReads n) (by simp) (by simp)
    · intro b' eq
      exact absurd eq (scalar b')
  obtain ⟨reads, how⟩ := worker
  cases how with
  | keep =>
    have := finish (o := .buffer b) (reads_monitored mon live running reads) (afterReads reads)
      (by intro b' eq; cases eq; exact ⟨v, liveReads reads⟩)
    simpa [workerEvents] using this
  | release =>
    have := releases reads .unit (by intro b' h; cases h)
    simpa [workerEvents] using this
  | yield =>
    have := releases (reads + 1) (.i32 v) (by intro b' h; cases h)
    simpa [workerEvents] using this

/-- After a join, the generation went back to the creator or was released. -/
private theorem child_events_settle (worker : Worker) (c b v : Nat) :
    (workerResult worker b v).owes = some (b, v) ∧
        (∀ k, Event.dropped k b ∉ workerEvents worker c b v ++ [.joined c]) ∨
      (workerResult worker b v).owes = none ∧
        Event.dropped c b ∈ workerEvents worker c b v ++ [.joined c] := by
  obtain ⟨reads, how⟩ := worker
  cases how <;> simp [workerResult, Binding.owes, workerEvents, List.mem_replicate]

private theorem workerResult_child (worker : Worker) (b v : Nat) :
    (workerResult worker b v).child = none := by
  obtain ⟨reads, how⟩ := worker
  cases how <;> rfl

private theorem workerResult_bound (worker : Worker) (b v : Nat) :
    workerResult worker b v ≠ .unbound := by
  obtain ⟨reads, how⟩ := worker
  cases how <;> simp [workerResult]

/-! ## The invariant holds at entry and across every statement -/

theorem initial_invariant : Inv initial [] where
  monitored := monitored_nil
  rootOpen := by simp
  childPositive := by simp [initial]
  generationFresh := by intro b _ e he; cases he
  childFresh := by intro c _ e he; cases he
  named := by simp [initial]
  owedLive := by simp [initial, Binding.owes]
  owedOnce := by simp [initial, Binding.owes]
  childPending := by simp [initial, Binding.child]
  childOnce := by simp [initial, Binding.child]
  releasedOrOwed := by simp
  joinedOrOwed := by simp

private theorem alloc_step {st : State} {t : List Event} (inv : Inv st t) {x v : Nat}
    (unbound : st.env x = .unbound) :
    Inv ⟨x :: st.names, bind st.env x (.buffer st.nextGeneration v),
        st.nextGeneration + 1, st.nextChild⟩
      (t ++ [.allocated 0 st.nextGeneration v]) where
  monitored := monitored_snoc inv.monitored
    ⟨inv.generationFresh _ (Nat.le_refl _), root_acts t⟩
  rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
  childPositive := inv.childPositive
  generationFresh := by
    intro b hb
    refine fresh_append (inv.generationFresh b (by simp at hb; omega)) ?_
    intro e he
    simp at he hb
    subst he
    simp [bufferOf]
    omega
  childFresh := by
    intro c hc
    refine unborn_append (inv.childFresh c hc) ?_
    intro e he
    simp at he
    subst he
    simp [subjectOf]
  named := by
    intro y hy
    by_cases eq : y = x
    · simp [eq]
    · simp only [bind, eq, ite_false] at hy
      exact List.mem_cons_of_mem _ (inv.named y hy)
  owedLive := by
    intro y b v' h
    by_cases eq : y = x
    · simp [bind, eq, Binding.owes] at h
      obtain ⟨rfl, rfl⟩ := h
      refine ⟨⟨0, by simp⟩, fun k hk => ?_⟩
      simp at hk
      exact inv.generationFresh _ (Nat.le_refl _) _ hk rfl
    · simp only [bind, eq, ite_false] at h
      exact live_append (inv.owedLive y b v' h) (by simp)
  owedOnce := by
    intro y z b v₁ v₂ hy hz
    have old : ∀ w b v', w ≠ x → (bind st.env x (.buffer st.nextGeneration v) w).owes =
        some (b, v') → (st.env w).owes = some (b, v') := by
      intro w b v' ne h
      simpa [bind, ne] using h
    have new : ∀ b v', (bind st.env x (.buffer st.nextGeneration v) x).owes =
        some (b, v') → b = st.nextGeneration := by
      intro b v' h
      simp [bind, Binding.owes] at h
      exact h.1.symm
    by_cases ey : y = x <;> by_cases ez : z = x
    · rw [ey, ez]
    · subst ey
      have := live_below inv (inv.owedLive z b v₂ (old z b v₂ ez hz))
      have := new b v₁ hy
      omega
    · subst ez
      have := live_below inv (inv.owedLive y b v₁ (old y b v₁ ey hy))
      have := new b v₂ hz
      omega
    · exact inv.owedOnce y z b v₁ v₂ (old y b v₁ ey hy) (old z b v₂ ez hz)
  childPending := by
    intro y c h
    by_cases eq : y = x
    · simp [bind, eq, Binding.child] at h
    · simp only [bind, eq, ite_false] at h
      exact pending_append (inv.childPending y c h) (by simp) (by simp)
  childOnce := by
    intro y z c hy hz
    by_cases ey : y = x
    · simp [bind, ey, Binding.child] at hy
    · by_cases ez : z = x
      · simp [bind, ez, Binding.child] at hz
      · simp only [bind, ey, ez, ite_false] at hy hz
        exact inv.childOnce y z c hy hz
  releasedOrOwed := by
    intro k b v' h
    simp at h
    rcases h with h | ⟨_, rfl, rfl⟩
    · rcases inv.releasedOrOwed k b v' h with ⟨k', hk'⟩ | ⟨y, w, hy⟩
      · exact Or.inl ⟨k', by simp [hk']⟩
      · refine Or.inr ⟨y, w, ?_⟩
        have : y ≠ x := by
          intro eq
          rw [eq, unbound] at hy
          cases hy
        simpa [bind, this] using hy
    · exact Or.inr ⟨x, v', by simp [bind, Binding.owes]⟩
  joinedOrOwed := by
    intro c w h
    simp at h
    rcases inv.joinedOrOwed c w h with h | ⟨y, hy⟩
    · exact Or.inl (by simp [h])
    · refine Or.inr ⟨y, ?_⟩
      have : y ≠ x := by
        intro eq
        rw [eq, unbound] at hy
        cases hy
      simpa [bind, this] using hy

private theorem read_step {st : State} {t : List Event} (inv : Inv st t) {x y b v : Nat}
    (held : st.env x = .buffer b v) (unbound : st.env y = .unbound) :
    Inv ⟨y :: st.names, bind st.env y (.int v), st.nextGeneration, st.nextChild⟩
      (t ++ [.read 0 b v]) := by
  have live : Live t b v := inv.owedLive x b v (by simp [held, Binding.owes])
  have below := live_below inv live
  have owes : ∀ z g w, (bind st.env y (.int v) z).owes = some (g, w) ↔
      (st.env z).owes = some (g, w) := by
    intro z g w
    by_cases eq : z = y
    · subst eq
      simp [bind, unbound, Binding.owes]
    · simp [bind, eq]
  have child : ∀ z c, (bind st.env y (.int v) z).child = some c ↔
      (st.env z).child = some c := by
    intro z c
    by_cases eq : z = y
    · subst eq
      simp [bind, unbound, Binding.child]
    · simp [bind, eq]
  exact {
    monitored := monitored_snoc inv.monitored ⟨live, root_acts t⟩
    rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg
      refine fresh_append (inv.generationFresh g hg) ?_
      intro e he
      simp at he hg
      subst he
      simp [bufferOf]
      omega
    childFresh := by
      intro c hc
      refine unborn_append (inv.childFresh c hc) ?_
      intro e he
      simp at he
      subst he
      simp [subjectOf]
    named := by
      intro z hz
      by_cases eq : z = y
      · simp [eq]
      · simp only [bind, eq, ite_false] at hz
        exact List.mem_cons_of_mem _ (inv.named z hz)
    owedLive := fun z g w h => live_append (inv.owedLive z g w ((owes z g w).mp h)) (by simp)
    owedOnce := fun z z' g w w' h h' =>
      inv.owedOnce z z' g w w' ((owes z g w).mp h) ((owes z' g w').mp h')
    childPending := fun z c h =>
      pending_append (inv.childPending z c ((child z c).mp h)) (by simp) (by simp)
    childOnce := fun z z' c h h' =>
      inv.childOnce z z' c ((child z c).mp h) ((child z' c).mp h')
    releasedOrOwed := by
      intro k g w h
      simp at h
      rcases inv.releasedOrOwed k g w h with ⟨k', hk'⟩ | ⟨z, w', hz⟩
      · exact Or.inl ⟨k', by simp [hk']⟩
      · exact Or.inr ⟨z, w', (owes z g w').mpr hz⟩
    joinedOrOwed := by
      intro c w h
      simp at h
      rcases inv.joinedOrOwed c w h with h | ⟨z, hz⟩
      · exact Or.inl (by simp [h])
      · exact Or.inr ⟨z, (child z c).mpr hz⟩ }

private theorem drop_step {st : State} {t : List Event} (inv : Inv st t) {x b v : Nat}
    (held : st.env x = .buffer b v) :
    Inv ⟨st.names, bind st.env x .spent, st.nextGeneration, st.nextChild⟩
      (t ++ [.dropped 0 b]) := by
  have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
  have live : Live t b v := inv.owedLive x b v owed
  have below := live_below inv live
  have owes : ∀ z g w, (bind st.env x .spent z).owes = some (g, w) →
      z ≠ x ∧ g ≠ b ∧ (st.env z).owes = some (g, w) := by
    intro z g w h
    by_cases eq : z = x
    · simp [bind, eq, Binding.owes] at h
    · simp only [bind, eq, ite_false] at h
      refine ⟨eq, ?_, h⟩
      rintro rfl
      exact eq (inv.owedOnce z x g w v h owed)
  have child : ∀ z c, (bind st.env x .spent z).child = some c ↔ (st.env z).child = some c := by
    intro z c
    by_cases eq : z = x
    · simp [bind, eq, held, Binding.child]
    · simp [bind, eq]
  exact {
    monitored := monitored_snoc inv.monitored ⟨⟨v, live⟩, root_acts t⟩
    rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg
      refine fresh_append (inv.generationFresh g hg) ?_
      intro e he
      simp at he hg
      subst he
      simp [bufferOf]
      omega
    childFresh := by
      intro c hc
      refine unborn_append (inv.childFresh c hc) ?_
      intro e he
      simp at he
      subst he
      simp [subjectOf]
    named := by
      intro z hz
      by_cases eq : z = x
      · subst eq
        exact inv.named z (by simp [held])
      · simp only [bind, eq, ite_false] at hz
        exact inv.named z hz
    owedLive := by
      intro z g w h
      obtain ⟨_, ne, h⟩ := owes z g w h
      exact live_append (inv.owedLive z g w h) (by simp [ne])
    owedOnce := fun z z' g w w' h h' =>
      inv.owedOnce z z' g w w' (owes z g w h).2.2 (owes z' g w' h').2.2
    childPending := fun z c h =>
      pending_append (inv.childPending z c ((child z c).mp h)) (by simp) (by simp)
    childOnce := fun z z' c h h' =>
      inv.childOnce z z' c ((child z c).mp h) ((child z' c).mp h')
    releasedOrOwed := by
      intro k g w h
      simp at h
      rcases inv.releasedOrOwed k g w h with ⟨k', hk'⟩ | ⟨z, w', hz⟩
      · exact Or.inl ⟨k', by simp [hk']⟩
      · by_cases eq : z = x
        · rw [eq, owed] at hz
          cases hz
          exact Or.inl ⟨0, by simp⟩
        · exact Or.inr ⟨z, w', by simpa [bind, eq] using hz⟩
    joinedOrOwed := by
      intro c w h
      simp at h
      rcases inv.joinedOrOwed c w h with h | ⟨z, hz⟩
      · exact Or.inl (by simp [h])
      · exact Or.inr ⟨z, (child z c).mpr hz⟩ }

private theorem spawn_step {st : State} {t : List Event} (inv : Inv st t)
    {h x b v index : Nat} {code : Worker}
    (held : st.env x = .buffer b v) (unbound : st.env h = .unbound) :
    Inv ⟨h :: st.names, bind (bind st.env x .spent) h (.handle st.nextChild code b v),
        st.nextGeneration, st.nextChild + 1⟩
      (t ++ [.spawned st.nextChild index]) := by
  have ne : h ≠ x := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
  have atHandle : bind (bind st.env x .spent) h (.handle st.nextChild code b v) h =
      .handle st.nextChild code b v := by simp [bind]
  have elsewhere : ∀ z, z ≠ h → z ≠ x →
      bind (bind st.env x .spent) h (.handle st.nextChild code b v) z = st.env z := by
    intro z hz hx
    simp [bind, hz, hx]
  have atMoved : bind (bind st.env x .spent) h (.handle st.nextChild code b v) x = .spent := by
    simp [bind, Ne.symm ne]
  -- a name that owes a generation: the handle, for `b`, or an untouched name
  have owes : ∀ z g w,
      (bind (bind st.env x .spent) h (.handle st.nextChild code b v) z).owes = some (g, w) →
      (z = h ∧ g = b ∧ w = v) ∨ (z ≠ h ∧ z ≠ x ∧ (st.env z).owes = some (g, w)) := by
    intro z g w hz
    by_cases eh : z = h
    · subst eh
      rw [atHandle] at hz
      cases hz
      exact Or.inl ⟨rfl, rfl, rfl⟩
    · by_cases ex : z = x
      · subst ex
        rw [atMoved] at hz
        cases hz
      · rw [elsewhere z eh ex] at hz
        exact Or.inr ⟨eh, ex, hz⟩
  have child : ∀ z c,
      (bind (bind st.env x .spent) h (.handle st.nextChild code b v) z).child = some c →
      (z = h ∧ c = st.nextChild) ∨ (z ≠ h ∧ (st.env z).child = some c) := by
    intro z c hz
    by_cases eh : z = h
    · subst eh
      rw [atHandle] at hz
      cases hz
      exact Or.inl ⟨rfl, rfl⟩
    · by_cases ex : z = x
      · subst ex
        rw [atMoved] at hz
        cases hz
      · rw [elsewhere z eh ex] at hz
        exact Or.inr ⟨eh, hz⟩
  have fresh := inv.childFresh _ (Nat.le_refl _)
  exact {
    monitored := monitored_snoc inv.monitored ⟨inv.childPositive, fresh⟩
    rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
    childPositive := by simp
    generationFresh := by
      intro g hg
      refine fresh_append (inv.generationFresh g hg) ?_
      intro e he
      simp at he
      subst he
      simp [bufferOf]
    childFresh := by
      intro c hc
      simp at hc
      refine unborn_append (inv.childFresh c (by omega)) ?_
      intro e he
      simp at he
      subst he
      simp [subjectOf]
      omega
    named := by
      intro z hz
      by_cases eh : z = h
      · simp [eh]
      · refine List.mem_cons_of_mem _ (inv.named z ?_)
        by_cases ex : z = x
        · subst ex
          simp [held]
        · intro none
          exact hz (by rw [← none]; exact elsewhere z eh ex)
    owedLive := by
      intro z g w hz
      rcases owes z g w hz with ⟨_, rfl, rfl⟩ | ⟨_, _, hz⟩
      · exact live_append (inv.owedLive x g w owed) (by simp)
      · exact live_append (inv.owedLive z g w hz) (by simp)
    owedOnce := by
      intro z z' g w w' hold hold'
      rcases owes z g w hold with ⟨rfl, rfl, _⟩ | ⟨_, nx, hz⟩ <;>
        rcases owes z' g w' hold' with ⟨rfl, eq, _⟩ | ⟨_, nx', hz'⟩
      · rfl
      · exact absurd (inv.owedOnce z' x g w' v hz' owed) nx'
      · subst eq
        exact absurd (inv.owedOnce z x g w v hz owed) nx
      · exact inv.owedOnce z z' g w w' hz hz'
    childPending := by
      intro z c hz
      rcases child z c hz with ⟨_, rfl⟩ | ⟨_, hz⟩
      · refine ⟨inv.childPositive, ⟨⟨index, by simp⟩, fun j => ?_⟩, fun o ho => ?_⟩
        · simp at j
          exact fresh _ j rfl
        · simp at ho
          exact fresh _ ho (by simp [subjectOf, inv.childPositive])
      · exact pending_append (inv.childPending z c hz) (by simp) (by simp)
    childOnce := by
      intro z z' c hold hold'
      rcases child z c hold with ⟨rfl, rfl⟩ | ⟨_, hz⟩ <;>
        rcases child z' _ hold' with ⟨rfl, eq⟩ | ⟨_, hz'⟩
      · rfl
      · have := running_below inv (inv.childPending z' _ hz').2.1
        omega
      · subst eq
        have := running_below inv (inv.childPending z _ hz).2.1
        omega
      · exact inv.childOnce z z' c hz hz'
    releasedOrOwed := by
      intro k g w hk
      simp at hk
      rcases inv.releasedOrOwed k g w hk with ⟨k', hk'⟩ | ⟨z, w', hz⟩
      · exact Or.inl ⟨k', by simp [hk']⟩
      · by_cases ex : z = x
        · subst ex
          rw [owed] at hz
          cases hz
          exact Or.inr ⟨h, v, (congrArg Binding.owes atHandle).trans rfl⟩
        · have eh : z ≠ h := by
            rintro rfl
            rw [unbound] at hz
            cases hz
          exact Or.inr ⟨z, w', (congrArg Binding.owes (elsewhere z eh ex)).trans hz⟩
    joinedOrOwed := by
      intro c w hc
      simp at hc
      rcases hc with hc | ⟨rfl, _⟩
      · rcases inv.joinedOrOwed c w hc with hj | ⟨z, hz⟩
        · exact Or.inl (by simp [hj])
        · have eh : z ≠ h := by
            rintro rfl
            rw [unbound] at hz
            cases hz
          have ex : z ≠ x := by
            rintro rfl
            rw [held] at hz
            cases hz
          exact Or.inr ⟨z, (congrArg Binding.child (elsewhere z eh ex)).trans hz⟩
      · exact Or.inr ⟨h, (congrArg Binding.child atHandle).trans rfl⟩ }

private theorem join_step {st : State} {t : List Event} (inv : Inv st t)
    {y h c b v : Nat} {code : Worker}
    (held : st.env h = .handle c code b v) (unbound : st.env y = .unbound) :
    Inv ⟨y :: st.names, bind (bind st.env h .spent) y (workerResult code b v),
        st.nextGeneration, st.nextChild⟩
      (t ++ (workerEvents code c b v ++ [.joined c])) := by
  have ne : y ≠ h := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env h).owes = some (b, v) := by simp [held, Binding.owes]
  have own : (st.env h).child = some c := by simp [held, Binding.child]
  have live := inv.owedLive h b v owed
  have pending := inv.childPending h c own
  have nz := pending.1
  have atResult : bind (bind st.env h .spent) y (workerResult code b v) y =
      workerResult code b v := by simp [bind]
  have atHandle : bind (bind st.env h .spent) y (workerResult code b v) h = .spent := by
    simp [bind, Ne.symm ne]
  have elsewhere : ∀ z, z ≠ y → z ≠ h →
      bind (bind st.env h .spent) y (workerResult code b v) z = st.env z := by
    intro z hy hh
    simp [bind, hy, hh]
  have settle := child_events_settle code c b v
  have owes : ∀ z g w,
      (bind (bind st.env h .spent) y (workerResult code b v) z).owes = some (g, w) →
      (z = y ∧ g = b ∧ w = v ∧ (workerResult code b v).owes = some (b, v)) ∨
        (z ≠ y ∧ z ≠ h ∧ g ≠ b ∧ (st.env z).owes = some (g, w)) := by
    intro z g w hz
    by_cases ey : z = y
    · subst ey
      rw [atResult] at hz
      rcases settle with ⟨some_, _⟩ | ⟨none_, _⟩
      · have := some_.symm.trans hz
        cases this
        exact Or.inl ⟨rfl, rfl, rfl, some_⟩
      · rw [none_] at hz
        cases hz
    · by_cases eh : z = h
      · subst eh
        rw [atHandle] at hz
        cases hz
      · rw [elsewhere z ey eh] at hz
        refine Or.inr ⟨ey, eh, ?_, hz⟩
        rintro rfl
        exact eh (inv.owedOnce z h g w v hz owed)
  have child : ∀ z c',
      (bind (bind st.env h .spent) y (workerResult code b v) z).child = some c' →
      c' ≠ c ∧ (st.env z).child = some c' := by
    intro z c' hz
    by_cases ey : z = y
    · subst ey
      rw [atResult, workerResult_child] at hz
      cases hz
    · by_cases eh : z = h
      · subst eh
        rw [atHandle] at hz
        cases hz
      · rw [elsewhere z ey eh] at hz
        refine ⟨?_, hz⟩
        rintro rfl
        exact eh (inv.childOnce z h c' hz own)
  have about : ∀ {e : Event} {c'}, c' ≠ c → e ∈ workerEvents code c b v ++ [.joined c] →
      subjectOf e ≠ some c' := fun other he hs => other (child_events_about nz he hs)
  exact {
    monitored := child_events_monitored inv.monitored live pending
    rootOpen := by
      intro o ho
      rcases List.mem_append.mp ho with ho | ho
      · exact inv.rootOpen o ho
      · rcases mem_child_events ho with ho | ho | ⟨_, ho, _⟩ | ho <;> cases ho
        exact nz rfl
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg
      have := live_below inv live
      refine fresh_append (inv.generationFresh g hg) fun e he hm => ?_
      have := child_events_mention he hm
      simp at hg
      omega
    childFresh := by
      intro c' hc
      have := running_below inv pending.2.1
      refine unborn_append (inv.childFresh c' hc) fun e he hs => ?_
      have := child_events_about nz he hs
      simp at hc
      omega
    named := by
      intro z hz
      by_cases ey : z = y
      · simp [ey]
      · refine List.mem_cons_of_mem _ (inv.named z ?_)
        by_cases eh : z = h
        · subst eh
          simp [held]
        · intro none
          exact hz (by rw [← none]; exact elsewhere z ey eh)
    owedLive := by
      intro z g w hz
      rcases owes z g w hz with ⟨_, rfl, rfl, kept⟩ | ⟨_, _, other, hz⟩
      · rcases settle with ⟨_, undropped⟩ | ⟨none_, _⟩
        · exact live_append live undropped
        · rw [none_] at kept
          cases kept
      · refine live_append (inv.owedLive z g w hz) fun k hk => ?_
        exact other (child_events_mention hk rfl)
    owedOnce := by
      intro z z' g w w' hz hz'
      rcases owes z g w hz with ⟨rfl, rfl, _, _⟩ | ⟨_, _, other, hz⟩ <;>
        rcases owes z' g w' hz' with ⟨rfl, eq, _, _⟩ | ⟨_, _, other', hz'⟩
      · rfl
      · exact absurd rfl other'
      · exact absurd eq other
      · exact inv.owedOnce z z' g w w' hz hz'
    childPending := by
      intro z c' hz
      obtain ⟨other, hz⟩ := child z c' hz
      have old := inv.childPending z c' hz
      refine pending_append old ?_ ?_
      · exact fun hj => about other hj rfl
      · exact fun o ho => about other ho (by simp [subjectOf, old.1])
    childOnce := fun z z' c' hz hz' =>
      inv.childOnce z z' c' (child z c' hz).2 (child z' c' hz').2
    releasedOrOwed := by
      intro k g w hk
      rcases List.mem_append.mp hk with hk | hk
      · rcases inv.releasedOrOwed k g w hk with ⟨k', hk'⟩ | ⟨z, w', hz⟩
        · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
        · by_cases eh : z = h
          · subst eh
            rw [owed] at hz
            cases hz
            rcases settle with ⟨some_, _⟩ | ⟨_, dropped⟩
            · exact Or.inr ⟨y, v, (congrArg Binding.owes atResult).trans some_⟩
            · exact Or.inl ⟨c, List.mem_append_right _ dropped⟩
          · have ey : z ≠ y := by
              rintro rfl
              rw [unbound] at hz
              cases hz
            exact Or.inr ⟨z, w', (congrArg Binding.owes (elsewhere z ey eh)).trans hz⟩
      · rcases mem_child_events hk with hk | hk | ⟨_, hk, _⟩ | hk <;> cases hk
    joinedOrOwed := by
      intro c' w hc
      rcases List.mem_append.mp hc with hc | hc
      · rcases inv.joinedOrOwed c' w hc with hj | ⟨z, hz⟩
        · exact Or.inl (List.mem_append_left _ hj)
        · by_cases eh : z = h
          · subst eh
            rw [own] at hz
            cases hz
            exact Or.inl (by simp)
          · have ey : z ≠ y := by
              rintro rfl
              rw [unbound] at hz
              cases hz
            exact Or.inr ⟨z, (congrArg Binding.child (elsewhere z ey eh)).trans hz⟩
      · rcases mem_child_events hc with hc | hc | ⟨_, hc, _⟩ | hc <;> cases hc }

/-- Every accepted statement keeps the invariant. -/
theorem statement_keeps_invariant {workers : List Worker} {st st' : State}
    {t events : List Event} {stmt : Stmt} (inv : Inv st t)
    (accepted : lowerStmt workers st stmt = some (st', events)) : Inv st' (t ++ events) := by
  cases stmt with
  | alloc x value =>
    simp only [lowerStmt] at accepted
    split at accepted
    · rename_i ok
      cases accepted
      exact alloc_step inv ok.1
    · cases accepted
  | spawn h worker x =>
    simp only [lowerStmt] at accepted
    split at accepted
    · rename_i held
      split at accepted
      · rename_i unbound
        cases accepted
        exact spawn_step inv held unbound
      · cases accepted
    · cases accepted
  | join y h =>
    simp only [lowerStmt] at accepted
    split at accepted
    · rename_i held
      split at accepted
      · rename_i unbound
        cases accepted
        exact join_step inv held unbound
      · cases accepted
    · cases accepted
  | read y x =>
    simp only [lowerStmt] at accepted
    split at accepted
    · rename_i held
      split at accepted
      · rename_i unbound
        cases accepted
        exact read_step inv held unbound
      · cases accepted
    · cases accepted
  | drop x =>
    simp only [lowerStmt] at accepted
    split at accepted
    · rename_i held
      cases accepted
      exact drop_step inv held
    · cases accepted

/-- Every accepted body, of any length, keeps the invariant. -/
theorem body_keeps_invariant {workers : List Worker} :
    ∀ {body : List Stmt} {st st' : State} {t events : List Event}, Inv st t →
      lowerBody workers st body = some (st', events) → Inv st' (t ++ events) := by
  intro body
  induction body with
  | nil =>
    intro st st' t events inv accepted
    simp only [lowerBody] at accepted
    cases accepted
    simpa using inv
  | cons stmt rest ih =>
    intro st st' t events inv accepted
    simp only [lowerBody] at accepted
    split at accepted
    · cases accepted
    · rename_i first
      split at accepted
      · cases accepted
      · rename_i second
        cases accepted
        rw [← List.append_assoc]
        exact ih (statement_keeps_invariant inv first) second

/-! ## The theorems about every program of the fragment -/

/-- An accepted program's trace keeps every prefix guard and ends closed. -/
theorem accepted_program_is_monitored_and_closed {program : Program} {t : List Event}
    (accepted : lower program = some t) : Monitored t ∧ Closed t := by
  unfold lower at accepted
  split at accepted
  · cases accepted
  · rename_i st events body
    split at accepted
    · rename_i settled
      split at accepted
      · cases accepted
      · rename_i value _
        cases accepted
        have inv : Inv st events := by
          simpa using body_keeps_invariant initial_invariant body
        have dead : ∀ x, (st.env x).live = false := by
          intro x
          by_cases bound : st.env x = .unbound
          · rw [bound]
            rfl
          · simpa using List.all_eq_true.mp settled x (inv.named x bound)
        have noneOwed : ∀ x g w, (st.env x).owes ≠ some (g, w) := by
          intro x g w h
          have := dead x
          cases e : st.env x <;> simp [e, Binding.owes, Binding.live] at h this
        have noChild : ∀ x c, (st.env x).child ≠ some c := by
          intro x c h
          have := dead x
          cases e : st.env x <;> simp [e, Binding.child, Binding.live] at h this
        refine ⟨monitored_snoc inv.monitored ⟨inv.rootOpen, root_acts _, ?_⟩, ?_, ?_, ?_⟩
        · intro b h
          cases h
        · intro k b v h
          simp at h
          rcases inv.releasedOrOwed k b v h with ⟨k', hk'⟩ | ⟨x, w, hx⟩
          · exact ⟨k', by simp [hk']⟩
          · exact absurd hx (noneOwed x b w)
        · intro c w h
          simp at h
          rcases inv.joinedOrOwed c w h with h | ⟨x, hx⟩
          · simp [h]
          · exact absurd hx (noChild x c)
        · exact ⟨events, _, rfl⟩
    · cases accepted

/-- **For every program of the fragment**: if the lowering accepts it, its
trace satisfies every order constraint of the F02 relation. -/
theorem accepted_program_trace_is_ordered {program : Program} {t : List Event}
    (accepted : lower program = some t) : checkOrder t = 0 :=
  let ⟨mon, closed⟩ := accepted_program_is_monitored_and_closed accepted
  monitored_closed_trace_is_ordered mon closed

/-- **For every program of the fragment**: the F02 reference check admits an
accepted program's trace, or refuses it for one reason only, two
indistinguishable reads (class 2). -/
theorem accepted_program_class {program : Program} {t : List Event}
    (accepted : lower program = some t) :
    declare t = if hasDuplicate t then 2 else 0 :=
  let ⟨mon, closed⟩ := accepted_program_is_monitored_and_closed accepted
  monitored_closed_trace_class mon closed

/-- **For every program of the fragment** in which no task reads one generation
twice: an accepted program's trace is admitted by the whole F02 reference
check. -/
theorem accepted_program_trace_is_declared {program : Program} {t : List Event}
    (accepted : lower program = some t) (single : readsOnce t = true) : declare t = 0 :=
  let ⟨mon, closed⟩ := accepted_program_is_monitored_and_closed accepted
  monitored_closed_trace_is_declared mon closed single

/-- **For every program of the fragment** with single reads: the F02 relation
admits the program's own trace as an observation of itself, so the relation an
observed rendering is compared under is never empty here. Nothing is claimed
about any other rendering. -/
theorem accepted_program_trace_relates_to_itself {program : Program} {t : List Event}
    (accepted : lower program = some t) (single : readsOnce t = true) : relate t t = 0 := by
  obtain ⟨mon, closed⟩ := accepted_program_is_monitored_and_closed accepted
  simp [relate, monitored_trace_is_attributable mon,
    monitored_single_reads_are_distinct mon single, monitored_closed_trace_is_ordered mon closed]

/-! ## The hypothesis is needed, and the fragment is not vacuous -/

/-- The statement without `readsOnce` is false: this accepted program reads its
`Buffer` twice, and the reference check refuses its trace as ambiguous. -/
def rereadProgram : Program :=
  ⟨[], [.alloc 0 5, .read 1 0, .read 2 0, .drop 0], .var 2⟩

theorem single_reads_are_needed :
    ∃ t, lower rereadProgram = some t ∧ checkOrder t = 0 ∧ declare t = 2 :=
  ⟨_, rfl, by decide, by decide⟩

/-- CT01's program (`compiler/tests/fixtures/ct/CT01/case.qr`), as a term. -/
def ct01Program : Program :=
  ⟨[.leaf 0 .keep], [.alloc 0 42, .spawn 1 0 0, .join 2 1, .read 3 2, .drop 2], .var 3⟩

/-- The lowering gives CT01's program the very trace the fixture-bound proof leg
is about. -/
theorem ct01_program_lowers_to_the_recorded_run :
    lower ct01Program = some roundTrip := by decide

/-- `compiler/tests/fixtures/f02/concurrent_round_trip.qr`, as a term. -/
def concurrentProgram : Program :=
  ⟨[.leaf 1 .keep],
    [.alloc 0 42, .alloc 1 7, .spawn 2 0 0, .read 3 1, .drop 1, .join 4 2, .read 5 4,
      .drop 4], .var 5⟩

theorem concurrent_program_lowers_to_the_recorded_run :
    lower concurrentProgram = some concurrent := by decide

/-- Refusals: each is one defect away from CT01's program. -/
theorem defective_programs_are_refused :
    -- the moved Buffer is used after the move
    lower ⟨[.leaf 0 .keep], [.alloc 0 42, .spawn 1 0 0, .read 3 0, .join 2 1, .drop 2],
      .lit 0⟩ = none ∧
    -- the returned Buffer is never released
    lower ⟨[.leaf 0 .keep], [.alloc 0 42, .spawn 1 0 0, .join 2 1], .lit 0⟩ = none ∧
    -- the child is never joined
    lower ⟨[.leaf 0 .release], [.alloc 0 42, .spawn 1 0 0], .lit 0⟩ = none ∧
    -- the child is joined twice
    lower ⟨[.leaf 0 .release], [.alloc 0 42, .spawn 1 0 0, .join 2 1, .join 3 1],
      .lit 0⟩ = none ∧
    -- a Buffer the child released is released again
    lower ⟨[.leaf 0 .release], [.alloc 0 42, .spawn 1 0 0, .join 2 1, .drop 2],
      .lit 0⟩ = none := by
  decide

/-- A name is bound once in this AST. The compiler also admits a second binding
of a name in a nested success arm (shadowing); such a program is outside the
fragment until its names are made distinct. -/
theorem name_reuse_is_refused :
    lower ⟨[], [.alloc 0 5, .drop 0, .alloc 0 6, .drop 0], .lit 1⟩ = none ∧
    lower ⟨[], [.alloc 0 5, .drop 0, .alloc 1 6, .drop 1], .lit 1⟩ =
      some [.allocated 0 1 5, .dropped 0 1, .allocated 0 2 6, .dropped 0 2,
        .completed 0 (.i32 1)] := by
  decide

end QCore.SourceTaskTrace
