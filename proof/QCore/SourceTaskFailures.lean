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
import QCore.TaskTraceJoinFailureMonitor

/-! Card TASK-TRACE-FAILURE-SCRIPTS: the lowering of `QCore.SourceTaskTrace`
extended from the all-success run to every scripted run.

`Code` is that module's straight line with its failure arms written out: each
allocation and creation is a `match` with an error arm, a join is `?` or a
`match`, and a worker may attempt one Buffer of its own and may finish by
raising a typed error, with or without its Buffer.

`accepts` is the acceptance decision. It looks at every arm and never at a
script. `run` is one run under a `Script` of refused root allocations, refused
creations and refused worker allocations. `lower` puts them together.

Card TASK-TRACE-LOANS-WRITES adds the creator's whole-payload write and the
shared read loan: a borrowing worker reads a Buffer its creator keeps, and the
creator may read it but not write, release or move it until every borrower is
joined. Every theorem below, the ones about scripts included, covers both. A
range write lease is not in this fragment: its events are outside the order
alphabet by constraint 15n. `QCore.SourceTaskSharing` states what the loans of a
trace mean.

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

/-- How a worker that only borrows its parameter ends. -/
inductive Reply where
  /-- `return;` -/
  | done
  /-- `let v = qcore_buffer_read(buffer); return v;` -/
  | value
  /-- `raise WorkerError::Failed;` -/
  | raise
  deriving DecidableEq, Repr

/-- A leaf worker: `reads` reads of its parameter, then its finish. `attempt`
first tries to allocate one Buffer of its own; it drops that Buffer and takes
`granted`, or takes `refused` when the allocation is refused. `reader` and
`readerAttempt` are the same over a `borrow<Buffer>` parameter. -/
inductive Worker where
  | leaf (reads : Nat) (finish : Finish)
  | attempt (reads value : Nat) (granted refused : Finish)
  | reader (reads : Nat) (reply : Reply)
  | readerAttempt (reads value : Nat) (granted refused : Reply)
  deriving DecidableEq, Repr

/-- A value written into a Buffer. -/
inductive Operand where
  | lit (value : Nat)
  | var (x : Nat)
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
  /-- `let y = qcore_buffer_write(x, value);` -/
  | write (y x : Nat) (value : Operand) (rest : Code)
  /-- `drop x;` -/
  | drop (x : Nat) (rest : Code)
  /-- `let y = qcore_error_payload(e);` -/
  | take (y e : Nat) (rest : Code)
  /-- `match qcore_buffer_new(value) { Ok x => rest, Err e => failed }` -/
  | alloc (x value e : Nat) (failed rest : Code)
  /-- `match spawn s WORKER(move x) { Ok h => rest, Err e => failed }` -/
  | spawn (h worker x e : Nat) (failed rest : Code)
  /-- `match spawn s WORKER(read x share SHARE) { Ok h => rest, Err e => failed }` -/
  | share (h worker x share e : Nat) (failed rest : Code)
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

/-- A borrower's end, as the finish that binds the same result. -/
def Reply.finish : Reply → Finish
  | .done => .release
  | .value => .yield
  | .raise => .raise

def Worker.finish : Worker → Bool → Finish
  | .leaf _ finish, _ => finish
  | .attempt _ _ granted refused, no => if no then refused else granted
  | .reader _ reply, _ => reply.finish
  | .readerAttempt _ _ granted refused, no => if no then refused.finish else granted.finish

def Worker.attempts : Worker → Bool
  | .leaf _ _ => false
  | .attempt _ _ _ _ => true
  | .reader _ _ => false
  | .readerAttempt _ _ _ _ => true

/-- The parameter is `borrow<Buffer>`: the creator keeps the Buffer. -/
def Worker.borrows : Worker → Bool
  | .leaf _ _ => false
  | .attempt _ _ _ _ => false
  | .reader _ _ => true
  | .readerAttempt _ _ _ _ => true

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
    | .reader _ _ => true
    | .readerAttempt _ value _ _ => decide (value < literalLimit)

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
`held` one that still owes its Buffer. A handle keeps the read share its child
was given, 0 for a child that was given the Buffer itself. -/
inductive Binding where
  | unbound
  | spent
  | unit
  | int (value : Nat)
  | buffer (generation value : Nat)
  | handle (child : Nat) (worker : Worker) (generation value share : Nat)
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
  | .handle _ _ _ _ _ => true
  | .held _ _ _ => true
  | _ => false

def State.settled (st : State) : Bool := st.names.all fun x => !(st.env x).live

/-- The share of this generation that a binding's child holds. -/
def Binding.shareOf (generation : Nat) : Binding → Option Nat
  | .handle _ worker g _ share => if worker.borrows && g == generation then some share else none
  | _ => none

/-- The outstanding read shares of a generation. -/
def State.shares (st : State) (generation : Nat) : List Nat :=
  st.names.filterMap fun x => (st.env x).shareOf generation

/-- The creator may write, release or move the generation. -/
def State.unlent (st : State) (generation : Nat) : Bool := (st.shares generation).isEmpty

/-- The generation a binding's child borrows. -/
def Binding.lent : Binding → Option Nat
  | .handle _ worker generation _ _ => if worker.borrows then some generation else none
  | _ => none

/-- `ScopedTaskLedger::lend`: a positive share, at most two borrowers at once,
and no more than the whole authority between them. The task checker adds that one
Buffer at a time is lent. -/
def State.lendable (st : State) (generation share : Nat) : Bool :=
  (st.names.filterMap fun x => (st.env x).lent).all (· == generation) &&
  decide (0 < share) && decide ((st.shares generation).length < 2) &&
    decide ((st.shares generation).sum + share ≤ 1024)

def State.operand (st : State) : Operand → Option Nat
  | .lit value => if value < literalLimit then some value else none
  | .var x =>
      match st.env x with
      | .int value => some value
      | _ => none

/-! ## Events of one child -/

/-- Task `c` numbers its own Buffers from `c * 2^32 + 1`; the entry, task 0,
from 1. So the entry may allocate fewer than `2^32`. -/
def identityLimit : Nat := 4294967296

def scratch (child : Nat) : Nat := child * 4294967296 + 1

/-- A borrower releases nothing: the Buffer is its creator's. -/
def releases (borrowed : Bool) (child generation : Nat) : List FEvent :=
  if borrowed then [] else [.dropped child generation]

def Finish.events (finish : Finish) (borrowed : Bool) (child generation value : Nat) :
    List FEvent :=
  match finish with
  | .keep => [.completed child (.buffer generation)]
  | .release => releases borrowed child generation ++ [.completed child .unit]
  | .yield =>
      .read child generation value :: releases borrowed child generation ++
        [.completed child (.i32 value)]
  | .raise =>
      releases borrowed child generation ++ [.completed child (.error tagWorkerErrorFailed)]
  | .surrender => [.completed child (.errorWithBuffer tagRecoveryFailed generation)]

/-- The payload of the Buffer the worker tries to allocate itself. -/
def Worker.scratchValue : Worker → Option Nat
  | .leaf _ _ => none
  | .attempt _ value _ _ => some value
  | .reader _ _ => none
  | .readerAttempt _ value _ _ => some value

def attemptEvents (worker : Worker) (refused : Bool) (child : Nat) : List FEvent :=
  match worker.scratchValue with
  | none => []
  | some value =>
      if refused then [.allocationFailed child]
      else [.allocated child (scratch child) value, .dropped child (scratch child)]

def Worker.reads : Worker → Nat
  | .leaf reads _ => reads
  | .attempt reads _ _ _ => reads
  | .reader reads _ => reads
  | .readerAttempt reads _ _ _ => reads

/-- What a join of this worker reports, before the join itself. -/
def workerEvents (worker : Worker) (refused : Bool) (child generation value : Nat) :
    List FEvent :=
  List.replicate worker.reads (.read child generation value) ++
    (attemptEvents worker refused child ++
      (worker.finish refused).events worker.borrows child generation value)

/-- The join closes the loan of a borrower. -/
def repayments (worker : Worker) (child generation : Nat) : List FEvent :=
  if worker.borrows then [.returned child generation] else []

/-- Everything a join reports. -/
def joinEvents (worker : Worker) (refused : Bool) (child generation value : Nat) :
    List FEvent :=
  workerEvents worker refused child generation value ++ [.joined child] ++
    repayments worker child generation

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
    bind (bind st.env x .spent) h (.handle st.nextChild worker generation value 0),
    st.nextGeneration, st.nextChild + 1⟩

/-- Create a child that borrows: no name is consumed. -/
def State.lend (st : State) (h : Nat) (worker : Worker) (generation value share : Nat) :
    State :=
  ⟨h :: st.names, bind st.env h (.handle st.nextChild worker generation value share),
    st.nextGeneration, st.nextChild + 1⟩

/-- Give `x` a new value and bind the write's `unit` result. -/
def State.put (st : State) (y x generation value : Nat) : State :=
  ⟨y :: st.names, bind (bind st.env x (.buffer generation value)) y .unit,
    st.nextGeneration, st.nextChild⟩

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
  | .write y x value rest =>
      match st.env x, st.operand value with
      | .buffer generation _, some written =>
          st.fresh y && st.unlent generation &&
            accepts workers (st.put y x generation written) rest
      | _, _ => false
  | .drop x rest =>
      match st.env x with
      | .buffer generation _ => st.unlent generation && accepts workers (st.spend x) rest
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
          st.fresh h && st.fresh e && !code.borrows && st.unlent generation &&
            accepts workers (st.note e (.fault tagSpawnError)) failed &&
            accepts workers (st.create h x code generation value) rest
      | _, _ => false
  | .share h worker x share e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          st.fresh h && st.fresh e && code.borrows && st.lendable generation share &&
            accepts workers (st.note e (.fault tagSpawnError)) failed &&
            accepts workers (st.lend h code generation value share) rest
      | _, _ => false
  | .join y h rest =>
      match st.env h with
      | .handle _ code generation value _ =>
          st.fresh y && !code.has .surrender &&
            (!code.has .raise || (st.move h y (code.raised generation value)).settled) &&
            accepts workers (st.move h y (code.returned generation value)) rest
      | _ => false
  | .collect y h e failed rest =>
      match st.env h with
      | .handle _ code generation value _ =>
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
  | .write y x value rest =>
      match st.env x, st.operand value with
      | .buffer generation _, some written =>
          if st.fresh y && st.unlent generation then
            emit [.written 0 generation written]
              (run workers (st.put y x generation written) script rest)
          else none
      | _, _ => none
  | .drop x rest =>
      match st.env x with
      | .buffer generation _ =>
          if st.unlent generation then
            emit [.dropped 0 generation] (run workers (st.spend x) script rest)
          else none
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
            if st.fresh h && !code.borrows && st.unlent generation then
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
  | .share h worker x share e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          if (next script.creations).1 then
            if st.fresh h && code.borrows && st.lendable generation share then
              emit [.spawned st.nextChild worker, .loaned st.nextChild generation]
                (run workers (st.lend h code generation value share)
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
      | .handle child code generation value _ =>
          let refused := script.refuses code child
          let events := joinEvents code refused child generation value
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
      | .handle child code generation value _ =>
          let refused := script.refuses code child
          let events := joinEvents code refused child generation value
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
  | .handle _ worker generation value _ =>
      if worker.borrows then none else some (generation, value)
  | .held _ generation value => some (generation, value)
  | _ => none

/-- The child a binding owes a join for. -/
def Binding.child : Binding → Option Nat
  | .handle child _ _ _ _ => some child
  | _ => none

/-- The loan a binding owes a join for: the borrower, the generation it reads and
the value it reads there. -/
def Binding.lends : Binding → Option (Nat × Nat × Nat)
  | .handle child worker generation value _ =>
      if worker.borrows then some (child, generation, value) else none
  | _ => none

/-- A child whose handle is outstanding: created, not completed, not joined. -/
def Pending (t : List FEvent) (c : Nat) : Prop :=
  c ≠ 0 ∧ Running t c ∧ ∀ o, FEvent.completed c o ∉ t

/-- The loans of the trace are those the handles stand for, and the creator
still holds each lent Buffer with the value the borrower reads. -/
structure Lending (env : Nat → Binding) (t : List FEvent) : Prop where
  lentLive : ∀ x c b v, (env x).lends = some (c, b, v) → ∃ y, env y = .buffer b v
  lentOpen : ∀ x c b v, (env x).lends = some (c, b, v) →
    FEvent.loaned c b ∈ t ∧ FEvent.returned c b ∉ t
  returnedOrLent : ∀ c b, FEvent.loaned c b ∈ t →
    FEvent.returned c b ∈ t ∨ ∃ x v, (env x).lends = some (c, b, v)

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
  lending : Lending st.env t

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

/-- The event allocates, writes or releases the generation. -/
def alters (b : Nat) : FEvent → Bool
  | .allocated _ c _ => c == b
  | .written _ c _ => c == b
  | .dropped _ c => c == b
  | _ => false

private theorem alters_mentions {b : Nat} {e : FEvent} (h : alters b e = true) :
    bufferOf e = some b := by
  cases e <;> simp_all [alters, bufferOf]

private theorem live_append {t es : List FEvent} {b v : Nat} (h : Live t b v)
    (new : ∀ e ∈ es, alters b e = false) : Live (t ++ es) b v := by
  obtain ⟨⟨k, w, hk⟩, holds, held⟩ := h
  refine ⟨⟨k, w, List.mem_append_left _ hk⟩, ?_, fun k' hk' => ?_⟩
  · have quiet : ∀ (es : List FEvent) (now : Option Nat), (∀ e ∈ es, alters b e = false) →
        es.foldl (settles b) now = now := by
      intro es
      induction es with
      | nil => intro _ _; rfl
      | cons e rest ih =>
        intro now new
        have here := new e List.mem_cons_self
        rw [List.foldl_cons, ih _ fun e he => new e (List.mem_cons_of_mem _ he)]
        cases e <;> simp_all [alters, settles]
    unfold current at holds ⊢
    rw [List.foldl_append, holds, quiet es _ new]
  · rcases List.mem_append.mp hk' with h | h
    · exact held k' h
    · have := new _ h
      simp [alters] at this

private theorem unlent_append {t es : List FEvent} {b : Nat} (h : Unlent t b)
    (new : ∀ c, FEvent.loaned c b ∉ es) : Unlent (t ++ es) b := by
  intro c hc
  rcases List.mem_append.mp hc with hc | hc
  · exact List.mem_append_left _ (h c hc)
  · exact absurd hc (new c)

private theorem fresh_unlent {t : List FEvent} {b : Nat} (h : Fresh t b) : Unlent t b :=
  fun _ hc => absurd rfl (h _ hc)

private theorem live_allocated {t : List FEvent} {k b v : Nat} (h : Fresh t b) :
    Live (t ++ [.allocated k b v]) b v := by
  refine ⟨⟨k, v, by simp⟩, by simp [current, settles], fun k' hk => ?_⟩
  simp at hk
  exact h _ hk rfl

private theorem live_written {t : List FEvent} {k b v w : Nat} (h : Live t b w) :
    Live (t ++ [.written k b v]) b v := by
  obtain ⟨⟨k', w', hk⟩, _, held⟩ := h
  refine ⟨⟨k', w', by simp [hk]⟩, by simp [current, settles], fun k' hk => ?_⟩
  simp at hk
  exact held _ hk

/-- Neither opens nor closes a loan. -/
def Loanless (es : List FEvent) : Prop :=
  ∀ e ∈ es, ∀ c b, e ≠ .loaned c b ∧ e ≠ .returned c b

private theorem lending_kept {env env' : Nat → Binding} {t es : List FEvent}
    (l : Lending env t) (same : ∀ x, (env' x).lends = (env x).lends) (quiet : Loanless es)
    (owner : ∀ x c b v, (env x).lends = some (c, b, v) → ∀ y, env y = .buffer b v →
      ∃ y', env' y' = .buffer b v) : Lending env' (t ++ es) where
  lentLive := by
    intro x c b v h
    rw [same] at h
    obtain ⟨y, hy⟩ := l.lentLive x c b v h
    exact owner x c b v h y hy
  lentOpen := by
    intro x c b v h
    rw [same] at h
    obtain ⟨opened, back⟩ := l.lentOpen x c b v h
    refine ⟨List.mem_append_left _ opened, fun hr => ?_⟩
    rcases List.mem_append.mp hr with hr | hr
    · exact back hr
    · exact (quiet _ hr c b).2 rfl
  returnedOrLent := by
    intro c b h
    rcases List.mem_append.mp h with h | h
    · rcases l.returnedOrLent c b h with h | ⟨x, v, hx⟩
      · exact Or.inl (List.mem_append_left _ h)
      · exact Or.inr ⟨x, v, (same x).trans hx⟩
    · exact absurd rfl (quiet _ h c b).1

/-- A generation some name other than its creator's own Buffer accounts for has
no loan out. -/
private theorem owed_unlent {st : State} {t : List FEvent} (inv : Inv st t) {x b v : Nat}
    (owed : (st.env x).owes = some (b, v)) (away : ∀ v', st.env x ≠ .buffer b v') :
    Unlent t b := by
  intro c h
  rcases inv.lending.returnedOrLent c b h with h | ⟨z, w, hz⟩
  · exact h
  · obtain ⟨y, hy⟩ := inv.lending.lentLive z c b w hz
    have := inv.owedOnce y x b w v (by simp [hy, Binding.owes]) owed
    subst this
    exact absurd hy (away w)

private theorem lends_share {binding : Binding} {c b v : Nat}
    (h : binding.lends = some (c, b, v)) : ∃ s, binding.shareOf b = some s := by
  cases binding <;> simp [Binding.lends] at h
  rename_i share
  obtain ⟨borrows, _, rfl, _⟩ := h
  exact ⟨share, by simp [Binding.shareOf, borrows]⟩

private theorem no_lender {st : State} {t : List FEvent} (inv : Inv st t) {b : Nat}
    (free : st.unlent b = true) (x c v : Nat) : (st.env x).lends ≠ some (c, b, v) := by
  intro h
  obtain ⟨s, hs⟩ := lends_share h
  have bound : st.env x ≠ .unbound := by
    intro eq
    simp [eq, Binding.lends] at h
  have : s ∈ st.shares b := List.mem_filterMap.mpr ⟨x, inv.named x bound, hs⟩
  rw [State.unlent, List.isEmpty_iff] at free
  rw [free] at this
  cases this

/-- The check on outstanding shares means what the trace needs. -/
private theorem state_unlent {st : State} {t : List FEvent} (inv : Inv st t) {b : Nat}
    (free : st.unlent b = true) : Unlent t b := by
  intro c h
  rcases inv.lending.returnedOrLent c b h with h | ⟨x, v, hx⟩
  · exact h
  · exact absurd hx (no_lender inv free x c v)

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

private theorem mem_releases {borrowed : Bool} {c b : Nat} {e : FEvent}
    (h : e ∈ releases borrowed c b) : borrowed = false ∧ e = .dropped c b := by
  cases borrowed <;> simp [releases] at h
  exact ⟨rfl, h⟩

private theorem mem_finish_events {f : Finish} {borrowed : Bool} {c b v : Nat} {e : FEvent}
    (h : e ∈ f.events borrowed c b v) :
    e = .read c b v ∨ (borrowed = false ∧ e = .dropped c b) ∨ ∃ o, e = .completed c o ∧
      ∀ b', o.carries = some b' → b' = b := by
  cases f <;> simp only [Finish.events, List.mem_append, List.mem_cons, List.not_mem_nil,
    or_false, List.cons_append] at h
  · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries, eq_comm]⟩)
  · rcases h with h | h
    · exact Or.inr (Or.inl (mem_releases h))
    · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries]⟩)
  · rcases h with h | h | h
    · exact Or.inl h
    · exact Or.inr (Or.inl (mem_releases h))
    · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries]⟩)
  · rcases h with h | h
    · exact Or.inr (Or.inl (mem_releases h))
    · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries]⟩)
  · exact Or.inr (Or.inr ⟨_, h, by simp [FOutcome.carries, eq_comm]⟩)

private theorem mem_attempt_events {worker : Worker} {refused : Bool} {c : Nat} {e : FEvent}
    (h : e ∈ attemptEvents worker refused c) :
    e = .allocationFailed c ∨ (∃ v, e = .allocated c (scratch c) v) ∨
      e = .dropped c (scratch c) := by
  unfold attemptEvents at h
  split at h
  · cases h
  · cases refused <;> simp at h
    · rcases h with h | h
      · exact Or.inr (Or.inl ⟨_, h⟩)
      · exact Or.inr (Or.inr h)
    · exact Or.inl h

private theorem mem_worker_events {worker : Worker} {refused : Bool} {c b v : Nat} {e : FEvent}
    (h : e ∈ workerEvents worker refused c b v ++ [.joined c]) :
    (e = .read c b v ∨ (worker.borrows = false ∧ e = .dropped c b) ∨
        ∃ o, e = .completed c o ∧ ∀ b', o.carries = some b' → b' = b) ∨
      e ∈ attemptEvents worker refused c ∨ e = .joined c := by
  simp only [workerEvents, List.mem_append, List.mem_replicate, List.mem_singleton] at h
  rcases h with (⟨_, h⟩ | h | h) | h
  · exact Or.inl (Or.inl h)
  · exact Or.inr (Or.inl h)
  · exact Or.inl (mem_finish_events h)
  · exact Or.inr (Or.inr h)

private theorem mem_join_events {worker : Worker} {refused : Bool} {c b v : Nat} {e : FEvent}
    (h : e ∈ joinEvents worker refused c b v) :
    e ∈ workerEvents worker refused c b v ++ [.joined c] ∨
      (worker.borrows = true ∧ e = .returned c b) := by
  simp only [joinEvents, List.mem_append] at h
  rcases h with h | h
  · exact Or.inl (by simpa using h)
  · cases borrows : worker.borrows <;> simp [repayments, borrows] at h
    exact Or.inr ⟨rfl, h⟩

private theorem worker_events_mention {worker : Worker} {refused : Bool} {c b v b' : Nat}
    {e : FEvent} (h : e ∈ workerEvents worker refused c b v ++ [.joined c])
    (mention : bufferOf e = some b') : b' = b ∨ b' = scratch c := by
  rcases mem_worker_events h with (rfl | ⟨_, rfl⟩ | ⟨o, rfl, ho⟩) | h | rfl
  · exact Or.inl (by simpa [bufferOf] using mention.symm)
  · exact Or.inl (by simpa [bufferOf] using mention.symm)
  · refine Or.inl (ho b' ?_)
    cases o <;> simp [bufferOf, FOutcome.carries] at mention ⊢ <;> exact mention
  · rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl
    · simp [bufferOf] at mention
    · exact Or.inr (by simpa [bufferOf] using mention.symm)
    · exact Or.inr (by simpa [bufferOf] using mention.symm)
  · simp [bufferOf] at mention

private theorem child_events_mention {worker : Worker} {refused : Bool} {c b v b' : Nat}
    {e : FEvent} (h : e ∈ joinEvents worker refused c b v)
    (mention : bufferOf e = some b') : b' = b ∨ b' = scratch c := by
  rcases mem_join_events h with h | ⟨_, rfl⟩
  · exact worker_events_mention h mention
  · exact Or.inl (by simpa [bufferOf] using mention.symm)

private theorem child_events_about {worker : Worker} {refused : Bool} {c b v c' : Nat}
    {e : FEvent} (nz : c ≠ 0) (h : e ∈ joinEvents worker refused c b v)
    (about : subjectOf e = some c') : c' = c := by
  rcases mem_join_events h with h | ⟨_, rfl⟩
  · rcases mem_worker_events h with (rfl | ⟨_, rfl⟩ | ⟨o, rfl, _⟩) | h | rfl
    · simpa [subjectOf, nz] using about.symm
    · simpa [subjectOf, nz] using about.symm
    · simpa [subjectOf, nz] using about.symm
    · rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl <;>
        simpa [subjectOf, nz] using about.symm
    · simpa [subjectOf] using about.symm
  · simpa [subjectOf] using about.symm

private theorem child_completes {worker : Worker} {refused : Bool} {c b v k : Nat} {o : FOutcome}
    (h : FEvent.completed k o ∈ joinEvents worker refused c b v) : c = k := by
  rcases mem_join_events h with h | ⟨_, h⟩
  · rcases mem_worker_events h with (h | ⟨_, h⟩ | ⟨_, h, _⟩) | h | h
    · cases h
    · cases h
    · cases h
      rfl
    · rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
    · cases h
  · cases h

private theorem child_creates_nobody {worker : Worker} {refused : Bool} {c b v k w : Nat} :
    FEvent.spawned k w ∉ joinEvents worker refused c b v := by
  intro h
  rcases mem_join_events h with h | ⟨_, h⟩
  · rcases mem_worker_events h with (h | ⟨_, h⟩ | ⟨_, h, _⟩) | h | h
    · cases h
    · cases h
    · cases h
    · rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
    · cases h
  · cases h

private theorem worker_events_loanless {worker : Worker} {refused : Bool} {c b v : Nat} :
    Loanless (workerEvents worker refused c b v ++ [.joined c]) := by
  intro e h k g
  rcases mem_worker_events h with (rfl | ⟨_, rfl⟩ | ⟨o, rfl, _⟩) | h | rfl
  · simp
  · simp
  · simp
  · rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl <;> simp
  · simp

/-- A borrower alters no generation but the one it allocates itself. -/
private theorem borrower_alters {worker : Worker} {refused : Bool} {c b v b' : Nat}
    {e : FEvent} (borrows : worker.borrows = true)
    (h : e ∈ joinEvents worker refused c b v) (hit : alters b' e = true) :
    b' = scratch c := by
  rcases mem_join_events h with h | ⟨_, rfl⟩
  · rcases mem_worker_events h with (rfl | ⟨no, _⟩ | ⟨o, rfl, _⟩) | h | rfl
    · simp [alters] at hit
    · rw [borrows] at no
      cases no
    · simp [alters] at hit
    · rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl <;> simp [alters] at hit
      · exact hit.symm
      · exact hit.symm
    · simp [alters] at hit
  · simp [alters] at hit

/-- The child releases the Buffer it allocates itself. -/
private theorem child_scratch_released {worker : Worker} {refused : Bool} {c b v k g w : Nat}
    (h : FEvent.allocated k g w ∈ joinEvents worker refused c b v) :
    FEvent.dropped c g ∈ joinEvents worker refused c b v := by
  rcases mem_join_events h with h | ⟨_, h⟩
  · rcases mem_worker_events h with (h | ⟨_, h⟩ | ⟨_, h, _⟩) | h | h
    · cases h
    · cases h
    · cases h
    · have : FEvent.dropped c g ∈ attemptEvents worker refused c := by
        unfold attemptEvents at h ⊢
        split at h
        · cases h
        · cases refused <;> simp at h ⊢
          exact h.2.1
      simp [joinEvents, workerEvents, this]
    · cases h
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
    · simp [List.mem_replicate, alters]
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
  refine ⟨?_, live_append live fun e he => ?_, pending_append pending ?_ ?_⟩
  · unfold attemptEvents
    split
    · simpa using mon
    · rename_i value _
      cases refused with
      | true =>
        exact monitored_snoc mon fun _ => pending.2.1
      | false =>
        have first := monitored_snoc (e := .allocated c (scratch c) value) mon
          ⟨unused, fun _ => pending.2.1⟩
        have second := monitored_snoc (e := .dropped c (scratch c)) first
          ⟨⟨value, live_allocated unused⟩, unlent_append (fresh_unlent unused) (by simp),
            fun _ => running_append pending.2.1 (by simp)⟩
        simpa using second
  · rcases mem_attempt_events he with rfl | ⟨_, rfl⟩ | rfl <;> simp [alters] <;> omega
  · intro h
    rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h
  · intro o h
    rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h

private theorem collect_monitored {t : List FEvent} {c : Nat} {o : FOutcome}
    (mon : Monitored t) (pending : Pending t c)
    (owned : ∀ b', o.carries = some b' → (∃ v', Live t b' v') ∧ Unlent t b') :
    Monitored (t ++ [.completed c o] ++ [.joined c]) := by
  refine monitored_snoc (monitored_snoc mon ⟨pending.2.2, fun _ => pending.2.1, owned⟩) ?_
  exact ⟨pending.1, running_append pending.2.1 (by simp), o, by simp⟩

private theorem scalar_owned {t : List FEvent} {o : FOutcome} (scalar : o.carries = none) :
    ∀ b', o.carries = some b' → (∃ v', Live t b' v') ∧ Unlent t b' := by
  intro b' eq
  rw [scalar] at eq
  cases eq

private theorem finish_monitored {t : List FEvent} {c b v : Nat} (f : Finish)
    (mon : Monitored t) (live : Live t b v) (free : Unlent t b) (pending : Pending t c) :
    Monitored (t ++ (f.events false c b v ++ [.joined c])) := by
  have releases : ∀ {t' : List FEvent} {o : FOutcome}, Monitored t' → Live t' b v →
      Unlent t' b → Pending t' c → o.carries = none →
      Monitored (t' ++ [.dropped c b] ++ [.completed c o] ++ [.joined c]) := by
    intro t' o mon' live' free' pending' scalar
    exact collect_monitored
      (monitored_snoc mon' ⟨⟨v, live'⟩, free', fun _ => pending'.2.1⟩)
      (pending_append pending' (by simp) (by simp)) (scalar_owned scalar)
  cases f with
  | keep =>
    simpa [Finish.events] using collect_monitored (o := .buffer b) mon pending
      (by intro b' eq; cases eq; exact ⟨⟨v, live⟩, free⟩)
  | release =>
    simpa [Finish.events, SourceTaskFailures.releases] using
      releases (o := .unit) mon live free pending rfl
  | yield =>
    have := releases (o := .i32 v)
      (monitored_snoc (e := .read c b v) mon ⟨live, fun _ => pending.2.1⟩)
      (live_append live (by simp [alters])) (unlent_append free (by simp))
      (pending_append pending (by simp) (by simp)) rfl
    simpa [Finish.events, SourceTaskFailures.releases] using this
  | raise =>
    simpa [Finish.events, SourceTaskFailures.releases] using
      releases (o := .error tagWorkerErrorFailed) mon live free pending rfl
  | surrender =>
    simpa [Finish.events] using collect_monitored (o := .errorWithBuffer tagRecoveryFailed b)
      mon pending (by intro b' eq; cases eq; exact ⟨⟨v, live⟩, free⟩)

/-- A borrower's finish hands no Buffer over. -/
private theorem borrower_finish {worker : Worker} (borrows : worker.borrows = true)
    (refused : Bool) : worker.finish refused = .release ∨ worker.finish refused = .yield ∨
      worker.finish refused = .raise := by
  cases worker with
  | leaf _ _ => simp [Worker.borrows] at borrows
  | attempt _ _ _ _ => simp [Worker.borrows] at borrows
  | reader _ reply => cases reply <;> simp [Worker.finish, Reply.finish]
  | readerAttempt _ _ granted no =>
    cases refused <;> cases granted <;> cases no <;> simp [Worker.finish, Reply.finish]

private theorem borrower_finish_monitored {t : List FEvent} {c b v : Nat} {f : Finish}
    (kind : f = .release ∨ f = .yield ∨ f = .raise)
    (mon : Monitored t) (live : Live t b v) (pending : Pending t c) :
    Monitored (t ++ (f.events true c b v ++ [.joined c])) := by
  rcases kind with rfl | rfl | rfl
  · simpa [Finish.events, releases] using
      collect_monitored (o := .unit) mon pending (scalar_owned rfl)
  · simpa [Finish.events, releases] using collect_monitored (o := .i32 v)
      (monitored_snoc (e := .read c b v) mon ⟨live, fun _ => pending.2.1⟩)
      (pending_append pending (by simp) (by simp)) (scalar_owned rfl)
  · simpa [Finish.events, releases] using
      collect_monitored (o := .error tagWorkerErrorFailed) mon pending (scalar_owned rfl)

/-- The child's reads and its own attempt, before its finish. -/
private theorem before_finish {t : List FEvent} {c b v : Nat} (worker : Worker)
    (refused : Bool) (mon : Monitored t) (live : Live t b v) (pending : Pending t c)
    (below : b < identityLimit) (unused : Fresh t (scratch c)) :
    let t' := t ++ List.replicate worker.reads (.read c b v) ++ attemptEvents worker refused c
    Monitored t' ∧ Live t' b v ∧ Pending t' c := by
  have above := scratch_above pending.1
  exact attempt_monitored worker refused
    (reads_monitored mon live pending.2.1 worker.reads)
    (live_append live (by simp [List.mem_replicate, alters]))
    (pending_append pending (by simp [List.mem_replicate]) (by simp [List.mem_replicate]))
    (fresh_append unused (by
      intro e he
      simp only [List.mem_replicate] at he
      obtain ⟨_, rfl⟩ := he
      simp [bufferOf]
      omega)) below

/-- Everything a join reports about a child that owns its Buffer keeps its guard. -/
private theorem child_events_monitored {t : List FEvent} {c b v : Nat} {worker : Worker}
    {refused : Bool} (owns : worker.borrows = false) (mon : Monitored t) (live : Live t b v)
    (free : Unlent t b) (pending : Pending t c)
    (below : b < identityLimit) (unused : Fresh t (scratch c)) :
    Monitored (t ++ joinEvents worker refused c b v) := by
  obtain ⟨mon', live', pending'⟩ := before_finish worker refused mon live pending below unused
  have free' := unlent_append free
    (es := List.replicate worker.reads (.read c b v) ++ attemptEvents worker refused c) (by
      intro k h
      rcases List.mem_append.mp h with h | h
      · simp [List.mem_replicate] at h
      · rcases mem_attempt_events h with h | ⟨_, h⟩ | h <;> cases h)
  simpa [joinEvents, repayments, owns, workerEvents, List.append_assoc] using
    finish_monitored (worker.finish refused) mon' live' (by simpa using free') pending'

/-- The same for a borrower, up to its join. -/
private theorem borrower_events_monitored {t : List FEvent} {c b v : Nat} {worker : Worker}
    {refused : Bool} (borrows : worker.borrows = true) (mon : Monitored t)
    (live : Live t b v) (pending : Pending t c)
    (below : b < identityLimit) (unused : Fresh t (scratch c)) :
    Monitored (t ++ (workerEvents worker refused c b v ++ [.joined c])) := by
  obtain ⟨mon', live', pending'⟩ := before_finish worker refused mon live pending below unused
  simpa [workerEvents, borrows, List.append_assoc] using
    borrower_finish_monitored (borrower_finish borrows refused) mon' live' pending'

/-- After a join, the generation went back to the creator or was released. -/
private theorem child_events_settle (worker : Worker) (owns : worker.borrows = false)
    (refused : Bool) (c b v : Nat) (below : b < identityLimit) (nz : c ≠ 0) :
    ((worker.finish refused).result b v).owes = some (b, v) ∧
        (∀ e ∈ joinEvents worker refused c b v, alters b e = false) ∨
      ((worker.finish refused).result b v).owes = none ∧
        FEvent.dropped c b ∈ joinEvents worker refused c b v := by
  have above := scratch_above nz
  have quiet : ∀ e ∈ attemptEvents worker refused c, alters b e = false := by
    intro e h
    rcases mem_attempt_events h with rfl | ⟨_, rfl⟩ | rfl <;> simp [alters] <;> omega
  have kept : ∀ o, (∀ e ∈ joinEvents worker refused c b v,
      e = .read c b v ∨ e ∈ attemptEvents worker refused c ∨ e = .completed c o ∨
        e = .joined c) → ∀ e ∈ joinEvents worker refused c b v, alters b e = false := by
    intro o only e he
    rcases only e he with rfl | h | rfl | rfl
    · rfl
    · exact quiet e h
    · rfl
    · rfl
  cases f : worker.finish refused with
  | keep =>
    refine Or.inl ⟨rfl, kept (.buffer b) ?_⟩
    intro e he
    simp only [joinEvents, workerEvents, repayments, owns, f, Finish.events, List.mem_append,
      List.mem_replicate, List.mem_singleton, List.not_mem_nil, Bool.false_eq_true, ite_false,
      or_false] at he
    rcases he with (⟨_, h⟩ | h | h) | h
    · exact Or.inl h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr (Or.inl h))
    · exact Or.inr (Or.inr (Or.inr h))
  | surrender =>
    refine Or.inl ⟨rfl, kept (.errorWithBuffer tagRecoveryFailed b) ?_⟩
    intro e he
    simp only [joinEvents, workerEvents, repayments, owns, f, Finish.events, List.mem_append,
      List.mem_replicate, List.mem_singleton, List.not_mem_nil, Bool.false_eq_true, ite_false,
      or_false] at he
    rcases he with (⟨_, h⟩ | h | h) | h
    · exact Or.inl h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr (Or.inl h))
    · exact Or.inr (Or.inr (Or.inr h))
  | release => exact Or.inr ⟨rfl, by simp [joinEvents, workerEvents, f, Finish.events, releases, owns]⟩
  | yield => exact Or.inr ⟨rfl, by simp [joinEvents, workerEvents, f, Finish.events, releases, owns]⟩
  | raise => exact Or.inr ⟨rfl, by simp [joinEvents, workerEvents, f, Finish.events, releases, owns]⟩

private theorem result_child (f : Finish) (b v : Nat) : (f.result b v).child = none := by
  cases f <;> rfl

private theorem result_lends (f : Finish) (b v : Nat) : (f.result b v).lends = none := by
  cases f <;> rfl

private theorem buffer_lends (b v : Nat) : (Binding.buffer b v).lends = none := rfl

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
  lending := ⟨by simp [initial, Binding.lends], by simp [initial, Binding.lends], by simp⟩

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
      exact live_allocated (inv.generationFresh _ (Nat.le_refl _) room)
    · simp only [bind, eq, ite_false] at h
      have := inv.owedBelow y b v' h
      refine live_append (inv.owedLive y b v' h) ?_
      simp [alters]
      omega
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
  lending := by
    refine lending_kept inv.lending ?_ (by simp [Loanless]) ?_
    · intro y
      by_cases eq : y = x
      · simp [bind, eq, unbound, Binding.lends]
      · simp [bind, eq]
    · intro _ _ b v' _ y hy
      have : y ≠ x := by
        rintro rfl
        rw [unbound] at hy
        cases hy
      exact ⟨y, by simpa [bind, this] using hy⟩

/-- A fresh name bound to something that owes nothing, with one event that
creates, releases and finishes nothing: a read, or a refused attempt. -/
private theorem note_step {st : State} {t : List FEvent} (inv : Inv st t) {y : Nat}
    {value : Binding} {e : FEvent} (unbound : st.env y = .unbound)
    (inert : value.owes = none) (childless : value.child = none) (loanless : value.lends = none) (guard : Guard t e)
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
  have unaltered : ∀ b, ∀ e' ∈ [e], alters b e' = false := by
    intro b e' h
    rw [List.mem_singleton.mp h]
    rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> rfl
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
      live_append (inv.owedLive z g w ((owes z g w).mp h)) (unaltered g)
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
      · rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp at h
    lending := by
      refine lending_kept inv.lending ?_ ?_ ?_
      · intro z
        by_cases eq : z = y
        · subst eq
          simp [State.note, bind, unbound, loanless]
          rfl
        · simp [State.note, bind, eq]
      · intro e' he c b
        rw [List.mem_singleton.mp he]
        rcases quiet with ⟨_, _, rfl, _⟩ | rfl | ⟨_, rfl⟩ <;> simp
      · intro _ _ b v _ z hz
        have : z ≠ y := by
          rintro rfl
          rw [unbound] at hz
          cases hz
        exact ⟨z, by simpa [State.note, bind, this] using hz⟩ }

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
      · exact Or.inr ⟨z, (child z c).mpr hz⟩
    lending := by
      have := lending_kept (es := []) (env' := (st.move e y (.buffer b v)).env) inv.lending
        ?_ (by simp [Loanless]) ?_
      · simpa using this
      · intro z
        rw [env]
        split
        · rename_i eq
          subst eq
          simp [unbound, Binding.lends]
        · split
          · rename_i eq
            subst eq
            simp [held, Binding.lends]
          · rfl
      · intro _ _ g w _ z hz
        have ey : z ≠ y := by
          rintro rfl
          rw [unbound] at hz
          cases hz
        have ee : z ≠ e := by
          rintro rfl
          rw [held] at hz
          cases hz
        exact ⟨z, by rw [kept z ey ee]; exact hz⟩ }

private theorem drop_step {st : State} {t : List FEvent} (inv : Inv st t) {x b v : Nat}
    (held : st.env x = .buffer b v) (free : st.unlent b = true) :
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
    monitored := monitored_snoc inv.monitored ⟨⟨v, live⟩, state_unlent inv free, root_acts t⟩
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
      exact live_append (inv.owedLive z g w h) (by simp [alters, Ne.symm ne])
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
      · exact Or.inr ⟨z, (child z c).mpr hz⟩
    lending := by
      refine lending_kept inv.lending ?_ (by simp [Loanless]) ?_
      · intro z
        by_cases eq : z = x
        · simp [bind, eq, held, Binding.lends]
        · simp [bind, eq]
      · intro z c g w lent y hy
        have : y ≠ x := by
          rintro rfl
          rw [held] at hy
          cases hy
          exact no_lender inv free z c _ lent
        exact ⟨y, by simpa [bind, this] using hy⟩ }

/-- A write changes the value of the creator's Buffer and binds `unit`. -/
private theorem write_step {st : State} {t : List FEvent} (inv : Inv st t) {y x b v w : Nat}
    (held : st.env x = .buffer b v) (unbound : st.env y = .unbound)
    (free : st.unlent b = true) : Inv (st.put y x b w) (t ++ [.written 0 b w]) := by
  have ne : y ≠ x := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
  have live : Live t b v := inv.owedLive x b v owed
  have below := inv.owedBelow x b v owed
  have env : ∀ z, (st.put y x b w).env z =
      if z = y then .unit else if z = x then .buffer b w else st.env z := by
    intro z
    simp [State.put, bind]
  have owes : ∀ z g u, ((st.put y x b w).env z).owes = some (g, u) →
      (z = x ∧ g = b ∧ u = w) ∨ (z ≠ x ∧ g ≠ b ∧ (st.env z).owes = some (g, u)) := by
    intro z g u h
    rw [env] at h
    split at h
    · cases h
    · split at h
      · rename_i eq
        cases h
        exact Or.inl ⟨eq, rfl, rfl⟩
      · rename_i other
        refine Or.inr ⟨other, ?_, h⟩
        rintro rfl
        exact other (inv.owedOnce z x g u v h owed)
  have child : ∀ z c, ((st.put y x b w).env z).child = some c ↔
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
    monitored := monitored_snoc inv.monitored
      ⟨⟨v, live⟩, state_unlent inv free, root_acts t⟩
    rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg lim
      refine fresh_append (inv.generationFresh g hg lim) ?_
      intro e he
      simp [State.put] at he hg
      subst he
      simp [bufferOf]
      omega
    generationLimit := inv.generationLimit
    owedBelow := by
      intro z g u h
      rcases owes z g u h with ⟨_, rfl, _⟩ | ⟨_, _, h⟩
      · exact below
      · exact inv.owedBelow z g u h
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
      by_cases ey : z = y
      · simp [State.put, ey]
      · refine List.mem_cons_of_mem _ (inv.named z ?_)
        by_cases ex : z = x
        · subst ex
          simp [held]
        · simpa [env, ey, ex] using hz
    owedLive := by
      intro z g u h
      rcases owes z g u h with ⟨_, rfl, rfl⟩ | ⟨_, other, h⟩
      · exact live_written live
      · exact live_append (inv.owedLive z g u h) (by simp [alters, Ne.symm other])
    owedOnce := by
      intro z z' g u u' h h'
      rcases owes z g u h with ⟨rfl, rfl, _⟩ | ⟨_, other, hz⟩ <;>
        rcases owes z' g u' h' with ⟨rfl, eq, _⟩ | ⟨_, other', hz'⟩
      · rfl
      · exact absurd rfl other'
      · exact absurd eq other
      · exact inv.owedOnce z z' g u u' hz hz'
    childPending := fun z c h =>
      pending_append (inv.childPending z c ((child z c).mp h)) (by simp) (by simp)
    childOnce := fun z z' c h h' =>
      inv.childOnce z z' c ((child z c).mp h) ((child z' c).mp h')
    releasedOrOwed := by
      intro k g u h
      simp at h
      rcases inv.releasedOrOwed k g u h with ⟨k', hk'⟩ | ⟨z, u', hz⟩
      · exact Or.inl ⟨k', by simp [hk']⟩
      · by_cases ex : z = x
        · subst ex
          rw [owed] at hz
          cases hz
          exact Or.inr ⟨z, w, by simp [env, Ne.symm ne, Binding.owes]⟩
        · have ey : z ≠ y := by
            rintro rfl
            rw [unbound] at hz
            cases hz
          exact Or.inr ⟨z, u', by simpa [env, ex, ey] using hz⟩
    joinedOrOwed := by
      intro c u h
      simp at h
      rcases inv.joinedOrOwed c u h with h | ⟨z, hz⟩
      · exact Or.inl (by simp [h])
      · exact Or.inr ⟨z, (child z c).mpr hz⟩
    lending := by
      refine lending_kept inv.lending ?_ (by simp [Loanless]) ?_
      · intro z
        rw [env]
        split
        · rename_i eq
          subst eq
          simp [unbound, Binding.lends]
        · split
          · rename_i eq
            subst eq
            simp [held, Binding.lends]
          · rfl
      · intro z c g u lent z' hz
        have ex : z' ≠ x := by
          rintro rfl
          rw [held] at hz
          cases hz
          exact no_lender inv free z c _ lent
        have ey : z' ≠ y := by
          rintro rfl
          rw [unbound] at hz
          cases hz
        exact ⟨z', by simpa [env, ex, ey] using hz⟩ }

private theorem spawn_step {st : State} {t : List FEvent} (inv : Inv st t)
    {h x b v index : Nat} {code : Worker}
    (held : st.env x = .buffer b v) (unbound : st.env h = .unbound)
    (owns : code.borrows = false) (free : st.unlent b = true) :
    Inv ⟨h :: st.names, bind (bind st.env x .spent) h (.handle st.nextChild code b v 0),
        st.nextGeneration, st.nextChild + 1⟩
      (t ++ [.spawned st.nextChild index]) := by
  have ne : h ≠ x := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
  have atHandle : bind (bind st.env x .spent) h (.handle st.nextChild code b v 0) h =
      .handle st.nextChild code b v 0 := by simp [bind]
  have elsewhere : ∀ z, z ≠ h → z ≠ x →
      bind (bind st.env x .spent) h (.handle st.nextChild code b v 0) z = st.env z := by
    intro z hz hx
    simp [bind, hz, hx]
  have atMoved : bind (bind st.env x .spent) h (.handle st.nextChild code b v 0) x = .spent := by
    simp [bind, Ne.symm ne]
  -- a name that owes a generation: the handle, for `b`, or an untouched name
  have owes : ∀ z g w,
      (bind (bind st.env x .spent) h (.handle st.nextChild code b v 0) z).owes = some (g, w) →
      (z = h ∧ g = b ∧ w = v) ∨ (z ≠ h ∧ z ≠ x ∧ (st.env z).owes = some (g, w)) := by
    intro z g w hz
    by_cases eh : z = h
    · subst eh
      rw [atHandle] at hz
      simp [Binding.owes, owns] at hz
      exact Or.inl ⟨rfl, hz.1.symm, hz.2.symm⟩
    · by_cases ex : z = x
      · subst ex
        rw [atMoved] at hz
        cases hz
      · rw [elsewhere z eh ex] at hz
        exact Or.inr ⟨eh, ex, hz⟩
  have child : ∀ z c,
      (bind (bind st.env x .spent) h (.handle st.nextChild code b v 0) z).child = some c →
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
      · exact live_append (inv.owedLive x g w owed) (by simp [alters])
      · exact live_append (inv.owedLive z g w hz) (by simp [alters])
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
          exact Or.inr ⟨h, v, (congrArg Binding.owes atHandle).trans (by simp [Binding.owes, owns])⟩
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
      · exact Or.inr ⟨h, (congrArg Binding.child atHandle).trans rfl⟩
    lending := by
      refine lending_kept inv.lending ?_ (by simp [Loanless]) ?_
      · intro z
        by_cases eh : z = h
        · subst eh
          exact (congrArg Binding.lends atHandle).trans (by simp [Binding.lends, owns, unbound])
        · by_cases ex : z = x
          · subst ex
            exact (congrArg Binding.lends atMoved).trans (by simp [Binding.lends, held])
          · exact congrArg Binding.lends (elsewhere z eh ex)
      · intro z c g w lent y hy
        have eh : y ≠ h := by
          rintro rfl
          rw [unbound] at hy
          cases hy
        have ex : y ≠ x := by
          rintro rfl
          rw [held] at hy
          cases hy
          exact no_lender inv free z c _ lent
        exact ⟨y, (elsewhere y eh ex).trans hy⟩ }

/-- A borrower is created: no name is consumed and one loan opens. -/
private theorem share_step {st : State} {t : List FEvent} (inv : Inv st t)
    {h x b v index share : Nat} {code : Worker}
    (held : st.env x = .buffer b v) (unbound : st.env h = .unbound)
    (borrows : code.borrows = true) :
    Inv (st.lend h code b v share)
      (t ++ [.spawned st.nextChild index, .loaned st.nextChild b]) := by
  have live : Live t b v := inv.owedLive x b v (by simp [held, Binding.owes])
  have below : b < st.nextGeneration := inv.owedBelow x b v (by simp [held, Binding.owes])
  have fresh := inv.childFresh _ (Nat.le_refl _)
  have env : ∀ z, (st.lend h code b v share).env z =
      if z = h then .handle st.nextChild code b v share else st.env z := fun _ => rfl
  have owes : ∀ z g w, ((st.lend h code b v share).env z).owes = some (g, w) ↔
      (st.env z).owes = some (g, w) := by
    intro z g w
    rw [env]
    split
    · rename_i eq
      subst eq
      simp [unbound, Binding.owes, borrows]
    · rfl
  have child : ∀ z c, ((st.lend h code b v share).env z).child = some c →
      (z = h ∧ c = st.nextChild) ∨ (z ≠ h ∧ (st.env z).child = some c) := by
    intro z c hz
    rw [env] at hz
    split at hz
    · rename_i eq
      cases hz
      exact Or.inl ⟨eq, rfl⟩
    · rename_i other
      exact Or.inr ⟨other, hz⟩
  have away : ∀ z, st.env z ≠ .unbound → z ≠ h := by
    rintro z bound rfl
    exact bound unbound
  have monitored : Monitored (t ++ [.spawned st.nextChild index, .loaned st.nextChild b]) := by
    have := monitored_snoc (e := .loaned st.nextChild b)
      (monitored_snoc (e := .spawned st.nextChild index) inv.monitored
        ⟨inv.childPositive, fresh⟩) (by
      refine ⟨⟨inv.childPositive, ⟨⟨index, by simp⟩, fun j => ?_⟩, fun o ho => ?_⟩,
        ⟨v, live_append live (by simp [alters])⟩, fun w hr => ?_, fun hl => ?_, fun hr => ?_⟩
      · simp at j
        exact fresh _ j rfl
      · simp at ho
        exact fresh _ ho (by simp [subjectOf, inv.childPositive])
      · simp at hr
        exact fresh _ hr (by simp [subjectOf, inv.childPositive])
      · simp at hl
        exact fresh _ hl rfl
      · simp at hr
        exact fresh _ hr rfl)
    simpa using this
  exact {
    monitored := monitored
    rootOpen := by intro o h; simp at h; exact inv.rootOpen o h
    childPositive := by simp [State.lend]
    generationFresh := by
      intro g hg lim
      refine fresh_append (inv.generationFresh g hg lim) ?_
      intro e he
      simp [State.lend] at he hg
      rcases he with rfl | rfl
      · simp [bufferOf]
      · simp [bufferOf]
        omega
    generationLimit := inv.generationLimit
    owedBelow := fun z g w hz => inv.owedBelow z g w ((owes z g w).mp hz)
    scratchFresh := by
      intro c nz open_
      refine fresh_append (inv.scratchFresh c nz (by simpa using open_)) ?_
      intro e he
      have := scratch_above nz
      have := inv.generationLimit
      simp at he
      rcases he with rfl | rfl
      · simp [bufferOf]
      · simp [bufferOf]
        omega
    childFresh := by
      intro c hc
      simp [State.lend] at hc
      refine unborn_append (inv.childFresh c (by omega)) ?_
      intro e he
      simp at he
      rcases he with rfl | rfl <;> simp [subjectOf] <;> omega
    named := by
      intro z hz
      by_cases eh : z = h
      · simp [State.lend, eh]
      · refine List.mem_cons_of_mem _ (inv.named z ?_)
        simpa [env, eh] using hz
    owedLive := fun z g w hz =>
      live_append (inv.owedLive z g w ((owes z g w).mp hz)) (by simp [alters])
    owedOnce := fun z z' g w w' hz hz' =>
      inv.owedOnce z z' g w w' ((owes z g w).mp hz) ((owes z' g w').mp hz')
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
      · exact Or.inr ⟨z, w', (owes z g w').mpr hz⟩
    joinedOrOwed := by
      intro c w hc
      simp at hc
      rcases hc with hc | ⟨rfl, _⟩
      · rcases inv.joinedOrOwed c w hc with hj | ⟨z, hz⟩
        · exact Or.inl (by simp [hj])
        · have eh := away z (by intro eq; rw [eq] at hz; cases hz)
          exact Or.inr ⟨z, by rw [env, ite_eq_right eh]; exact hz⟩
      · exact Or.inr ⟨h, by rw [env, ite_eq_left rfl]; rfl⟩
    lending := by
      have owner : ∀ y g w, st.env y = .buffer g w →
          (st.lend h code b v share).env y = .buffer g w := by
        intro y g w hy
        rw [env, ite_eq_right (away y (by simp [hy]))]
        exact hy
      have cases_ : ∀ z c g w, ((st.lend h code b v share).env z).lends = some (c, g, w) →
          (c = st.nextChild ∧ g = b ∧ w = v) ∨ (st.env z).lends = some (c, g, w) := by
        intro z c g w hz
        rw [env] at hz
        split at hz
        · simp [Binding.lends, borrows] at hz
          exact Or.inl ⟨hz.1.symm, hz.2.1.symm, hz.2.2.symm⟩
        · exact Or.inr hz
      constructor
      · intro z c g w hz
        rcases cases_ z c g w hz with ⟨_, rfl, rfl⟩ | hz
        · exact ⟨x, owner x _ _ held⟩
        · obtain ⟨y, hy⟩ := inv.lending.lentLive z c g w hz
          exact ⟨y, owner y _ _ hy⟩
      · intro z c g w hz
        rcases cases_ z c g w hz with ⟨rfl, rfl, rfl⟩ | hz
        · refine ⟨by simp, fun hr => ?_⟩
          simp at hr
          exact fresh _ hr rfl
        · obtain ⟨opened, back⟩ := inv.lending.lentOpen z c g w hz
          exact ⟨List.mem_append_left _ opened, by simpa using back⟩
      · intro c g hl
        simp at hl
        rcases hl with hl | ⟨rfl, rfl⟩
        · rcases inv.lending.returnedOrLent c g hl with hr | ⟨z, w, hz⟩
          · exact Or.inl (by simp [hr])
          · have eh := away z (by intro eq; simp [eq, Binding.lends] at hz)
            exact Or.inr ⟨z, w, by rw [env, ite_eq_right eh]; exact hz⟩
        · exact Or.inr ⟨h, v, by rw [env, ite_eq_left rfl]; simp [Binding.lends, borrows]⟩ }

private theorem join_step {st : State} {t : List FEvent} (inv : Inv st t)
    {y h c b v s : Nat} {code : Worker} (refused : Bool) (owns : code.borrows = false)
    (held : st.env h = .handle c code b v s) (unbound : st.env y = .unbound) :
    Inv ⟨y :: st.names, bind (bind st.env h .spent) y ((code.finish refused).result b v),
        st.nextGeneration, st.nextChild⟩
      (t ++ joinEvents code refused c b v) := by
  have ne : y ≠ h := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have owed : (st.env h).owes = some (b, v) := by simp [held, Binding.owes, owns]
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
  have settle := child_events_settle code owns refused c b v below nz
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
  have about : ∀ {e : FEvent} {c'}, c' ≠ c → e ∈ joinEvents code refused c b v →
      subjectOf e ≠ some c' := fun other he hs => other (child_events_about nz he hs)
  exact {
    monitored := child_events_monitored owns inv.monitored live
      (owed_unlent inv owed (by simp [held])) pending below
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
        exact open_ (by simp [joinEvents])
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
      · refine live_append (inv.owedLive z g w hz) fun e he => ?_
        cases hit : alters g e with
        | false => rfl
        | true =>
        exfalso
        have small := inv.owedBelow z g w hz
        have := inv.generationLimit
        have := scratch_above nz
        rcases child_events_mention he (alters_mentions hit) with eq | eq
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
            exact Or.inl (by simp [joinEvents])
          · have ey : z ≠ y := by
              rintro rfl
              rw [unbound] at hz
              cases hz
            exact Or.inr ⟨z, (congrArg Binding.child (elsewhere z ey eh)).trans hz⟩
      · exact absurd hc child_creates_nobody
    lending := by
      refine lending_kept inv.lending ?_ ?_ ?_
      · intro z
        by_cases ey : z = y
        · subst ey
          exact (congrArg Binding.lends atResult).trans
            (by rw [result_lends]; simp [unbound, Binding.lends])
        · by_cases eh : z = h
          · subst eh
            exact (congrArg Binding.lends atHandle).trans (by simp [held, Binding.lends, owns])
          · exact congrArg Binding.lends (elsewhere z ey eh)
      · intro e he
        rcases mem_join_events he with he | ⟨no, _⟩
        · exact worker_events_loanless e he
        · rw [owns] at no
          cases no
      · intro _ _ g w _ z hz
        have ey : z ≠ y := by
          rintro rfl
          rw [unbound] at hz
          cases hz
        have eh : z ≠ h := by
          rintro rfl
          rw [held] at hz
          cases hz
        exact ⟨z, (elsewhere z ey eh).trans hz⟩ }

/-- A borrower is joined: its loan closes and the creator owes what it owed. -/
private theorem repay_step {st : State} {t : List FEvent} (inv : Inv st t)
    {y h c b v s : Nat} {code : Worker} (refused : Bool) (borrows : code.borrows = true)
    (held : st.env h = .handle c code b v s) (unbound : st.env y = .unbound) :
    Inv (st.move h y ((code.finish refused).result b v))
      (t ++ joinEvents code refused c b v) := by
  have ne : y ≠ h := by
    rintro rfl
    rw [held] at unbound
    cases unbound
  have own : (st.env h).child = some c := by simp [held, Binding.child]
  have lent : (st.env h).lends = some (c, b, v) := by simp [held, Binding.lends, borrows]
  obtain ⟨x, owner⟩ := inv.lending.lentLive h c b v lent
  obtain ⟨opened, outstanding⟩ := inv.lending.lentOpen h c b v lent
  have owed : (st.env x).owes = some (b, v) := by simp [owner, Binding.owes]
  have live := inv.owedLive x b v owed
  have below : b < identityLimit :=
    Nat.lt_of_lt_of_le (inv.owedBelow x b v owed) inv.generationLimit
  have pending := inv.childPending h c own
  have nz := pending.1
  have above := scratch_above nz
  have scalar : ((code.finish refused).result b v).owes = none := by
    rcases borrower_finish borrows refused with f | f | f <;> rw [f] <;> rfl
  have env : ∀ z, (st.move h y ((code.finish refused).result b v)).env z =
      if z = y then (code.finish refused).result b v else if z = h then .spent
      else st.env z := by
    intro z
    simp [State.move, bind]
  have owes : ∀ z g w,
      ((st.move h y ((code.finish refused).result b v)).env z).owes = some (g, w) ↔
        (st.env z).owes = some (g, w) := by
    intro z g w
    rw [env]
    split
    · rename_i eq
      subst eq
      rw [scalar]
      simp [unbound, Binding.owes]
    · split
      · rename_i eq
        subst eq
        simp [held, Binding.owes, borrows]
      · rfl
  have child : ∀ z c',
      ((st.move h y ((code.finish refused).result b v)).env z).child = some c' →
        c' ≠ c ∧ (st.env z).child = some c' := by
    intro z c' hz
    rw [env] at hz
    split at hz
    · rw [result_child] at hz
      cases hz
    · split at hz
      · cases hz
      · rename_i eh
        refine ⟨?_, hz⟩
        rintro rfl
        exact eh (inv.childOnce z h c' hz own)
  have lends : ∀ z c' g w,
      ((st.move h y ((code.finish refused).result b v)).env z).lends = some (c', g, w) →
        c' ≠ c ∧ (st.env z).lends = some (c', g, w) := by
    intro z c' g w hz
    have some_child : ((st.move h y ((code.finish refused).result b v)).env z).child =
        some c' := by
      revert hz
      cases (st.move h y ((code.finish refused).result b v)).env z <;>
        simp [Binding.lends, Binding.child]
      intro _ eq _ _
      exact eq
    refine ⟨(child z c' some_child).1, ?_⟩
    rw [env] at hz
    split at hz
    · rw [result_lends] at hz
      cases hz
    · split at hz
      · cases hz
      · exact hz
  have away : ∀ z, st.env z ≠ .unbound → z ≠ y := by
    rintro z bound rfl
    exact bound unbound
  have kept : ∀ z, z ≠ y → z ≠ h →
      (st.move h y ((code.finish refused).result b v)).env z = st.env z := by
    intro z ey eh
    simp [env, ey, eh]
  have about : ∀ {e : FEvent} {c'}, c' ≠ c → e ∈ joinEvents code refused c b v →
      subjectOf e ≠ some c' := fun other he hs => other (child_events_about nz he hs)
  have quiet : ∀ g, g < identityLimit → ∀ e ∈ joinEvents code refused c b v,
      alters g e = false := by
    intro g small e he
    cases hit : alters g e with
    | false => rfl
    | true =>
      have := borrower_alters borrows he hit
      omega
  have split_ : joinEvents code refused c b v =
      workerEvents code refused c b v ++ [.joined c] ++ [.returned c b] := by
    simp [joinEvents, repayments, borrows]
  have unreturned : ∀ c' g, FEvent.returned c' g ∈ joinEvents code refused c b v →
      c' = c ∧ g = b := by
    intro c' g hr
    rcases mem_join_events hr with hr | ⟨_, hr⟩
    · exact absurd rfl (worker_events_loanless _ hr c' g).2
    · cases hr
      exact ⟨rfl, rfl⟩
  exact {
    monitored := by
      rw [split_, ← List.append_assoc]
      refine monitored_snoc (borrower_events_monitored borrows inv.monitored live pending below
        (inv.scratchFresh c nz pending.2.1.2)) ⟨by simp [opened], by simp, ?_, v, ?_⟩
      · intro hr
        rcases List.mem_append.mp hr with hr | hr
        · exact outstanding hr
        · exact (worker_events_loanless _ hr c b).2 rfl
      · refine live_append live fun e he => quiet b below e ?_
        rw [split_]
        exact List.mem_append_left _ he
    rootOpen := by
      intro o ho
      rcases List.mem_append.mp ho with ho | ho
      · exact inv.rootOpen o ho
      · exact nz (child_completes ho)
    childPositive := inv.childPositive
    generationFresh := by
      intro g hg lim
      have := inv.owedBelow x b v owed
      refine fresh_append (inv.generationFresh g hg lim) fun e he hm => ?_
      have := child_events_mention he hm
      simp [State.move] at hg
      omega
    generationLimit := inv.generationLimit
    owedBelow := fun z g w hz => inv.owedBelow z g w ((owes z g w).mp hz)
    scratchFresh := by
      intro c' nz' open_
      have other : c' ≠ c := by
        rintro rfl
        exact open_ (by simp [joinEvents])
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
      simp [State.move] at hc
      omega
    named := by
      intro z hz
      by_cases ey : z = y
      · simp [State.move, ey]
      · refine List.mem_cons_of_mem _ (inv.named z ?_)
        by_cases eh : z = h
        · subst eh
          simp [held]
        · rwa [kept z ey eh] at hz
    owedLive := by
      intro z g w hz
      have hz := (owes z g w).mp hz
      exact live_append (inv.owedLive z g w hz)
        (quiet g (Nat.lt_of_lt_of_le (inv.owedBelow z g w hz) inv.generationLimit))
    owedOnce := fun z z' g w w' hz hz' =>
      inv.owedOnce z z' g w w' ((owes z g w).mp hz) ((owes z' g w').mp hz')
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
        · exact Or.inr ⟨z, w', (owes z g w').mpr hz⟩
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
            exact Or.inl (by simp [joinEvents])
          · have ey := away z (by intro eq; rw [eq] at hz; cases hz)
            exact Or.inr ⟨z, by rw [kept z ey eh]; exact hz⟩
      · exact absurd hc child_creates_nobody
    lending := by
      constructor
      · intro z c' g w hz
        obtain ⟨_, hz⟩ := lends z c' g w hz
        obtain ⟨z', hz'⟩ := inv.lending.lentLive z c' g w hz
        have ey := away z' (by simp [hz'])
        have eh : z' ≠ h := by
          rintro rfl
          rw [held] at hz'
          cases hz'
        exact ⟨z', by rw [kept z' ey eh]; exact hz'⟩
      · intro z c' g w hz
        obtain ⟨other, hz⟩ := lends z c' g w hz
        obtain ⟨there, back⟩ := inv.lending.lentOpen z c' g w hz
        refine ⟨List.mem_append_left _ there, fun hr => ?_⟩
        rcases List.mem_append.mp hr with hr | hr
        · exact back hr
        · exact other (unreturned c' g hr).1
      · intro c' g hl
        rcases List.mem_append.mp hl with hl | hl
        · rcases inv.lending.returnedOrLent c' g hl with hr | ⟨z, w, hz⟩
          · exact Or.inl (List.mem_append_left _ hr)
          · by_cases eh : z = h
            · subst eh
              rw [lent] at hz
              cases hz
              exact Or.inl (by simp [split_])
            · have ey := away z (by intro eq; simp [eq, Binding.lends] at hz)
              exact Or.inr ⟨z, w, by rw [kept z ey eh]; exact hz⟩
        · rcases mem_join_events hl with hl | ⟨_, hl⟩
          · exact absurd rfl (worker_events_loanless _ hl c' g).1
          · cases hl }

/-- A join of either kind of child. -/
private theorem any_join_step {st : State} {t : List FEvent} (inv : Inv st t)
    {y h c b v s : Nat} {code : Worker} (refused : Bool)
    (held : st.env h = .handle c code b v s) (unbound : st.env y = .unbound) :
    Inv (st.move h y ((code.finish refused).result b v))
      (t ++ joinEvents code refused c b v) := by
  cases borrows : code.borrows with
  | false => exact join_step inv refused borrows held unbound
  | true => exact repay_step inv refused borrows held unbound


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
  refine ⟨monitored_snoc inv.monitored ⟨inv.rootOpen, root_acts _, ?_⟩, ?_, ?_, ?_, ?_⟩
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
  · intro b c h
    simp at h
    rcases inv.lending.returnedOrLent c b h with h | ⟨x, v, hx⟩
    · simp [h]
    · have := dead x
      cases e : st.env x <;> simp [e, Binding.lends, Binding.live] at hx this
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
        exact ih (note_step inv (fresh_unbound fresh) rfl rfl rfl
          ⟨inv.owedLive x b v owed, root_acts t⟩
          (Or.inl ⟨b, v, rfl, inv.owedBelow x b v owed⟩)) later
      · cases h
    · cases h
  | write y x value rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held _
      split at h
      · rename_i ok
        rw [Bool.and_eq_true] at ok
        obtain ⟨more, later, rfl⟩ := emit_some h
        rw [← List.append_assoc]
        exact ih (write_step inv held (fresh_unbound ok.1) ok.2) later
      · cases h
    · cases h
  | drop x rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      split at h
      · rename_i free
        obtain ⟨more, later, rfl⟩ := emit_some h
        rw [← List.append_assoc]
        exact ih (drop_step inv held free) later
      · cases h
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
        exact ihFailed (note_step inv (fresh_unbound fresh) rfl rfl rfl (root_acts t)
          (Or.inr (Or.inl rfl))) later
      · cases h
  | spawn h' worker x e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      split at h
      · split at h
        · rename_i ok
          simp only [Bool.and_eq_true, Bool.not_eq_true'] at ok
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihRest (spawn_step inv held (fresh_unbound ok.1.1) ok.1.2 ok.2) later
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihFailed (note_step inv (fresh_unbound fresh) rfl rfl rfl trivial
            (Or.inr (Or.inr ⟨_, rfl⟩))) later
        · cases h
    · cases h
  | share h' worker x share e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i held
      split at h
      · split at h
        · rename_i ok
          simp only [Bool.and_eq_true] at ok
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihRest (share_step inv held (fresh_unbound ok.1.1) ok.1.2) later
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihFailed (note_step inv (fresh_unbound fresh) rfl rfl rfl trivial
            (Or.inr (Or.inr ⟨_, rfl⟩))) later
        · cases h
    · cases h
  | join y h' rest ih =>
    intro st script left t events inv h
    simp only [run] at h
    split at h
    · rename_i c code b v _ held
      split at h
      · rename_i fresh
        have after := any_join_step inv (script.refuses code c) held (fresh_unbound fresh)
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
          exact ihFailed (any_join_step inv (script.refuses _ _) held (fresh_unbound fresh)) later
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emit_some h
          rw [← List.append_assoc]
          exact ihRest (any_join_step inv (script.refuses _ _) held (fresh_unbound fresh)) later
        · cases h
    · cases h

/-! ## An accepted program has a run under every script -/

theorem has_finish (worker : Worker) (refused : Bool) :
    worker.has (worker.finish refused) = true := by
  cases refused <;> simp [Worker.has]

/-- The `Ok` arm is checked against the value a normal finish really gives. -/
theorem returned_is_the_result {worker : Worker} (formed : worker.wellFormed = true)
    (refused : Bool) (normal : (worker.finish refused).fails = false) (b v : Nat) :
    worker.returned b v = (worker.finish refused).result b v := by
  have here := has_finish worker refused
  simp only [Worker.wellFormed, Bool.and_eq_true, Bool.not_eq_true', Bool.and_eq_false_iff]
    at formed
  cases f : worker.finish refused <;> rw [f] at here normal <;>
    simp_all [Worker.returned, Finish.result, Finish.fails]

theorem raised_is_the_result {worker : Worker} (formed : worker.wellFormed = true)
    (refused : Bool) (fails : (worker.finish refused).fails = true) (b v : Nat) :
    worker.raised b v = (worker.finish refused).result b v := by
  have here := has_finish worker refused
  simp only [Worker.wellFormed, Bool.and_eq_true, Bool.not_eq_true', Bool.and_eq_false_iff]
    at formed
  cases f : worker.finish refused <;> rw [f] at here fails <;>
    simp_all [Worker.raised, Finish.result, Finish.fails]

/-- Every handle in the state is on a well-formed worker. -/
def Formed (st : State) : Prop :=
  ∀ x c worker b v s, st.env x = .handle c worker b v s → worker.wellFormed = true

private theorem formed_bind {env : Nat → Binding} {names names' : List Nat} {g g' n n' : Nat}
    (formed : Formed ⟨names, env, g, n⟩) {y : Nat} {value : Binding}
    (ok : ∀ c worker b v s, value = .handle c worker b v s → worker.wellFormed = true) :
    Formed ⟨names', bind env y value, g', n'⟩ := by
  intro x c worker b v s h
  simp only [bind] at h
  split at h
  · exact ok c worker b v s h
  · exact formed x c worker b v s h

private theorem emit_isSome {events : List FEvent} {later : Option (List FEvent × Script)}
    (h : later.isSome = true) : (emit events later).isSome = true := by
  simpa [emit] using h

private theorem result_is_no_handle {f : Finish} {b v c b' v' s : Nat} {worker : Worker} :
    f.result b v ≠ .handle c worker b' v' s := by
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
      exact emit_isSome (ih script (formed_bind formed (by intro _ _ _ _ _ h; cases h)) h.2)
    · cases h
  | write y x value rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held given_
      simp only [Bool.and_eq_true] at h
      simp only [run, held, given_, h.1.1, h.1.2, Bool.and_self, ite_true]
      exact emit_isSome (ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (by intro _ _ _ _ _ h; cases h))
        (by intro _ _ _ _ _ h; cases h)) h.2)
    · cases h
  | drop x rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1, ite_true]
      exact emit_isSome (ih script (formed_bind formed (by intro _ _ _ _ _ h; cases h)) h.2)
    · cases h
  | take y e rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1, ite_true]
      exact ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (by intro _ _ _ _ _ h; cases h)) (by intro _ _ _ _ _ h; cases h)) h.2
    · cases h
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts, Bool.and_eq_true] at h
    obtain ⟨⟨⟨⟨⟨freshX, freshE⟩, _⟩, room⟩, bad⟩, good⟩ := h
    simp only [run, freshX, freshE, room, Bool.and_self, ite_true]
    split
    · exact emit_isSome (ihRest _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) good)
    · exact emit_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) bad)
  | spawn h' worker x e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i code _ _ there held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshH, freshE⟩, owns⟩, free⟩, bad⟩, good⟩ := h
      simp only [run, there, held, freshH, freshE, owns, free, Bool.and_self, ite_true]
      split
      · refine emit_isSome (ihRest _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ _ h; cases h)) ?_) good)
        intro _ _ _ _ _ eq
        cases eq
        exact List.all_eq_true.mp sound _ (List.mem_of_getElem? there)
      · exact emit_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) bad)
    · cases h
  | share h' worker x share e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i code _ _ there held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshH, freshE⟩, borrows⟩, free⟩, bad⟩, good⟩ := h
      simp only [run, there, held, freshH, freshE, borrows, free, Bool.and_self, ite_true]
      split
      · refine emit_isSome (ihRest _ (formed_bind formed ?_) good)
        intro _ _ _ _ _ eq
        cases eq
        exact List.all_eq_true.mp sound _ (List.mem_of_getElem? there)
      · exact emit_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) bad)
    · cases h
  | join y h' rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i child code b v _ held
      have ok := formed _ _ _ _ _ _ held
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
          (formed_bind formed (by intro _ _ _ _ _ h; cases h))
          (fun _ _ _ _ _ h => absurd h result_is_no_handle)) good)
    · cases h
  | collect y h' e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i child code b v _ held
      have ok := formed _ _ _ _ _ _ held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, _⟩, _⟩, bad⟩, good⟩ := h
      simp only [run, held, freshY, freshE, ite_true]
      split
      · rename_i fails
        rw [raised_is_the_result ok _ fails b v] at bad
        exact emit_isSome (ihFailed _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ _ h; cases h))
          (fun _ _ _ _ _ h => absurd h result_is_no_handle)) bad)
      · rename_i normal
        rw [returned_is_the_result ok _ (by simpa using normal) b v] at good
        exact emit_isSome (ihRest _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ _ h; cases h))
          (fun _ _ _ _ _ h => absurd h result_is_no_handle)) good)
    · cases h

/-! ## The theorems about every program and every script -/

/-- **For every accepted program and every script** the run exists: a refused
allocation, a refused creation or a raised worker error always meets an arm the
acceptance decision has checked. -/
theorem accepted_program_runs {program : Program} (accepted : program.accepted = true)
    (script : Script) : (run program.workers initial script program.body).isSome = true := by
  simp only [Program.accepted, Bool.and_eq_true] at accepted
  exact accepted_code_runs accepted.1 script (by intro x c w b v s h; cases h) accepted.2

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
  | .handle child worker generation value => .handle child (ofWorker worker) generation value 0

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

/-- The first slice lends nothing. -/
private theorem ofState_unlent (st : SourceTaskTrace.State) (b : Nat) :
    (ofState st).unlent b = true := by
  simp only [State.unlent, List.isEmpty_iff, State.shares, List.filterMap_eq_nil_iff, ofState]
  intro x _
  cases held : st.env x with
  | handle child worker g v => cases worker; rfl
  | _ => rfl

private theorem ofWorker_owns (worker : SourceTaskTrace.Worker) :
    (ofWorker worker).borrows = false := by
  cases worker
  rfl

private theorem ofWorker_events (worker : SourceTaskTrace.Worker) (c b v : Nat) :
    joinEvents (ofWorker worker) false c b v =
      (SourceTaskTrace.workerEvents worker c b v ++ [TaskTraceRelation.Event.joined c]).map ofEvent := by
  obtain ⟨reads, how⟩ := worker
  cases how <;>
    simp [joinEvents, repayments, releases, Worker.borrows, Worker.scratchValue,
      workerEvents, ofWorker, ofFinish, Worker.reads, attemptEvents, Worker.finish,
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
              have free := ofState_unlent st b
              simp only [ofState, ofBinding] at free
              simp only [allSucceed, ofBinding] at next
              simp [ofWorker_owns, free, next, emit, ofEvent]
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
            have free := ofState_unlent st b
            simp only [ofState, ofBinding] at free
            simp only [ofBinding] at next
            simp [free, next, emit, ofEvent]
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

/-! ## Card TASK-TRACE-ABORTED-JOIN: backend join failures (`join_outcomes`)

Extends the scripted lowering to `JoinScript`, adding `join_outcomes` (CTP-7).
A `false` join decision aborts the run immediately with a terminal
`JEvent.joinFailed child`, leaving no root result and leaving live Buffers,
unjoined children and open loans unsettled. Every existing definition and
theorem above is preserved unchanged. -/

/-- The decisions of one run, including backend join outcomes (`CTP-7`).
A missing decision succeeds; a decision that the run never asks for makes the
script inapplicable. -/
structure JoinScript where
  /-- The entry's allocations, in the order they are tried. -/
  allocations : List Bool
  /-- The creations, in the order they are tried. -/
  creations : List Bool
  /-- The joins, in the order they are tried. `false` aborts the run. -/
  join_outcomes : List Bool
  /-- The children whose own allocation is refused. -/
  refusedIn : List Nat
  deriving DecidableEq, Repr

/-- Decisions for a worker's own allocation are consumed when the child is
spawned (matching eager leaf execution in `reference.rs`). -/
def JoinScript.after (script : JoinScript) (worker : Worker) (child : Nat) : JoinScript :=
  if worker.attempts then
    { script with refusedIn := script.refusedIn.filter (· != child) }
  else script

/-- No decision is left over. -/
def JoinScript.used (script : JoinScript) : Bool :=
  script.allocations.isEmpty && script.creations.isEmpty &&
    script.join_outcomes.isEmpty && script.refusedIn.isEmpty

/-- Lift a join-failure-free script into `JoinScript`. -/
def JoinScript.ofScript (script : Script) : JoinScript :=
  ⟨script.allocations, script.creations, [], script.refusedIn⟩

def emitJoin (events : List TaskTraceJoinFailure.JEvent) :
    Option (List TaskTraceJoinFailure.JEvent × JoinScript) →
    Option (List TaskTraceJoinFailure.JEvent × JoinScript) :=
  Option.map fun (more, script) => (events ++ more, script)

/-- One run over `QCore.TaskTraceJoinFailure.JEvent` under a `JoinScript`.
`origRefused` holds the initial `refusedIn` list so that a child spawned before
an abort consumes its worker-allocation decision at spawn while a subsequent
successful join still knows whether that child's allocation was refused. -/
def runJoin (workers : List Worker) (origRefused : List Nat) (st : State) (script : JoinScript) :
    Code → Option (List TaskTraceJoinFailure.JEvent × JoinScript)
  | .ret result =>
      if st.settled then (endValue st result).map fun o => ([.completed 0 o], script) else none
  | .read y x rest =>
      match st.env x with
      | .buffer generation value =>
          if st.fresh y then
            emitJoin [.read 0 generation value]
              (runJoin workers origRefused (st.note y (.int value)) script rest)
          else none
      | _ => none
  | .write y x value rest =>
      match st.env x, st.operand value with
      | .buffer generation _, some written =>
          if st.fresh y && st.unlent generation then
            emitJoin [.written 0 generation written]
              (runJoin workers origRefused (st.put y x generation written) script rest)
          else none
      | _, _ => none
  | .drop x rest =>
      match st.env x with
      | .buffer generation _ =>
          if st.unlent generation then
            emitJoin [.dropped 0 generation]
              (runJoin workers origRefused (st.spend x) script rest)
          else none
      | _ => none
  | .take y e rest =>
      match st.env e with
      | .held _ generation value =>
          if st.fresh y then
            runJoin workers origRefused (st.move e y (.buffer generation value)) script rest
          else none
      | _ => none
  | .alloc x value e failed rest =>
      if (next script.allocations).1 then
        if st.fresh x && decide (st.nextGeneration < identityLimit) then
          emitJoin [.allocated 0 st.nextGeneration value]
            (runJoin workers origRefused (st.allocate x value)
              { script with allocations := (next script.allocations).2 } rest)
        else none
      else if st.fresh e then
        emitJoin [.allocationFailed 0]
          (runJoin workers origRefused (st.note e (.fault tagAllocError))
            { script with allocations := (next script.allocations).2 } failed)
      else none
  | .spawn h worker x e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          if (next script.creations).1 then
            if st.fresh h && !code.borrows && st.unlent generation then
              let nextScript :=
                ({ script with creations := (next script.creations).2 }).after code st.nextChild
              emitJoin [.spawned st.nextChild worker]
                (runJoin workers origRefused (st.create h x code generation value) nextScript rest)
            else none
          else if st.fresh e then
            emitJoin [.creationFailed worker]
              (runJoin workers origRefused (st.note e (.fault tagSpawnError))
                { script with creations := (next script.creations).2 } failed)
          else none
      | _, _ => none
  | .share h worker x share e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          if (next script.creations).1 then
            if st.fresh h && code.borrows && st.lendable generation share then
              let nextScript :=
                ({ script with creations := (next script.creations).2 }).after code st.nextChild
              emitJoin [.spawned st.nextChild worker, .loaned st.nextChild generation]
                (runJoin workers origRefused (st.lend h code generation value share) nextScript rest)
            else none
          else if st.fresh e then
            emitJoin [.creationFailed worker]
              (runJoin workers origRefused (st.note e (.fault tagSpawnError))
                { script with creations := (next script.creations).2 } failed)
          else none
      | _, _ => none
  | .join y h rest =>
      match st.env h with
      | .handle child code generation value _ =>
          if st.fresh y then
            let decision := next script.join_outcomes
            let script' := { script with join_outcomes := decision.2 }
            if !decision.1 then
              some ([.joinFailed child], script')
            else
              let refused := code.attempts && origRefused.contains child
              let events :=
                (joinEvents code refused child generation value).map TaskTraceJoinFailure.embed
              let result := (code.finish refused).result generation value
              if (code.finish refused).fails then
                match result with
                | .fault tag =>
                    if (st.move h y result).settled then
                      some (events ++ [.completed 0 (.error tag)], script')
                    else none
                | _ => none
              else emitJoin events (runJoin workers origRefused (st.move h y result) script' rest)
          else none
      | _ => none
  | .collect y h e failed rest =>
      match st.env h with
      | .handle child code generation value _ =>
          let decision := next script.join_outcomes
          let script' := { script with join_outcomes := decision.2 }
          if !decision.1 then
            if st.fresh y && st.fresh e then
              some ([.joinFailed child], script')
            else none
          else
            let refused := code.attempts && origRefused.contains child
            let events :=
              (joinEvents code refused child generation value).map TaskTraceJoinFailure.embed
            let result := (code.finish refused).result generation value
            if (code.finish refused).fails then
              if st.fresh e then
                emitJoin events (runJoin workers origRefused (st.move h e result) script' failed)
              else none
            else if st.fresh y then
              emitJoin events (runJoin workers origRefused (st.move h y result) script' rest)
            else none
      | _ => none

inductive JoinDecision where
  | refused
  | unused
  | trace (events : List TaskTraceJoinFailure.JEvent)
  deriving DecidableEq, Repr

structure JoinCase where
  workers : List Worker
  body : Code
  script : JoinScript
  deriving DecidableEq, Repr

/-- The acceptance decision, then the trace over `JEvent` under `script`. -/
def lowerJoin (program : Program) (script : JoinScript) : JoinDecision :=
  if program.accepted then
    match runJoin program.workers script.refusedIn initial script program.body with
    | none => .refused
    | some (events, left) => if left.used then .trace events else .unused
  else .refused

/-- `lowerJoin` over one vector row. -/
def lowerJoinCase (row : JoinCase) : JoinDecision :=
  lowerJoin ⟨row.workers, row.body⟩ row.script

private theorem emitJoin_some {events es : List TaskTraceJoinFailure.JEvent} {left : JoinScript}
    {later : Option (List TaskTraceJoinFailure.JEvent × JoinScript)}
    (h : emitJoin events later = some (es, left)) :
    ∃ more, later = some (more, left) ∧ es = events ++ more := by
  cases later with
  | none => simp [emitJoin] at h
  | some pair =>
    obtain ⟨more, script⟩ := pair
    simp only [emitJoin, Option.map_some, Option.some.injEq, Prod.mk.injEq] at h
    exact ⟨more, by rw [h.2], h.1.symm⟩

private theorem emitJoin_isSome {events : List TaskTraceJoinFailure.JEvent}
    {later : Option (List TaskTraceJoinFailure.JEvent × JoinScript)}
    (h : later.isSome = true) : (emitJoin events later).isSome = true := by
  simpa [emitJoin] using h

private theorem embed_inj_event {a b : FEvent}
    (h : TaskTraceJoinFailure.embed a = TaskTraceJoinFailure.embed b) : a = b := by
  cases a <;> cases b <;> simp [TaskTraceJoinFailure.embed] at h <;> simp [h]

private theorem mem_map_embed {t : List FEvent} {e : FEvent} :
    TaskTraceJoinFailure.embed e ∈ t.map TaskTraceJoinFailure.embed ↔ e ∈ t := by
  constructor
  · intro h
    obtain ⟨e', he', eq⟩ := List.mem_map.mp h
    exact embed_inj_event eq ▸ he'
  · intro h
    exact List.mem_map.mpr ⟨e, h, rfl⟩

/-- A backend join failure on an outstanding handle produces a monitored,
aborted `JEvent` trace directly from `Inv st t`. -/
private theorem abort_step {st : State} {t : List FEvent} (inv : Inv st t)
    {h c b v s : Nat} {code : Worker} (held : st.env h = .handle c code b v s) :
    TaskTraceJoinFailureMonitor.Monitored
        (t.map TaskTraceJoinFailure.embed ++ [.joinFailed c]) ∧
      TaskTraceJoinFailureMonitor.Finished
        (t.map TaskTraceJoinFailure.embed ++ [.joinFailed c]) := by
  have pend := inv.childPending h c (by simp [held, Binding.child])
  have mon0 := TaskTraceJoinFailureMonitor.monitored_embed inv.monitored
  have guard : TaskTraceJoinFailureMonitor.Guard
      (t.map TaskTraceJoinFailure.embed) (.joinFailed c) := by
    refine ⟨pend.1,
      ⟨let ⟨w, hw⟩ := pend.2.1.1; ⟨w, mem_map_embed.mpr hw⟩,
        fun hj => pend.2.1.2 (mem_map_embed.mp hj)⟩,
      fun o ho => pend.2.2 o (mem_map_embed.mp ho),
      fun o ho => inv.rootOpen o (mem_map_embed.mp ho),
      fun c' hc' => ?_⟩
    obtain ⟨e, _, eq⟩ := List.mem_map.mp hc'
    cases e <;> simp [TaskTraceJoinFailure.embed] at eq
  refine ⟨TaskTraceJoinFailureMonitor.monitored_snoc mon0 guard, Or.inr ⟨?_, ⟨_, c, rfl⟩⟩⟩
  intro c' b' hl hj
  have hl' : FEvent.loaned c' b' ∈ t := by
    rcases List.mem_append.mp hl with h1 | h2
    · exact mem_map_embed.mp h1
    · simp at h2
  have hj' : FEvent.joined c' ∈ t := by
    rcases List.mem_append.mp hj with h1 | h2
    · exact mem_map_embed.mp h1
    · simp at h2
  rcases inv.lending.returnedOrLent c' b' hl' with hr | ⟨x, w, hx⟩
  · exact List.mem_append_left _ (mem_map_embed.mpr hr)
  · have hchild : (st.env x).child = some c' := by
      cases e : st.env x <;> simp [e, Binding.lends] at hx
      simp [Binding.child, hx.2.1]
    exact absurd hj' (inv.childPending x c' hchild).2.1.2

private theorem embed_finished {t : List FEvent}
    (h : Monitored t ∧ Closed t) :
    TaskTraceJoinFailureMonitor.Monitored (t.map TaskTraceJoinFailure.embed) ∧
      TaskTraceJoinFailureMonitor.Finished (t.map TaskTraceJoinFailure.embed) :=
  ⟨TaskTraceJoinFailureMonitor.monitored_embed h.1,
    Or.inl (TaskTraceJoinFailureMonitor.closed_embed h.2)⟩

/-- From any state the invariant holds of, a `runJoin` ends monitored and
finished (either returning `Closed` or join-aborted `Aborted`), whatever the
script says. -/
theorem runJoin_is_monitored_and_finished {workers : List Worker} {origRefused : List Nat} :
    ∀ {code : Code} {st : State} {script left : JoinScript} {t : List FEvent}
      {events : List TaskTraceJoinFailure.JEvent}, Inv st t →
      runJoin workers origRefused st script code = some (events, left) →
      TaskTraceJoinFailureMonitor.Monitored (t.map TaskTraceJoinFailure.embed ++ events) ∧
        TaskTraceJoinFailureMonitor.Finished (t.map TaskTraceJoinFailure.embed ++ events) := by
  intro code
  induction code with
  | ret result =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i settled
      cases value : endValue st result with
      | none => simp [value] at h
      | some o =>
        simp only [value, Option.map_some, Option.some.injEq, Prod.mk.injEq] at h
        rw [← h.1]
        have := embed_finished (finish_step inv settled (endValue_scalar value))
        simpa [TaskTraceJoinFailure.embed] using this
    · cases h
  | read y x rest ih =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i b v held
      split at h
      · rename_i fresh
        obtain ⟨more, later, rfl⟩ := emitJoin_some h
        have owed : (st.env x).owes = some (b, v) := by simp [held, Binding.owes]
        have step := ih (note_step (e := .read 0 b v) inv (fresh_unbound fresh) rfl rfl rfl
          ⟨inv.owedLive x b v owed, root_acts t⟩
          (Or.inl ⟨b, v, rfl, inv.owedBelow x b v owed⟩)) later
        simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
      · cases h
    · cases h
  | write y x value rest ih =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i held _
      split at h
      · rename_i ok
        rw [Bool.and_eq_true] at ok
        obtain ⟨more, later, rfl⟩ := emitJoin_some h
        have step := ih (write_step inv held (fresh_unbound ok.1) ok.2) later
        simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
      · cases h
    · cases h
  | drop x rest ih =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i held
      split at h
      · rename_i free
        obtain ⟨more, later, rfl⟩ := emitJoin_some h
        have step := ih (drop_step inv held free) later
        simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
      · cases h
    · cases h
  | take y e rest ih =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i held
      split at h
      · rename_i fresh
        exact ih (take_step inv held (fresh_unbound fresh)) h
      · cases h
    · cases h
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · split at h
      · rename_i ok
        simp only [Bool.and_eq_true, decide_eq_true_eq] at ok
        obtain ⟨more, later, rfl⟩ := emitJoin_some h
        have step := ihRest (alloc_step inv (fresh_unbound ok.1) ok.2) later
        simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
      · cases h
    · split at h
      · rename_i fresh
        obtain ⟨more, later, rfl⟩ := emitJoin_some h
        have step := ihFailed (note_step (e := .allocationFailed 0) inv (fresh_unbound fresh)
          rfl rfl rfl (root_acts t) (Or.inr (Or.inl rfl))) later
        simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
      · cases h
  | spawn h' worker x e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i held
      split at h
      · split at h
        · rename_i ok
          simp only [Bool.and_eq_true, Bool.not_eq_true'] at ok
          obtain ⟨more, later, rfl⟩ := emitJoin_some h
          have step := ihRest (spawn_step (index := worker) inv held (fresh_unbound ok.1.1) ok.1.2 ok.2) later
          simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emitJoin_some h
          have step := ihFailed (note_step (e := .creationFailed worker) inv (fresh_unbound fresh)
            rfl rfl rfl trivial (Or.inr (Or.inr ⟨_, rfl⟩))) later
          simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
        · cases h
    · cases h
  | share h' worker x share e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i held
      split at h
      · split at h
        · rename_i ok
          simp only [Bool.and_eq_true] at ok
          obtain ⟨more, later, rfl⟩ := emitJoin_some h
          have step := ihRest (share_step (index := worker) inv held (fresh_unbound ok.1.1) ok.1.2) later
          simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
        · cases h
      · split at h
        · rename_i fresh
          obtain ⟨more, later, rfl⟩ := emitJoin_some h
          have step := ihFailed (note_step (e := .creationFailed worker) inv (fresh_unbound fresh)
            rfl rfl rfl trivial (Or.inr (Or.inr ⟨_, rfl⟩))) later
          simpa [TaskTraceJoinFailure.embed, List.append_assoc] using step
        · cases h
    · cases h
  | join y h' rest ih =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i c code b v _ held
      split at h
      · rename_i fresh
        split at h
        · simp only [Option.some.injEq, Prod.mk.injEq] at h
          rw [← h.1]
          exact abort_step inv held
        · have after := any_join_step inv (code.attempts && origRefused.contains c) held
            (fresh_unbound fresh)
          split at h
          · split at h
            · rename_i tag eq
              split at h
              · rename_i settled
                simp only [Option.some.injEq, Prod.mk.injEq] at h
                rw [← h.1]
                have fin := embed_finished (finish_step (o := .error tag) after settled rfl)
                simpa [TaskTraceJoinFailure.embed, List.map_append, List.append_assoc] using fin
              · cases h
            · cases h
          · obtain ⟨more, later, rfl⟩ := emitJoin_some h
            have step := ih after later
            simpa [List.map_append, List.append_assoc] using step
      · cases h
    · cases h
  | collect y h' e failed rest ihFailed ihRest =>
    intro st script left t events inv h
    simp only [runJoin] at h
    split at h
    · rename_i c code b v _ held
      split at h
      · split at h
        · simp only [Option.some.injEq, Prod.mk.injEq] at h
          rw [← h.1]
          exact abort_step inv held
        · cases h
      · split at h
        · split at h
          · rename_i fresh
            obtain ⟨more, later, rfl⟩ := emitJoin_some h
            have step := ihFailed
              (any_join_step inv (code.attempts && origRefused.contains c) held
                (fresh_unbound fresh)) later
            simpa [List.map_append, List.append_assoc] using step
          · cases h
        · split at h
          · rename_i fresh
            obtain ⟨more, later, rfl⟩ := emitJoin_some h
            have step := ihRest
              (any_join_step inv (code.attempts && origRefused.contains c) held
                (fresh_unbound fresh)) later
            simpa [List.map_append, List.append_assoc] using step
          · cases h
    · cases h

theorem accepted_code_runs_with_joins {workers : List Worker} {origRefused : List Nat}
    (sound : workers.all Worker.wellFormed = true) :
    ∀ {code : Code} {st : State} (script : JoinScript), Formed st →
      accepts workers st code = true → (runJoin workers origRefused st script code).isSome = true := by
  intro code
  induction code with
  | ret result =>
    intro st script formed h
    simp only [accepts, Bool.and_eq_true] at h
    simpa [runJoin, h.1] using h.2
  | read y x rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [runJoin, held, h.1, ite_true]
      exact emitJoin_isSome (ih script (formed_bind formed (by intro _ _ _ _ _ h; cases h)) h.2)
    · cases h
  | write y x value rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held given_
      simp only [Bool.and_eq_true] at h
      simp only [runJoin, held, given_, h.1.1, h.1.2, Bool.and_self, ite_true]
      exact emitJoin_isSome (ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (by intro _ _ _ _ _ h; cases h))
        (by intro _ _ _ _ _ h; cases h)) h.2)
    · cases h
  | drop x rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [runJoin, held, h.1, ite_true]
      exact emitJoin_isSome (ih script (formed_bind formed (by intro _ _ _ _ _ h; cases h)) h.2)
    · cases h
  | take y e rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [runJoin, held, h.1, ite_true]
      exact ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (by intro _ _ _ _ _ h; cases h)) (by intro _ _ _ _ _ h; cases h)) h.2
    · cases h
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts, Bool.and_eq_true] at h
    obtain ⟨⟨⟨⟨⟨freshX, freshE⟩, _⟩, room⟩, bad⟩, good⟩ := h
    simp only [runJoin, freshX, freshE, room, Bool.and_self, ite_true]
    split
    · exact emitJoin_isSome (ihRest _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) good)
    · exact emitJoin_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) bad)
  | spawn h' worker x e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i code _ _ there held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshH, freshE⟩, owns⟩, free⟩, bad⟩, good⟩ := h
      simp only [runJoin, there, held, freshH, freshE, owns, free, Bool.and_self, ite_true]
      split
      · refine emitJoin_isSome (ihRest _ (formed_bind (names := []) (g := 0) (n := 0)
          (formed_bind formed (by intro _ _ _ _ _ h; cases h)) ?_) good)
        intro _ _ _ _ _ eq
        cases eq
        exact List.all_eq_true.mp sound _ (List.mem_of_getElem? there)
      · exact emitJoin_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) bad)
    · cases h
  | share h' worker x share e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i code _ _ there held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshH, freshE⟩, borrows⟩, free⟩, bad⟩, good⟩ := h
      simp only [runJoin, there, held, freshH, freshE, borrows, free, Bool.and_self, ite_true]
      split
      · refine emitJoin_isSome (ihRest _ (formed_bind formed ?_) good)
        intro _ _ _ _ _ eq
        cases eq
        exact List.all_eq_true.mp sound _ (List.mem_of_getElem? there)
      · exact emitJoin_isSome (ihFailed _ (formed_bind formed (by intro _ _ _ _ _ h; cases h)) bad)
    · cases h
  | join y h' rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i child code b v _ held
      have ok := formed _ _ _ _ _ _ held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨freshY, noPayload⟩, quiet⟩, good⟩ := h
      simp only [runJoin, held, freshY, ite_true]
      split
      · rfl
      · have here := has_finish code (code.attempts && origRefused.contains child)
        split
        · rename_i fails
          have same := raised_is_the_result ok _ fails b v
          cases f : code.finish (code.attempts && origRefused.contains child) <;>
            rw [f] at here fails same <;> simp [Finish.fails] at fails
          · rw [here, same] at quiet
            simp only [Finish.result, Bool.not_true, Bool.false_or] at quiet ⊢
            simp [quiet]
          · simp [here] at noPayload
        · rename_i normal
          have same := returned_is_the_result ok _ (by simpa using normal) b v
          rw [same] at good
          exact emitJoin_isSome (ih _ (formed_bind (names := []) (g := 0) (n := 0)
            (formed_bind formed (by intro _ _ _ _ _ h; cases h))
            (fun _ _ _ _ _ h => absurd h result_is_no_handle)) good)
    · cases h
  | collect y h' e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i child code b v _ held
      have ok := formed _ _ _ _ _ _ held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, _⟩, _⟩, bad⟩, good⟩ := h
      simp only [runJoin, held, freshY, freshE, Bool.and_self, ite_true]
      split
      · rfl
      · split
        · rename_i fails
          rw [raised_is_the_result ok _ fails b v] at bad
          exact emitJoin_isSome (ihFailed _ (formed_bind (names := []) (g := 0) (n := 0)
            (formed_bind formed (by intro _ _ _ _ _ h; cases h))
            (fun _ _ _ _ _ h => absurd h result_is_no_handle)) bad)
        · rename_i normal
          rw [returned_is_the_result ok _ (by simpa using normal) b v] at good
          exact emitJoin_isSome (ihRest _ (formed_bind (names := []) (g := 0) (n := 0)
            (formed_bind formed (by intro _ _ _ _ _ h; cases h))
            (fun _ _ _ _ _ h => absurd h result_is_no_handle)) good)
    · cases h

/-- **For every accepted program and every join script** the run exists. -/
theorem accepted_program_runs_with_joins {program : Program} (accepted : program.accepted = true)
    (script : JoinScript) :
    (runJoin program.workers script.refusedIn initial script program.body).isSome = true := by
  simp only [Program.accepted, Bool.and_eq_true] at accepted
  exact accepted_code_runs_with_joins accepted.1 script
    (by intro x c w b v s h; cases h) accepted.2

/-- Acceptance ignores the join script as well. -/
theorem join_refusal_ignores_the_script (program : Program) (script : JoinScript) :
    lowerJoin program script = .refused ↔ program.accepted = false := by
  unfold lowerJoin
  cases accepted : program.accepted with
  | false => simp
  | true =>
    have runs := accepted_program_runs_with_joins accepted script
    cases r : runJoin program.workers script.refusedIn initial script program.body with
    | none => simp [r] at runs
    | some pair => cases used : pair.2.used <;> simp [used]

theorem scripted_join_run_is_monitored_and_finished {program : Program} {script : JoinScript}
    {t : List TaskTraceJoinFailure.JEvent} (traced : lowerJoin program script = .trace t) :
    TaskTraceJoinFailureMonitor.Monitored t ∧ TaskTraceJoinFailureMonitor.Finished t := by
  unfold lowerJoin at traced
  split at traced
  · split at traced
    · cases traced
    · rename_i events left ran
      split at traced
      · cases traced
        simpa using runJoin_is_monitored_and_finished initial_invariant ran
      · cases traced
  · cases traced

/-- **For every accepted program and every join script**: the trace satisfies
every order constraint of `QCore.TaskTraceJoinFailure.checkOrder` (code `0`),
including when a backend join failure aborts the run with unsettled Buffers,
children or loans. -/
theorem scripted_join_trace_is_ordered {program : Program} {script : JoinScript}
    {t : List TaskTraceJoinFailure.JEvent} (traced : lowerJoin program script = .trace t) :
    TaskTraceJoinFailure.checkOrder t = 0 :=
  let ⟨mon, fin⟩ := scripted_join_run_is_monitored_and_finished traced
  TaskTraceJoinFailureMonitor.monitored_finished_trace_is_ordered mon fin

/-- The whole CTP-7 reference check admits the trace, or refuses it only for
two indistinguishable events (class 2). -/
theorem scripted_join_trace_class {program : Program} {script : JoinScript}
    {t : List TaskTraceJoinFailure.JEvent} (traced : lowerJoin program script = .trace t) :
    TaskTraceJoinFailure.declare t = if TaskTraceJoinFailure.hasDuplicate t then 2 else 0 :=
  let ⟨mon, fin⟩ := scripted_join_run_is_monitored_and_finished traced
  TaskTraceJoinFailureMonitor.monitored_finished_trace_class mon fin

/-- When no read, write or refused attempt repeats, the CTP-7 reference check
admits the trace. -/
theorem scripted_join_trace_is_declared {program : Program} {script : JoinScript}
    {t : List TaskTraceJoinFailure.JEvent} (traced : lowerJoin program script = .trace t)
    (single : TaskTraceJoinFailureMonitor.repeatsNothing t = true) :
    TaskTraceJoinFailure.declare t = 0 :=
  let ⟨mon, fin⟩ := scripted_join_run_is_monitored_and_finished traced
  TaskTraceJoinFailureMonitor.monitored_finished_trace_is_declared mon fin single

/-! ## Non-vacuity of aborted join runs -/

theorem ct12_program_aborts_on_join_failure :
    lowerJoin ct12Program ⟨[], [], [false], []⟩ =
      .trace [.allocated 0 1 42, .spawned 1 0, .joinFailed 1] ∧
    TaskTraceJoinFailure.checkOrder [.allocated 0 1 42, .spawned 1 0, .joinFailed 1] = 0 ∧
    TaskTraceJoinFailure.declare [.allocated 0 1 42, .spawned 1 0, .joinFailed 1] = 0 ∧
    lowerJoin ct12Program ⟨[], [], [false, true], []⟩ = .unused := by
  decide

/-- Two borrowers on one Buffer: aborting the first join leaves the Buffer,
both loans and the second child unsettled; aborting the second join keeps the
first child's completion, join and loan return before the terminal abort. -/
def twoBorrowerProgram : Program :=
  ⟨[.reader 0 .value, .reader 0 .done],
    .alloc 0 42 9 (.ret (.raise 9))
      (.share 1 0 0 512 8 (.drop 0 (.ret (.raise 8)))
        (.share 2 1 0 512 7 (.join 3 1 (.drop 0 (.ret (.raise 7))))
          (.join 4 1 (.join 5 2 (.drop 0 (.ret (.var 4)))))))⟩

theorem two_borrower_program_aborts_on_either_join :
    lowerJoin twoBorrowerProgram ⟨[], [], [false], []⟩ =
      .trace [.allocated 0 1 42, .spawned 1 0, .loaned 1 1, .spawned 2 1, .loaned 2 1,
        .joinFailed 1] ∧
    lowerJoin twoBorrowerProgram ⟨[], [], [true, false], []⟩ =
      .trace [.allocated 0 1 42, .spawned 1 0, .loaned 1 1, .spawned 2 1, .loaned 2 1,
        .read 1 1 42, .completed 1 (.i32 42), .joined 1, .returned 1 1, .joinFailed 2] ∧
    TaskTraceJoinFailure.declare
      [.allocated 0 1 42, .spawned 1 0, .loaned 1 1, .spawned 2 1, .loaned 2 1,
        .joinFailed 1] = 0 ∧
    TaskTraceJoinFailure.declare
      [.allocated 0 1 42, .spawned 1 0, .loaned 1 1, .spawned 2 1, .loaned 2 1,
        .read 1 1 42, .completed 1 (.i32 42), .joined 1, .returned 1 1, .joinFailed 2] = 0 := by
  decide

end QCore.SourceTaskFailures
