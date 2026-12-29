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
import QCore.SourceTaskFailures
import QCore.TaskLeaseDiscipline

/-! Card TASK-TRACE-LOANS-WRITES: range write leases in the source-to-trace
lowering.

`Code` is the program of `QCore.SourceTaskFailures` with two more statements:
`spawn s w(lend x LO..HI)`, which gives a child write authority over some bytes
of a Buffer its creator keeps, and the creator's read of one byte. A `writer`
reads and writes bytes through its lease, may try one allocation of its own, and
returns `unit`, returns a byte, or raises `WorkerError::Failed`.

`lower` gives the observation of the reference run, in the alphabet
`QCore.TaskTraceLeaseBoundary` transcribes, because such a run has no F02 trace
(constraint 15n). The theorems, for every program, script and observation:

* `scripted_observation_is_disciplined`: the run obeys the lease discipline of
  `QCore.TaskLeaseDiscipline`, whose theorems say what that means;
* `lease_run_is_refused_at_its_first_lease`: `referenceTrace` refuses the run by
  name at its first lease event, unless the creator read a byte before it, and
  then at that byte;
* `lease_free_lowering_is_the_earlier_one`: a program without the two statements
  has the trace `QCore.SourceTaskFailures.lower` gives it.

A payload is the `Nat` below `2^32` with the bits of the `i32`, and byte 0 is its
lowest: the object representation on a little-endian host.

These are theorems about these Lean definitions. That the Rust frontend, checker
and reference run compute `lower`, and `reference_trace` its refusal index, is
measured on shared vectors (`compiler/tests/source_task_failure_vectors.rs`),
not proved, and nothing here is about the emitted C. -/

namespace QCore.SourceTaskLeases

open QCore.TaskTraceFailures (FEvent FOutcome tagAllocError tagSpawnError tagWorkerErrorFailed)
open QCore.SourceTaskTrace (literalLimit)
open QCore.SourceTaskFailures (Finish Reply Operand Ret Script identityLimit scratch next)
open QCore.TaskTraceLeaseBoundary
open QCore.TaskLedger (Range)
open QCore.TaskLeaseDiscipline

/-! ## The source fragment -/

/-- One byte access of a lease holder; `index` counts from the lease's `low`. -/
inductive ByteOp where
  /-- `let v = qcore_buffer_read(part, index);` -/
  | read (index : Nat)
  /-- `let v = qcore_buffer_write(part, index, value);` -/
  | write (index value : Nat)
  deriving DecidableEq, Repr

/-- `plain` is a worker of `QCore.SourceTaskFailures`. The other two have a
`lend<Buffer>` parameter: their byte accesses, then their reply, whose `value` is
the byte at index 0. `writerAttempt` first tries to allocate one Buffer of its
own and drops it. -/
inductive Worker where
  | plain (code : SourceTaskFailures.Worker)
  | writer (ops : List ByteOp) (reply : Reply)
  | writerAttempt (ops : List ByteOp) (value : Nat) (granted refused : Reply)
  deriving DecidableEq, Repr

/-- The entry's body: that of `QCore.SourceTaskFailures`, and two statements. -/
inductive Code where
  | ret (result : Ret)
  | read (y x : Nat) (rest : Code)
  /-- `let y = qcore_buffer_read(x, index);` -/
  | readByte (y x index : Nat) (rest : Code)
  | write (y x : Nat) (value : Operand) (rest : Code)
  | drop (x : Nat) (rest : Code)
  | take (y e : Nat) (rest : Code)
  | alloc (x value e : Nat) (failed rest : Code)
  | spawn (h worker x e : Nat) (failed rest : Code)
  | share (h worker x share e : Nat) (failed rest : Code)
  /-- `match spawn s WORKER(lend x LOW..HIGH) { Ok h => rest, Err e => failed }` -/
  | lease (h worker x low high e : Nat) (failed rest : Code)
  | join (y h : Nat) (rest : Code)
  | collect (y h e : Nat) (failed rest : Code)
  deriving DecidableEq, Repr

structure Program where
  workers : List Worker
  body : Code
  deriving DecidableEq, Repr

/-! ## Workers -/

/-- What the creator sees of a worker: its result, its errors, and that it gives
the Buffer back. In all of these a lease holder is a borrower. -/
def Worker.custody : Worker → SourceTaskFailures.Worker
  | .plain code => code
  | .writer _ reply => .reader 0 reply
  | .writerAttempt _ value granted refused => .readerAttempt 0 value granted refused

/-- The parameter is `lend<Buffer>`. -/
def Worker.leases : Worker → Bool
  | .plain _ => false
  | _ => true

def Worker.ops : Worker → List ByteOp
  | .plain _ => []
  | .writer ops _ => ops
  | .writerAttempt ops _ _ _ => ops

def ByteOp.index : ByteOp → Nat
  | .read index => index
  | .write index _ => index

def ByteOp.wellFormed : ByteOp → Bool
  | .read index => decide (index < literalLimit)
  | .write index value => decide (index < literalLimit) && decide (value < literalLimit)

def Worker.wellFormed (worker : Worker) : Bool :=
  worker.custody.wellFormed && worker.ops.all ByteOp.wellFormed

/-- The worker's footprint fits a lease of this many bytes. -/
def fits (ops : List ByteOp) (extent : Nat) : Bool := ops.all fun op => decide (op.index < extent)

/-! ## Payload bytes -/

def byteAt (payload index : Nat) : Nat := payload / 256 ^ index % 256

/-- Replace one byte. -/
def setByte (payload index byte : Nat) : Nat :=
  payload - byteAt payload index * 256 ^ index + byte * 256 ^ index

private theorem small_byte {i : Nat} (h : i < payloadBytes) : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 := by
  simp only [payloadBytes] at h
  omega

/-- A byte of the payload is what was last written there, and a write changes no
other byte. -/
theorem byte_written {payload i j byte : Nat} (hi : i < payloadBytes) (hj : j < payloadBytes)
    (small : byte < 256) :
    byteAt (setByte payload i byte) j = if j = i then byte else byteAt payload j := by
  rcases small_byte hi with rfl | rfl | rfl | rfl <;>
    rcases small_byte hj with rfl | rfl | rfl | rfl <;>
    simp [byteAt, setByte] <;> omega

/-- The payload stays the bits of an `i32`. -/
theorem written_payload_is_an_i32 {payload i byte : Nat} (hi : i < payloadBytes)
    (small : byte < 256) (fits : payload < 4294967296) : setByte payload i byte < 4294967296 := by
  rcases small_byte hi with rfl | rfl | rfl | rfl <;> simp [byteAt, setByte] <;> omega

/-! ## Names -/

/-- What a source name denotes. `lessee` is the handle of a child that holds a
lease of the Buffer `owner` is bound to. -/
inductive Binding where
  | plain (value : SourceTaskFailures.Binding)
  | lessee (child : Nat) (custody : SourceTaskFailures.Worker) (ops : List ByteOp)
      (owner generation : Nat) (range : Range)
  deriving DecidableEq, Repr

structure State where
  names : List Nat
  env : Nat → Binding
  nextGeneration : Nat
  nextChild : Nat

def initial : State := ⟨[], fun _ => .plain .unbound, 1, 1⟩

def bind (env : Nat → Binding) (x : Nat) (value : Binding) : Nat → Binding :=
  fun y => if y = x then value else env y

def Binding.live : Binding → Bool
  | .plain value => value.live
  | .lessee .. => true

def State.settled (st : State) : Bool := st.names.all fun x => !(st.env x).live

def Binding.shareOf (generation : Nat) : Binding → Option Nat
  | .plain value => value.shareOf generation
  | .lessee .. => none

def Binding.lent : Binding → Option Nat
  | .plain value => value.lent
  | .lessee .. => none

/-- The lease a binding's child holds. -/
def Binding.leased : Binding → Option Lease
  | .plain _ => none
  | .lessee child _ _ _ generation range => some ⟨child, generation, range⟩

def State.shares (st : State) (generation : Nat) : List Nat :=
  st.names.filterMap fun x => (st.env x).shareOf generation

/-- The Buffers lent for reading, one entry per borrower. -/
def State.lent (st : State) : List Nat := st.names.filterMap fun x => (st.env x).lent

/-- The leases that are out. -/
def State.leases (st : State) : List Lease := st.names.filterMap fun x => (st.env x).leased

/-- No lease of the generation is out: its creator may read it. -/
def State.unleased (st : State) (generation : Nat) : Bool :=
  st.leases.all (·.buffer != generation)

/-- No lease and no loan is out: its creator may write, release or move it. -/
def State.whole (st : State) (generation : Nat) : Bool :=
  (st.shares generation).isEmpty && st.unleased generation

/-- As in `QCore.SourceTaskFailures`, and no lease is out of any Buffer. -/
def State.lendable (st : State) (generation share : Nat) : Bool :=
  st.lent.all (· == generation) && decide (0 < share) &&
    decide ((st.shares generation).length < 2) &&
    decide ((st.shares generation).sum + share ≤ 1024) && st.leases.isEmpty

/-- The ledger's rule for a new lease (`leasable_is_the_ledgers_rule`), and the
task checker's: no read loan is out of any Buffer. -/
def State.leasable (st : State) (generation : Nat) (range : Range) : Bool :=
  st.lent.isEmpty &&
    TaskLeaseDiscipline.leasable
      ((st.leases.filter (·.buffer == generation)).map (·.range)) range

def State.operand (st : State) : Operand → Option Nat
  | .lit value => if value < literalLimit then some value else none
  | .var x =>
      match st.env x with
      | .plain (.int value) => some value
      | _ => none

/-! ## Events -/

/-- The observation constructor the encoder maps to this event. -/
def observe : FEvent → Observed
  | .allocated task buffer payload => .bufferAllocated task buffer payload
  | .allocationFailed task => .bufferAllocationFailed task
  | .spawned child worker => .spawn child worker
  | .creationFailed worker => .createFailed worker
  | .read task buffer value => .bufferRead task buffer value
  | .written task buffer value => .bufferWritten task buffer value
  | .dropped task buffer => .bufferDropped task buffer
  | .loaned borrower buffer => .bufferLoaned borrower buffer
  | .returned borrower buffer => .bufferReturned borrower buffer
  | .completed task outcome => .result task (.encodable outcome)
  | .joined child => .join child

/-- One byte access through a lease that starts at `low`. -/
def ByteOp.event (child generation low payload : Nat) : ByteOp → Observed
  | .read index => .bufferByteRead child generation (low + index) (byteAt payload (low + index))
  | .write index value => .bufferByteWritten child generation (low + index) (value % 256)

def ByteOp.payload (low payload : Nat) : ByteOp → Nat
  | .read _ => payload
  | .write index value => setByte payload (low + index) (value % 256)

def opEvents (child generation low : Nat) : Nat → List ByteOp → List Observed
  | _, [] => []
  | payload, op :: rest =>
      op.event child generation low payload ::
        opEvents child generation low (op.payload low payload) rest

/-- The payload the accesses leave. -/
def opPayload (low : Nat) : Nat → List ByteOp → Nat
  | payload, [] => payload
  | payload, op :: rest => opPayload low (op.payload low payload) rest

/-- A lease holder's reply. `byte` is the lease's first byte. -/
def replyEvents (finish : Finish) (child generation low byte : Nat) : List Observed :=
  match finish with
  | .yield =>
      [.bufferByteRead child generation low byte, .result child (.encodable (.i32 byte))]
  | .raise => [.result child (.encodable (.error tagWorkerErrorFailed))]
  | _ => [.result child (.encodable .unit)]

/-- Everything the join of a lease holder reports. -/
def leaseJoinEvents (custody : SourceTaskFailures.Worker) (ops : List ByteOp) (refused : Bool)
    (child generation low payload : Nat) : List Observed :=
  opEvents child generation low payload ops ++
    ((SourceTaskFailures.attemptEvents custody refused child).map observe ++
      (replyEvents (custody.finish refused) child generation low
        (byteAt (opPayload low payload ops) low) ++
        [.join child, .bufferLeaseReturned child generation]))

/-! ## State changes -/

def State.fresh (st : State) (x : Nat) : Bool := decide (st.env x = .plain .unbound)

def State.note (st : State) (y : Nat) (value : SourceTaskFailures.Binding) : State :=
  ⟨y :: st.names, bind st.env y (.plain value), st.nextGeneration, st.nextChild⟩

def State.move (st : State) (x y : Nat) (value : SourceTaskFailures.Binding) : State :=
  ⟨y :: st.names, bind (bind st.env x (.plain .spent)) y (.plain value), st.nextGeneration,
    st.nextChild⟩

def State.spend (st : State) (x : Nat) : State :=
  ⟨st.names, bind st.env x (.plain .spent), st.nextGeneration, st.nextChild⟩

def State.allocate (st : State) (x value : Nat) : State :=
  ⟨x :: st.names, bind st.env x (.plain (.buffer st.nextGeneration value)),
    st.nextGeneration + 1, st.nextChild⟩

def State.create (st : State) (h x : Nat) (worker : SourceTaskFailures.Worker)
    (generation value : Nat) : State :=
  ⟨h :: st.names,
    bind (bind st.env x (.plain .spent)) h (.plain (.handle st.nextChild worker generation value 0)),
    st.nextGeneration, st.nextChild + 1⟩

/-- Create a child without giving up a name. -/
def State.lend (st : State) (h : Nat) (handle : Binding) : State :=
  ⟨h :: st.names, bind st.env h handle, st.nextGeneration, st.nextChild + 1⟩

def State.put (st : State) (y x generation value : Nat) : State :=
  ⟨y :: st.names, bind (bind st.env x (.plain (.buffer generation value))) y (.plain .unit),
    st.nextGeneration, st.nextChild⟩

def endValue (st : State) : Ret → Option FOutcome
  | .lit value => if value < literalLimit then some (.i32 value) else none
  | .var x =>
      match st.env x with
      | .plain (.int value) => some (.i32 value)
      | _ => none
  | .raise e =>
      match st.env e with
      | .plain (.fault tag) => some (.error tag)
      | _ => none

/-- A joined child: what it was, what its result is made of, what the join reports
when its own allocation is refused or not, and the state without its handle. -/
structure Closed where
  child : Nat
  custody : SourceTaskFailures.Worker
  generation : Nat
  value : Nat
  events : Bool → List Observed
  left : State

/-- Join the child `h` stands for. A lease holder has run by then, so its creator
finds the bytes it wrote in the Buffer. -/
def State.close (st : State) (h : Nat) : Option Closed :=
  match st.env h with
  | .plain (.handle child custody generation value _) =>
      some ⟨child, custody, generation, value,
        fun refused =>
          (SourceTaskFailures.joinEvents custody refused child generation value).map observe,
        st.spend h⟩
  | .lessee child custody ops owner generation range =>
      match st.env owner with
      | .plain (.buffer _ payload) =>
          let payload' := opPayload range.low payload ops
          some ⟨child, custody, generation, byteAt payload' range.low,
            fun refused => leaseJoinEvents custody ops refused child generation range.low payload,
            (State.mk st.names (bind st.env owner (.plain (.buffer generation payload')))
              st.nextGeneration st.nextChild).spend h⟩
      | _ => none
  | _ => none

/-! ## Acceptance: every arm, no script -/

def accepts (workers : List Worker) (st : State) : Code → Bool
  | .ret result => st.settled && (endValue st result).isSome
  | .read y x rest =>
      match st.env x with
      | .plain (.buffer generation value) =>
          st.fresh y && st.unleased generation && accepts workers (st.note y (.int value)) rest
      | _ => false
  | .readByte y x index rest =>
      match st.env x with
      | .plain (.buffer generation value) =>
          st.fresh y && st.unleased generation && decide (index < payloadBytes) &&
            accepts workers (st.note y (.int (byteAt value index))) rest
      | _ => false
  | .write y x value rest =>
      match st.env x, st.operand value with
      | .plain (.buffer generation _), some written =>
          st.fresh y && st.whole generation &&
            accepts workers (st.put y x generation written) rest
      | _, _ => false
  | .drop x rest =>
      match st.env x with
      | .plain (.buffer generation _) => st.whole generation && accepts workers (st.spend x) rest
      | _ => false
  | .take y e rest =>
      match st.env e with
      | .plain (.held _ generation value) =>
          st.fresh y && accepts workers (st.move e y (.buffer generation value)) rest
      | _ => false
  | .alloc x value e failed rest =>
      st.fresh x && st.fresh e && decide (value < literalLimit) &&
        decide (st.nextGeneration < identityLimit) &&
        accepts workers (st.note e (.fault tagAllocError)) failed &&
        accepts workers (st.allocate x value) rest
  | .spawn h worker x e failed rest =>
      match workers[worker]?, st.env x with
      | some (.plain code), .plain (.buffer generation value) =>
          st.fresh h && st.fresh e && !code.borrows && st.whole generation &&
            accepts workers (st.note e (.fault tagSpawnError)) failed &&
            accepts workers (st.create h x code generation value) rest
      | _, _ => false
  | .share h worker x share e failed rest =>
      match workers[worker]?, st.env x with
      | some (.plain code), .plain (.buffer generation value) =>
          st.fresh h && st.fresh e && code.borrows && st.lendable generation share &&
            accepts workers (st.note e (.fault tagSpawnError)) failed &&
            accepts workers
              (st.lend h (.plain (.handle st.nextChild code generation value share))) rest
      | _, _ => false
  | .lease h worker x low high e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .plain (.buffer generation _) =>
          st.fresh h && st.fresh e && code.leases && st.leasable generation ⟨low, high⟩ &&
            fits code.ops (high - low) &&
            accepts workers (st.note e (.fault tagSpawnError)) failed &&
            accepts workers
              (st.lend h (.lessee st.nextChild code.custody code.ops x generation ⟨low, high⟩)) rest
      | _, _ => false
  | .join y h rest =>
      match st.close h with
      | some c =>
          st.fresh y && !c.custody.has .surrender &&
            (!c.custody.has .raise ||
              (c.left.note y (c.custody.raised c.generation c.value)).settled) &&
            accepts workers (c.left.note y (c.custody.returned c.generation c.value)) rest
      | _ => false
  | .collect y h e failed rest =>
      match st.close h with
      | some c =>
          st.fresh y && st.fresh e && c.custody.mayReturn && c.custody.mayRaise &&
            accepts workers (c.left.note e (c.custody.raised c.generation c.value)) failed &&
            accepts workers (c.left.note y (c.custody.returned c.generation c.value)) rest
      | _ => false

/-! ## One run under a script -/

abbrev Ran := Option (List Observed × Script)

def emit (events : List Observed) : Ran → Ran :=
  Option.map fun (more, script) => (events ++ more, script)

/-- The events of one run, and the decisions it left. `none` is a program that
this run cannot follow; `accepted_program_runs` says no accepted program is. -/
def run (workers : List Worker) (st : State) (script : Script) : Code → Ran
  | .ret result =>
      if st.settled then
        (endValue st result).map fun o => ([.result 0 (.encodable o)], script)
      else none
  | .read y x rest =>
      match st.env x with
      | .plain (.buffer generation value) =>
          if st.fresh y && st.unleased generation then
            emit [.bufferRead 0 generation value]
              (run workers (st.note y (.int value)) script rest)
          else none
      | _ => none
  | .readByte y x index rest =>
      match st.env x with
      | .plain (.buffer generation value) =>
          if st.fresh y && st.unleased generation then
            emit [.bufferByteRead 0 generation index (byteAt value index)]
              (run workers (st.note y (.int (byteAt value index))) script rest)
          else none
      | _ => none
  | .write y x value rest =>
      match st.env x, st.operand value with
      | .plain (.buffer generation _), some written =>
          if st.fresh y && st.whole generation then
            emit [.bufferWritten 0 generation written]
              (run workers (st.put y x generation written) script rest)
          else none
      | _, _ => none
  | .drop x rest =>
      match st.env x with
      | .plain (.buffer generation _) =>
          if st.whole generation then
            emit [.bufferDropped 0 generation] (run workers (st.spend x) script rest)
          else none
      | _ => none
  | .take y e rest =>
      match st.env e with
      | .plain (.held _ generation value) =>
          if st.fresh y then run workers (st.move e y (.buffer generation value)) script rest
          else none
      | _ => none
  | .alloc x value e failed rest =>
      if (next script.allocations).1 then
        if st.fresh x && decide (st.nextGeneration < identityLimit) then
          emit [.bufferAllocated 0 st.nextGeneration value]
            (run workers (st.allocate x value)
              { script with allocations := (next script.allocations).2 } rest)
        else none
      else if st.fresh e then
        emit [.bufferAllocationFailed 0]
          (run workers (st.note e (.fault tagAllocError))
            { script with allocations := (next script.allocations).2 } failed)
      else none
  | .spawn h worker x e failed rest =>
      match workers[worker]?, st.env x with
      | some (.plain code), .plain (.buffer generation value) =>
          if (next script.creations).1 then
            if st.fresh h && !code.borrows && st.whole generation then
              emit [.spawn st.nextChild worker]
                (run workers (st.create h x code generation value)
                  { script with creations := (next script.creations).2 } rest)
            else none
          else if st.fresh e then
            emit [.createFailed worker]
              (run workers (st.note e (.fault tagSpawnError))
                { script with creations := (next script.creations).2 } failed)
          else none
      | _, _ => none
  | .share h worker x share e failed rest =>
      match workers[worker]?, st.env x with
      | some (.plain code), .plain (.buffer generation value) =>
          if (next script.creations).1 then
            if st.fresh h && code.borrows && st.lendable generation share then
              emit [.spawn st.nextChild worker, .bufferLoaned st.nextChild generation]
                (run workers
                  (st.lend h (.plain (.handle st.nextChild code generation value share)))
                  { script with creations := (next script.creations).2 } rest)
            else none
          else if st.fresh e then
            emit [.createFailed worker]
              (run workers (st.note e (.fault tagSpawnError))
                { script with creations := (next script.creations).2 } failed)
          else none
      | _, _ => none
  | .lease h worker x low high e failed rest =>
      match workers[worker]?, st.env x with
      | some code, .plain (.buffer generation _) =>
          if (next script.creations).1 then
            if st.fresh h && code.leases && st.leasable generation ⟨low, high⟩ &&
                fits code.ops (high - low) then
              emit [.spawn st.nextChild worker, .bufferLeased st.nextChild generation low high]
                (run workers
                  (st.lend h
                    (.lessee st.nextChild code.custody code.ops x generation ⟨low, high⟩))
                  { script with creations := (next script.creations).2 } rest)
            else none
          else if st.fresh e then
            emit [.createFailed worker]
              (run workers (st.note e (.fault tagSpawnError))
                { script with creations := (next script.creations).2 } failed)
          else none
      | _, _ => none
  | .join y h rest =>
      match st.close h with
      | some c =>
          let refused := script.refuses c.custody c.child
          let result := (c.custody.finish refused).result c.generation c.value
          if st.fresh y then
            if (c.custody.finish refused).fails then
              match result with
              | .fault tag =>
                  if (c.left.note y result).settled then
                    some (c.events refused ++ [.result 0 (.encodable (.error tag))],
                      script.after c.custody c.child)
                  else none
              | _ => none
            else
              emit (c.events refused)
                (run workers (c.left.note y result) (script.after c.custody c.child) rest)
          else none
      | _ => none
  | .collect y h e failed rest =>
      match st.close h with
      | some c =>
          let refused := script.refuses c.custody c.child
          let result := (c.custody.finish refused).result c.generation c.value
          if (c.custody.finish refused).fails then
            if st.fresh e then
              emit (c.events refused)
                (run workers (c.left.note e result) (script.after c.custody c.child) failed)
            else none
          else if st.fresh y then
            emit (c.events refused)
              (run workers (c.left.note y result) (script.after c.custody c.child) rest)
          else none
      | _ => none

/-! ## The lowering -/

inductive Decision where
  /-- The program is not accepted, whatever the script says. -/
  | refused
  /-- The program is accepted; the script has decisions the run never asks for. -/
  | unused
  | observation (events : List Observed)
  deriving DecidableEq, Repr

structure Case where
  workers : List Worker
  body : Code
  script : Script
  deriving DecidableEq, Repr

def Program.accepted (program : Program) : Bool :=
  program.workers.all Worker.wellFormed && accepts program.workers initial program.body

/-- The acceptance decision, then the observation of the run the script selects. -/
def lower (program : Program) (script : Script) : Decision :=
  if program.accepted then
    match run program.workers initial script program.body with
    | none => .refused
    | some (events, left) => if left.used then .observation events else .unused
  else .refused

/-- What the shared vectors compare: the decision, and for an observation the
position at which `referenceTrace` refuses it, if it does. -/
inductive Verdict where
  | refused
  | unused
  | encoded (events : List Observed)
  | stopped (events : List Observed) (index : Nat)
  deriving DecidableEq, Repr

/-- `lower` and the crossing over one vector row. -/
def lowerCase (row : Case) : Verdict :=
  match lower ⟨row.workers, row.body⟩ row.script with
  | .refused => .refused
  | .unused => .unused
  | .observation events =>
      match referenceTrace events with
      | .ok _ => .encoded events
      | .error refusal => .stopped events refusal.index

/-! ## The invariant: the leases out are those the handles stand for -/

/-- The generation a binding accounts for. -/
def Binding.owes : Binding → Option Nat
  | .plain (.buffer generation _) => some generation
  | .plain (.handle _ worker generation _ _) => if worker.borrows then none else some generation
  | .plain (.held _ generation _) => some generation
  | _ => none

/-- The child a binding is the handle of. -/
def Binding.child : Binding → Option Nat
  | .plain (.handle child _ _ _ _) => some child
  | .lessee child _ _ _ _ _ => some child
  | _ => none

structure Inv (st : State) (w : Watch) : Prop where
  out : w.leases = st.leases
  named : ∀ x, st.env x ≠ .plain .unbound ↔ x ∈ st.names
  childNew : ∀ x c, (st.env x).child = some c → c ≠ 0 ∧ c < st.nextChild ∧ c ∉ w.joined
  joinedOld : ∀ c ∈ w.joined, c < st.nextChild
  childPositive : st.nextChild ≠ 0
  childOnce : ∀ x y c, (st.env x).child = some c → (st.env y).child = some c → x = y
  owedBelow : ∀ x b, (st.env x).owes = some b → b < st.nextGeneration
  owedOnce : ∀ x y b, (st.env x).owes = some b → (st.env y).owes = some b → x = y
  limit : st.nextGeneration ≤ identityLimit
  /-- The creator still holds a leased Buffer, and the footprint fits. -/
  lessor : ∀ x c code ops o g r, st.env x = .lessee c code ops o g r →
    (∃ v, st.env o = .plain (.buffer g v)) ∧ fits ops (r.high - r.low) = true ∧ r.low < r.high ∧
      code.borrows = true
  unmixed : ∀ x y, (st.env x).lent ≠ none → (st.env y).leased = none

theorem initial_invariant : Inv initial start := by
  constructor <;> simp [initial, start, State.leases, Binding.child, Binding.owes, Binding.lent,
    Binding.leased, identityLimit]

private theorem mem_leases {st : State} {l : Lease} :
    l ∈ st.leases ↔ ∃ x ∈ st.names, (st.env x).leased = some l := by
  simp [State.leases, List.mem_filterMap]

private theorem leased_is_lessee {b : Binding} {l : Lease} (h : b.leased = some l) :
    ∃ c code ops o g r, b = .lessee c code ops o g r ∧ l = ⟨c, g, r⟩ := by
  cases b <;> simp [Binding.leased] at h
  exact ⟨_, _, _, _, _, _, rfl, h.symm⟩

/-- The creator holds every leased Buffer itself. -/
private theorem leased_buffer {st : State} {w : Watch} (inv : Inv st w) {l : Lease}
    (h : l ∈ w.leases) : ∃ o v, st.env o = .plain (.buffer l.buffer v) := by
  rw [inv.out, mem_leases] at h
  obtain ⟨x, _, h⟩ := h
  obtain ⟨c, code, ops, o, g, r, eq, rfl⟩ := leased_is_lessee h
  exact ⟨o, (inv.lessor _ _ _ _ _ _ _ eq).1⟩

private theorem free_iff {w : Watch} {b : Nat} :
    w.free b = true ↔ ∀ l ∈ w.leases, l.buffer ≠ b := by
  simp [Watch.free]

private theorem free_of_unleased {st : State} {w : Watch} (inv : Inv st w) {b : Nat}
    (h : st.unleased b = true) : w.free b = true := by
  simpa [Watch.free, inv.out, State.unleased] using h

private theorem free_above {st : State} {w : Watch} (inv : Inv st w) {b : Nat}
    (h : st.nextGeneration ≤ b) : w.free b = true := by
  rw [free_iff]
  intro l hl eq
  obtain ⟨o, v, held⟩ := leased_buffer inv hl
  have := inv.owedBelow o l.buffer (by simp [held, Binding.owes])
  omega

private theorem free_scratch {st : State} {w : Watch} (inv : Inv st w) {c : Nat} (nz : c ≠ 0) :
    w.free (scratch c) = true := by
  refine free_above inv ?_
  have := inv.limit
  simp only [identityLimit, scratch] at *
  omega

/-- The Buffer an ordinary child was given or lent is not leased. -/
private theorem free_for_child {st : State} {w : Watch} (inv : Inv st w) {x c g v s : Nat}
    {code : SourceTaskFailures.Worker} (held : st.env x = .plain (.handle c code g v s)) :
    w.free g = true := by
  rw [free_iff]
  intro l hl eq
  obtain ⟨o, v', owner⟩ := leased_buffer inv hl
  cases borrows : code.borrows with
  | false =>
    have := inv.owedOnce x o g (by simp [held, Binding.owes, borrows])
      (by simp [owner, Binding.owes, eq])
    subst this
    rw [held] at owner
    cases owner
  | true =>
    rw [inv.out, mem_leases] at hl
    obtain ⟨y, _, hl⟩ := hl
    have := inv.unmixed x y (by simp [held, Binding.lent, SourceTaskFailures.Binding.lent, borrows])
    rw [hl] at this
    cases this

/-! ## Events that change nothing the watch keeps -/

private theorem calm {w : Watch} {es : List Observed}
    (h : ∀ e ∈ es, w.admits e = true ∧ w.next e = w) :
    w.admitsAll es = true ∧ w.after es = w := by
  induction es with
  | nil => exact ⟨rfl, rfl⟩
  | cons e rest ih =>
    have here := h e List.mem_cons_self
    have later := ih fun e he => h e (List.mem_cons_of_mem _ he)
    refine ⟨by simp [Watch.admitsAll, here.1, here.2, later.1], ?_⟩
    show (w.next e).after rest = w
    rw [here.2, later.2]

private theorem attempt_calm {w : Watch} {code : SourceTaskFailures.Worker} {refused : Bool}
    {c : Nat} (free : w.free (scratch c) = true) :
    ∀ e ∈ (SourceTaskFailures.attemptEvents code refused c).map observe,
      w.admits e = true ∧ w.next e = w := by
  intro e h
  unfold SourceTaskFailures.attemptEvents at h
  split at h
  · cases h
  · cases refused <;> simp [observe] at h
    · rcases h with rfl | rfl <;> exact ⟨free, rfl⟩
    · subst h
      exact ⟨rfl, rfl⟩

private theorem ops_calm {w : Watch} {c g low extent : Nat}
    (holds : ∀ i, i < extent → w.holds c g (low + i) = true) :
    ∀ {ops : List ByteOp} {payload : Nat}, fits ops extent = true →
      ∀ e ∈ opEvents c g low payload ops, w.admits e = true ∧ w.next e = w := by
  intro ops
  induction ops with
  | nil => intro _ _ e h; cases h
  | cons op rest ih =>
    intro payload fit e h
    simp only [fits, List.all_cons, Bool.and_eq_true, decide_eq_true_eq] at fit
    rcases List.mem_cons.mp h with rfl | h
    · have here := holds _ fit.1
      cases op <;> simp only [ByteOp.index] at here <;>
        simp [ByteOp.event, Watch.admits, Watch.next, here]
    · exact ih fit.2 e h

private theorem admits_then {w : Watch} {a b : List Observed} (h : w.admitsAll a = true)
    (h' : (w.after a).admitsAll b = true) : w.admitsAll (a ++ b) = true := by
  rw [admitsAll_append, h, h']
  rfl

/-- What an ordinary child reports is admitted; the join is all the watch keeps. -/
private theorem child_events {w : Watch} {code : SourceTaskFailures.Worker} {refused : Bool}
    {c g v : Nat} (nz : c ≠ 0) (free : w.free g = true) (own : w.free (scratch c) = true) :
    w.admitsAll ((SourceTaskFailures.joinEvents code refused c g v).map observe) = true ∧
      w.after ((SourceTaskFailures.joinEvents code refused c g v).map observe) =
        ⟨w.leases, c :: w.joined⟩ := by
  have work := calm (w := w)
    (es := (SourceTaskFailures.workerEvents code refused c g v).map observe) (by
      intro e h
      simp only [SourceTaskFailures.workerEvents, List.map_append, List.mem_append] at h
      rcases h with h | h | h
      · simp only [List.map_replicate, List.mem_replicate] at h
        rw [h.2]
        exact ⟨free, rfl⟩
      · exact attempt_calm own e h
      · cases f : code.finish refused <;> cases b : code.borrows <;>
          simp [f, b, SourceTaskFailures.Finish.events, SourceTaskFailures.releases, observe] at h <;>
          grind [Watch.admits, Watch.next])
  have tail : ∀ w' : Watch, w'.admitsAll
        ((SourceTaskFailures.repayments code c g).map observe) = true ∧
      w'.after ((SourceTaskFailures.repayments code c g).map observe) = w' := by
    intro w'
    cases b : code.borrows <;>
      simp [SourceTaskFailures.repayments, b, observe, Watch.admitsAll, Watch.admits, Watch.after,
        Watch.next]
  simp only [SourceTaskFailures.joinEvents, List.map_append, List.map_cons, List.map_nil, observe,
    admitsAll_append, after_append, work, tail]
  simp [Watch.admitsAll, Watch.admits, Watch.after, Watch.next]

/-- What a lease holder reports is admitted, and its lease is back at the end. -/
private theorem lessee_events {w : Watch} {code : SourceTaskFailures.Worker} {refused : Bool}
    {c g payload : Nat} {ops : List ByteOp} {r : Range} (nz : c ≠ 0)
    (out : (⟨c, g, r⟩ : Lease) ∈ w.leases) (own : w.free (scratch c) = true)
    (fit : fits ops (r.high - r.low) = true) (some_ : r.low < r.high) :
    w.admitsAll (leaseJoinEvents code ops refused c g r.low payload) = true ∧
      w.after (leaseJoinEvents code ops refused c g r.low payload) =
        ⟨w.leases.filter fun l => !(l.holder == c && l.buffer == g), c :: w.joined⟩ := by
  have holds : ∀ i, i < r.high - r.low → w.holds c g (r.low + i) = true := by
    intro i lt
    simp only [Watch.holds, List.any_eq_true]
    refine ⟨_, out, ?_⟩
    simp only [beq_self_eq_true, Bool.true_and, Range.has, Bool.and_eq_true, decide_eq_true_eq]
    omega
  have ops_ := calm (ops_calm (payload := payload) holds fit)
  have tries := calm (attempt_calm (code := code) (refused := refused) own)
  have first := holds 0 (by omega)
  have reply : ∀ byte, w.admitsAll (replyEvents (code.finish refused) c g r.low byte) = true ∧
      w.after (replyEvents (code.finish refused) c g r.low byte) = w := by
    intro byte
    refine calm ?_
    intro e h
    simp only [Nat.add_zero] at first
    unfold replyEvents at h
    split at h <;> simp at h <;> grind [Watch.admits, Watch.next]
  simp only [leaseJoinEvents, admitsAll_append, after_append, ops_, tries, reply, Bool.true_and]
  refine ⟨?_, rfl⟩
  simp only [Watch.admitsAll, Watch.admits, Watch.next, Bool.and_true, Bool.true_and,
    Bool.and_eq_true, List.any_eq_true]
  exact ⟨by simp, _, out, by simp⟩

/-! ## Each state change keeps the invariant -/

private theorem leases_of {names : List Nat} {env env' : Nat → Binding} {g g' n n' : Nat}
    (h : ∀ x ∈ names, (env' x).leased = (env x).leased) :
    (State.mk names env' g' n').leases = (State.mk names env g n).leases := by
  simp only [State.leases]
  induction names with
  | nil => rfl
  | cons x rest ih =>
    rw [List.filterMap_cons, List.filterMap_cons, h x List.mem_cons_self,
      ih fun y hy => h y (List.mem_cons_of_mem _ hy)]

private theorem lent_is_handle {b : Binding} (h : b.child = none) :
    b.lent = none ∧ b.leased = none := by
  cases b with
  | plain value =>
    cases value <;>
      simp_all [Binding.lent, Binding.child, Binding.leased, SourceTaskFailures.Binding.lent]
  | lessee => simp [Binding.child] at h

/-- Rebinding names that are no handles, before and after. -/
private theorem rebind {st : State} {w : Watch} (inv : Inv st w) {names' : List Nat}
    {env' : Nat → Binding} {g' : Nat}
    (names : (names' = st.names ∧ ∀ x, env' x = .plain .unbound ↔ st.env x = .plain .unbound) ∨
      ∃ y, st.env y = .plain .unbound ∧ names' = y :: st.names ∧
        ∀ x, env' x = .plain .unbound ↔ st.env x = .plain .unbound ∧ x ≠ y)
    (handles : ∀ x, env' x = st.env x ∨ ((env' x).child = none ∧ (st.env x).child = none))
    (owners : ∀ o b v, st.env o = .plain (.buffer b v) → w.free b = false →
      ∃ v', env' o = .plain (.buffer b v'))
    (below : ∀ x b, (env' x).owes = some b → b < g')
    (once : ∀ x y b, (env' x).owes = some b → (env' y).owes = some b → x = y)
    (limit : g' ≤ identityLimit) : Inv ⟨names', env', g', st.nextChild⟩ w := by
  have child : ∀ x, (env' x).child = (st.env x).child := by
    intro x
    rcases handles x with eq | ⟨a, b⟩
    · rw [eq]
    · rw [a, b]
  have lent : ∀ x, (env' x).lent = (st.env x).lent ∧ (env' x).leased = (st.env x).leased := by
    intro x
    rcases handles x with eq | ⟨a, b⟩
    · simp [eq]
    · simp [lent_is_handle a, lent_is_handle b]
  have named := inv.named
  refine ⟨?_, ?_, ?_, inv.joinedOld, inv.childPositive, ?_, below, once, limit, ?_, ?_⟩
  · refine inv.out.trans ?_
    rcases names with ⟨rfl, _⟩ | ⟨y, unbound, rfl, _⟩
    · exact (leases_of fun x _ => (lent x).2).symm
    · have := leases_of (names := st.names) (g := st.nextGeneration) (n := st.nextChild) (g' := g')
        (n' := st.nextChild) fun x _ => (lent x).2
      simp only [State.leases] at this ⊢
      rw [List.filterMap_cons, (lent y).2, unbound, this]
      rfl
  · intro x
    rcases names with ⟨rfl, same⟩ | ⟨y, unbound, rfl, same⟩
    · exact (not_congr (same x)).trans (named x)
    · have := named x
      simp only [ne_eq, same, List.mem_cons]
      grind
  · intro x c h
    exact inv.childNew x c ((child x).symm.trans h)
  · intro x y c hx hy
    exact inv.childOnce x y c ((child x).symm.trans hx) ((child y).symm.trans hy)
  · intro x c code ops o g r (h : env' x = _)
    have old : st.env x = .lessee c code ops o g r := by
      rcases handles x with eq | ⟨none_, _⟩
      · exact eq ▸ h
      · rw [h] at none_
        cases none_
    obtain ⟨⟨v, held⟩, rest⟩ := inv.lessor x c code ops o g r old
    refine ⟨owners o g v held ?_, rest⟩
    have mem : (⟨c, g, r⟩ : Lease) ∈ w.leases := by
      rw [inv.out, mem_leases]
      exact ⟨x, (inv.named x).mp (by simp [old]), by simp [old, Binding.leased]⟩
    cases free : w.free g with
    | false => rfl
    | true => exact absurd rfl (free_iff.mp free _ mem)
  · intro x y hx
    exact (lent y).2.trans (inv.unmixed x y (by rw [← (lent x).1]; exact hx))

private theorem fresh_unbound {st : State} {x : Nat} (h : st.fresh x = true) :
    st.env x = .plain .unbound := by
  simpa [State.fresh] using h

/-- Bind a fresh name to a value that is no handle; a generation it accounts for
is accounted for by no other name. -/
private theorem note_step {st : State} {w : Watch} (inv : Inv st w) {y : Nat}
    {value : SourceTaskFailures.Binding} (fresh : st.fresh y = true) (bound : value ≠ .unbound)
    (child : (Binding.plain value).child = none)
    (owes : ∀ b, (Binding.plain value).owes = some b →
      b < st.nextGeneration ∧ ∀ x, (st.env x).owes ≠ some b) :
    Inv (st.note y value) w := by
  have unbound := fresh_unbound fresh
  have below := inv.owedBelow
  have once := inv.owedOnce
  refine rebind inv (.inr ⟨y, unbound, rfl, ?_⟩) ?_ ?_ ?_ ?_ inv.limit <;> grind [bind, Binding.child]

private theorem quiet_step {st : State} {w : Watch} (inv : Inv st w) {y : Nat}
    {value : SourceTaskFailures.Binding} (fresh : st.fresh y = true)
    (quiet : (∃ v, value = .int v) ∨ ∃ tag, value = .fault tag) : Inv (st.note y value) w := by
  refine note_step inv fresh ?_ ?_ ?_ <;>
    rcases quiet with ⟨v, rfl⟩ | ⟨tag, rfl⟩ <;> simp [Binding.child, Binding.owes]

private theorem spend_step {st : State} {w : Watch} (inv : Inv st w) {x b v : Nat}
    (held : st.env x = .plain (.buffer b v)) (free : w.free b = true) :
    Inv (st.spend x) w := by
  have below := inv.owedBelow
  have once := inv.owedOnce
  refine rebind inv (.inl ⟨rfl, ?_⟩) ?_ ?_ ?_ ?_ inv.limit <;>
    grind [bind, Binding.child, Binding.owes]

private theorem take_step {st : State} {w : Watch} (inv : Inv st w) {x y tag b v : Nat}
    (held : st.env x = .plain (.held tag b v)) (fresh : st.fresh y = true) :
    Inv (st.move x y (.buffer b v)) w := by
  have unbound := fresh_unbound fresh
  have below := inv.owedBelow
  have once := inv.owedOnce
  refine rebind inv (.inr ⟨y, unbound, rfl, ?_⟩) ?_ ?_ ?_ ?_ inv.limit <;>
    grind [bind, Binding.child, Binding.owes]

private theorem put_step {st : State} {w : Watch} (inv : Inv st w) {x y b v v' : Nat}
    (held : st.env x = .plain (.buffer b v)) (fresh : st.fresh y = true) :
    Inv (st.put y x b v') w := by
  have unbound := fresh_unbound fresh
  have below := inv.owedBelow
  have once := inv.owedOnce
  refine rebind inv (.inr ⟨y, unbound, rfl, ?_⟩) ?_ ?_ ?_ ?_ inv.limit <;>
    grind [bind, Binding.child, Binding.owes]

private theorem allocate_step {st : State} {w : Watch} (inv : Inv st w) {x v : Nat}
    (fresh : st.fresh x = true) (room : st.nextGeneration < identityLimit) :
    Inv (st.allocate x v) w := by
  have unbound := fresh_unbound fresh
  have below := inv.owedBelow
  have once := inv.owedOnce
  refine rebind inv (.inr ⟨x, unbound, rfl, ?_⟩) ?_ ?_ ?_ ?_ (by omega) <;>
    grind [bind, Binding.child, Binding.owes]

/-- A new handle `h`, whether or not its creator keeps the Buffer. `env'` is the
state's bindings, the given Buffer already gone. -/
private theorem handle_step {st : State} {w : Watch} (inv : Inv st w) {h : Nat}
    {env' : Nat → Binding} {handle : Binding}
    (fresh : st.env h = .plain .unbound)
    (inv' : Inv ⟨st.names, env', st.nextGeneration, st.nextChild⟩ w)
    (kept : env' h = .plain .unbound) (child : handle.child = some st.nextChild)
    (owes : ∀ b, handle.owes = some b → b < st.nextGeneration ∧ ∀ x, (env' x).owes ≠ some b)
    (lessor : ∀ c code ops o g r, handle = .lessee c code ops o g r → o ≠ h ∧
      (∃ v, env' o = .plain (.buffer g v)) ∧ fits ops (r.high - r.low) = true ∧ r.low < r.high ∧
        code.borrows = true)
    (mixed : handle.lent ≠ none → w.leases = [])
    (alone : handle.leased ≠ none → handle.lent = none ∧ ∀ x ∈ st.names, (env' x).lent = none) :
    Inv ⟨h :: st.names, bind env' h handle, st.nextGeneration, st.nextChild + 1⟩
      ⟨handle.leased.toList ++ w.leases, w.joined⟩ := by
  have away : h ∉ st.names := fun mem => (inv.named h).mpr mem fresh
  have bound : handle ≠ .plain .unbound := by
    intro eq
    simp [eq, Binding.child] at child
  have named := inv'.named
  have childNew := inv'.childNew
  have childOnce := inv'.childOnce
  have below := inv'.owedBelow
  have once := inv'.owedOnce
  have unmixed := inv'.unmixed
  have old := inv'.lessor
  have joinedOld := inv.joinedOld
  have positive := inv.childPositive
  simp only at named childNew childOnce below once unmixed old
  have outside : ∀ x, (env' x).lent ≠ none → x ∈ st.names := by
    intro x hx
    refine (named x).mp fun eq => hx ?_
    rw [eq]
    rfl
  have none_out : w.leases = [] → ∀ x, (env' x).leased = none := by
    intro empty x
    cases l : (env' x).leased with
    | none => rfl
    | some held =>
      have mem : held ∈ w.leases := by
        rw [inv'.out, mem_leases]
        refine ⟨x, (named x).mp fun eq => ?_, l⟩
        rw [eq] at l
        cases l
      rw [empty] at mem
      cases mem
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, inv.limit, ?_, ?_⟩
  · have same := leases_of (names := st.names) (env := env') (env' := bind env' h handle)
      (g := st.nextGeneration) (n := st.nextChild) (g' := st.nextGeneration)
      (n' := st.nextChild + 1) (by intro x mem; grind [bind])
    have out := inv'.out
    simp only [State.leases] at same out ⊢
    rw [List.filterMap_cons, same, out]
    simp only [bind, ite_true]
    cases handle.leased <;> rfl
  · intro x
    grind [bind]
  · intro x c
    grind [bind]
  · intro c mem
    exact Nat.lt_succ_of_lt (joinedOld c mem)
  · simp
  · intro x y c
    grind [bind]
  · intro x b
    grind [bind]
  · intro x y b
    grind [bind]
  · intro x c code ops o g r (eq : bind env' h handle x = _)
    show (∃ v, bind env' h handle o = _) ∧ _
    grind [bind]
  · intro x y
    show (bind env' h handle x).lent ≠ none → (bind env' h handle y).leased = none
    grind [bind]

/-- The handle `h` goes, and with it the lease its child held. -/
private theorem close_handle {st : State} {w : Watch} (inv : Inv st w) {h c : Nat}
    {env' : Nat → Binding} {keep : Lease → Bool} (handle : (st.env h).child = some c)
    (spent : env' h = .plain .spent)
    (others : ∀ x, x ≠ h → env' x = st.env x ∨
      ∃ b v v', st.env x = .plain (.buffer b v) ∧ env' x = .plain (.buffer b v'))
    (kept : ∀ x, ((st.env x).leased).filter keep = (env' x).leased) :
    Inv ⟨st.names, env', st.nextGeneration, st.nextChild⟩
      ⟨w.leases.filter keep, c :: w.joined⟩ := by
  have named := inv.named
  have childNew := inv.childNew
  have childOnce := inv.childOnce
  have below := inv.owedBelow
  have once := inv.owedOnce
  have unmixed := inv.unmixed
  have lessor := inv.lessor
  have joinedOld := inv.joinedOld
  have child : ∀ x, (env' x).child = if x = h then none else (st.env x).child := by
    grind [Binding.child]
  have owes : ∀ x, x ≠ h → (env' x).owes = (st.env x).owes := by grind [Binding.owes]
  have owes' : (env' h).owes = none := by rw [spent]; rfl
  have lent : ∀ x, (env' x).lent ≠ none → (st.env x).lent ≠ none := by
    intro x
    by_cases eq : x = h
    · rw [eq, spent]
      exact fun no => absurd rfl no
    · rcases others x eq with same | ⟨b, v, v', _, same⟩
      · rw [same]
        exact id
      · rw [same]
        exact fun no => absurd rfl no
  have leased : ∀ x, (st.env x).leased = none → (env' x).leased = none := by
    intro x none_
    rw [← kept x, none_]
    rfl
  refine ⟨?_, ?_, ?_, ?_, inv.childPositive, ?_, ?_, ?_, inv.limit, ?_, ?_⟩
  · simp only [inv.out, State.leases, List.filter_filterMap]
    congr 1
    funext x
    exact kept x
  · intro x
    grind [Binding.child]
  · intro x k hx
    grind
  · intro k mem
    grind
  · intro x y k hx hy
    grind
  · intro x b hx
    grind
  · intro x y b hx hy
    grind
  · intro x k code ops o g r (eq : env' x = _)
    show (∃ v, env' o = _) ∧ _
    have : x ≠ h := by grind
    have old : st.env x = .lessee k code ops o g r := by grind
    have := lessor x k code ops o g r old
    grind [Binding.child]
  · intro x y hx
    exact leased y (unmixed x y (lent x hx))

private theorem borrower_finish {code : SourceTaskFailures.Worker} (borrows : code.borrows = true)
    (refused : Bool) : code.finish refused ≠ .keep ∧ code.finish refused ≠ .surrender := by
  cases code <;> simp [SourceTaskFailures.Worker.borrows] at borrows
  · rename_i reply
    cases reply <;> simp [SourceTaskFailures.Worker.finish, Reply.finish]
  · rename_i granted refused'
    cases refused <;> cases granted <;> cases refused' <;>
      simp [SourceTaskFailures.Worker.finish, Reply.finish]

/-- A join: what it reports is admitted, and binding the result keeps the
invariant. -/
private theorem close_step {st : State} {w : Watch} (inv : Inv st w) {h : Nat} {c : Closed}
    (closed : st.close h = some c) (refused : Bool) {y : Nat} (fresh : st.fresh y = true) :
    w.admitsAll (c.events refused) = true ∧
      Inv (c.left.note y ((c.custody.finish refused).result c.generation c.value))
        (w.after (c.events refused)) := by
  have unbound := fresh_unbound fresh
  have once := inv.owedOnce
  have below := inv.owedBelow
  have childOnce := inv.childOnce
  unfold State.close at closed
  split at closed
  · rename_i child custody g v s held
    cases closed
    obtain ⟨nz, _, _⟩ := inv.childNew h child (by simp [held, Binding.child])
    obtain ⟨ok, after⟩ := child_events (code := custody) (refused := refused) (v := v) nz
      (free_for_child inv held) (free_scratch inv nz)
    refine ⟨ok, ?_⟩
    simp only [after]
    have all : w.leases.filter (fun _ => true) = w.leases := List.filter_eq_self.mpr fun _ _ => rfl
    have left := close_handle inv (h := h) (c := child) (keep := fun _ => true)
      (env' := bind st.env h (.plain .spent)) (by simp [held, Binding.child]) (by simp [bind])
      (by grind [bind]) (by
        intro x
        by_cases eq : x = h
        · subst eq
          simp [held, bind, Binding.leased]
        · cases l : (st.env x).leased <;> simp [bind, eq, l, Option.filter])
    rw [all] at left
    have yh : y ≠ h := by grind
    refine note_step left (by simpa [State.fresh, State.spend, bind, yh] using unbound) ?_ ?_ ?_
    · cases custody.finish refused <;> simp [Finish.result]
    · cases custody.finish refused <;> rfl
    · intro b hb
      have fin := fun borrows => borrower_finish (code := custody) borrows refused
      have eq : b = g ∧ custody.borrows = false := by
        cases f : custody.finish refused <;> rw [f] at hb fin <;>
          simp [Finish.result, Binding.owes] at hb fin <;> exact ⟨hb.symm, fin⟩
      obtain ⟨rfl, owns⟩ := eq
      have mine : (st.env h).owes = some b := by simp [held, Binding.owes, owns]
      refine ⟨below h b mine, fun x hx => ?_⟩
      have : (bind st.env h (.plain .spent) x).owes = some b := hx
      grind [bind, Binding.owes]
  · rename_i child custody ops owner g range held
    obtain ⟨⟨payload', owned⟩, fit, some_, borrows⟩ := inv.lessor _ _ _ _ _ _ _ held
    rw [owned] at closed
    cases closed
    obtain ⟨nz, _, _⟩ := inv.childNew h child (by simp [held, Binding.child])
    have mem : (⟨child, g, range⟩ : Lease) ∈ w.leases := by
      rw [inv.out, mem_leases]
      exact ⟨h, (inv.named h).mp (by simp [held]), by simp [held, Binding.leased]⟩
    obtain ⟨ok, after⟩ := lessee_events (code := custody) (refused := refused)
      (payload := payload') nz mem (free_scratch inv nz) fit some_
    refine ⟨ok, ?_⟩
    simp only [after]
    have away : owner ≠ h := by grind
    have left := close_handle inv (h := h) (c := child)
      (keep := fun l => !(l.holder == child && l.buffer == g))
      (env' := bind (bind st.env owner (.plain (.buffer g (opPayload range.low payload' ops)))) h
        (.plain .spent)) (by simp [held, Binding.child]) (by simp [bind])
      (by grind [bind]) (by
        intro x
        by_cases eq : x = h
        · subst eq
          simp [held, bind, Binding.leased, Option.filter]
        · by_cases eq' : x = owner
          · subst eq'
            simp [owned, bind, eq, Binding.leased]
          · simp only [bind, eq, eq', ite_false]
            cases l : (st.env x).leased with
            | none => rfl
            | some found =>
              obtain ⟨c', _, _, _, _, _, there, rfl⟩ := leased_is_lessee l
              have : c' ≠ child := by
                intro same
                exact eq (childOnce x h child (by simp [there, Binding.child, same])
                  (by simp [held, Binding.child]))
              simp [Option.filter, this])
    have yh : y ≠ h := by grind
    have yo : y ≠ owner := by grind
    refine note_step left (by simpa [State.fresh, State.spend, bind, yh, yo] using unbound) ?_ ?_ ?_
    · cases custody.finish refused <;> simp [Finish.result]
    · cases custody.finish refused <;> rfl
    · intro b hb
      have fin := borrower_finish borrows refused
      cases f : custody.finish refused <;> rw [f] at hb fin <;>
        simp [Finish.result, Binding.owes] at hb fin
  · cases closed

/-! ## Every run -/

private theorem emit_some {events es : List Observed} {left : Script} {later : Ran}
    (h : emit events later = some (es, left)) :
    ∃ more, later = some (more, left) ∧ es = events ++ more := by
  cases later with
  | none => cases h
  | some pair =>
    obtain ⟨more, script⟩ := pair
    simp only [emit, Option.map_some, Option.some.injEq, Prod.mk.injEq] at h
    exact ⟨more, by rw [h.2], h.1.symm⟩

/-- What is left to show of a run from a state the watch agrees with. -/
def Kept (w : Watch) (es : List Observed) : Prop :=
  w.admitsAll es = true ∧ (w.after es).leases = []

private theorem kept_append {w : Watch} {a b : List Observed} (h : w.admitsAll a = true)
    (later : Kept (w.after a) b) : Kept w (a ++ b) :=
  ⟨admits_then h later.1, by rw [after_append]; exact later.2⟩

private theorem kept_cons {w : Watch} {e : Observed} {b : List Observed} (h : w.admits e = true)
    (later : Kept (w.next e) b) : Kept w ([e] ++ b) :=
  kept_append (by simp [Watch.admitsAll, h]) later

private theorem settled_leases {st : State} {w : Watch} (inv : Inv st w)
    (settled : st.settled = true) : w.leases = [] := by
  rw [inv.out, List.eq_nil_iff_forall_not_mem]
  intro l h
  obtain ⟨x, mem, h⟩ := mem_leases.mp h
  obtain ⟨_, _, _, _, _, _, eq, _⟩ := leased_is_lessee h
  have := List.all_eq_true.mp settled x mem
  simp [eq, Binding.live] at this

private theorem finish_step {st : State} {w : Watch} (inv : Inv st w) (o : FOutcome)
    (settled : st.settled = true) : Kept w [.result 0 (.encodable o)] := by
  have empty := settled_leases inv settled
  exact ⟨by simp [Watch.admitsAll, Watch.admits, empty], empty⟩

private theorem whole_free {st : State} {w : Watch} (inv : Inv st w) {b : Nat}
    (h : st.whole b = true) : w.free b = true := by
  simp only [State.whole, Bool.and_eq_true] at h
  exact free_of_unleased inv h.2

theorem run_is_kept {workers : List Worker} :
    ∀ {code : Code} {st : State} {w : Watch} {script left : Script} {es : List Observed},
      Inv st w → run workers st script code = some (es, left) → Kept w es := by
  intro code
  induction code with
  | ret result =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · rename_i settled
      cases ended : endValue st result with
      | none => simp [ended] at ran
      | some o =>
        simp only [ended, Option.map_some, Option.some.injEq, Prod.mk.injEq] at ran
        rw [← ran.1]
        exact finish_step inv o settled
    · cases ran
  | read y x rest ih =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · split at ran
      · rename_i held ok
        simp only [Bool.and_eq_true] at ok
        obtain ⟨more, later, rfl⟩ := emit_some ran
        exact kept_cons (free_of_unleased inv ok.2) (ih (quiet_step inv ok.1 (.inl ⟨_, rfl⟩)) later)
      · cases ran
    · cases ran
  | readByte y x index rest ih =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · split at ran
      · rename_i held ok
        simp only [Bool.and_eq_true] at ok
        obtain ⟨more, later, rfl⟩ := emit_some ran
        exact kept_cons (by simp [Watch.admits, free_of_unleased inv ok.2])
          (ih (quiet_step inv ok.1 (.inl ⟨_, rfl⟩)) later)
      · cases ran
    · cases ran
  | write y x value rest ih =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · split at ran
      · rename_i held _ ok
        simp only [Bool.and_eq_true] at ok
        obtain ⟨more, later, rfl⟩ := emit_some ran
        exact kept_cons (whole_free inv ok.2) (ih (put_step inv held ok.1) later)
      · cases ran
    · cases ran
  | drop x rest ih =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · split at ran
      · rename_i held ok
        obtain ⟨more, later, rfl⟩ := emit_some ran
        have free := whole_free inv ok
        exact kept_cons free (ih (spend_step inv held free) later)
      · cases ran
    · cases ran
  | take y e rest ih =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · split at ran
      · rename_i held ok
        exact ih (take_step inv held ok) ran
      · cases ran
    · cases ran
  | alloc x value e failed rest ihFailed ihRest =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · split at ran
      · rename_i ok
        simp only [Bool.and_eq_true, decide_eq_true_eq] at ok
        obtain ⟨more, later, rfl⟩ := emit_some ran
        exact kept_cons (free_above inv (Nat.le_refl _)) (ihRest (allocate_step inv ok.1 ok.2) later)
      · cases ran
    · split at ran
      · rename_i ok
        obtain ⟨more, later, rfl⟩ := emit_some ran
        exact kept_cons rfl (ihFailed (quiet_step inv ok (.inr ⟨_, rfl⟩)) later)
      · cases ran
  | spawn h worker x e failed rest ihFailed ihRest =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · rename_i code g v there held
      split at ran
      · split at ran
        · rename_i ok
          simp only [Bool.and_eq_true, Bool.not_eq_true'] at ok
          obtain ⟨⟨fresh, owns⟩, whole⟩ := ok
          obtain ⟨more, later, rfl⟩ := emit_some ran
          have free := whole_free inv whole
          have unbound := fresh_unbound fresh
          have once := inv.owedOnce
          refine kept_cons rfl (ihRest (handle_step inv unbound (spend_step inv held free) ?_ rfl
            ?_ ?_ ?_ ?_) later)
          · grind [bind]
          · intro b hb
            simp only [Binding.owes, owns, Bool.false_eq_true, ite_false, Option.some.injEq] at hb
            subst hb
            have mine : (st.env x).owes = some g := by simp [held, Binding.owes]
            exact ⟨inv.owedBelow x g mine, by grind [bind, Binding.owes]⟩
          · intro _ _ _ _ _ _ eq
            cases eq
          · simp [Binding.lent, SourceTaskFailures.Binding.lent, owns]
          · simp [Binding.leased]
        · cases ran
      · split at ran
        · rename_i ok
          obtain ⟨more, later, rfl⟩ := emit_some ran
          exact kept_cons rfl (ihFailed (quiet_step inv ok (.inr ⟨_, rfl⟩)) later)
        · cases ran
    · cases ran
  | share h worker x share e failed rest ihFailed ihRest =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · rename_i code g v there held
      split at ran
      · split at ran
        · rename_i ok
          simp only [Bool.and_eq_true] at ok
          obtain ⟨⟨fresh, borrows⟩, lendable⟩ := ok
          obtain ⟨more, later, rfl⟩ := emit_some ran
          simp only [State.lendable, Bool.and_eq_true, List.isEmpty_iff] at lendable
          have empty : w.leases = [] := inv.out.trans lendable.2
          have unbound := fresh_unbound fresh
          refine kept_append ?_ (ihRest (handle_step inv unbound inv unbound rfl ?_ ?_ ?_ ?_) later)
          · simp [Watch.admitsAll, Watch.admits, Watch.free, Watch.next, empty]
          · simp [Binding.owes, borrows]
          · intro _ _ _ _ _ _ eq
            cases eq
          · exact fun _ => empty
          · simp [Binding.leased]
        · cases ran
      · split at ran
        · rename_i ok
          obtain ⟨more, later, rfl⟩ := emit_some ran
          exact kept_cons rfl (ihFailed (quiet_step inv ok (.inr ⟨_, rfl⟩)) later)
        · cases ran
    · cases ran
  | lease h worker x low high e failed rest ihFailed ihRest =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · rename_i code g v there held
      split at ran
      · split at ran
        · rename_i ok
          simp only [Bool.and_eq_true] at ok
          obtain ⟨⟨⟨fresh, leases⟩, leasable⟩, fit⟩ := ok
          obtain ⟨more, later, rfl⟩ := emit_some ran
          simp only [State.leasable, Bool.and_eq_true, List.isEmpty_iff] at leasable
          have unbound := fresh_unbound fresh
          have some_ : low < high := by
            have := leasable.2
            simp only [TaskLeaseDiscipline.leasable, Bool.and_eq_true, decide_eq_true_eq] at this
            exact this.1.1.1
          have borrows : code.custody.borrows = true := by
            cases code <;> simp [Worker.leases] at leases <;> rfl
          refine kept_append ?_ (ihRest (handle_step inv unbound inv unbound rfl ?_ ?_ ?_ ?_) later)
          · have new : st.nextChild ∉ w.joined := fun mem =>
              Nat.lt_irrefl _ (inv.joinedOld _ mem)
            simp [Watch.admitsAll, Watch.admits, Watch.next, Watch.on, inv.out, leasable.2, new]
          · simp [Binding.owes]
          · intro _ _ _ _ _ _ eq
            cases eq
            exact ⟨by grind, ⟨v, held⟩, fit, some_, borrows⟩
          · simp [Binding.lent]
          · refine fun _ => ⟨rfl, fun y mem => ?_⟩
            have none_ := leasable.1
            simp only [State.lent, List.filterMap_eq_nil_iff] at none_
            exact none_ y mem
        · cases ran
      · split at ran
        · rename_i ok
          obtain ⟨more, later, rfl⟩ := emit_some ran
          exact kept_cons rfl (ihFailed (quiet_step inv ok (.inr ⟨_, rfl⟩)) later)
        · cases ran
    · cases ran
  | join y h rest ih =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · rename_i c closed
      split at ran
      · rename_i fresh
        have step := close_step inv closed (script.refuses c.custody c.child) fresh
        split at ran
        · split at ran
          · rename_i tag eq
            split at ran
            · rename_i settled
              simp only [Option.some.injEq, Prod.mk.injEq] at ran
              rw [← ran.1]
              exact kept_append step.1 (finish_step step.2 _ settled)
            · cases ran
          · cases ran
        · obtain ⟨more, later, rfl⟩ := emit_some ran
          exact kept_append step.1 (ih step.2 later)
      · cases ran
    · cases ran
  | collect y h e failed rest ihFailed ihRest =>
    intro st w script left es inv ran
    simp only [run] at ran
    split at ran
    · rename_i c closed
      split at ran
      · split at ran
        · rename_i fresh
          have step := close_step inv closed (script.refuses c.custody c.child) fresh
          obtain ⟨more, later, rfl⟩ := emit_some ran
          exact kept_append step.1 (ihFailed step.2 later)
        · cases ran
      · split at ran
        · rename_i fresh
          have step := close_step inv closed (script.refuses c.custody c.child) fresh
          obtain ⟨more, later, rfl⟩ := emit_some ran
          exact kept_append step.1 (ihRest step.2 later)
        · cases ran
    · cases ran

/-! ## An accepted program has a run under every script -/

/-- Every handle in the state is on a well-formed worker. -/
def Formed (st : State) : Prop :=
  (∀ x c code g v s, st.env x = .plain (.handle c code g v s) → code.wellFormed = true) ∧
    ∀ x c code ops o g r, st.env x = .lessee c code ops o g r → code.wellFormed = true

/-- What a rebinding must satisfy to keep `Formed`. -/
private def Sound (value : Binding) : Prop :=
  (∀ c code g v s, value = .plain (.handle c code g v s) → code.wellFormed = true) ∧
    ∀ c code ops o g r, value = .lessee c code ops o g r → code.wellFormed = true

private theorem formed_bind {env : Nat → Binding} {names names' : List Nat} {g g' n n' : Nat}
    (formed : Formed ⟨names, env, g, n⟩) {y : Nat} {value : Binding} (ok : Sound value) :
    Formed ⟨names', bind env y value, g', n'⟩ := by
  constructor
  · intro x c code b v s h
    simp only [bind] at h
    split at h
    · exact ok.1 c code b v s h
    · exact formed.1 x c code b v s h
  · intro x c code ops o b r h
    simp only [bind] at h
    split at h
    · exact ok.2 c code ops o b r h
    · exact formed.2 x c code ops o b r h

private theorem sound_plain {value : SourceTaskFailures.Binding}
    (h : ∀ c code g v s, value ≠ .handle c code g v s) : Sound (.plain value) := by
  refine ⟨?_, ?_⟩
  · intro c code g v s eq
    cases eq
    exact absurd rfl (h c code g v s)
  · intro _ _ _ _ _ _ eq
    cases eq

private theorem sound_result {f : Finish} {g v : Nat} : Sound (.plain (f.result g v)) :=
  sound_plain (by cases f <;> simp [Finish.result])

private theorem close_formed {st : State} {h : Nat} {c : Closed} (formed : Formed st)
    (closed : st.close h = some c) : c.custody.wellFormed = true ∧ Formed c.left := by
  have spent : Sound (.plain .spent) := sound_plain (by simp)
  unfold State.close at closed
  split at closed
  · rename_i held
    cases closed
    exact ⟨formed.1 _ _ _ _ _ _ held, formed_bind formed spent⟩
  · rename_i held
    split at closed
    · cases closed
      exact ⟨formed.2 _ _ _ _ _ _ _ held,
        formed_bind (names := []) (g := 0) (n := 0) (formed_bind formed (sound_plain (by simp)))
          spent⟩
    · cases closed
  · cases closed

private theorem emit_isSome {events : List Observed} {later : Ran} (h : later.isSome = true) :
    (emit events later).isSome = true := by
  simpa [emit] using h

theorem accepted_code_runs {workers : List Worker}
    (sound : workers.all Worker.wellFormed = true) :
    ∀ {code : Code} {st : State} (script : Script), Formed st →
      accepts workers st code = true → (run workers st script code).isSome = true := by
  have good_worker : ∀ {i : Nat} {code : Worker}, workers[i]? = some code →
      code.custody.wellFormed = true := by
    intro i code there
    have := List.all_eq_true.mp sound _ (List.mem_of_getElem? there)
    simp only [Worker.wellFormed, Bool.and_eq_true] at this
    exact this.1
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
      simp only [run, held, h.1.1, h.1.2, Bool.and_self, ite_true]
      exact emit_isSome (ih script (formed_bind formed (sound_plain (by simp))) h.2)
    · cases h
  | readByte y x index rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1.1.1, h.1.1.2, Bool.and_self, ite_true]
      exact emit_isSome (ih script (formed_bind formed (sound_plain (by simp))) h.2)
    · cases h
  | write y x value rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held written
      simp only [Bool.and_eq_true] at h
      simp only [run, held, written, h.1.1, h.1.2, Bool.and_self, ite_true]
      exact emit_isSome (ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (sound_plain (by simp))) (sound_plain (by simp))) h.2)
    · cases h
  | drop x rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1, ite_true]
      exact emit_isSome (ih script (formed_bind formed (sound_plain (by simp))) h.2)
    · cases h
  | take y e rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i held
      simp only [Bool.and_eq_true] at h
      simp only [run, held, h.1, ite_true]
      exact ih script (formed_bind (names := []) (g := 0) (n := 0)
        (formed_bind formed (sound_plain (by simp))) (sound_plain (by simp))) h.2
    · cases h
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts, Bool.and_eq_true] at h
    obtain ⟨⟨⟨⟨⟨freshX, freshE⟩, _⟩, room⟩, bad⟩, good⟩ := h
    simp only [run, freshX, freshE, room, Bool.and_self, ite_true]
    split
    · exact emit_isSome (ihRest _ (formed_bind formed (sound_plain (by simp))) good)
    · exact emit_isSome (ihFailed _ (formed_bind formed (sound_plain (by simp))) bad)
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
          (formed_bind formed (sound_plain (by simp))) ⟨?_, ?_⟩) good)
        · intro _ _ _ _ _ eq
          cases eq
          exact good_worker there
        · intro _ _ _ _ _ _ eq
          cases eq
      · exact emit_isSome (ihFailed _ (formed_bind formed (sound_plain (by simp))) bad)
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
      · refine emit_isSome (ihRest _ (formed_bind formed ⟨?_, ?_⟩) good)
        · intro _ _ _ _ _ eq
          cases eq
          exact good_worker there
        · intro _ _ _ _ _ _ eq
          cases eq
      · exact emit_isSome (ihFailed _ (formed_bind formed (sound_plain (by simp))) bad)
    · cases h
  | lease h' worker x low high e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i code _ _ there held
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨⟨freshH, freshE⟩, leases⟩, free⟩, fit⟩, bad⟩, good⟩ := h
      simp only [run, there, held, freshH, freshE, leases, free, fit, Bool.and_self, ite_true]
      split
      · refine emit_isSome (ihRest _ (formed_bind formed ⟨?_, ?_⟩) good)
        · intro _ _ _ _ _ eq
          cases eq
        · intro _ _ _ _ _ _ eq
          cases eq
          exact good_worker there
      · exact emit_isSome (ihFailed _ (formed_bind formed (sound_plain (by simp))) bad)
    · cases h
  | join y h' rest ih =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i c closed
      obtain ⟨ok, left⟩ := close_formed formed closed
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨freshY, noPayload⟩, quiet⟩, good⟩ := h
      simp only [run, closed, freshY, ite_true]
      have here := SourceTaskFailures.has_finish c.custody (script.refuses c.custody c.child)
      split
      · rename_i fails
        have same := SourceTaskFailures.raised_is_the_result ok _ fails c.generation c.value
        cases f : c.custody.finish (script.refuses c.custody c.child) <;>
          rw [f] at here fails same <;> simp [Finish.fails] at fails
        · rw [here, same] at quiet
          simp only [Finish.result, Bool.not_true, Bool.false_or] at quiet ⊢
          simp [quiet]
        · simp [here] at noPayload
      · rename_i normal
        rw [SourceTaskFailures.returned_is_the_result ok _ (by simpa using normal)] at good
        exact emit_isSome (ih _ (formed_bind left sound_result) good)
    · cases h
  | collect y h' e failed rest ihFailed ihRest =>
    intro st script formed h
    simp only [accepts] at h
    split at h
    · rename_i c closed
      obtain ⟨ok, left⟩ := close_formed formed closed
      simp only [Bool.and_eq_true] at h
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, _⟩, _⟩, bad⟩, good⟩ := h
      simp only [run, closed, freshY, freshE, ite_true]
      split
      · rename_i fails
        rw [SourceTaskFailures.raised_is_the_result ok _ fails] at bad
        exact emit_isSome (ihFailed _ (formed_bind left sound_result) bad)
      · rename_i normal
        rw [SourceTaskFailures.returned_is_the_result ok _ (by simpa using normal)] at good
        exact emit_isSome (ihRest _ (formed_bind left sound_result) good)
    · cases h

/-! ## The theorems about every program and every script -/

/-- **For every accepted program and every script** the run exists. -/
theorem accepted_program_runs {program : Program} (accepted : program.accepted = true)
    (script : Script) : (run program.workers initial script program.body).isSome = true := by
  simp only [Program.accepted, Bool.and_eq_true] at accepted
  exact accepted_code_runs accepted.1 script
    ⟨(by intro x c w b v s h; cases h), (by intro x c w b v s r h; cases h)⟩ accepted.2

/-- `refused` is the acceptance decision alone. -/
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

/-- **For every program and every script, the observation obeys the lease
discipline**: leases of one Buffer that are out together are disjoint, nobody uses
the whole Buffer while one is out, a child touches a byte only inside a lease it
holds, and every lease is returned after its borrower's join. The four are
`leases_out_together_are_disjoint`, `no_whole_access_under_a_lease`,
`a_byte_access_is_inside_its_lease` and `a_lease_is_returned_after_the_join`. -/
theorem scripted_observation_is_disciplined {program : Program} {script : Script}
    {t : List Observed} (lowered : lower program script = .observation t) :
    disciplined t = true := by
  unfold lower at lowered
  split at lowered
  · split at lowered
    · cases lowered
    · rename_i events left ran
      split at lowered
      · cases lowered
        obtain ⟨ok, back⟩ := run_is_kept initial_invariant ran
        simp [disciplined, ok, back]
      · cases lowered
  · cases lowered

/-- **`referenceTrace` refuses every lease run by name at its first lease event**,
which opens a lease, when the creator read no byte before it. -/
theorem lease_run_is_refused_at_its_first_lease {program : Program} {script : Script}
    {t : List Observed} {i : Nat} (lowered : lower program script = .observation t)
    (first : t.findIdx? isLease = some i) (whole : (t.take i).any ownerByte = false) :
    referenceTrace t = .error (.unsupportedObservedEvent i) ∧
      ∃ c b low high, t[i]? = some (.bufferLeased c b low high) :=
  refused_at_the_first_lease (scripted_observation_is_disciplined lowered) first whole

/-- Without that condition: whatever `referenceTrace` refuses, it refuses by name,
at the first event that opens a lease or is the creator's read of one byte. -/
theorem refusal_is_a_lease_or_an_owner_byte {program : Program} {script : Script}
    {t : List Observed} {refusal : Refusal} (lowered : lower program script = .observation t)
    (refused : referenceTrace t = .error refusal) :
    ∃ i e, refusal = .unsupportedObservedEvent i ∧ t[i]? = some e ∧
      (opening e = true ∨ ownerByte e = true) ∧
      ∀ j e', t[j]? = some e' → j < i → isRefusable e' = false :=
  refused_at_a_lease_or_an_owner_byte (scripted_observation_is_disciplined lowered) refused

/-! ## A program without the two statements -/

def ofCode : SourceTaskFailures.Code → Code
  | .ret result => .ret result
  | .read y x rest => .read y x (ofCode rest)
  | .write y x value rest => .write y x value (ofCode rest)
  | .drop x rest => .drop x (ofCode rest)
  | .take y e rest => .take y e (ofCode rest)
  | .alloc x value e failed rest => .alloc x value e (ofCode failed) (ofCode rest)
  | .spawn h worker x e failed rest => .spawn h worker x e (ofCode failed) (ofCode rest)
  | .share h worker x share e failed rest =>
      .share h worker x share e (ofCode failed) (ofCode rest)
  | .join y h rest => .join y h (ofCode rest)
  | .collect y h e failed rest => .collect y h e (ofCode failed) (ofCode rest)

def ofProgram (program : SourceTaskFailures.Program) : Program :=
  ⟨program.workers.map .plain, ofCode program.body⟩

def ofState (st : SourceTaskFailures.State) : State :=
  ⟨st.names, fun x => .plain (st.env x), st.nextGeneration, st.nextChild⟩

private theorem ofState_bind (env : Nat → SourceTaskFailures.Binding) (x : Nat)
    (value : SourceTaskFailures.Binding) :
    (fun y => Binding.plain (SourceTaskFailures.bind env x value y)) =
      bind (fun y => .plain (env y)) x (.plain value) := by
  funext y
  simp only [SourceTaskFailures.bind, bind]
  split <;> rfl

private theorem ofState_leases (st : SourceTaskFailures.State) : (ofState st).leases = [] :=
  List.filterMap_eq_nil_iff.mpr fun _ _ => rfl

private theorem ofState_unleased (st : SourceTaskFailures.State) (g : Nat) :
    (ofState st).unleased g = true := by
  simp [State.unleased, ofState_leases]

private theorem ofState_whole (st : SourceTaskFailures.State) (g : Nat) :
    (ofState st).whole g = st.unlent g := by
  simp only [State.whole, ofState_unleased, Bool.and_true]
  rfl

private theorem ofState_lendable (st : SourceTaskFailures.State) (g share : Nat) :
    (ofState st).lendable g share = st.lendable g share := by
  simp only [State.lendable, ofState_leases, List.isEmpty_nil, Bool.and_true]
  rfl

private theorem ofState_fresh (st : SourceTaskFailures.State) (x : Nat) :
    (ofState st).fresh x = st.fresh x := by
  simp [State.fresh, SourceTaskFailures.State.fresh, ofState]

private theorem ofState_operand (st : SourceTaskFailures.State) (value : Operand) :
    (ofState st).operand value = st.operand value := by
  cases value with
  | lit value => rfl
  | var x => cases h : st.env x <;> simp [State.operand, SourceTaskFailures.State.operand, ofState, h]

private theorem ofState_end (st : SourceTaskFailures.State) (result : Ret) :
    endValue (ofState st) result = SourceTaskFailures.endValue st result := by
  cases result with
  | lit value => rfl
  | var x => cases h : st.env x <;> simp [endValue, SourceTaskFailures.endValue, ofState, h]
  | raise e => cases h : st.env e <;> simp [endValue, SourceTaskFailures.endValue, ofState, h]

private theorem ofState_settled (st : SourceTaskFailures.State) :
    (ofState st).settled = st.settled := rfl

private theorem ofState_note (st : SourceTaskFailures.State) (y : Nat)
    (value : SourceTaskFailures.Binding) :
    (ofState st).note y value = ofState (st.note y value) := by
  simp [State.note, SourceTaskFailures.State.note, ofState, ofState_bind]

private theorem ofState_move (st : SourceTaskFailures.State) (x y : Nat)
    (value : SourceTaskFailures.Binding) :
    (ofState st).move x y value = ofState (st.move x y value) := by
  simp [State.move, SourceTaskFailures.State.move, ofState, ofState_bind]

private theorem ofState_spend (st : SourceTaskFailures.State) (x : Nat) :
    (ofState st).spend x = ofState (st.spend x) := by
  simp [State.spend, SourceTaskFailures.State.spend, ofState, ofState_bind]

private theorem ofState_left (st : SourceTaskFailures.State) (h y : Nat)
    (value : SourceTaskFailures.Binding) :
    ((ofState st).spend h).note y value = ofState (st.move h y value) := by
  simp [State.spend, State.note, SourceTaskFailures.State.move, ofState, ofState_bind]

private theorem ofState_allocate (st : SourceTaskFailures.State) (x value : Nat) :
    (ofState st).allocate x value = ofState (st.allocate x value) := by
  simp [State.allocate, SourceTaskFailures.State.allocate, ofState, ofState_bind]

private theorem ofState_put (st : SourceTaskFailures.State) (y x g v : Nat) :
    (ofState st).put y x g v = ofState (st.put y x g v) := by
  simp [State.put, SourceTaskFailures.State.put, ofState, ofState_bind]

private theorem ofState_create (st : SourceTaskFailures.State) (h x : Nat)
    (worker : SourceTaskFailures.Worker) (g v : Nat) :
    (ofState st).create h x worker g v = ofState (st.create h x worker g v) := by
  simp [State.create, SourceTaskFailures.State.create, ofState, ofState_bind]

private theorem ofState_lend (st : SourceTaskFailures.State) (h : Nat)
    (worker : SourceTaskFailures.Worker) (g v share : Nat) :
    (ofState st).lend h (.plain (.handle st.nextChild worker g v share)) =
      ofState (st.lend h worker g v share) := by
  simp [State.lend, SourceTaskFailures.State.lend, ofState, ofState_bind]

private theorem ofState_close {st : SourceTaskFailures.State} {h c g v s : Nat}
    {code : SourceTaskFailures.Worker} (held : st.env h = .handle c code g v s) :
    (ofState st).close h = some ⟨c, code, g, v,
      fun refused => (SourceTaskFailures.joinEvents code refused c g v).map observe,
      (ofState st).spend h⟩ := by
  have : (ofState st).env h = .plain (.handle c code g v s) := by simp [ofState, held]
  simp [State.close, this]

private theorem ofState_close_none {st : SourceTaskFailures.State} {h : Nat}
    (none_ : ∀ c code g v s, st.env h ≠ .handle c code g v s) :
    (ofState st).close h = none := by
  have : (ofState st).env h = .plain (st.env h) := rfl
  unfold State.close
  rw [this]
  cases held : st.env h <;> simp
  exact none_ _ _ _ _ _ held

private theorem ofState_env (st : SourceTaskFailures.State) (x : Nat) :
    (ofState st).env x = .plain (st.env x) := rfl

private theorem plain_worker (workers : List SourceTaskFailures.Worker) (i : Nat) :
    (workers.map Worker.plain)[i]? = workers[i]?.map .plain := List.getElem?_map

/-- The two acceptance decisions agree on a body without the two statements. -/
theorem lease_free_acceptance {workers : List SourceTaskFailures.Worker} :
    ∀ {code : SourceTaskFailures.Code} {st : SourceTaskFailures.State},
      accepts (workers.map .plain) (ofState st) (ofCode code) =
        SourceTaskFailures.accepts workers st code := by
  intro code
  induction code with
  | ret result =>
    intro st
    simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_settled, ofState_end]
  | read y x rest ih =>
    intro st
    cases held : st.env x <;>
      simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_env, held, ofState_fresh,
        ofState_unleased, ofState_note, ih]
  | write y x value rest ih =>
    intro st
    cases held : st.env x <;> cases written : st.operand value <;>
      simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_env, ofState_operand, held, written,
        ofState_fresh, ofState_whole, ofState_put, ih]
  | drop x rest ih =>
    intro st
    cases held : st.env x <;>
      simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_env, held, ofState_whole,
        ofState_spend, ih]
  | take y e rest ih =>
    intro st
    cases held : st.env e <;>
      simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_env, held, ofState_fresh,
        ofState_move, ih]
  | alloc x value e failed rest ihFailed ihRest =>
    intro st
    simp only [ofCode, accepts, SourceTaskFailures.accepts, ofState_fresh, ofState_note,
      ofState_allocate, ihFailed, ihRest]
    rfl
  | spawn h worker x e failed rest ihFailed ihRest =>
    intro st
    cases there : workers[worker]? <;> cases held : st.env x <;>
      simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_env, there, held,
        ofState_fresh, ofState_whole, ofState_note, ofState_create, ihFailed, ihRest]
  | share h worker x share e failed rest ihFailed ihRest =>
    intro st
    have child : (ofState st).nextChild = st.nextChild := rfl
    cases there : workers[worker]? <;> cases held : st.env x <;>
      simp [ofCode, accepts, SourceTaskFailures.accepts, ofState_env, there, held,
        ofState_fresh, ofState_lendable, ofState_note, child, ofState_lend, ihFailed, ihRest]
  | join y h rest ih =>
    intro st
    cases held : st.env h with
    | handle c code g v s =>
      simp [ofCode, accepts, SourceTaskFailures.accepts, held, ofState_close held, ofState_fresh,
        ofState_left, ofState_settled, ih]
    | _ =>
      simp [ofCode, accepts, SourceTaskFailures.accepts, held,
        ofState_close_none (st := st) (h := h) (by simp [held])]
  | collect y h e failed rest ihFailed ihRest =>
    intro st
    cases held : st.env h with
    | handle c code g v s =>
      simp [ofCode, accepts, SourceTaskFailures.accepts, held, ofState_close held, ofState_fresh,
        ofState_left, ihFailed, ihRest]
    | _ =>
      simp [ofCode, accepts, SourceTaskFailures.accepts, held,
        ofState_close_none (st := st) (h := h) (by simp [held])]

/-- A trace of the earlier slice, in the observation alphabet. -/
def observed : Option (List FEvent × Script) → Ran :=
  Option.map fun (events, script) => (events.map observe, script)

private theorem observed_emit (events : List FEvent) (later : Option (List FEvent × Script)) :
    observed (SourceTaskFailures.emit events later) = emit (events.map observe) (observed later) := by
  cases later <;> simp [observed, SourceTaskFailures.emit, emit]

/-- And so do the runs, event by event. -/
theorem lease_free_run {workers : List SourceTaskFailures.Worker} :
    ∀ {code : SourceTaskFailures.Code} {st : SourceTaskFailures.State} {script : Script},
      run (workers.map .plain) (ofState st) script (ofCode code) =
        observed (SourceTaskFailures.run workers st script code) := by
  intro code
  induction code with
  | ret result =>
    intro st script
    cases settled : st.settled <;> cases ended : SourceTaskFailures.endValue st result <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_settled, ofState_end, settled, ended,
        observed, observe]
  | read y x rest ih =>
    intro st script
    cases held : st.env x <;> cases fresh : st.fresh y <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_env, held, ofState_fresh, fresh,
        ofState_unleased, ofState_note, ih, observed_emit, observe] <;> rfl
  | write y x value rest ih =>
    intro st script
    cases held : st.env x <;> cases written : st.operand value <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_env, ofState_operand, held, written,
        ofState_fresh, ofState_whole, ofState_put, ih, apply_ite observed, observed_emit, observe] <;>
      rfl
  | drop x rest ih =>
    intro st script
    cases held : st.env x <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_env, held, ofState_whole,
        ofState_spend, ih, apply_ite observed, observed_emit, observe] <;> rfl
  | take y e rest ih =>
    intro st script
    cases held : st.env e <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_env, held, ofState_fresh,
        ofState_move, ih, apply_ite observed] <;> rfl
  | alloc x value e failed rest ihFailed ihRest =>
    intro st script
    have g : (ofState st).nextGeneration = st.nextGeneration := rfl
    simp [ofCode, run, SourceTaskFailures.run, ofState_fresh, ofState_note, g,
      ofState_allocate, ihFailed, ihRest, apply_ite observed, observed_emit, observe]
    rfl
  | spawn h worker x e failed rest ihFailed ihRest =>
    intro st script
    have child : (ofState st).nextChild = st.nextChild := rfl
    cases there : workers[worker]? <;> cases held : st.env x <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_env, there, held, child,
        ofState_fresh, ofState_whole, ofState_note, ofState_create, ihFailed, ihRest,
        apply_ite observed, observed_emit, observe] <;> rfl
  | share h worker x share e failed rest ihFailed ihRest =>
    intro st script
    have child : (ofState st).nextChild = st.nextChild := rfl
    cases there : workers[worker]? <;> cases held : st.env x <;>
      simp [ofCode, run, SourceTaskFailures.run, ofState_env, there, held, child,
        ofState_fresh, ofState_lendable, ofState_note, ofState_lend, ihFailed, ihRest,
        apply_ite observed, observed_emit, observe] <;> rfl
  | join y h rest ih =>
    intro st script
    cases held : st.env h with
    | handle c code g v s =>
      simp only [ofCode, run, SourceTaskFailures.run, held, ofState_close held, ofState_fresh,
        ofState_left, ofState_settled, ih]
      cases st.fresh y
      · rfl
      · cases f : code.finish (script.refuses code c) <;>
          simp only [Finish.fails, Finish.result, ite_true, Bool.false_eq_true, ite_false,
            observed_emit]
        · rcases Bool.eq_false_or_eq_true
              (st.move h y (.fault tagWorkerErrorFailed)).settled with settled | settled <;>
            simp [settled, observed, observe]
        · rfl
    | _ =>
      simp [ofCode, run, SourceTaskFailures.run, held,
        ofState_close_none (st := st) (h := h) (by simp [held])] <;> rfl
  | collect y h e failed rest ihFailed ihRest =>
    intro st script
    cases held : st.env h with
    | handle c code g v s =>
      simp only [ofCode, run, SourceTaskFailures.run, held, ofState_close held, ofState_fresh,
        ofState_left, ihFailed, ihRest]
      cases (code.finish (script.refuses code c)).fails <;> cases st.fresh y <;>
        cases st.fresh e <;> simp [observed_emit] <;> rfl
    | _ =>
      simp [ofCode, run, SourceTaskFailures.run, held,
        ofState_close_none (st := st) (h := h) (by simp [held])] <;> rfl

private theorem observe_encodes (t : List FEvent) :
    ∀ index, traceFrom index (t.map observe) = .ok t := by
  induction t with
  | nil => intro _; rfl
  | cons e rest ih =>
    intro index
    cases e <;> simp [observe, traceFrom, encodeEventAt, ih]

/-- **A program without a lease and without a byte read has the trace the earlier
slice gives it**, under every script, and `referenceTrace` encodes it whole. So
`QCore.SourceTaskFailures.scripted_trace_is_ordered` and the theorems of
`QCore.SourceTaskSharing` hold of the encoded trace. -/
theorem lease_free_lowering_is_the_earlier_one (program : SourceTaskFailures.Program)
    (script : Script) :
    lower (ofProgram program) script =
      match SourceTaskFailures.lower program script with
      | .refused => .refused
      | .unused => .unused
      | .trace t => .observation (t.map observe) := by
  have wf : (program.workers.map Worker.plain).all Worker.wellFormed =
      program.workers.all SourceTaskFailures.Worker.wellFormed := by
    rw [List.all_map]
    congr 1
    funext worker
    simp [Worker.wellFormed, Worker.custody, Worker.ops]
  have start_ : initial = ofState SourceTaskFailures.initial := rfl
  have accepted : (ofProgram program).accepted = program.accepted := by
    simp only [Program.accepted, SourceTaskFailures.Program.accepted, ofProgram, wf, start_,
      lease_free_acceptance]
  simp only [lower, SourceTaskFailures.lower, accepted]
  cases program.accepted with
  | false => rfl
  | true =>
    simp only [ite_true, ofProgram, start_, lease_free_run]
    cases SourceTaskFailures.run program.workers SourceTaskFailures.initial script program.body with
    | none => rfl
    | some pair =>
      obtain ⟨events, left⟩ := pair
      cases used : left.used <;> simp [observed, used]

theorem lease_free_trace_is_encoded (t : List FEvent) : referenceTrace (t.map observe) = .ok t :=
  observe_encodes t 0

/-! ## The fragment is not vacuous, and its limits are real -/

/-- CT07's shape: two children hold the halves of one payload, and the creator
reads what they wrote after both joins. -/
def halvesProgram : Program :=
  ⟨[.writer [.write 0 9] .done, .writer [.write 1 255, .read 1] .value],
    .alloc 0 0 9 (.ret (.raise 9)) (.lease 1 0 0 0 2 8 (.drop 0 (.ret (.raise 8)))
      (.lease 2 1 0 2 4 7 (.join 3 1 (.drop 0 (.ret (.raise 7))))
        (.join 3 1 (.join 4 2 (.readByte 5 0 0 (.read 6 0 (.drop 0 (.ret (.var 5)))))))))⟩

/-- Both leases are out at once, and the third event is the first of them. The
creator reads the bits of the `i32` -16777207. -/
theorem halves_program_runs :
    lowerCase ⟨halvesProgram.workers, halvesProgram.body, ⟨[], [], []⟩⟩ = .stopped
      [.bufferAllocated 0 1 0, .spawn 1 0, .bufferLeased 1 1 0 2, .spawn 2 1,
        .bufferLeased 2 1 2 4, .bufferByteWritten 1 1 0 9, .result 1 (.encodable .unit), .join 1,
        .bufferLeaseReturned 1 1, .bufferByteWritten 2 1 3 255, .bufferByteRead 2 1 3 255,
        .bufferByteRead 2 1 2 0, .result 2 (.encodable (.i32 0)), .join 2,
        .bufferLeaseReturned 2 1, .bufferByteRead 0 1 0 9, .bufferRead 0 1 4278190089,
        .bufferDropped 0 1, .result 0 (.encodable (.i32 9))] 2 := by
  decide

/-- With the second creation refused the first lease is still out, still first,
and still returned. With the first refused no lease is opened, and the
observation is encoded. -/
theorem refused_creations_open_no_lease :
    lowerCase ⟨halvesProgram.workers, halvesProgram.body, ⟨[], [true, false], []⟩⟩ = .stopped
      [.bufferAllocated 0 1 0, .spawn 1 0, .bufferLeased 1 1 0 2, .createFailed 1,
        .bufferByteWritten 1 1 0 9, .result 1 (.encodable .unit), .join 1,
        .bufferLeaseReturned 1 1, .bufferDropped 0 1,
        .result 0 (.encodable (.error tagSpawnError))] 2 ∧
    lowerCase ⟨halvesProgram.workers, halvesProgram.body, ⟨[], [false], []⟩⟩ = .encoded
      [.bufferAllocated 0 1 0, .createFailed 0, .bufferDropped 0 1,
        .result 0 (.encodable (.error tagSpawnError))] := by
  decide

/-- A creator that reads one byte before it leases: the refusal is at that byte,
position 1, and not at the lease, position 3. The condition of
`lease_run_is_refused_at_its_first_lease` is needed. -/
theorem an_owner_byte_is_refused_before_the_lease :
    ∃ t, lower ⟨[.writer [] .raise], .alloc 0 5 9 (.ret (.raise 9)) (.readByte 1 0 0
        (.lease 2 0 0 0 4 8 (.drop 0 (.ret (.raise 8)))
          (.collect 3 2 4 (.drop 0 (.ret (.raise 4))) (.drop 0 (.ret (.lit 0))))))⟩
        ⟨[], [], []⟩ = .observation t ∧
      t.findIdx? isLease = some 3 ∧ referenceTrace t = .error (.unsupportedObservedEvent 1) :=
  ⟨_, rfl, by decide, rfl⟩

/-- A program around one lease of `low..high` to `worker`, with `during` between
the creation and the join. -/
def oneLease (worker : Worker) (low high : Nat) (during : Code → Code) : Program :=
  ⟨[worker], .alloc 0 5 9 (.ret (.raise 9)) (.lease 1 0 0 low high 8 (.drop 0 (.ret (.raise 8)))
    (during (.join 2 1 (.drop 0 (.ret (.lit 0))))))⟩

/-- The same with a second lease, of `low..high`, beside the lease of `1..3`. -/
def secondLease (low high : Nat) : Program :=
  oneLease (.writer [] .done) 1 3 (.lease 3 0 0 low high 7
    (.join 6 1 (.drop 0 (.ret (.raise 7)))) ∘ .join 4 3)

/-- Each defect refuses the program under every script; the first line is the same
programs without one. -/
theorem defective_leases_are_refused (script : Script) :
    ((oneLease (.writer [.write 1 7] .done) 1 3 id).accepted = true ∧
      (secondLease 3 4).accepted = true ∧ (secondLease 0 1).accepted = true) ∧
    -- an empty range, and one past the payload
    lower (oneLease (.writer [] .done) 2 2 id) script = .refused ∧
    lower (oneLease (.writer [] .done) 1 5 id) script = .refused ∧
    -- an access past the end of the lease
    lower (oneLease (.writer [.write 2 7] .done) 1 3 id) script = .refused ∧
    -- the creator reads, reads a byte, writes or releases under the lease
    lower (oneLease (.writer [] .done) 1 3 (.read 5 0)) script = .refused ∧
    lower (oneLease (.writer [] .done) 1 3 (.readByte 5 0 0)) script = .refused ∧
    lower (oneLease (.writer [] .done) 1 3 (.write 5 0 (.lit 1))) script = .refused ∧
    lower ⟨[.writer [] .done], .alloc 0 5 9 (.ret (.raise 9)) (.lease 1 0 0 1 3 8
      (.drop 0 (.ret (.raise 8))) (.drop 0 (.join 2 1 (.ret (.lit 0)))))⟩ script = .refused ∧
    -- a second lease that shares a byte
    lower (secondLease 2 4) script = .refused ∧ lower (secondLease 0 2) script = .refused := by
  simp only [refusal_ignores_the_script]
  decide

end QCore.SourceTaskLeases
