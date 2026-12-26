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

import QCore.SourceTaskTrace
import QCore.TaskTraceFailureMonitor

/-! Card TASK-TRACE-FAILURE-SCRIPTS: the lowering of `QCore.SourceTaskTrace`
extended from the all-success run to every scripted run.

`Code` is that module's straight line with its failure arms written out: each
allocation and creation is a `match` with an error arm, a join is `?` or a
`match`, and a worker may attempt one Buffer of its own and may finish by
raising a typed error, with or without its Buffer.

`accepts` is the acceptance decision. It looks at every arm and never at a
script. `run` is one run under a `Script` of refused root allocations, refused
creations and refused worker allocations. `lower` puts them together.

These are theorems about these Lean definitions. That the Rust frontend,
checker and reference run compute `lower` is measured on shared vectors
(`compiler/tests/source_task_failure_vectors.rs`), not proved, and nothing here
is about the emitted C. A backend join failure (CTP-7), which aborts the run, is
not a decision of this script. -/

namespace QCore.SourceTaskFailures

open QCore.TaskTraceFailures QCore.TaskTraceFailureMonitor
open QCore.SourceTaskTrace (Stmt literalLimit)

/-! ## The source fragment -/

/-- How a leaf worker disposes of its owned parameter. -/
inductive Finish where
  /-- `return move buffer;` -/
  | keep
  /-- `drop buffer; return;` -/
  | release
  /-- `let v = qcore_buffer_read(buffer); drop buffer; return v;` -/
  | yield
  /-- `drop buffer; raise WorkerError::Failed;` -/
  | raise
  /-- `raise Recovery::Failed(buffer);` -/
  | surrender
  deriving DecidableEq, Repr

/-- A leaf worker: `reads` reads of its parameter, then its finish. `attempt`
first tries to allocate one Buffer of its own; it drops that Buffer and takes
`granted`, or takes `refused` when the allocation is refused. -/
inductive Worker where
  | leaf (reads : Nat) (finish : Finish)
  | attempt (reads value : Nat) (granted refused : Finish)
  deriving DecidableEq, Repr

/-- The entry's end: `return literal;`, `return x;` or `raise e;`. -/
inductive Ret where
  | lit (value : Nat)
  | var (x : Nat)
  | raise (e : Nat)
  deriving DecidableEq, Repr

/-- The entry's body. `failed` is the `Result::Err { error: e }` arm. -/
inductive Code where
  | ret (result : Ret)
  /-- `let y = qcore_buffer_read(x);` -/
  | read (y x : Nat) (rest : Code)
  /-- `drop x;` -/
  | drop (x : Nat) (rest : Code)
  /-- `let y = qcore_error_payload(e);` -/
  | take (y e : Nat) (rest : Code)
  /-- `match qcore_buffer_new(value) { Ok x => rest, Err e => failed }` -/
  | alloc (x value e : Nat) (failed rest : Code)
  /-- `match spawn s WORKER(move x) { Ok h => rest, Err e => failed }` -/
  | spawn (h worker x e : Nat) (failed rest : Code)
  /-- `let y = join move h?;` -/
  | join (y h : Nat) (rest : Code)
  /-- `match join move h { Ok y => rest, Err e => failed }` -/
  | collect (y h e : Nat) (failed rest : Code)
  deriving DecidableEq, Repr

structure Program where
  workers : List Worker
  body : Code
  deriving DecidableEq, Repr

/-- The decisions of one run. A missing decision succeeds; a decision that the
run never asks for makes the script inapplicable. -/
structure Script where
  /-- The entry's allocations, in the order they are tried. -/
  allocations : List Bool
  /-- The creations, in the order they are tried. -/
  creations : List Bool
  /-- The children whose own allocation is refused. -/
  refusedIn : List Nat
  deriving DecidableEq, Repr

/-! ## Workers -/

def Worker.finish : Worker → Bool → Finish
  | .leaf _ finish, _ => finish
  | .attempt _ _ granted refused, no => if no then refused else granted

def Worker.attempts : Worker → Bool
  | .leaf _ _ => false
  | .attempt _ _ _ _ => true

/-- Some path of the worker ends this way. -/
def Worker.has (worker : Worker) (finish : Finish) : Bool :=
  worker.finish false == finish || worker.finish true == finish

/-- One declared result type, one kind of error row, and a literal in range. -/
def Worker.wellFormed (worker : Worker) : Bool :=
  !(worker.has .keep && worker.has .release) && !(worker.has .keep && worker.has .yield) &&
    !(worker.has .release && worker.has .yield) &&
    !(worker.has .raise && worker.has .surrender) &&
    match worker with
    | .leaf _ _ => true
    | .attempt _ value _ _ => decide (value < literalLimit)

/-- An outcome that carries custody is checked by the worker's actual exits;
any other declared outcome is assumed possible. -/
def Worker.tracked (worker : Worker) : Bool := worker.has .keep || worker.has .surrender

/-- The checker can reach the `Ok` arm of a `match` on this worker's join. -/
def Worker.mayReturn (worker : Worker) : Bool :=
  !worker.tracked || worker.has .keep || worker.has .release || worker.has .yield

/-- The checker can reach the `Err` arm. -/
def Worker.mayRaise (worker : Worker) : Bool :=
  !worker.tracked || worker.has .raise || worker.has .surrender

/-! ## Names -/

/-- What a source name denotes. `fault` is a bound error without a Buffer and
`held` one that still owes its Buffer. -/
inductive Binding where
  | unbound
  | spent
  | unit
  | int (value : Nat)
  | buffer (generation value : Nat)
  | handle (child : Nat) (worker : Worker) (generation value : Nat)
  | fault (tag : Nat)
  | held (tag generation value : Nat)
  deriving DecidableEq, Repr

structure State where
  names : List Nat
  env : Nat → Binding
  nextGeneration : Nat
  nextChild : Nat

def initial : State := ⟨[], fun _ => .unbound, 1, 1⟩

def bind (env : Nat → Binding) (x : Nat) (value : Binding) : Nat → Binding :=
  fun y => if y = x then value else env y

/-- A binding that still owes a release or a join. -/
def Binding.live : Binding → Bool
  | .buffer _ _ => true
  | .handle _ _ _ _ => true
  | .held _ _ _ => true
  | _ => false

def State.settled (st : State) : Bool := st.names.all fun x => !(st.env x).live

/-! ## Events of one child -/

/-- Task `c` numbers its own Buffers from `c * 2^32 + 1`; the entry, task 0,
from 1. So the entry may allocate fewer than `2^32`. -/
def identityLimit : Nat := 4294967296

def scratch (child : Nat) : Nat := child * 4294967296 + 1

def Finish.events (finish : Finish) (child generation value : Nat) : List FEvent :=
  match finish with
  | .keep => [.completed child (.buffer generation)]
  | .release => [.dropped child generation, .completed child .unit]
  | .yield =>
      [.read child generation value, .dropped child generation, .completed child (.i32 value)]
  | .raise => [.dropped child generation, .completed child (.error tagWorkerErrorFailed)]
  | .surrender => [.completed child (.errorWithBuffer tagRecoveryFailed generation)]

def attemptEvents (worker : Worker) (refused : Bool) (child : Nat) : List FEvent :=
  match worker with
  | .leaf _ _ => []
  | .attempt _ value _ _ =>
      if refused then [.allocationFailed child]
      else [.allocated child (scratch child) value, .dropped child (scratch child)]

def Worker.reads : Worker → Nat
  | .leaf reads _ => reads
  | .attempt reads _ _ _ => reads

/-- What a join of this worker reports, before the join itself. -/
def workerEvents (worker : Worker) (refused : Bool) (child generation value : Nat) :
    List FEvent :=
  List.replicate worker.reads (.read child generation value) ++
    (attemptEvents worker refused child ++
      (worker.finish refused).events child generation value)

/-- The value a join binds after this finish, in its `Ok` or its `Err` arm. -/
def Finish.result (finish : Finish) (generation value : Nat) : Binding :=
  match finish with
  | .keep => .buffer generation value
  | .release => .unit
  | .yield => .int value
  | .raise => .fault tagWorkerErrorFailed
  | .surrender => .held tagRecoveryFailed generation value

def Finish.fails : Finish → Bool
  | .raise => true
  | .surrender => true
  | _ => false

/-- What the `Ok` arm binds, from the declared result type alone. -/
def Worker.returned (worker : Worker) (generation value : Nat) : Binding :=
  if worker.has .keep then .buffer generation value
  else if worker.has .yield then .int value
  else .unit

/-- What the `Err` arm binds, from the declared error row alone. -/
def Worker.raised (worker : Worker) (generation value : Nat) : Binding :=
  if worker.has .surrender then .held tagRecoveryFailed generation value
  else .fault tagWorkerErrorFailed

/-! ## State changes, shared by the acceptance decision and the run -/

def State.fresh (st : State) (x : Nat) : Bool := decide (st.env x = .unbound)

/-- Bind a fresh name to a value that owes nothing. -/
def State.note (st : State) (y : Nat) (value : Binding) : State :=
  ⟨y :: st.names, bind st.env y value, st.nextGeneration, st.nextChild⟩

/-- Consume `x` and bind a fresh name. -/
def State.move (st : State) (x y : Nat) (value : Binding) : State :=
  ⟨y :: st.names, bind (bind st.env x .spent) y value, st.nextGeneration, st.nextChild⟩

def State.spend (st : State) (x : Nat) : State :=
  ⟨st.names, bind st.env x .spent, st.nextGeneration, st.nextChild⟩

def State.allocate (st : State) (x value : Nat) : State :=
  ⟨x :: st.names, bind st.env x (.buffer st.nextGeneration value),
    st.nextGeneration + 1, st.nextChild⟩

def State.create (st : State) (h x : Nat) (worker : Worker) (generation value : Nat) : State :=
  ⟨h :: st.names,
    bind (bind st.env x .spent) h (.handle st.nextChild worker generation value),
    st.nextGeneration, st.nextChild + 1⟩

/-- `raise e;` names an error without a Buffer. -/
def endValue (st : State) : Ret → Option FOutcome
  | .lit value => if value < literalLimit then some (.i32 value) else none
  | .var x =>
      match st.env x with
      | .int value => some (.i32 value)
      | _ => none
  | .raise e =>
      match st.env e with
      | .fault tag => some (.error tag)
      | _ => none

/-! ## Acceptance: every arm, no script -/

def accepts (workers : List Worker) (st : State) : Code → Bool
  | .ret result => st.settled && (endValue st result).isSome
  | .read y x rest =>
      match st.env x with
      | .buffer _ value => st.fresh y && accepts workers (st.note y (.int value)) rest
      | _ => false
  | .drop x rest =>
      match st.env x with
      | .buffer _ _ => accepts workers (st.spend x) rest
      | _ => false
  | .take y e rest =>
      match st.env e with
      | .held _ generation value =>
          st.fresh y && accepts workers (st.move e y (.buffer generation value)) rest
      | _ => false
  | .alloc x value e failed rest =>
      st.fresh x && st.fresh e && decide (value < literalLimit) &&
        decide (st.nextGeneration < identityLimit) &&
        accepts workers (st.note e (.fault tagAllocError)) failed &&
        accepts workers (st.allocate x value) rest
  | .spawn h worker x e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          st.fresh h && st.fresh e &&
            accepts workers (st.note e (.fault tagSpawnError)) failed &&
            accepts workers (st.create h x code generation value) rest
      | _, _ => false
  | .join y h rest =>
      match st.env h with
      | .handle _ code generation value =>
          st.fresh y && !code.has .surrender &&
            (!code.has .raise || (st.move h y (code.raised generation value)).settled) &&
            accepts workers (st.move h y (code.returned generation value)) rest
      | _ => false
  | .collect y h e failed rest =>
      match st.env h with
      | .handle _ code generation value =>
          st.fresh y && st.fresh e && code.mayReturn && code.mayRaise &&
            accepts workers (st.move h e (code.raised generation value)) failed &&
            accepts workers (st.move h y (code.returned generation value)) rest
      | _ => false

/-! ## One run under a script -/

/-- The next decision, and the ones after it. -/
def next : List Bool → Bool × List Bool
  | [] => (true, [])
  | decision :: later => (decision, later)

/-- Whether this child's own allocation is refused. -/
def Script.refuses (script : Script) (worker : Worker) (child : Nat) : Bool :=
  worker.attempts && script.refusedIn.contains child

/-- Decisions are used up by the child that asks for one. -/
def Script.after (script : Script) (worker : Worker) (child : Nat) : Script :=
  if worker.attempts then
    { script with refusedIn := script.refusedIn.filter (· != child) }
  else script

/-- No decision is left over. -/
def Script.used (script : Script) : Bool :=
  script.allocations.isEmpty && script.creations.isEmpty && script.refusedIn.isEmpty

def emit (events : List FEvent) : Option (List FEvent × Script) → Option (List FEvent × Script) :=
  Option.map fun (more, script) => (events ++ more, script)

/-- The events of one run, and the decisions it left. `none` is a program that
this run cannot follow; `accepted_program_runs` says no accepted program is. -/
def run (workers : List Worker) (st : State) (script : Script) :
    Code → Option (List FEvent × Script)
  | .ret result =>
      if st.settled then (endValue st result).map fun o => ([.completed 0 o], script) else none
  | .read y x rest =>
      match st.env x with
      | .buffer generation value =>
          if st.fresh y then
            emit [.read 0 generation value] (run workers (st.note y (.int value)) script rest)
          else none
      | _ => none
  | .drop x rest =>
      match st.env x with
      | .buffer generation _ =>
          emit [.dropped 0 generation] (run workers (st.spend x) script rest)
      | _ => none
  | .take y e rest =>
      match st.env e with
      | .held _ generation value =>
          if st.fresh y then run workers (st.move e y (.buffer generation value)) script rest
          else none
      | _ => none
  | .alloc x value e failed rest =>
      if (next script.allocations).1 then
        if st.fresh x && decide (st.nextGeneration < identityLimit) then
          emit [.allocated 0 st.nextGeneration value]
            (run workers (st.allocate x value)
              { script with allocations := (next script.allocations).2 } rest)
        else none
      else if st.fresh e then
        emit [.allocationFailed 0]
          (run workers (st.note e (.fault tagAllocError))
            { script with allocations := (next script.allocations).2 } failed)
      else none
  | .spawn h worker x e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          if (next script.creations).1 then
            if st.fresh h then
              emit [.spawned st.nextChild worker]
                (run workers (st.create h x code generation value)
                  { script with creations := (next script.creations).2 } rest)
            else none
          else if st.fresh e then
            emit [.creationFailed worker]
              (run workers (st.note e (.fault tagSpawnError))
                { script with creations := (next script.creations).2 } failed)
          else none
      | _, _ => none
  | .join y h rest =>
      match st.env h with
      | .handle child code generation value =>
          let refused := script.refuses code child
          let events := workerEvents code refused child generation value ++ [.joined child]
          let result := (code.finish refused).result generation value
          if st.fresh y then
            if (code.finish refused).fails then
              match result with
              | .fault tag =>
                  if (st.move h y result).settled then
                    some (events ++ [.completed 0 (.error tag)], script.after code child)
                  else none
              | _ => none
            else emit events (run workers (st.move h y result) (script.after code child) rest)
          else none
      | _ => none
  | .collect y h e failed rest =>
      match st.env h with
      | .handle child code generation value =>
          let refused := script.refuses code child
          let events := workerEvents code refused child generation value ++ [.joined child]
          let result := (code.finish refused).result generation value
          if (code.finish refused).fails then
            if st.fresh e then
              emit events (run workers (st.move h e result) (script.after code child) failed)
            else none
          else if st.fresh y then
            emit events (run workers (st.move h y result) (script.after code child) rest)
          else none
      | _ => none

/-! ## The lowering -/

inductive Decision where
  /-- The program is not accepted, whatever the script says. -/
  | refused
  /-- The program is accepted; the script has decisions the run never asks for. -/
  | unused
  | trace (events : List FEvent)
  deriving DecidableEq, Repr

structure Case where
  workers : List Worker
  body : Code
  script : Script
  deriving DecidableEq, Repr

def Program.accepted (program : Program) : Bool :=
  program.workers.all Worker.wellFormed && accepts program.workers initial program.body

/-- The acceptance decision, then the trace of the run the script selects. -/
def lower (program : Program) (script : Script) : Decision :=
  if program.accepted then
    match run program.workers initial script program.body with
    | none => .refused
    | some (events, left) => if left.used then .trace events else .unused
  else .refused

/-- `lower` over one vector row. -/
def lowerCase (row : Case) : Decision := lower ⟨row.workers, row.body⟩ row.script

/-! ## The invariant: what the source state says about the trace so far -/

/-- The generation a binding owes a release for. -/
def Binding.owes : Binding → Option (Nat × Nat)
  | .buffer generation value => some (generation, value)
  | .handle _ _ generation value => some (generation, value)
  | .held _ generation value => some (generation, value)
  | _ => none

/-- The child a binding owes a join for. -/
def Binding.child : Binding → Option Nat
  | .handle child _ _ _ => some child
  | _ => none

/-- A child whose handle is outstanding: created, not completed, not joined. -/
def Pending (t : List FEvent) (c : Nat) : Prop :=
  c ≠ 0 ∧ Running t c ∧ ∀ o, FEvent.completed c o ∉ t

structure Inv (st : State) (t : List FEvent) : Prop where
  monitored : Monitored t
  rootOpen : ∀ o, FEvent.completed 0 o ∉ t
  childPositive : st.nextChild ≠ 0
  generationFresh : ∀ b, st.nextGeneration ≤ b → b < identityLimit → Fresh t b
  generationLimit : st.nextGeneration ≤ identityLimit
  owedBelow : ∀ x b v, (st.env x).owes = some (b, v) → b < st.nextGeneration
  scratchFresh : ∀ c, c ≠ 0 → FEvent.joined c ∉ t → Fresh t (scratch c)
  childFresh : ∀ c, st.nextChild ≤ c → Unborn t c
  named : ∀ x, st.env x ≠ .unbound → x ∈ st.names
  owedLive : ∀ x b v, (st.env x).owes = some (b, v) → Live t b v
  owedOnce : ∀ x y b v v', (st.env x).owes = some (b, v) →
    (st.env y).owes = some (b, v') → x = y
  childPending : ∀ x c, (st.env x).child = some c → Pending t c
  childOnce : ∀ x y c, (st.env x).child = some c → (st.env y).child = some c → x = y
  releasedOrOwed : ∀ k b v, FEvent.allocated k b v ∈ t →
    (∃ k', FEvent.dropped k' b ∈ t) ∨ ∃ x v', (st.env x).owes = some (b, v')
  joinedOrOwed : ∀ c w, FEvent.spawned c w ∈ t →
    FEvent.joined c ∈ t ∨ ∃ x, (st.env x).child = some c

private theorem scratch_above {c : Nat} (nz : c ≠ 0) : identityLimit < scratch c := by
  simp only [identityLimit, scratch]
  omega

private theorem scratch_injective {c c' : Nat} (h : scratch c = scratch c') : c = c' := by
  simp only [scratch] at h
  omega

/-! ## Facts that survive more events -/

private theorem fresh_append {t es : List FEvent} {b : Nat} (h : Fresh t b)
    (new : ∀ e ∈ es, bufferOf e ≠ some b) : Fresh (t ++ es) b := by
  intro e he
  rcases List.mem_append.mp he with he | he
  · exact h e he
  · exact new e he

private theorem unborn_append {t es : List FEvent} {c : Nat} (h : Unborn t c)
    (new : ∀ e ∈ es, subjectOf e ≠ some c) : Unborn (t ++ es) c := by
  intro e he
  rcases List.mem_append.mp he with he | he
  · exact h e he
  · exact new e he

private theorem live_append {t es : List FEvent} {b v : Nat} (h : Live t b v)
    (new : ∀ k, FEvent.dropped k b ∉ es) : Live (t ++ es) b v := by
  obtain ⟨⟨k, hk⟩, held⟩ := h
  refine ⟨⟨k, List.mem_append_left _ hk⟩, fun k' hk' => ?_⟩
  rcases List.mem_append.mp hk' with h | h
  · exact held k' h
  · exact new k' h

private theorem running_append {t es : List FEvent} {c : Nat} (h : Running t c)
    (new : FEvent.joined c ∉ es) : Running (t ++ es) c := by
  obtain ⟨⟨w, hw⟩, open_⟩ := h
  refine ⟨⟨w, List.mem_append_left _ hw⟩, fun h => ?_⟩
  rcases List.mem_append.mp h with h | h
  · exact open_ h
  · exact new h

private theorem pending_append {t es : List FEvent} {c : Nat} (h : Pending t c)
    (unjoined : FEvent.joined c ∉ es) (incomplete : ∀ o, FEvent.completed c o ∉ es) :
    Pending (t ++ es) c := by
  refine ⟨h.1, running_append h.2.1 unjoined, fun o ho => ?_⟩
  rcases List.mem_append.mp ho with ho | ho
  · exact h.2.2 o ho
  · exact incomplete o ho

private theorem running_below {st : State} {t : List FEvent} (inv : Inv st t) {c : Nat}
    (h : Running t c) : c < st.nextChild := by
  rcases Nat.lt_or_ge c st.nextChild with lt | ge
  · exact lt
  · obtain ⟨⟨w, hw⟩, _⟩ := h
    exact absurd rfl (inv.childFresh c ge _ hw)

private theorem root_acts (t : List FEvent) : Acting t 0 := fun h => absurd rfl h

/-! ## The child's own events -/

private theorem mem_finish_events {f : Finish} {c b v : Nat} {e : FEvent}
    (h : e ∈ f.events c b v) :
    e = .read c b v ∨ e = .dropped c b ∨ ∃ o, e = .completed c o ∧
      ∀ b', o.carries = some b' → b' = b := by
  cases f <;> simp [Finish.events] at h
  · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries, eq_comm]⟩)
  · rcases h with h | h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries]⟩)
  · rcases h with h | h | h
    · exact Or.inl h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries]⟩)
  · rcases h with h | h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries]⟩)
  · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries, eq_comm]⟩)

private theorem mem_attempt_events {worker : Worker} {refused : Bool} {c : Nat} {e : FEvent}
    (h : e ∈ attemptEvents worker refused c) :
    e = .allocationFailed c ∨ (∃ v, e = .allocated c (scratch c) v) ∨
      e = .dropped c (scratch c) := by
  cases worker <;> cases refused <;> simp [attemptEvents] at h
  · rcases h with h | h
    · exact Or.inr (Or.inl ⟨_, h⟩)
    · exact Or.inr (Or.inr h)
  · exact Or.inl h

private theorem mem_child_events {worker : Worker} {refused : Bool} {c b v : Nat} {e : FEvent}
    (h : e ∈ workerEvents worker refused c b v ++ [.joined c]) :
    (e = .read c b v ∨ e = .dropped c b ∨ ∃ o, e = .completed c o ∧
        ∀ b', o.carries = some b' → b' = b) ∨
      e ∈ attemptEvents worker refused c ∨ e = .joined c := by
  simp only [workerEvents, List.mem_append, List.mem_replicate, List.mem_singleton] at h
  rcases h with (⟨_, h⟩ | h | h) | h
  · exact Or.inl (Or.inl h)
  · exact Or.inr (Or.inl h)
  · exact Or.inl (mem_finish_events h)
  · exact Or.inr (Or.inr h)

private theorem child_events_mention {worker : Worker} {refused : Bool} {c b v b' : Nat}
    {e : FEvent} (h : e ∈ workerEvents worker refused c b v ++ [.joined c])
    (mention : bufferOf e = some b') : b' = b ∨ b' = scratch c := by
  rcases mem_child_events h with (rfl | rfl | ⟨o, rfl, ho⟩) | h | rfl
  · exact Or.inl (by simpa [bufferOf] using mention.symm)
  · exact Or.inl (by simpa [bufferOf] using mention.symm)
  · refine Or.inl (ho b' ?_)
    cases o <;> simp [bufferOf, FOutcome.carries] at mention ⊢ <;> exact mention
  · rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl
    · simp [bufferOf] at mention
    · exact Or.inr (by simpa [bufferOf] using mention.symm)
    · exact Or.inr (by simpa [bufferOf] using mention.symm)
  · simp [bufferOf] at mention

private theorem child_events_about {worker : Worker} {refused : Bool} {c b v c' : Nat}
    {e : FEvent} (nz : c ≠ 0) (h : e ∈ workerEvents worker refused c b v ++ [.joined c])
    (about : subjectOf e = some c') : c' = c := by
  rcases mem_child_events h with (rfl | rfl | ⟨o, rfl, _⟩) | h | rfl
  · simpa [subjectOf, nz] using about.symm
  · simpa [subjectOf, nz] using about.symm
  · simpa [subjectOf, nz] using about.symm
  · rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl <;>
      simpa [subjectOf, nz] using about.symm
  · simpa [subjectOf] using about.symm

private theorem child_completes {worker : Worker} {refused : Bool} {c b v k : Nat} {o : FOutcome}
    (h : FEvent.completed k o ∈ workerEvents worker refused c b v ++ [.joined c]) : c = k := by
  rcases mem_child_events h with (h | h | ⟨_, h, _⟩) | h | h
  · cases h
  · cases h
  · cases h
    rfl
  · rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
  · cases h

private theorem child_creates_nobody {worker : Worker} {refused : Bool} {c b v k w : Nat} :
    FEvent.spawned k w ∉ workerEvents worker refused c b v ++ [.joined c] := by
  intro h
  rcases mem_child_events h with (h | h | ⟨_, h, _⟩) | h | h
  · cases h
  · cases h
  · cases h
  · rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
  · cases h

/-- The child releases the Buffer it allocates itself. -/
private theorem child_scratch_released {worker : Worker} {refused : Bool} {c b v k g w : Nat}
    (h : FEvent.allocated k g w ∈ workerEvents worker refused c b v ++ [.joined c]) :
    FEvent.dropped c g ∈ workerEvents worker refused c b v ++ [.joined c] := by
  rcases mem_child_events h with (h | h | ⟨_, h, _⟩) | h | h
  · cases h
  · cases h
  · cases h
  · cases worker with
    | leaf _ _ => simp [attemptEvents] at h
    | attempt _ _ _ _ =>
      cases refused with
      | true => simp [attemptEvents] at h
      | false =>
        simp [attemptEvents] at h
        obtain ⟨_, rfl, _⟩ := h
        simp [workerEvents, attemptEvents]
  · cases h

private theorem reads_monitored {t : List FEvent} {c b v : Nat} (mon : Monitored t)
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

/-- The child's own attempt keeps every guard and settles its own Buffer. -/
private theorem attempt_monitored {t : List FEvent} {c b v : Nat} (worker : Worker)
    (refused : Bool) (mon : Monitored t) (live : Live t b v) (pending : Pending t c)
    (unused : Fresh t (scratch c)) (below : b < identityLimit) :
    Monitored (t ++ attemptEvents worker refused c) ∧
      Live (t ++ attemptEvents worker refused c) b v ∧
      Pending (t ++ attemptEvents worker refused c) c := by
  have above := scratch_above pending.1
  refine ⟨?_, live_append live fun k hk => ?_, pending_append pending ?_ ?_⟩
  · cases worker with
    | leaf _ _ => simpa [attemptEvents] using mon
    | attempt _ value _ _ =>
      cases refused with
      | true =>
        exact monitored_snoc mon fun _ => pending.2.1
      | false =>
        have first := monitored_snoc (e := .allocated c (scratch c) value) mon
          ⟨unused, fun _ => pending.2.1⟩
        have second := monitored_snoc (e := .dropped c (scratch c)) first
          ⟨⟨value, ⟨c, by simp⟩, fun k hk => by
              simp at hk
              exact unused _ hk rfl⟩,
            fun _ => running_append pending.2.1 (by simp)⟩
        simpa [attemptEvents] using second
  · rcases mem_attempt_events hk with h | ⟨_, h⟩ | h <;> cases h
    omega
  · intro h
    rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
  · intro o h
    rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h

private theorem finish_monitored {t : List FEvent} {c b v : Nat} (f : Finish)
    (mon : Monitored t) (live : Live t b v) (pending : Pending t c) :
    Monitored (t ++ (f.events c b v ++ [.joined c])) := by
  have collect : ∀ {t' : List FEvent} {o : FOutcome}, Monitored t' → Pending t' c →
      (∀ b', o.carries = some b' → ∃ v', Live t' b' v') →
      Monitored (t' ++ [.completed c o] ++ [.joined c]) := by
    intro t' o mon' pending' owned
    refine monitored_snoc (monitored_snoc mon' ⟨pending'.2.2, fun _ => pending'.2.1, owned⟩) ?_
    exact ⟨pending'.1, running_append pending'.2.1 (by simp), o, by simp⟩
  have releases : ∀ {t' : List FEvent} {o : FOutcome}, Monitored t' → Live t' b v →
      Pending t' c → o.carries = none →
      Monitored (t' ++ [.dropped c b] ++ [.completed c o] ++ [.joined c]) := by
    intro t' o mon' live' pending' scalar
    refine collect (monitored_snoc mon' ⟨⟨v, live'⟩, fun _ => pending'.2.1⟩)
      (pending_append pending' (by simp) (by simp)) ?_
    intro b' eq
    rw [scalar] at eq
    cases eq
  cases f with
  | keep =>
    simpa [Finish.events] using collect (o := .buffer b) mon pending
      (by intro b' eq; cases eq; exact ⟨v, live⟩)
  | release => simpa [Finish.events] using releases (o := .unit) mon live pending rfl
  | yield =>
    have := releases (o := .i32 v)
      (monitored_snoc (e := .read c b v) mon ⟨live, fun _ => pending.2.1⟩)
      (live_append live (by simp)) (pending_append pending (by simp) (by simp)) rfl
    simpa [Finish.events] using this
  | raise =>
    simpa [Finish.events] using
      releases (o := .error tagWorkerErrorFailed) mon live pending rfl
  | surrender =>
    simpa [Finish.events] using collect (o := .errorWithBuffer tagRecoveryFailed b) mon pending
      (by intro b' eq; cases eq; exact ⟨v, live⟩)

/-- Everything a join reports keeps its guard. -/
private theorem child_events_monitored {t : List FEvent} {c b v : Nat} {worker : Worker}
    {refused : Bool} (mon : Monitored t) (live : Live t b v) (pending : Pending t c)
    (below : b < identityLimit) (unused : Fresh t (scratch c)) :
    Monitored (t ++ (workerEvents worker refused c b v ++ [.joined c])) := by
  have above := scratch_above pending.1
  obtain ⟨mon', live', pending'⟩ := attempt_monitored worker refused
    (reads_monitored mon live pending.2.1 worker.reads)
    (live_append live (by simp [List.mem_replicate]))
    (pending_append pending (by simp [List.mem_replicate]) (by simp [List.mem_replicate]))
    (fresh_append unused (by
      intro e he
      simp only [List.mem_replicate] at he
      obtain ⟨_, rfl⟩ := he
      simp [bufferOf]
      omega)) below
  simpa [workerEvents, List.append_assoc] using
    finish_monitored (worker.finish refused) mon' live' pending'

/-- After a join, the generation went back to the creator or was released. -/
private theorem child_events_settle (worker : Worker) (refused : Bool) (c b v : Nat)
    (below : b < identityLimit) (nz : c ≠ 0) :
    ((worker.finish refused).result b v).owes = some (b, v) ∧
        (∀ k, FEvent.dropped k b ∉ workerEvents worker refused c b v ++ [.joined c]) ∨
      ((worker.finish refused).result b v).owes = none ∧
        FEvent.dropped c b ∈ workerEvents worker refused c b v ++ [.joined c] := by
  have above := scratch_above nz
  have quiet : ∀ k, FEvent.dropped k b ∉ attemptEvents worker refused c := by
    intro k h
    rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
    omega
  cases f : worker.finish refused <;>
    simp [Finish.result, Binding.owes, workerEvents, List.mem_replicate, f, Finish.events, quiet]

private theorem result_child (f : Finish) (b v : Nat) : (f.result b v).child = none := by
  cases f <;> rfl

/-! ## The invariant holds at entry and across every state change -/

theorem initial_invariant : Inv initial [] where
  monitored := monitored_nil
  rootOpen := by simp
  childPositive := by simp [initial]
  generationFresh := by intro b _ _ e he; cases he
  generationLimit := by simp [initial, identityLimit]
  owedBelow := by simp [initial, Binding.owes]
  scratchFresh := by intro c _ _ e he; cases he
  childFresh := by intro c _ e he; cases he
  named := by simp [initial]
  owedLive := by simp [initial, Binding.owes]
  owedOnce := by simp [initial, Binding.owes]
  childPending := by simp [initial, Binding.child]
  childOnce := by simp [initial, Binding.child]
  releasedOrOwed := by simp
  joinedOrOwed := by simp

private theorem alloc_step {st : State} {t : List FEvent} (inv : Inv st t) {x v : Nat}
    (unbound : st.env x = .unbound) (room : st.nextGeneration < identityLimit) :
    Inv ⟨x :: st.names, bind st.env x (.buffer st.nextGeneration v),
        st.nextGeneration + 1, st.nextChild⟩
      (t ++ [.allocated 0 st.nextGeneration v]) where
  monitored := monitored_snoc inv.monitored
    ⟨inv.generationFresh _ (Nat.le_refl _) room, root_acts t⟩
  rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
  childPositive := inv.childPositive
  generationFresh := by
    intro b hb below
    refine fresh_append (inv.generationFresh b (by simp at hb; omega) below) ?_
    intro e he
    simp at he hb
    subst he
    simp [bufferOf]
    omega
  generationLimit := room
  owedBelow := by
    intro y b w h
    by_cases eq : y = x
    · simp [bind, eq, Binding.owes] at h
      obtain ⟨rfl, _⟩ := h
      exact Nat.lt_succ_self _
    · simp only [bind, eq, ite_false] at h
      exact Nat.lt_succ_of_lt (inv.owedBelow y b w h)
  scratchFresh := by
    intro c nz open_
    refine fresh_append (inv.scratchFresh c nz (by simpa using open_)) ?_
    intro e he
    simp at he
    subst he
    have := scratch_above nz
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
      exact inv.generationFresh _ (Nat.le_refl _) room _ hk rfl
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
      have := inv.owedBelow z b v₂ (old z b v₂ ez hz)
      have := new b v₁ hy
      omega
    · subst ez
      have := inv.owedBelow y b v₁ (old y b v₁ ey hy)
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

/-- A fresh name bound to something that owes nothing, with one event that
creates, releases and finishes nothing: a read, or a refused attempt. -/
private theorem note_step {st : State} {t : List FEvent} (inv : Inv st t) {y : Nat}
    {value : Binding} {e : FEvent} (unbound : st.env y = .unbound)
    (inert : value.owes = none) (childless : value.child = none) (guard : Guard t e)
    (quiet : (∃ b v, e = .read 0 b v ∧ b < st.nextGeneration) ∨ e = .allocationFailed 0 ∨
      ∃ w, e = .creationFailed w) :
    Inv (st.note y value) (t ++ [e]) := by
  have owes : ∀ z g w, ((st.note y value).env z).owes = some (g, w) ↔
      (st.env z).owes = some (g, w) := by
    intro z g w
    by_cases eq : z = y
    · subst eq
      simp [State.note, bind, unbound, inert]
      simp [Binding.owes]
    · simp [State.note, bind, eq]
  have child : ∀ z c, ((st.note y value).env z).child = some c ↔
      (st.env z).child = some c := by
    intro z c
    by_cases eq : z = y
    · subst eq
      simp [State.note, bind, unbound, childless]
      simp [Binding.child]
    · simp [State.note, bind, eq]
  have mention : ∀ b, bufferOf e = some b → b < st.nextGeneration := by
    intro b h
    rcases quiet with ⟨_, _, rfl, lt⟩ | rfl | ⟨_, rfl⟩ <;> simp [bufferOf] at h
    omega
  have subject : subjectOf e = none := by
    rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp [subjectOf]
  have undropped : ∀ k b, FEvent.dropped k b ∉ [e] := by
    intro k b h
    rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp at h
  have unjoined : ∀ c, FEvent.joined c ∉ [e] := by
    intro c h
    rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp at h
  have incomplete : ∀ k o, FEvent.completed k o ∉ [e] := by
    intro k o h
    rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp at h
  exact {
    monitored := monitored_snoc inv.monitored guard
    rootOpen := by
      intro o h
      rcases List.mem_append.mp h with h | h
      · exact inv.rootOpen o h
      · exact incomplete 0 o h
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg lim
      refine fresh_append (inv.generationFresh g hg lim) fun e' he hm => ?_
      rw [List.mem_singleton.mp he] at hm
      have := mention g hm
      simp only [State.note] at hg
      omega
    generationLimit := inv.generationLimit
    owedBelow := fun z g w h => inv.owedBelow z g w ((owes z g w).mp h)
    scratchFresh := by
      intro c nz open_
      refine fresh_append (inv.scratchFresh c nz fun h => open_ (List.mem_append_left _ h))
        fun e' he hm => ?_
      rw [List.mem_singleton.mp he] at hm
      have := mention _ hm
      have := scratch_above nz
      have := inv.generationLimit
      omega
    childFresh := by
      intro c hc
      refine unborn_append (inv.childFresh c hc) fun e' he hs => ?_
      rw [List.mem_singleton.mp he, subject] at hs
      cases hs
    named := by
      intro z hz
      by_cases eq : z = y
      · simp [State.note, eq]
      · simp only [State.note, bind, eq, ite_false] at hz
        exact List.mem_cons_of_mem _ (inv.named z hz)
    owedLive := fun z g w h =>
      live_append (inv.owedLive z g w ((owes z g w).mp h)) fun k => undropped k g
    owedOnce := fun z z' g w w' h h' =>
      inv.owedOnce z z' g w w' ((owes z g w).mp h) ((owes z' g w').mp h')
    childPending := fun z c h =>
      pending_append (inv.childPending z c ((child z c).mp h)) (unjoined c) (incomplete c)
    childOnce := fun z z' c h h' =>
      inv.childOnce z z' c ((child z c).mp h) ((child z' c).mp h')
    releasedOrOwed := by
      intro k g w h
      rcases List.mem_append.mp h with h | h
      · rcases inv.releasedOrOwed k g w h with ⟨k', hk'⟩ | ⟨z, w', hz⟩
        · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
        · exact Or.inr ⟨z, w', (owes z g w').mpr hz⟩
      · rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp at h
    joinedOrOwed := by
      intro c w h
      rcases List.mem_append.mp h with h | h
      · rcases inv.joinedOrOwed c w h with h | ⟨z, hz⟩
        · exact Or.inl (List.mem_append_left _ h)
        · exact Or.inr ⟨z, (child z c).mpr hz⟩
      · rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp at h }

/-- Taking the Buffer out of a bound error is no event: the debt changes its
name. -/
private theorem take_step {st : State} {t : List FEvent} (inv : Inv st t)
    {y e tag b v : Nat} (held : st.env e = .held tag b v) (unbound : st.env y = .unbound) :
    Inv (st.move e y (.buffer b v)) t := by
  have ne : y ≠ e := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env e).owes = some (b, v) := by simp [held, Binding.owes]
  have env : ∀ z, (st.move e y (.buffer b v)).env z =
      if z = y then .buffer b v else if z = e then .spent else st.env z := by
    intro z
    simp [State.move, bind]
  have owes : ∀ z g w, ((st.move e y (.buffer b v)).env z).owes = some (g, w) →
      (z = y ∧ g = b ∧ w = v) ∨ (z ≠ e ∧ (st.env z).owes = some (g, w)) := by
    intro z g w h
    rw [env] at h
    split at h
    · rename_i eq
      cases h
      exact Or.inl ⟨eq, rfl, rfl⟩
    · split at h
      · cases h
      · rename_i other
        exact Or.inr ⟨other, h⟩
  have kept : ∀ z, z ≠ y → z ≠ e → (st.move e y (.buffer b v)).env z = st.env z := by
    intro z hy he
    simp [env, hy, he]
  have child : ∀ z c, ((st.move e y (.buffer b v)).env z).child = some c ↔
      (st.env z).child = some c := by
    intro z c
    rw [env]
    split
    · rename_i eq
      subst eq
      simp [unbound, Binding.child]
    · split
      · rename_i eq
        subst eq
        simp [held, Binding.child]
      · rfl
  exact {
    monitored := inv.monitored
    rootOpen := inv.rootOpen
    childPositive := inv.childPositive
    generationFresh := inv.generationFresh
    generationLimit := inv.generationLimit
    owedBelow := by
      intro z g w h
      rcases owes z g w h with ⟨_, rfl, rfl⟩ | ⟨_, h⟩
      · exact inv.owedBelow e g w owed
      · exact inv.owedBelow z g w h
    scratchFresh := inv.scratchFresh
    childFresh := inv.childFresh
    named := by
      intro z hz
      by_cases ey : z = y
      · simp [State.move, ey]
      · refine List.mem_cons_of_mem _ (inv.named z ?_)
        by_cases ee : z = e
        · subst ee
          simp [held]
        · rwa [kept z ey ee] at hz
    owedLive := by
      intro z g w h
      rcases owes z g w h with ⟨_, rfl, rfl⟩ | ⟨_, h⟩
      · exact inv.owedLive e g w owed
      · exact inv.owedLive z g w h
    owedOnce := by
      intro z z' g w w' h h'
      rcases owes z g w h with ⟨rfl, rfl, _⟩ | ⟨other, hz⟩ <;>
        rcases owes z' g w' h' with ⟨rfl, eq, _⟩ | ⟨other', hz'⟩
      · rfl
      · exact absurd (inv.owedOnce z' e g w' v hz' owed) other'
      · subst eq
        exact absurd (inv.owedOnce z e g w v hz owed) other
      · exact inv.owedOnce z z' g w w' hz hz'
    childPending := fun z c h => inv.childPending z c ((child z c).mp h)
    childOnce := fun z z' c h h' =>
      inv.childOnce z z' c ((child z c).mp h) ((child z' c).mp h')
    releasedOrOwed := by
      intro k g w h
      rcases inv.releasedOrOwed k g w h with h | ⟨z, w', hz⟩
      · exact Or.inl h
      · by_cases ee : z = e
        · subst ee
          rw [owed] at hz
          cases hz
          exact Or.inr ⟨y, v, by simp [env, Binding.owes]⟩
        · have ey : z ≠ y := by
            rintro rfl
            rw [unbound] at hz
            cases hz
          exact Or.inr ⟨z, w', by rw [kept z ey ee]; exact hz⟩
    joinedOrOwed := by
      intro c w h
      rcases inv.joinedOrOwed c w h with h | ⟨z, hz⟩
      · exact Or.inl h
      · exact Or.inr ⟨z, (child z c).mpr hz⟩ }

private theorem drop_step {st : State} {t : List FEvent} (inv : Inv st t) {x b v : Nat}
    (held : st.env x = .buffer b v) :
    Inv ⟨st.names, bind st.env x .spent, st.nextGeneration, st.nextChild⟩
      (t ++ [.dropped 0 b]) := by
  have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
  have live : Live t b v := inv.owedLive x b v owed
  have below := inv.owedBelow x b v owed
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
      intro g hg lim
      refine fresh_append (inv.generationFresh g hg lim) ?_
      intro e he
      simp at he hg
      subst he
      simp [bufferOf]
      omega
    generationLimit := inv.generationLimit
    owedBelow := fun z g w h => inv.owedBelow z g w (owes z g w h).2.2
    scratchFresh := by
      intro c nz open_
      refine fresh_append (inv.scratchFresh c nz (by simpa using open_)) ?_
      intro e he
      simp at he
      subst he
      have := scratch_above nz
      have := inv.generationLimit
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

private theorem spawn_step {st : State} {t : List FEvent} (inv : Inv st t)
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
      intro g hg lim
      refine fresh_append (inv.generationFresh g hg lim) ?_
      intro e he
      simp at he
      subst he
      simp [bufferOf]
    generationLimit := inv.generationLimit
    owedBelow := by
      intro z g w hz
      rcases owes z g w hz with ⟨_, rfl, rfl⟩ | ⟨_, _, hz⟩
      · exact inv.owedBelow x g w owed
      · exact inv.owedBelow z g w hz
    scratchFresh := by
      intro c nz open_
      refine fresh_append (inv.scratchFresh c nz (by simpa using open_)) ?_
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

private theorem join_step {st : State} {t : List FEvent} (inv : Inv st t)
    {y h c b v : Nat} {code : Worker} (refused : Bool)
    (held : st.env h = .handle c code b v) (unbound : st.env y = .unbound) :
    Inv ⟨y :: st.names, bind (bind st.env h .spent) y ((code.finish refused).result b v),
        st.nextGeneration, st.nextChild⟩
      (t ++ (workerEvents code refused c b v ++ [.joined c])) := by
  have ne : y ≠ h := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env h).owes = some (b, v) := by simp [held, Binding.owes]
  have own : (st.env h).child = some c := by simp [held, Binding.child]
  have live := inv.owedLive h b v owed
  have below : b < identityLimit := Nat.lt_of_lt_of_le (inv.owedBelow h b v owed) inv.generationLimit
  have pending := inv.childPending h c own
  have nz := pending.1
  have atResult : bind (bind st.env h .spent) y ((code.finish refused).result b v) y =
      (code.finish refused).result b v := by simp [bind]
  have atHandle : bind (bind st.env h .spent) y ((code.finish refused).result b v) h = .spent := by
    simp [bind, Ne.symm ne]
  have elsewhere : ∀ z, z ≠ y → z ≠ h →
      bind (bind st.env h .spent) y ((code.finish refused).result b v) z = st.env z := by
    intro z hy hh
    simp [bind, hy, hh]
  have settle := child_events_settle code refused c b v below nz
  have owes : ∀ z g w,
      (bind (bind st.env h .spent) y ((code.finish refused).result b v) z).owes = some (g, w) →
      (z = y ∧ g = b ∧ w = v ∧ ((code.finish refused).result b v).owes = some (b, v)) ∨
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
      (bind (bind st.env h .spent) y ((code.finish refused).result b v) z).child = some c' →
      c' ≠ c ∧ (st.env z).child = some c' := by
    intro z c' hz
    by_cases ey : z = y
    · subst ey
      rw [atResult, result_child] at hz
      cases hz
    · by_cases eh : z = h
      · subst eh
        rw [atHandle] at hz
        cases hz
      · rw [elsewhere z ey eh] at hz
        refine ⟨?_, hz⟩
        rintro rfl
        exact eh (inv.childOnce z h c' hz own)
  have about : ∀ {e : FEvent} {c'}, c' ≠ c → e ∈ workerEvents code refused c b v ++ [.joined c] →
      subjectOf e ≠ some c' := fun other he hs => other (child_events_about nz he hs)
  exact {
    monitored := child_events_monitored inv.monitored live pending below
      (inv.scratchFresh c nz pending.2.1.2)
    rootOpen := by
      intro o ho
      rcases List.mem_append.mp ho with ho | ho
      · exact inv.rootOpen o ho
      · exact nz (child_completes ho)
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg lim
      have := inv.owedBelow h b v owed
      have := scratch_above nz
      refine fresh_append (inv.generationFresh g hg lim) fun e he hm => ?_
      have := child_events_mention he hm
      simp at hg
      omega
    generationLimit := inv.generationLimit
    owedBelow := by
      intro z g w hz
      rcases owes z g w hz with ⟨_, rfl, rfl, _⟩ | ⟨_, _, _, hz⟩
      · exact inv.owedBelow h g w owed
      · exact inv.owedBelow z g w hz
    scratchFresh := by
      intro c' nz' open_
      have other : c' ≠ c := by
        rintro rfl
        exact open_ (by simp)
      have above := scratch_above nz'
      refine fresh_append (inv.scratchFresh c' nz'
        (fun hj => open_ (List.mem_append_left _ hj))) fun e he hm => ?_
      rcases child_events_mention he hm with eq | eq
      · omega
      · exact other (scratch_injective eq)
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
        have small := inv.owedBelow z g w hz
        have := inv.generationLimit
        have := scratch_above nz
        rcases child_events_mention hk rfl with eq | eq
        · exact other eq
        · omega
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
      · exact Or.inl ⟨c, List.mem_append_right _ (child_scratch_released hk)⟩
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
      · exact absurd hc child_creates_nobody }


/-! ## Every run -/

private theorem emit_some {events es : List FEvent} {left : Script}
    {later : Option (List FEvent × Script)} (h : emit events later = some (es, left)) :
    ∃ more, later = some (more, left) ∧ es = events ++ more := by
  cases later with
  | none => simp [emit] at h
  | some pair =>
    obtain ⟨more, script⟩ := pair
    simp only [emit, Option.map_some, Option.some.injEq, Prod.mk.injEq] at h
    exact ⟨more, by rw [h.2], h.1.symm⟩

private theorem fresh_unbound {st : State} {x : Nat} (h : st.fresh x = true) :
    st.env x = .unbound := by
  simpa [State.fresh] using h

/-- A settled state may end the entry with any result that carries no Buffer. -/
private theorem finish_step {st : State} {t : List FEvent} (inv : Inv st t) {o : FOutcome}
    (settled : st.settled = true) (scalar : o.carries = none) :
    Monitored (t ++ [.completed 0 o]) ∧ Closed (t ++ [.completed 0 o]) := by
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
    rw [scalar] at h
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
  · exact ⟨t, _, rfl⟩

private theorem endValue_scalar {st : State} {result : Ret} {o : FOutcome}
    (h : endValue st result = some o) : o.carries = none := by
  cases result <;> simp only [endValue] at h <;> split at h <;> cases h <;> rfl

/-- From any state the invariant holds of, a run ends monitored and closed,
whatever the script says. -/
theorem run_is_monitored_and_closed {workers : List Worker} :
    ∀ {code : Code} {st : State} {script left : Script} {t events : List FEvent}, Inv st t →
      run workers st script code = some (events, left) →
      Monitored (t ++ events) ∧ Closed (t ++ events) := by
  intro code
  induction code with
  | ret result =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i settled
      cases value : endValue st result with
      | none => simp [value] at h
      | some o =>
        simp only [value, Option.map_some, Option.some.injEq, Prod.mk.injEq] at h
        rw [← h.1]
        exact finish_step inv settled (endValue_scalar value)
    · cases h
  | read y x rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i b v held
      split at h
      · rename_i fresh
        obtain ⟨more, later, rfl⟩ := emit_some h
        have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
        rw [← List.append_assoc]
        exact ih (note_step inv (fresh_unbound fresh) rfl rfl
          ⟨inv.owedLive x b v owed, root_acts t⟩
          (Or.inl ⟨b, v, rfl, inv.owedBelow x b v owed⟩)) later
      · cases h
    · cases h
  | drop x rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      obtain ⟨more, later, rfl⟩ := emit_some h
      rw [← List.append_assoc]
      exact ih (drop_step inv held) later
    · cases h
  | take y e rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      split at h
      · rename_i fresh
        exact ih (take_step inv held (fresh_unbound fresh)) h
      · cases h
    · cases h
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · split at h
      · rename_i ok
        simp only [Bool.and_eq_true, decide_eq_true_eq] at ok
        obtain ⟨more, later, rfl⟩ := emit_some h
        rw [← List.append_assoc]
        exact ihRest (alloc_step inv (fresh_unbound ok.1) ok.2) later
      · cases h
    · split at h
      · rename_i fresh
        obtain ⟨more, later, rfl⟩ := emit_some h
        rw [← List.append_assoc]
        exact ihFailed (note_step inv (fresh_unbound fresh) rfl rfl (root_acts t)
          (Or.inr (Or.inl rfl))) later
      · cases h
  | spawn h' worker x e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      split at h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihRest (spawn_step inv held (fresh_unbound fresh)) later
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihFailed (note_step inv (fresh_unbound fresh) rfl rfl trivial
            (Or.inr (Or.inr ⟨_, rfl⟩))) later
        · cases h
    · cases h
  | join y h' rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i c code b v held
      split at h
      · rename_i fresh
        have after := join_step inv (script.refuses code c) held (fresh_unbound fresh)
        split at h
        · split at h
          · rename_i tag eq
            split at h
            · rename_i settled
              simp only [Option.some.injEq, Prod.mk.injEq] at h
              rw [← h.1, ← List.append_assoc]
              exact finish_step after settled rfl
            · cases h
          · cases h
        · obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ih after later
      · cases h
    · cases h
  | collect y h' e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      split at h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihFailed (join_step inv (script.refuses _ _) held (fresh_unbound fresh)) later
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihRest (join_step inv (script.refuses _ _) held (fresh_unbound fresh)) later
        · cases h
    · cases h

/-! ## An accepted program has a run under every script -/

private theorem has_finish (worker : Worker) (refused : Bool) :
    worker.has (worker.finish refused) = true := by
  cases refused <;> simp [Worker.has]

/-- The `Ok` arm is checked against the value a normal finish really gives. -/
private theorem returned_is_the_result {worker : Worker} (formed : worker.wellFormed = true)
    (refused : Bool) (normal : (worker.finish refused).fails = false) (b v : Nat) :
    worker.returned b v = (worker.finish refused).result b v := by
  have here := has_finish worker refused
  simp only [Worker.wellFormed, Bool.and_eq_true, Bool.not_eq_true', Bool.and_eq_false_iff]
    at formed
  cases f : worker.finish refused <;> rw [f] at here normal <;>
    simp_all [Worker.returned, Finish.result, Finish.fails]

private theorem raised_is_the_result {worker : Worker} (formed : worker.wellFormed = true)
    (refused : Bool) (fails : (worker.finish refused).fails = true) (b v : Nat) :
    worker.raised b v = (worker.finish refused).result b v := by
  have here := has_finish worker refused
  simp only [Worker.wellFormed, Bool.and_eq_true, Bool.not_eq_true', Bool.and_eq_false_iff]
    at formed
  cases f : worker.finish refused <;> rw [f] at here fails <;>
    simp_all [Worker.raised, Finish.result, Finish.fails]

/-- Every handle in the state is on a well-formed worker. -/
def Formed (st : State) : Prop :=
  ∀ x c worker b v, st.env x = .handle c worker b v → worker.wellFormed = true

private theorem formed_bind {env : Nat → Binding} {names names' : List Nat} {g g' n n' : Nat}
    (formed : Formed ⟨names, env, g, n⟩) {y : Nat} {value : Binding}
    (ok : ∀ c worker b v, value = .handle c worker b v → worker.wellFormed = true) :
    Formed ⟨names', bind env y value, g', n'⟩ := by
  intro x c worker b v h
  simp only [bind] at h
  split at h
  · exact ok c worker b v h
  · exact formed x c worker b v h

private theorem emit_isSome {events : List FEvent} {later : Option (List FEvent × Script)}
    (h : later.isSome = true) : (emit events later).isSome = true := by
  simpa [emit] using h

private theorem result_is_no_handle {f : Finish} {b v c b' v' : Nat} {worker : Worker} :
    f.result b v ≠ .handle c worker b' v' := by
  cases f <;> simp [Finish.result]

theorem accepted_code_runs {workers : List Worker}
    (sound : workers.all Worker.wellFormed = true) :
    ∀ {code : Code} {st : State} (script : Script), Formed st →
      accepts workers st code = true → (run workers st script code).isSome = true := by
  intro code
  induction code with
  | ret result =>
    intro st script formed h
    simp only [accepts, Bool.and_eq_true] at h
    simpa [run, h.1] using h.2
  | read y x rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1, ite_true]
      exact emit_isSome (ih script (formed_bind formed (by intro _ _ _ _ h; cases h)) h.2)
    · cases h
  | drop x rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [run, held]
      exact emit_isSome (ih script (formed_bind formed (by intro _ _ _ _ h; cases h)) h)
    · cases h
  | take y e rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1, ite_true]
      exact ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (by intro _ _ _ _ h; cases h)) (by intro _ _ _ _ h; cases h)) h.2
    · cases h
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts, Bool.and_eq_true] at h
    obtain ⟨⟨⟨⟨⟨freshX, freshE⟩, _⟩, room⟩, bad⟩, good⟩ := h
    simp only [run, freshX, freshE, room, Bool.and_self, ite_true]
    split
    · exact emit_isSome (ihRest _ (formed_bind formed (by intro _ _ _ _ h; cases h)) good)
    · exact emit_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ h; cases h)) bad)
  | spawn h' worker x e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i code _ _ there held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨freshH, freshE⟩, bad⟩, good⟩ := h
      simp only [run, there, held, freshH, freshE, ite_true]
      split
      · refine emit_isSome (ihRest _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ h; cases h)) ?_) good)
        intro _ _ _ _ eq
        cases eq
        exact List.all_eq_true.mp sound _ (List.mem_of_getElem? there)
      · exact emit_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ h; cases h)) bad)
    · cases h
  | join y h' rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i child code b v held
      have ok := formed _ _ _ _ _ held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨freshY, noPayload⟩, quiet⟩, good⟩ := h
      simp only [run, held, freshY, ite_true]
      have here := has_finish code (script.refuses code child)
      split
      · rename_i fails
        have same := raised_is_the_result ok _ fails b v
        cases f : code.finish (script.refuses code child) <;> rw [f] at here fails same <;>
          simp [Finish.fails] at fails
        · rw [here, same] at quiet
          simp only [Finish.result, Bool.not_true, Bool.false_or] at quiet ⊢
          simp [quiet]
        · simp [here] at noPayload
      · rename_i normal
        have same := returned_is_the_result ok _ (by simpa using normal) b v
        rw [same] at good
        exact emit_isSome (ih _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ h; cases h))
          (fun _ _ _ _ h => absurd h result_is_no_handle)) good)
    · cases h
  | collect y h' e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i child code b v held
      have ok := formed _ _ _ _ _ held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, _⟩, _⟩, bad⟩, good⟩ := h
      simp only [run, held, freshY, freshE, ite_true]
      split
      · rename_i fails
        rw [raised_is_the_result ok _ fails b v] at bad
        exact emit_isSome (ihFailed _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ h; cases h))
          (fun _ _ _ _ h => absurd h result_is_no_handle)) bad)
      · rename_i normal
        rw [returned_is_the_result ok _ (by simpa using normal) b v] at good
        exact emit_isSome (ihRest _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ h; cases h))
          (fun _ _ _ _ h => absurd h result_is_no_handle)) good)
    · cases h

/-! ## The theorems about every program and every script -/

/-- **For every accepted program and every script** the run exists: a refused
allocation, a refused creation or a raised worker error always meets an arm the
acceptance decision has checked. -/
theorem accepted_program_runs {program : Program} (accepted : program.accepted = true)
    (script : Script) : (run program.workers initial script program.body).isSome = true := by
  simp only [Program.accepted, Bool.and_eq_true] at accepted
  exact accepted_code_runs accepted.1 script (by intro x c w b v h; cases h) accepted.2

/-- `refused` is the acceptance decision alone; no script turns an accepted
program into a refused one. -/
theorem refusal_ignores_the_script (program : Program) (script : Script) :
    lower program script = .refused ↔ program.accepted = false := by
  unfold lower
  cases accepted : program.accepted with
  | false => simp
  | true =>
    have runs := accepted_program_runs accepted script
    cases r : run program.workers initial script program.body with
    | none => simp [r] at runs
    | some pair => cases used : pair.2.used <;> simp [used]

theorem scripted_run_is_monitored_and_closed {program : Program} {script : Script}
    {t : List FEvent} (traced : lower program script = .trace t) : Monitored t ∧ Closed t := by
  unfold lower at traced
  split at traced
  · split at traced
    · cases traced
    · rename_i events left ran
      split at traced
      · cases traced
        simpa using run_is_monitored_and_closed initial_invariant ran
      · cases traced
  · cases traced

/-- **For every program of the fragment and every script**: a scripted run's
trace satisfies every order constraint of the CTP-1 relation, whichever
allocations and creations are refused and whichever workers raise. -/
theorem scripted_trace_is_ordered {program : Program} {script : Script} {t : List FEvent}
    (traced : lower program script = .trace t) : checkOrder t = 0 :=
  let ⟨mon, closed⟩ := scripted_run_is_monitored_and_closed traced
  monitored_closed_trace_is_ordered mon closed

/-- The whole reference check admits the trace, or refuses it for one reason
only: two of its events are equal (class 2). -/
theorem scripted_trace_class {program : Program} {script : Script} {t : List FEvent}
    (traced : lower program script = .trace t) :
    declare t = if hasDuplicate t then 2 else 0 :=
  let ⟨mon, closed⟩ := scripted_run_is_monitored_and_closed traced
  monitored_closed_trace_class mon closed

/-- When no read and no refused attempt repeats, the whole reference check
admits the trace. -/
theorem scripted_trace_is_declared {program : Program} {script : Script} {t : List FEvent}
    (traced : lower program script = .trace t) (single : repeatsNothing t = true) :
    declare t = 0 :=
  let ⟨mon, closed⟩ := scripted_run_is_monitored_and_closed traced
  monitored_closed_trace_is_declared mon closed single

/-! ## The first slice is the empty script -/

def ofFinish : SourceTaskTrace.Finish → Finish
  | .keep => .keep
  | .release => .release
  | .yield => .yield

def ofWorker : SourceTaskTrace.Worker → Worker
  | .leaf reads finish => .leaf reads (ofFinish finish)

def ofBinding : SourceTaskTrace.Binding → Binding
  | .unbound => .unbound
  | .spent => .spent
  | .unit => .unit
  | .int value => .int value
  | .buffer generation value => .buffer generation value
  | .handle child worker generation value => .handle child (ofWorker worker) generation value

def ofOutcome : TaskTraceRelation.Outcome → FOutcome
  | .unit => .unit
  | .i32 value => .i32 value
  | .buffer generation => .buffer generation

/-- The first slice's alphabet, inside this one. -/
def ofEvent : TaskTraceRelation.Event → FEvent
  | .allocated task buffer payload => .allocated task buffer payload
  | .allocationFailed task => .allocationFailed task
  | .spawned child worker => .spawned child worker
  | .creationFailed worker => .creationFailed worker
  | .read task buffer value => .read task buffer value
  | .dropped task buffer => .dropped task buffer
  | .loaned borrower buffer => .loaned borrower buffer
  | .returned borrower buffer => .returned borrower buffer
  | .completed task outcome => .completed task (ofOutcome outcome)
  | .joined child => .joined child

def ofRet : SourceTaskTrace.Ret → Ret
  | .lit value => .lit value
  | .var x => .var x

/-- The first slice's body with the failure arms `failed` and the binder `e`
written in. The first slice leaves both unsaid. -/
def ofBody (e : Nat) (failed : Code) (result : SourceTaskTrace.Ret) : List Stmt → Code
  | [] => .ret (ofRet result)
  | .alloc x value :: rest => .alloc x value e failed (ofBody e failed result rest)
  | .spawn h worker x :: rest => .spawn h worker x e failed (ofBody e failed result rest)
  | .join y h :: rest => .join y h (ofBody e failed result rest)
  | .read y x :: rest => .read y x (ofBody e failed result rest)
  | .drop x :: rest => .drop x (ofBody e failed result rest)

def allSucceed : Script := ⟨[], [], []⟩

private theorem ofBinding_unbound {b : SourceTaskTrace.Binding} :
    ofBinding b = .unbound ↔ b = .unbound := by
  cases b <;> simp [ofBinding]

/-- The state of the first slice, read here. -/
def ofState (st : SourceTaskTrace.State) : State :=
  ⟨st.names, fun x => ofBinding (st.env x), st.nextGeneration, st.nextChild⟩

private theorem ofState_bind (env : Nat → SourceTaskTrace.Binding) (x : Nat)
    (value : SourceTaskTrace.Binding) :
    (fun y => ofBinding (SourceTaskTrace.bind env x value y)) =
      bind (fun y => ofBinding (env y)) x (ofBinding value) := by
  funext y
  simp only [SourceTaskTrace.bind, bind]
  split <;> rfl

private theorem ofState_settled (st : SourceTaskTrace.State) :
    (ofState st).settled = st.names.all fun x => !(st.env x).live := by
  simp only [State.settled, ofState]
  congr 1
  funext x
  cases st.env x <;> rfl

private theorem ofWorker_events (worker : SourceTaskTrace.Worker) (c b v : Nat) :
    workerEvents (ofWorker worker) false c b v ++ [.joined c] =
      (SourceTaskTrace.workerEvents worker c b v ++ [TaskTraceRelation.Event.joined c]).map ofEvent := by
  obtain ⟨reads, how⟩ := worker
  cases how <;>
    simp [workerEvents, ofWorker, ofFinish, Worker.reads, attemptEvents, Worker.finish,
      Finish.events, SourceTaskTrace.workerEvents, ofEvent, ofOutcome, List.replicate_succ']

private theorem ofWorker_result (worker : SourceTaskTrace.Worker) (b v : Nat) :
    ((ofWorker worker).finish false).result b v =
      ofBinding (SourceTaskTrace.workerResult worker b v) := by
  obtain ⟨reads, how⟩ := worker
  cases how <;> rfl

private theorem ofWorker_succeeds (worker : SourceTaskTrace.Worker) :
    ((ofWorker worker).finish false).fails = false := by
  obtain ⟨reads, how⟩ := worker
  cases how <;> rfl

private theorem ofWorker_never_attempts (worker : SourceTaskTrace.Worker) :
    (ofWorker worker).attempts = false := by
  cases worker
  rfl

/-- One accepted body of the first slice, statement by statement. `room` keeps
the entry's own Buffer numbers below `2^32`. -/
private theorem all_success_body {workers : List SourceTaskTrace.Worker} {e : Nat}
    {failed : Code} {result : SourceTaskTrace.Ret} {value : Nat} :
    ∀ {body : List Stmt} {st final : SourceTaskTrace.State}
      {events : List TaskTraceRelation.Event},
      st.nextGeneration + body.length ≤ identityLimit →
      SourceTaskTrace.lowerBody workers st body = some (final, events) →
      (final.names.all fun x => !(final.env x).live) = true →
      SourceTaskTrace.resultValue final result = some value →
      run (workers.map ofWorker) (ofState st) allSucceed (ofBody e failed result body) =
        some ((events ++ [TaskTraceRelation.Event.completed 0 (.i32 value)]).map ofEvent, allSucceed) := by
  intro body
  induction body with
  | nil =>
    intro st final events _ body settled ended
    simp only [SourceTaskTrace.lowerBody, Option.some.injEq, Prod.mk.injEq] at body
    obtain ⟨rfl, rfl⟩ := body
    have ends : endValue (ofState st) (ofRet result) = some (.i32 value) := by
      cases result with
      | lit literal =>
        simp only [SourceTaskTrace.resultValue] at ended
        split at ended
        · rename_i lt
          cases ended
          simp [ofRet, endValue, lt]
        · cases ended
      | var x =>
        simp only [SourceTaskTrace.resultValue] at ended
        split at ended
        · rename_i held
          cases ended
          simp [ofRet, endValue, ofState, held, ofBinding]
        · cases ended
    simp [ofBody, run, ofState_settled, settled, ends, ofEvent, ofOutcome]
  | cons stmt rest ih =>
    intro st final events room body settled ended
    simp only [SourceTaskTrace.lowerBody] at body
    split at body
    · cases body
    · rename_i st' first step
      split at body
      · cases body
      · rename_i final' more later
        simp only [Option.some.injEq, Prod.mk.injEq] at body
        obtain ⟨rfl, rfl⟩ := body
        simp only [List.length_cons] at room
        cases stmt with
        | alloc x payload =>
          simp only [SourceTaskTrace.lowerStmt] at step
          split at step
          · rename_i ok
            cases step
            have next := ih (by simp only; omega) later settled ended
            simp only [ofState, ofState_bind] at next
            have lt : st.nextGeneration < identityLimit := by omega
            simp [ofBody, run, allSucceed, SourceTaskFailures.next, State.fresh, ofState,
              ok.1, ofBinding, lt, State.allocate]
            simp only [allSucceed, ofBinding] at next
            simp [next, emit, ofEvent]
          · cases step
        | spawn h worker x =>
          simp only [SourceTaskTrace.lowerStmt] at step
          split at step
          · rename_i code b v there held
            split at step
            · rename_i unbound
              cases step
              have next := ih (by simp only; omega) later settled ended
              simp only [ofState, ofState_bind] at next
              simp [ofBody, run, allSucceed, SourceTaskFailures.next, State.fresh, ofState,
                there, held, unbound, ofBinding, State.create]
              simp only [allSucceed, ofBinding] at next
              simp [next, emit, ofEvent]
            · cases step
          · cases step
        | join y h =>
          simp only [SourceTaskTrace.lowerStmt] at step
          split at step
          · rename_i c code b v held
            split at step
            · rename_i unbound
              cases step
              have next := ih (by simp only; omega) later settled ended
              simp only [ofState, ofState_bind, ← ofWorker_result] at next
              simp only [ofBody, run, ofState, held, ofBinding, Script.refuses, Script.after,
                ofWorker_never_attempts, Bool.false_and, ofWorker_succeeds, State.fresh,
                unbound, decide_true, ite_true, Bool.false_eq_true, ite_false, State.move,
                ofWorker_events]
              simp only [ofBinding] at next
              simp [next, emit]
            · cases step
          · cases step
        | read y x =>
          simp only [SourceTaskTrace.lowerStmt] at step
          split at step
          · rename_i b v held
            split at step
            · rename_i unbound
              cases step
              have next := ih (by simp only; omega) later settled ended
              simp only [ofState, ofState_bind] at next
              simp [ofBody, run, State.fresh, ofState, held, unbound, ofBinding, State.note]
              simp only [ofBinding] at next
              simp [next, emit, ofEvent]
            · cases step
          · cases step
        | drop x =>
          simp only [SourceTaskTrace.lowerStmt] at step
          split at step
          · rename_i b v held
            cases step
            have next := ih (by simp only; omega) later settled ended
            simp only [ofState, ofState_bind] at next
            simp [ofBody, run, ofState, held, ofBinding, State.spend]
            simp only [ofBinding] at next
            simp [next, emit, ofEvent]
          · cases step

/-- **The first slice is the all-success run.** Write any failure arms into a
program `QCore.SourceTaskTrace.lower` accepts: under the script that refuses
nothing, `run` gives that very trace. -/
theorem all_success_run_is_the_first_slice {program : SourceTaskTrace.Program}
    {t : List TaskTraceRelation.Event} (e : Nat) (failed : Code)
    (accepted : SourceTaskTrace.lower program = some t)
    (room : program.body.length < identityLimit) :
    run (program.workers.map ofWorker) initial allSucceed
      (ofBody e failed program.result program.body) = some (t.map ofEvent, allSucceed) := by
  unfold SourceTaskTrace.lower at accepted
  split at accepted
  · cases accepted
  · rename_i st events body
    split at accepted
    · rename_i settled
      split at accepted
      · cases accepted
      · rename_i value ended
        cases accepted
        exact all_success_body (st := SourceTaskTrace.initial)
          (by simp only [SourceTaskTrace.initial]; omega) body settled ended
    · cases accepted

/-- The same, through `lower`: accepted failure arms change no event of the
all-success trace. -/
theorem all_success_lowering_is_the_first_slice {program : SourceTaskTrace.Program}
    {t : List TaskTraceRelation.Event} (e : Nat) (failed : Code)
    (accepted : SourceTaskTrace.lower program = some t)
    (room : program.body.length < identityLimit)
    (arms : Program.accepted
      ⟨program.workers.map ofWorker, ofBody e failed program.result program.body⟩ = true) :
    lower ⟨program.workers.map ofWorker, ofBody e failed program.result program.body⟩
      allSucceed = .trace (t.map ofEvent) := by
  simp only [lower, arms, ite_true, all_success_run_is_the_first_slice e failed accepted room]
  rfl

/-! ## The fragment is not vacuous, and its limits are real -/

/-- CT12's program: the refused creation gives the Buffer back to the entry. -/
def ct12Program : Program :=
  ⟨[.leaf 0 .keep],
    .alloc 0 42 9 (.ret (.raise 9)) (.spawn 1 0 0 8
      (.read 4 0 (.drop 0 (.ret (.var 4))))
      (.join 2 1 (.read 3 2 (.drop 2 (.ret (.var 3))))))⟩

theorem ct12_program_runs_under_both_creation_decisions :
    lower ct12Program allSucceed =
      .trace [.allocated 0 1 42, .spawned 1 0, .completed 1 (.buffer 1), .joined 1,
        .read 0 1 42, .dropped 0 1, .completed 0 (.i32 42)] ∧
    lower ct12Program ⟨[], [false], []⟩ =
      .trace [.allocated 0 1 42, .creationFailed 0, .read 0 1 42, .dropped 0 1,
        .completed 0 (.i32 42)] ∧
    lower ct12Program ⟨[false], [], []⟩ =
      .trace [.allocationFailed 0, .completed 0 (.error tagAllocError)] ∧
    lower ct12Program ⟨[false], [false], []⟩ = .unused := by
  decide

/-- A worker that returns its Buffer's value, or hands the Buffer back inside a
typed error when its own allocation is refused (CT17's shape). -/
def recoveryProgram : Program :=
  ⟨[.attempt 1 7 .yield .surrender],
    .alloc 0 42 9 (.ret (.raise 9)) (.spawn 1 0 0 8 (.drop 0 (.ret (.raise 8)))
      (.collect 2 1 3 (.take 4 3 (.read 5 4 (.drop 4 (.ret (.var 5))))) (.ret (.var 2))))⟩

theorem recovery_program_takes_the_buffer_back :
    lower recoveryProgram ⟨[], [], [1]⟩ =
      .trace [.allocated 0 1 42, .spawned 1 0, .read 1 1 42, .allocationFailed 1,
        .completed 1 (.errorWithBuffer tagRecoveryFailed 1), .joined 1, .read 0 1 42,
        .dropped 0 1, .completed 0 (.i32 42)] := by
  decide

/-- One defect in one arm refuses the program under every script, the ones that
never reach the arm included. -/
theorem defective_failure_arms_are_refused (script : Script) :
    -- the refused creation leaks the Buffer it gave back
    lower ⟨[.leaf 0 .release], .alloc 0 42 9 (.ret (.raise 9)) (.spawn 1 0 0 8
      (.ret (.raise 8)) (.join 2 1 (.ret (.lit 0))))⟩ script = .refused ∧
    -- the error arm drops a Buffer the child already released
    lower ⟨[.leaf 0 .raise], .alloc 0 42 9 (.ret (.raise 9)) (.spawn 1 0 0 8
      (.drop 0 (.ret (.raise 8))) (.collect 2 1 3 (.drop 0 (.ret (.raise 3)))
        (.ret (.lit 0))))⟩ script = .refused ∧
    -- the error arm forgets the Buffer inside the error
    lower ⟨[.attempt 0 7 .release .surrender], .alloc 0 42 9 (.ret (.raise 9))
      (.spawn 1 0 0 8 (.drop 0 (.ret (.raise 8))) (.collect 2 1 3 (.ret (.lit 0))
        (.ret (.lit 0))))⟩ script = .refused := by
  simp only [refusal_ignores_the_script]
  decide

/-- Two refused allocations of one task are equal events, so the whole check
refuses the trace although its order is admitted. -/
def retryProgram : Program :=
  ⟨[], .alloc 0 5 9 (.alloc 1 6 8 (.ret (.raise 9)) (.drop 1 (.ret (.lit 2))))
    (.drop 0 (.ret (.lit 1)))⟩

theorem single_refusals_are_needed :
    ∃ t, lower retryProgram ⟨[false, false], [], []⟩ = .trace t ∧ checkOrder t = 0 ∧
      declare t = 2 :=
  ⟨_, rfl, by decide, by decide⟩

end QCore.SourceTaskFailures
