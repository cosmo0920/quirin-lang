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

import QCore.TaskTraceModuleModel

/-! Card TASK-TRACE-EMITTED-EVENTS (Row R02, task route step 6):
a Lean model of the emitted C11 task runtime (`crates/qcore-core/src/task_c_emit.rs`)
and an abstract interleaving semantics for its `start`, `collect`, and `log`
operations.

## Runtime correspondence

In `task_c_emit.rs`:
* `qcore_buffer_event` logs directly to stdout (`qcore_buffer_log_event`) when
  `context->identity == 0` (the root task), and otherwise appends a
  `struct qcore_buffer_event` to the worker's private `record->context.events`
  array.
* `qcore_task_start` allocates a `struct qcore_task_start_record`, populates
  the worker's private context and moved capture, spawns the C11 thread
  (`thrd_create`), logs `QCORE_DIAG_TASK_SPAWN`, and returns the record handle;
  the caller clears the moved slot (`consume`).
* `qcore_task_collect` joins the worker thread (`thrd_join`, blocking until the
  worker finishes — join-before-read), reads `record->result` and replays
  `record->context.events` via `qcore_buffer_log_event`, logs the worker result
  via `qcore_task_log_result`, logs `QCORE_DIAG_TASK_JOIN`, and reclaims the
  record (`QCORE_TASK_FREE`).
* `main` calls the entry function and logs its result via
  `qcore_task_log_result(0, result)`.

## What is proved here

For every accepted `TaskModule` `m` (`moduleAccepted m`) and every complete
interleaving `EmittedRun (emitModule m) s` of the root thread and all spawned
leaf worker threads:
* **Schedule independence (`emitted_run_matches_reference`)**: `s.log = t`,
  where `runModule m = some t`.
* **F02 order (`emitted_run_preserves_order`)**: `checkOrder s.log = 0`.
* **F02 trace relation (`emitted_run_relates_to_reference`)**: when
  `readsOnce t = true`, `relate t s.log = 0`.
* **Clean teardown (`emitted_run_clean_teardown`)**: at termination,
  `s.records = []` (every `qcore_task_start_record` joined and freed) and
  `s.liveBuffers = []` (every `qcore_buffer` freed).
* **Join-before-read (`emitted_step_collect_requires_finished`)**: `rootCollect`
  only reads a worker's buffered events and result once that worker has
  finished (`WorkerPhase.finished`), and reclaims its record in the same step.
* **Non-vacuity (`emitted_run_exists`)**: every accepted `TaskModule` has at
  least one complete `EmittedRun`, and concrete schedules demonstrate distinct
  interleavings yielding the same reference trace.

## Declared premises (not proved here)

Clang compilation, C11 thread and memory-model semantics (`thrd_create`,
`thrd_join`), libc allocation/stdio (`malloc`, `calloc`, `free`, `fprintf`),
log parsing, and correspondence between Rust's `emit_task_c11` and `emitModule`
remain declared premises outside this proof. -/

namespace QCore.TaskTraceEmittedEvents

open QCore.TaskTraceRelation QCore.TaskTraceMonitor QCore.SourceTaskTrace QCore.TaskTraceModuleModel

/-! ## 1. Emitted C11 runtime model (`emitModule : TaskModule → EmittedProgram`) -/

/-- `struct qcore_buffer_event.kind` in `task_c_emit.rs`. -/
inductive BufferedEventKind where
  /-- case 0: `QCORE_DIAG_RESOURCE_ACQUIRE` -/
  | acquire
  /-- case 1: `QCORE_DIAG_RESOURCE_ACQUIRE_FAILED` -/
  | acquireFailed
  /-- case 2: `QCORE_DIAG_RESOURCE_READ` -/
  | read
  /-- case 3: `QCORE_DIAG_RESOURCE_RELEASE` -/
  | release
  deriving DecidableEq, BEq, Repr

/-- `struct qcore_buffer_event { int kind; uint64_t generation; int32_t payload; }`. -/
structure BufferedEvent where
  kind : BufferedEventKind
  generation : Nat
  payload : Nat
  deriving DecidableEq, BEq, Repr

/-- `qcore_buffer_log_event(task, event)` in `task_c_emit.rs`. -/
def logBufferEvent (task : Nat) (ev : BufferedEvent) : Event :=
  match ev.kind with
  | .acquire => .allocated task ev.generation ev.payload
  | .acquireFailed => .allocationFailed task
  | .read => .read task ev.generation ev.payload
  | .release => .dropped task ev.generation

/-- `struct qcore_task_result` (success kinds 0, 1, 2) in `task_c_emit.rs`. -/
inductive EmittedResult where
  /-- `kind == 0`: `"unit"` -/
  | unit
  /-- `kind == 1`: `"i32"` -/
  | i32 (value : Nat)
  /-- `kind == 2`: `"buffer"` -/
  | buffer (generation payload : Nat)
  deriving DecidableEq, BEq, Repr

/-- `qcore_task_log_result(identity, result)` in `task_c_emit.rs`. -/
def logResult (identity : Nat) : EmittedResult → Event
  | .unit => .completed identity .unit
  | .i32 v => .completed identity (.i32 v)
  | .buffer gen _ => .completed identity (.buffer gen)

/-- Runtime value held in a `struct qcore_task_slot`. -/
inductive EmittedVal where
  | unbound
  | null
  | unit
  | scalar (value : Nat)
  | buffer (generation payload : Nat)
  | handle (child : Nat)
  deriving DecidableEq, BEq, Repr

def resultToVal : EmittedResult → EmittedVal
  | .unit => .unit
  | .i32 v => .scalar v
  | .buffer gen payload => .buffer gen payload

def resultToRunSlot : EmittedResult → RunSlot
  | .unit => .unit
  | .i32 v => .int v
  | .buffer gen payload => .buffer gen payload

def bindEmitted (env : Nat → EmittedVal) (x : Nat) (v : EmittedVal) : Nat → EmittedVal :=
  fun y => if y = x then v else env y

/-- One emitted C statement in a basic block or worker body. -/
inductive EmittedInstr where
  /-- `s_dst.value.scalar = qcore_buffer_read(s_src.value.buffer, context);` -/
  | bufferRead (dst src : Nat)
  /-- `qcore_buffer_drop(s_src.value.buffer, context); s_src.value.buffer = NULL;` -/
  | bufferDrop (src : Nat)
  /-- `s_dst.result = qcore_task_collect(s_handle.handle); s_handle.handle = NULL;` -/
  | taskCollect (dst handle : Nat)
  deriving DecidableEq, BEq, Repr

/-- One emitted C block terminator. -/
inductive EmittedTerm where
  /-- `qcore_buffer_new(value, context)` with null-check branch. -/
  | bufferNew (dst value okBlock errBlock : Nat)
  /-- `qcore_task_start(fn, captures, 1, context, worker)` + `consume(arg)`. -/
  | taskStart (handle worker arg okBlock errBlock : Nat)
  /-- `goto qcore_block_target;` -/
  | goto (target : Nat)
  /-- `return returned;` (followed by `qcore_task_log_result` at root). -/
  | ret (op : TaskOperand)
  deriving DecidableEq, BEq, Repr

structure EmittedBlock where
  instructions : List EmittedInstr
  terminator : EmittedTerm
  deriving DecidableEq, BEq, Repr

structure EmittedWorker where
  instructions : List EmittedInstr
  terminator : EmittedTerm
  deriving DecidableEq, BEq, Repr

structure EmittedProgram where
  workers : List EmittedWorker
  entry : Nat
  blocks : List EmittedBlock
  deriving DecidableEq, BEq, Repr

def emitInstr : TaskInstr → EmittedInstr
  | .readBuffer dst src => .bufferRead dst src
  | .dropBuffer src => .bufferDrop src
  | .joinChild dst handle => .taskCollect dst handle

def emitTerm : TaskTerm → EmittedTerm
  | .tryAlloc dst value okBlock errBlock => .bufferNew dst value okBlock errBlock
  | .trySpawn handle worker arg okBlock errBlock => .taskStart handle worker arg okBlock errBlock
  | .goto target => .goto target
  | .ret op => .ret op

def emitBlock (b : TaskBlock) : EmittedBlock :=
  ⟨b.instructions.map emitInstr, emitTerm b.terminator⟩

def emitWorker (w : WorkerFn) : EmittedWorker :=
  ⟨w.instructions.map emitInstr, emitTerm w.terminator⟩

/-- Emit a lowered `TaskModule` into an `EmittedProgram` modeling the C11 runtime. -/
def emitModule (m : TaskModule) : EmittedProgram :=
  ⟨m.workers.map emitWorker, m.entry, m.blocks.map emitBlock⟩

/-! ## 2. Abstract interleaving semantics (`EmittedState`, `EmittedStep`, `EmittedRun`) -/

/-- Execution phase of a spawned C11 leaf worker thread inside its start record. -/
inductive WorkerPhase where
  | running (instrs : List EmittedInstr) (term : EmittedTerm) (env : Nat → EmittedVal)
  | finished (result : EmittedResult)

/-- `struct qcore_task_start_record` for one live (not yet reclaimed) child thread. -/
structure StartRecord where
  identity : Nat
  workerId : Nat
  phase : WorkerPhase
  events : List BufferedEvent

/-- Control state of the root thread (`identity == 0`). -/
inductive RootControl where
  | enter (fuel : Nat) (bid : Nat)
  | exec (fuel : Nat) (instrs : List EmittedInstr) (term : EmittedTerm)
  | done

/-- Global state of the concurrent emitted C11 task runtime. -/
structure EmittedState where
  control : RootControl
  env : Nat → EmittedVal
  nextGeneration : Nat
  nextChild : Nat
  records : List StartRecord
  liveBuffers : List Nat
  log : List Event

def initialEmittedState (prog : EmittedProgram) : EmittedState :=
  { control := .enter prog.blocks.length prog.entry
    env := fun _ => .unbound
    nextGeneration := 1
    nextChild := 1
    records := []
    liveBuffers := []
    log := [] }

/-- Evaluate a leaf worker's `return` statement on its private slot environment. -/
def evalWorkerReturn (env : Nat → EmittedVal) : TaskOperand → Option EmittedResult
  | .moveSlot src =>
      match env src with
      | .buffer gen val => some (.buffer gen val)
      | _ => none
  | .unit => some .unit
  | .slot src =>
      match env src with
      | .scalar val => some (.i32 val)
      | _ => none
  | .lit val =>
      if val < literalLimit then some (.i32 val) else none

/-- One atomic interleaving step of either the root thread or any running worker
thread. Workers write only to their own `StartRecord.events` and `StartRecord.phase`;
only the root writes to `log`; `rootCollect` requires `WorkerPhase.finished`
(modeling `thrd_join` — join-before-read) and frees the `StartRecord`. -/
inductive EmittedStep (prog : EmittedProgram) : EmittedState → EmittedState → Prop where
  | rootEnter {s : EmittedState} {fuel bid : Nat} {blk : EmittedBlock}
      (hctrl : s.control = .enter (fuel + 1) bid)
      (hblk : prog.blocks[bid]? = some blk) :
      EmittedStep prog s { s with control := .exec fuel blk.instructions blk.terminator }
  | rootRead {s : EmittedState} {fuel dst src gen val : Nat}
      {rest : List EmittedInstr} {term : EmittedTerm}
      (hctrl : s.control = .exec fuel (.bufferRead dst src :: rest) term)
      (hsrc : s.env src = .buffer gen val)
      (hdst : s.env dst = .unbound) :
      EmittedStep prog s
        { s with
          control := .exec fuel rest term
          env := bindEmitted s.env dst (.scalar val)
          log := s.log ++ [logBufferEvent 0 ⟨.read, gen, val⟩] }
  | rootDrop {s : EmittedState} {fuel src gen val : Nat}
      {rest : List EmittedInstr} {term : EmittedTerm}
      (hctrl : s.control = .exec fuel (.bufferDrop src :: rest) term)
      (hsrc : s.env src = .buffer gen val) :
      EmittedStep prog s
        { s with
          control := .exec fuel rest term
          env := bindEmitted s.env src .null
          liveBuffers := s.liveBuffers.filter (· != gen)
          log := s.log ++ [logBufferEvent 0 ⟨.release, gen, 0⟩] }
  | rootCollect {s : EmittedState} {fuel dst h child : Nat}
      {rest : List EmittedInstr} {term : EmittedTerm}
      {before after : List StartRecord} {rec : StartRecord} {res : EmittedResult}
      (hctrl : s.control = .exec fuel (.taskCollect dst h :: rest) term)
      (hh : s.env h = .handle child)
      (hdst : s.env dst = .unbound)
      (hrecs : s.records = before ++ rec :: after)
      (hid : rec.identity = child)
      (hfin : rec.phase = .finished res) :
      EmittedStep prog s
        { s with
          control := .exec fuel rest term
          env := bindEmitted (bindEmitted s.env h .null) dst (resultToVal res)
          records := before ++ after
          log := s.log ++ rec.events.map (logBufferEvent child) ++
            [logResult child res, .joined child] }
  | rootAlloc {s : EmittedState} {fuel dst val okBlock errBlock : Nat}
      (hctrl : s.control = .exec fuel [] (.bufferNew dst val okBlock errBlock))
      (hdst : s.env dst = .unbound)
      (hlim : val < literalLimit) :
      EmittedStep prog s
        { s with
          control := .enter fuel okBlock
          env := bindEmitted s.env dst (.buffer s.nextGeneration val)
          nextGeneration := s.nextGeneration + 1
          liveBuffers := s.nextGeneration :: s.liveBuffers
          log := s.log ++ [logBufferEvent 0 ⟨.acquire, s.nextGeneration, val⟩] }
  | rootStart {s : EmittedState} {fuel h worker arg okBlock errBlock gen val : Nat}
      {wfn : EmittedWorker}
      (hctrl : s.control = .exec fuel [] (.taskStart h worker arg okBlock errBlock))
      (hw : prog.workers[worker]? = some wfn)
      (harg : s.env arg = .buffer gen val)
      (hh : s.env h = .unbound) :
      EmittedStep prog s
        { s with
          control := .enter fuel okBlock
          env := bindEmitted (bindEmitted s.env arg .null) h (.handle s.nextChild)
          nextChild := s.nextChild + 1
          records :=
            { identity := s.nextChild
              workerId := worker
              phase := .running wfn.instructions wfn.terminator
                (bindEmitted (fun _ => .unbound) 0 (.buffer gen val))
              events := [] } :: s.records
          log := s.log ++ [.spawned s.nextChild worker] }
  | rootGoto {s : EmittedState} {fuel target : Nat}
      (hctrl : s.control = .exec fuel [] (.goto target)) :
      EmittedStep prog s { s with control := .enter fuel target }
  | rootReturnLit {s : EmittedState} {fuel val : Nat}
      (hctrl : s.control = .exec fuel [] (.ret (.lit val)))
      (hlim : val < literalLimit) :
      EmittedStep prog s
        { s with
          control := .done
          log := s.log ++ [logResult 0 (.i32 val)] }
  | rootReturnSlot {s : EmittedState} {fuel x val : Nat}
      (hctrl : s.control = .exec fuel [] (.ret (.slot x)))
      (hx : s.env x = .scalar val) :
      EmittedStep prog s
        { s with
          control := .done
          log := s.log ++ [logResult 0 (.i32 val)] }
  | workerRead {s : EmittedState} {before after : List StartRecord} {rec : StartRecord}
      {dst src gen val : Nat} {rest : List EmittedInstr} {term : EmittedTerm}
      {wenv : Nat → EmittedVal}
      (hrecs : s.records = before ++ rec :: after)
      (hphase : rec.phase = .running (.bufferRead dst src :: rest) term wenv)
      (hsrc : wenv src = .buffer gen val)
      (hdst : wenv dst = .unbound) :
      EmittedStep prog s
        { s with
          records := before ++
            { rec with
              phase := .running rest term (bindEmitted wenv dst (.scalar val))
              events := rec.events ++ [⟨.read, gen, val⟩] } :: after }
  | workerDrop {s : EmittedState} {before after : List StartRecord} {rec : StartRecord}
      {src gen val : Nat} {rest : List EmittedInstr} {term : EmittedTerm}
      {wenv : Nat → EmittedVal}
      (hrecs : s.records = before ++ rec :: after)
      (hphase : rec.phase = .running (.bufferDrop src :: rest) term wenv)
      (hsrc : wenv src = .buffer gen val) :
      EmittedStep prog s
        { s with
          records := before ++
            { rec with
              phase := .running rest term (bindEmitted wenv src .null)
              events := rec.events ++ [⟨.release, gen, 0⟩] } :: after
          liveBuffers := s.liveBuffers.filter (· != gen) }
  | workerReturn {s : EmittedState} {before after : List StartRecord} {rec : StartRecord}
      {op : TaskOperand} {wenv : Nat → EmittedVal} {res : EmittedResult}
      (hrecs : s.records = before ++ rec :: after)
      (hphase : rec.phase = .running [] (.ret op) wenv)
      (hret : evalWorkerReturn wenv op = some res) :
      EmittedStep prog s
        { s with records := before ++ { rec with phase := .finished res } :: after }

/-- Reflexive-transitive closure of `EmittedStep`. -/
inductive EmittedSteps (prog : EmittedProgram) : EmittedState → EmittedState → Prop where
  | refl {s : EmittedState} : EmittedSteps prog s s
  | tail {s1 s2 s3 : EmittedState}
      (h12 : EmittedSteps prog s1 s2) (h23 : EmittedStep prog s2 s3) :
      EmittedSteps prog s1 s3

/-- A complete interleaving run of `prog` from `initialEmittedState prog` to a
terminated root state (`s.control = .done`). -/
def EmittedRun (prog : EmittedProgram) (s : EmittedState) : Prop :=
  EmittedSteps prog (initialEmittedState prog) s ∧ s.control = .done

theorem EmittedSteps.trans {prog : EmittedProgram} {s1 s2 s3 : EmittedState}
    (h12 : EmittedSteps prog s1 s2) (h23 : EmittedSteps prog s2 s3) :
    EmittedSteps prog s1 s3 := by
  induction h23 with
  | refl => exact h12
  | tail _ hstep ih => exact .tail ih hstep

theorem EmittedSteps.single {prog : EmittedProgram} {s1 s2 : EmittedState}
    (h : EmittedStep prog s1 s2) : EmittedSteps prog s1 s2 :=
  .tail .refl h

/-! ## 3. Join-before-read operational properties -/

/-- Any `EmittedStep` that logs a `.joined child` event must be a `rootCollect`
of a `StartRecord` that was already in `WorkerPhase.finished`, and reclaims that
record from `s'.records`. -/
theorem emitted_step_collect_requires_finished {prog : EmittedProgram} {s s' : EmittedState}
    {child : Nat} (hstep : EmittedStep prog s s')
    (hnew : Event.joined child ∉ s.log) (hmem : Event.joined child ∈ s'.log) :
    ∃ before rec after res,
      s.records = before ++ rec :: after ∧
      rec.identity = child ∧
      rec.phase = .finished res ∧
      s'.records = before ++ after := by
  cases hstep with
  | rootEnter => exact absurd hmem hnew
  | rootRead =>
      simp only [List.mem_append, List.mem_singleton, logBufferEvent] at hmem
      rcases hmem with h | h
      · exact absurd h hnew
      · cases h
  | rootDrop =>
      simp only [List.mem_append, List.mem_singleton, logBufferEvent] at hmem
      rcases hmem with h | h
      · exact absurd h hnew
      · cases h
  | rootCollect hctrl hh hdst hrecs hid hfin =>
      rename_i fuel dst h c rest term before after rec res
      simp only [List.mem_append, List.mem_map, List.mem_cons, List.not_mem_nil, or_false] at hmem
      rcases hmem with (h | ⟨ev, _, hev⟩) | (h | h)
      · exact absurd h hnew
      · cases ev with
        | mk k g p => cases k <;> simp [logBufferEvent] at hev
      · cases res <;> simp [logResult] at h
      · cases h
        exact ⟨before, rec, after, res, hrecs, hid, hfin, rfl⟩
  | rootAlloc =>
      simp only [List.mem_append, List.mem_singleton, logBufferEvent] at hmem
      rcases hmem with h | h
      · exact absurd h hnew
      · cases h
  | rootStart =>
      simp only [List.mem_append, List.mem_singleton] at hmem
      rcases hmem with h | h
      · exact absurd h hnew
      · cases h
  | rootGoto => exact absurd hmem hnew
  | rootReturnLit =>
      simp only [List.mem_append, List.mem_singleton, logResult] at hmem
      rcases hmem with h | h
      · exact absurd h hnew
      · cases h
  | rootReturnSlot =>
      simp only [List.mem_append, List.mem_singleton, logResult] at hmem
      rcases hmem with h | h
      · exact absurd h hnew
      · cases h
  | workerRead => exact absurd hmem hnew
  | workerDrop => exact absurd hmem hnew
  | workerReturn => exact absurd hmem hnew

/-- No worker thread step modifies `s.log` or `s.control`. -/
theorem emitted_step_worker_preserves_log {prog : EmittedProgram} {s s' : EmittedState}
    (hstep : EmittedStep prog s s') (hneq : s'.log ≠ s.log) :
    s'.control ≠ s.control := by
  cases hstep with
  | rootEnter => exact absurd rfl hneq
  | rootRead hctrl => rw [hctrl]; intro h; cases h
  | rootDrop hctrl => rw [hctrl]; intro h; cases h
  | rootCollect hctrl => rw [hctrl]; intro h; cases h
  | rootAlloc hctrl => rw [hctrl]; intro h; cases h
  | rootStart hctrl => rw [hctrl]; intro h; cases h
  | rootGoto => exact absurd rfl hneq
  | rootReturnLit hctrl => rw [hctrl]; intro h; cases h
  | rootReturnSlot hctrl => rw [hctrl]; intro h; cases h
  | workerRead => exact absurd rfl hneq
  | workerDrop => exact absurd rfl hneq
  | workerReturn => exact absurd rfl hneq

/-! ## 4. General `TaskModule` monitor soundness (`moduleAccepted m → checkOrder t = 0`) -/

private theorem bindCheck_self (env : Nat → CheckSlot) (x : Nat) (v : CheckSlot) :
    bindCheck env x v x = v := by
  simp [bindCheck]

private theorem bindCheck_other (env : Nat → CheckSlot) {x y : Nat} (h : y ≠ x) (v : CheckSlot) :
    bindCheck env x v y = env y := by
  simp [bindCheck, h]

private theorem bindRun_self (env : Nat → RunSlot) (x : Nat) (v : RunSlot) :
    bindRun env x v x = v := by
  simp [bindRun]

private theorem bindRun_other (env : Nat → RunSlot) {x y : Nat} (h : y ≠ x) (v : RunSlot) :
    bindRun env x v y = env y := by
  simp [bindRun, h]

private theorem bindEmitted_self (env : Nat → EmittedVal) (x : Nat) (v : EmittedVal) :
    bindEmitted env x v x = v := by
  simp [bindEmitted]

private theorem bindEmitted_other (env : Nat → EmittedVal) {x y : Nat} (h : y ≠ x)
    (v : EmittedVal) :
    bindEmitted env x v y = env y := by
  simp [bindEmitted, h]

private theorem fresh_append {t es : List Event} {b : Nat} (h : Fresh t b)
    (h' : ∀ e ∈ es, bufferOf e ≠ some b) : Fresh (t ++ es) b := by
  intro e mem
  rcases List.mem_append.mp mem with m | m
  · exact h e m
  · exact h' e m

private theorem unborn_append {t es : List Event} {c : Nat} (h : Unborn t c)
    (h' : ∀ e ∈ es, subjectOf e ≠ some c) : Unborn (t ++ es) c := by
  intro e mem
  rcases List.mem_append.mp mem with m | m
  · exact h e m
  · exact h' e m

private theorem live_append {t es : List Event} {b v : Nat} (h : Live t b v)
    (h' : ∀ k, Event.dropped k b ∉ es) : Live (t ++ es) b v := by
  refine ⟨?_, ?_⟩
  · rcases h.1 with ⟨k, hk⟩
    exact ⟨k, List.mem_append_left es hk⟩
  · intro k mem
    rcases List.mem_append.mp mem with m | m
    · exact h.2 k m
    · exact h' k m

private theorem running_append {t es : List Event} {c : Nat} (h : Running t c)
    (h' : Event.joined c ∉ es) : Running (t ++ es) c := by
  refine ⟨?_, ?_⟩
  · rcases h.1 with ⟨w, hw⟩
    exact ⟨w, List.mem_append_left es hw⟩
  · intro mem
    rcases List.mem_append.mp mem with m | m
    · exact h.2 m
    · exact h' m

private theorem root_acts (t : List Event) : Acting t 0 := fun h => absurd rfl h

/-- Deterministic worker execution in the emitted runtime: executes `instrs` and
`term` from `wenv`, returning the buffered events and `EmittedResult`. -/
def evalWorkerInstrs (wenv : Nat → EmittedVal) :
    List EmittedInstr → Option ((Nat → EmittedVal) × List BufferedEvent)
  | [] => some (wenv, [])
  | .bufferRead dst src :: rest =>
      match wenv src with
      | .buffer gen val =>
          if wenv dst = .unbound then
            match evalWorkerInstrs (bindEmitted wenv dst (.scalar val)) rest with
            | none => none
            | some (wenv', evs) => some (wenv', ⟨.read, gen, val⟩ :: evs)
          else none
      | _ => none
  | .bufferDrop src :: rest =>
      match wenv src with
      | .buffer gen _ =>
          match evalWorkerInstrs (bindEmitted wenv src .null) rest with
          | none => none
          | some (wenv', evs) => some (wenv', ⟨.release, gen, 0⟩ :: evs)
      | _ => none
  | .taskCollect _ _ :: _ => none

def evalWorkerFrom (wenv : Nat → EmittedVal) (instrs : List EmittedInstr) (term : EmittedTerm) :
    Option (List BufferedEvent × EmittedResult) :=
  match evalWorkerInstrs wenv instrs with
  | none => none
  | some (wenv', evs) =>
      match term with
      | .ret op =>
          match evalWorkerReturn wenv' op with
          | none => none
          | some res => some (evs, res)
      | _ => none

/-- Slot-level correspondence for a checked leaf worker: only slot `0` can ever
hold `.buffer`, and every checked slot matches both `RunSlot` and `EmittedVal`. -/
private def WorkerEnvMatch (gen val : Nat) (cst : CheckState) (renv : Nat → RunSlot)
    (wenv : Nat → EmittedVal) : Prop :=
  (∀ x, cst.env x ≠ .unbound → x ∈ cst.names) ∧
  (∀ x, cst.env x = .buffer → x = 0) ∧
  (∀ x, match cst.env x with
    | .unbound => renv x = .unbound ∧ wenv x = .unbound
    | .spent => renv x = .spent ∧ wenv x = .null
    | .unit => renv x = .unit ∧ wenv x = .unit
    | .int => ∃ v, renv x = .int v ∧ wenv x = .scalar v
    | .buffer => renv x = .buffer gen val ∧ wenv x = .buffer gen val
    | .handle _ => False)

private theorem workerEnvMatch_init (gen val : Nat) :
    WorkerEnvMatch gen val workerInitialCheckState
      (bindRun (fun _ => .unbound) 0 (.buffer gen val))
      (bindEmitted (fun _ => .unbound) 0 (.buffer gen val)) := by
  refine ⟨?_, ?_, ?_⟩
  · intro x hx
    by_cases h0 : x = 0
    · subst h0; simp [workerInitialCheckState]
    · simp [workerInitialCheckState, bindCheck, h0] at hx
  · intro x hx
    by_cases h0 : x = 0
    · exact h0
    · simp [workerInitialCheckState, bindCheck, h0] at hx
  · intro x
    by_cases h0 : x = 0
    · subst h0; simp [workerInitialCheckState, bindCheck, bindRun, bindEmitted]
    · simp [workerInitialCheckState, bindCheck, bindRun, bindEmitted, h0]

private theorem workerInstrs_sound {child gen val : Nat} :
    ∀ (instrs : List TaskInstr) (cst cst' : CheckState) (renv : Nat → RunSlot)
      (wenv : Nat → EmittedVal),
      WorkerEnvMatch gen val cst renv wenv →
      checkWorkerInstrs cst instrs = some cst' →
      ∃ renv' wenv' bufs,
        runWorkerInstrs child renv instrs = some (renv', bufs.map (logBufferEvent child)) ∧
        evalWorkerInstrs wenv (instrs.map emitInstr) = some (wenv', bufs) ∧
        WorkerEnvMatch gen val cst' renv' wenv' ∧
        (∀ ev ∈ bufs, ev.generation = gen ∧
          (ev.kind = .read ∧ ev.payload = val ∨ ev.kind = .release)) ∧
        (cst.env 0 = .buffer → cst'.env 0 ≠ .buffer →
          ∃ pre post, bufs = pre ++ ⟨.release, gen, 0⟩ :: post ∧
            (∀ ev ∈ pre, ev.kind = .read ∧ ev.generation = gen ∧ ev.payload = val) ∧
            post = []) ∧
        (cst'.env 0 = .buffer →
          ∀ ev ∈ bufs, ev.kind = .read ∧ ev.generation = gen ∧ ev.payload = val) := by
  intro instrs
  induction instrs with
  | nil =>
      intro cst cst' renv wenv hmatch hchk
      simp only [checkWorkerInstrs, Option.some.injEq] at hchk
      subst hchk
      refine ⟨renv, wenv, [], by simp [runWorkerInstrs], by simp [evalWorkerInstrs], hmatch,
        by simp, fun h1 h2 => absurd h1 h2, by simp⟩
  | cons ins rest ih =>
      intro cst cst' renv wenv hmatch hchk
      simp only [checkWorkerInstrs] at hchk
      cases hstep : checkWorkerInstr cst ins with
      | none => simp [hstep] at hchk
      | some cst1 =>
          simp only [hstep] at hchk
          rcases hmatch with ⟨hnames, honly0, hslots⟩
          cases ins with
          | readBuffer dst src =>
              simp only [checkWorkerInstr] at hstep
              cases hsrc : cst.env src with
              | buffer =>
                  simp only [hsrc] at hstep
                  split at hstep
                  · rename_i hdst
                    cases hstep
                    have hsrc0 : src = 0 := honly0 src hsrc
                    have hsrcM := hslots src
                    rw [hsrc] at hsrcM
                    have hdstM := hslots dst
                    rw [hdst] at hdstM
                    have hne : dst ≠ src := by
                      intro heq; subst heq; rw [hsrc] at hdst; cases hdst
                    have hne0 : dst ≠ 0 := by rw [← hsrc0]; exact hne
                    have hmatch1 : WorkerEnvMatch gen val
                        ⟨dst :: cst.names, bindCheck cst.env dst .int⟩
                        (bindRun renv dst (.int val))
                        (bindEmitted wenv dst (.scalar val)) := by
                      refine ⟨?_, ?_, ?_⟩
                      · intro x hx
                        by_cases hxd : x = dst
                        · subst hxd; simp
                        · simp only [bindCheck, hxd, ↓reduceIte] at hx
                          exact List.mem_cons_of_mem _ (hnames x hx)
                      · intro x hx
                        by_cases hxd : x = dst
                        · subst hxd; simp [bindCheck] at hx
                        · simp only [bindCheck, hxd, ↓reduceIte] at hx
                          exact honly0 x hx
                      · intro x
                        by_cases hxd : x = dst
                        · subst hxd; simp [bindCheck, bindRun, bindEmitted]
                        · simp only [bindCheck, bindRun, bindEmitted, hxd, ↓reduceIte]
                          exact hslots x
                    obtain ⟨renv', wenv', bufs', hrun', heval', hmatch', hall', hdrop', hkeep'⟩ :=
                      ih _ _ _ _ hmatch1 hchk
                    refine ⟨renv', wenv', ⟨.read, gen, val⟩ :: bufs', ?_, ?_, hmatch', ?_, ?_, ?_⟩
                    · simp [runWorkerInstrs, runWorkerInstr, hsrcM.1, hdstM.1, hrun',
                        logBufferEvent]
                    · simp [emitInstr, evalWorkerInstrs, hsrcM.2, hdstM.2, heval']
                    · intro ev hev
                      rcases List.mem_cons.mp hev with rfl | hmem
                      · exact ⟨rfl, Or.inl ⟨rfl, rfl⟩⟩
                      · exact hall' ev hmem
                    · intro h0 h0'
                      have h01 : bindCheck cst.env dst .int 0 = .buffer := by
                        rw [bindCheck_other _ (Ne.symm hne0), h0]
                      obtain ⟨pre, post, hbuf, hpre, hpost⟩ := hdrop' h01 h0'
                      refine ⟨⟨.read, gen, val⟩ :: pre, post, by simp [hbuf], ?_, hpost⟩
                      intro ev hev
                      rcases List.mem_cons.mp hev with rfl | hmem
                      · exact ⟨rfl, rfl, rfl⟩
                      · exact hpre ev hmem
                    · intro h0' ev hev
                      rcases List.mem_cons.mp hev with rfl | hmem
                      · exact ⟨rfl, rfl, rfl⟩
                      · exact hkeep' h0' ev hmem
                  · cases hstep
              | unbound | spent | unit | int | handle _ => simp [hsrc] at hstep
          | dropBuffer src =>
              simp only [checkWorkerInstr] at hstep
              cases hsrc : cst.env src with
              | buffer =>
                  simp only [hsrc, Option.some.injEq] at hstep
                  subst hstep
                  have hsrc0 : src = 0 := honly0 src hsrc
                  subst hsrc0
                  have hsrcM := hslots 0
                  rw [hsrc] at hsrcM
                  have hmatch1 : WorkerEnvMatch gen val
                      ⟨cst.names, bindCheck cst.env 0 .spent⟩
                      (bindRun renv 0 .spent)
                      (bindEmitted wenv 0 .null) := by
                    refine ⟨?_, ?_, ?_⟩
                    · intro x hx
                      by_cases hx0 : x = 0
                      · subst hx0; exact hnames 0 (by simp [hsrc])
                      · simp only [bindCheck, hx0, ↓reduceIte] at hx
                        exact hnames x hx
                    · intro x hx
                      by_cases hx0 : x = 0
                      · subst hx0; simp [bindCheck] at hx
                      · simp only [bindCheck, hx0, ↓reduceIte] at hx
                        exact absurd (honly0 x hx) hx0
                    · intro x
                      by_cases hx0 : x = 0
                      · subst hx0; simp [bindCheck, bindRun, bindEmitted]
                      · simp only [bindCheck, bindRun, bindEmitted, hx0, ↓reduceIte]
                        exact hslots x
                  -- After dropping slot 0, no buffer remains so `rest` must be empty.
                  have hrest_nil : rest = [] := by
                    cases rest with
                    | nil => rfl
                    | cons ins2 rest2 =>
                        simp only [checkWorkerInstrs] at hchk
                        cases ins2 with
                        | readBuffer d s =>
                            simp only [checkWorkerInstr] at hchk
                            cases hs2 : bindCheck cst.env 0 .spent s with
                            | buffer =>
                                by_cases hs0 : s = 0
                                · subst hs0; simp [bindCheck] at hs2
                                · simp only [bindCheck, hs0, ↓reduceIte] at hs2
                                  exact absurd (honly0 s hs2) hs0
                            | unbound | spent | unit | int | handle _ => simp [hs2] at hchk
                        | dropBuffer s =>
                            simp only [checkWorkerInstr] at hchk
                            cases hs2 : bindCheck cst.env 0 .spent s with
                            | buffer =>
                                by_cases hs0 : s = 0
                                · subst hs0; simp [bindCheck] at hs2
                                · simp only [bindCheck, hs0, ↓reduceIte] at hs2
                                  exact absurd (honly0 s hs2) hs0
                            | unbound | spent | unit | int | handle _ => simp [hs2] at hchk
                        | joinChild _ _ => simp [checkWorkerInstr] at hchk
                  subst hrest_nil
                  simp only [checkWorkerInstrs, Option.some.injEq] at hchk
                  subst hchk
                  refine ⟨bindRun renv 0 .spent, bindEmitted wenv 0 .null, [⟨.release, gen, 0⟩],
                    ?_, ?_, hmatch1, ?_, ?_, ?_⟩
                  · simp [runWorkerInstrs, runWorkerInstr, hsrcM.1, logBufferEvent]
                  · simp [emitInstr, evalWorkerInstrs, hsrcM.2]
                  · intro ev hev; simp at hev; subst hev; exact ⟨rfl, Or.inr rfl⟩
                  · intro _ _; exact ⟨[], [], rfl, by simp, rfl⟩
                  · intro h0'; simp [bindCheck] at h0'
              | unbound | spent | unit | int | handle _ => simp [hsrc] at hstep
          | joinChild _ _ => simp [checkWorkerInstr] at hstep

/-- Every checked leaf worker executes deterministically in both `runWorker` and
`evalWorkerFrom`, with identical events (via `logBufferEvent` and `logResult`)
and identical results, releasing its buffer iff `sig ≠ .keep`. -/
theorem checked_worker_sound {w : WorkerFn} {sig : WorkerSig} {child gen val : Nat}
    (hchk : checkWorker w = some sig) :
    ∃ bufs res,
      runWorker w child gen val =
        some (bufs.map (logBufferEvent child) ++ [logResult child res], resultToRunSlot res) ∧
      evalWorkerFrom (bindEmitted (fun _ => .unbound) 0 (.buffer gen val))
        (emitWorker w).instructions (emitWorker w).terminator = some (bufs, res) ∧
      (sig = .keep → res = .buffer gen val ∧
        ∀ ev ∈ bufs, ev.kind = .read ∧ ev.generation = gen ∧ ev.payload = val) ∧
      (sig = .release → res = .unit ∧
        ∃ pre, bufs = pre ++ [⟨.release, gen, 0⟩] ∧
          ∀ ev ∈ pre, ev.kind = .read ∧ ev.generation = gen ∧ ev.payload = val) ∧
      (sig = .yield → (∃ v, res = .i32 v) ∧
        ∃ pre, bufs = pre ++ [⟨.release, gen, 0⟩] ∧
          ∀ ev ∈ pre, ev.kind = .read ∧ ev.generation = gen ∧ ev.payload = val) := by
  unfold checkWorker at hchk
  cases hwi : checkWorkerInstrs workerInitialCheckState w.instructions with
  | none => simp [hwi] at hchk
  | some cst =>
      simp only [hwi] at hchk
      obtain ⟨renv, wenv, bufs, hrunI, hevalI, hmatch, hall, hdrop, hkeep⟩ :=
        workerInstrs_sound (child := child) w.instructions _ _ _ _
          (workerEnvMatch_init gen val) hwi
      rcases hmatch with ⟨hnames, honly0, hslots⟩
      have h0in : 0 ∈ cst.names := by
        -- Slot 0 was in initial names and `checkWorkerInstrs` never removes names.
        have : ∀ (ins : List TaskInstr) (s1 s2 : CheckState),
            0 ∈ s1.names → checkWorkerInstrs s1 ins = some s2 → 0 ∈ s2.names := by
          intro ins
          induction ins with
          | nil => intro s1 s2 h0 h; simp [checkWorkerInstrs] at h; subst h; exact h0
          | cons a r ih =>
              intro s1 s2 h0 h
              simp only [checkWorkerInstrs] at h
              cases ha : checkWorkerInstr s1 a with
              | none => simp [ha] at h
              | some s1' =>
                  simp only [ha] at h
                  apply ih s1' s2 _ h
                  cases a with
                  | readBuffer d s =>
                      simp only [checkWorkerInstr] at ha
                      cases hcs : s1.env s with
                      | buffer =>
                          simp only [hcs] at ha
                          split at ha
                          · cases ha; exact List.mem_cons_of_mem _ h0
                          · cases ha
                      | unbound | spent | unit | int | handle _ => simp [hcs] at ha
                  | dropBuffer s =>
                      simp only [checkWorkerInstr] at ha
                      cases hcs : s1.env s with
                      | buffer =>
                          simp only [hcs, Option.some.injEq] at ha
                          subst ha; exact h0
                      | unbound | spent | unit | int | handle _ => simp [hcs] at ha
                  | joinChild _ _ => simp [checkWorkerInstr] at ha
        exact this w.instructions workerInitialCheckState cst (by simp [workerInitialCheckState]) hwi
      have hinit0 : workerInitialCheckState.env 0 = .buffer := by
        simp [workerInitialCheckState, bindCheck]
      cases hterm : w.terminator with
      | ret op =>
          simp only [hterm] at hchk
          cases op with
          | moveSlot src =>
              simp only at hchk
              cases hsrc : cst.env src with
              | buffer =>
                  simp only [hsrc] at hchk
                  split at hchk
                  · cases hchk
                    have hsrc0 : src = 0 := honly0 src hsrc
                    subst hsrc0
                    have hsrcM := hslots 0
                    rw [hsrc] at hsrcM
                    refine ⟨bufs, .buffer gen val, ?_, ?_, ?_, by simp, by simp⟩
                    · simp [runWorker, hrunI, hterm, hsrcM.1, logResult, resultToRunSlot]
                    · simp [emitWorker, evalWorkerFrom, hevalI, hterm, emitTerm,
                        evalWorkerReturn, hsrcM.2]
                    · intro _
                      exact ⟨rfl, hkeep hsrc⟩
                  · cases hchk
              | unbound | spent | unit | int | handle _ => simp [hsrc] at hchk
          | unit =>
              simp only at hchk
              split at hchk
              · rename_i hdead
                cases hchk
                have hnotbuf : cst.env 0 ≠ .buffer := by
                  intro hbuf
                  have := List.all_eq_true.mp hdead 0 h0in
                  simp [hbuf, CheckSlot.live] at this
                obtain ⟨pre, post, hbuf, hpre, hpost⟩ := hdrop hinit0 hnotbuf
                subst hpost
                refine ⟨bufs, .unit, ?_, ?_, by simp, ?_, by simp⟩
                · simp [runWorker, hrunI, hterm, logResult, resultToRunSlot]
                · simp [emitWorker, evalWorkerFrom, hevalI, hterm, emitTerm, evalWorkerReturn]
                · intro _
                  exact ⟨rfl, pre, hbuf, hpre⟩
              · cases hchk
          | slot src =>
              simp only at hchk
              cases hsrc : cst.env src with
              | int =>
                  simp only [hsrc] at hchk
                  split at hchk
                  · rename_i hdead
                    cases hchk
                    have hsrcM := hslots src
                    rw [hsrc] at hsrcM
                    rcases hsrcM with ⟨v, hrv, hwv⟩
                    have hnotbuf : cst.env 0 ≠ .buffer := by
                      intro hbuf
                      have := List.all_eq_true.mp hdead 0 h0in
                      simp [hbuf, CheckSlot.live] at this
                    obtain ⟨pre, post, hbuf, hpre, hpost⟩ := hdrop hinit0 hnotbuf
                    subst hpost
                    refine ⟨bufs, .i32 v, ?_, ?_, by simp, by simp, ?_⟩
                    · simp [runWorker, hrunI, hterm, hrv, logResult, resultToRunSlot]
                    · simp [emitWorker, evalWorkerFrom, hevalI, hterm, emitTerm,
                        evalWorkerReturn, hwv]
                    · intro _
                      exact ⟨⟨v, rfl⟩, pre, hbuf, hpre⟩
                  · cases hchk
              | unbound | spent | unit | buffer | handle _ => simp [hsrc] at hchk
          | lit v =>
              simp only at hchk
              split at hchk
              · rename_i hcond
                cases hchk
                have hlim : v < literalLimit := of_decide_eq_true (Bool.and_eq_true _ _ |>.mp hcond).1
                have hdead := (Bool.and_eq_true _ _ |>.mp hcond).2
                have hnotbuf : cst.env 0 ≠ .buffer := by
                  intro hbuf
                  have := List.all_eq_true.mp hdead 0 h0in
                  simp [hbuf, CheckSlot.live] at this
                obtain ⟨pre, post, hbuf, hpre, hpost⟩ := hdrop hinit0 hnotbuf
                subst hpost
                refine ⟨bufs, .i32 v, ?_, ?_, by simp, by simp, ?_⟩
                · simp [runWorker, hrunI, hterm, hlim, logResult, resultToRunSlot]
                · simp [emitWorker, evalWorkerFrom, hevalI, hterm, emitTerm,
                    evalWorkerReturn, hlim]
                · intro _
                  exact ⟨⟨v, rfl⟩, pre, hbuf, hpre⟩
              · cases hchk
      | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | goto _ => simp [hterm] at hchk

private theorem checkWorkers_getElem? {workers : List WorkerFn} {sigs : List WorkerSig}
    (h : checkWorkers workers = some sigs) :
    ∀ (i : Nat) (sig : WorkerSig), sigs[i]? = some sig →
      ∃ w, workers[i]? = some w ∧ checkWorker w = some sig := by
  induction workers generalizing sigs with
  | nil =>
      simp only [checkWorkers, Option.some.injEq] at h
      subst h
      intro i sig hi; simp at hi
  | cons w rest ih =>
      simp only [checkWorkers] at h
      cases hw : checkWorker w with
      | none => simp [hw] at h
      | some s =>
          simp only [hw] at h
          cases hr : checkWorkers rest with
          | none => simp [hr] at h
          | some ss =>
              simp only [hr, Option.some.injEq] at h
              subst h
              intro i sig hi
              cases i with
              | zero =>
                  simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
                  subst hi
                  exact ⟨w, rfl, hw⟩
              | succ j =>
                  simp only [List.getElem?_cons_succ] at hi
                  exact ih hr j sig hi

/-- Trace + slot invariant for an arbitrary accepted `TaskModule`. -/
private structure ModuleTraceInv (sigs : List WorkerSig) (cst : CheckState) (rst : RunState)
    (t : List Event) : Prop where
  monitored : Monitored t
  noRootComplete : ∀ o, Event.completed 0 o ∉ t
  boundInNames : ∀ x, cst.env x ≠ .unbound → x ∈ cst.names
  slotsMatch : ∀ x, match cst.env x with
    | .unbound => rst.env x = .unbound
    | .spent => rst.env x = .spent
    | .unit => rst.env x = .unit
    | .int => ∃ v, rst.env x = .int v
    | .buffer => ∃ g v, rst.env x = .buffer g v
    | .handle sig => ∃ c w g v, rst.env x = .handle c w g v ∧ sigs[w]? = some sig
  freshAbove : ∀ g, rst.nextGeneration ≤ g → Fresh t g
  unbornAbove : ∀ c, rst.nextChild ≤ c → Unborn t c
  childPos : 1 ≤ rst.nextChild
  bufLive : ∀ x g v, rst.env x = .buffer g v → Live t g v ∧ g < rst.nextGeneration
  handleLive : ∀ x c w g v, rst.env x = .handle c w g v →
    c ≠ 0 ∧ c < rst.nextChild ∧ Running t c ∧ (∀ o, Event.completed c o ∉ t) ∧
      Live t g v ∧ g < rst.nextGeneration
  bufUnique : ∀ x y g v1 v2, rst.env x = .buffer g v1 → rst.env y = .buffer g v2 → x = y
  handleUnique : ∀ x y c w1 g1 v1 w2 g2 v2,
    rst.env x = .handle c w1 g1 v1 → rst.env y = .handle c w2 g2 v2 → x = y
  handleBufUnique : ∀ x y c1 w1 g v1 c2 w2 v2,
    rst.env x = .handle c1 w1 g v1 → rst.env y = .handle c2 w2 g v2 → x = y
  bufDisjointHandle : ∀ x y g v1 c w v2,
    rst.env x = .buffer g v1 → rst.env y = .handle c w g v2 → False
  allocatedAccounted : ∀ k g v, Event.allocated k g v ∈ t →
    (∃ k', Event.dropped k' g ∈ t) ∨
    (∃ x, rst.env x = .buffer g v) ∨
    (∃ x c w, rst.env x = .handle c w g v)
  spawnedAccounted : ∀ c w, Event.spawned c w ∈ t →
    Event.joined c ∈ t ∨ (∃ x g v, rst.env x = .handle c w g v)

private theorem initial_moduleTraceInv (sigs : List WorkerSig) :
    ModuleTraceInv sigs initialCheckState initialRunState [] where
  monitored := monitored_nil
  noRootComplete := by simp
  boundInNames := by intro x hx; simp [initialCheckState] at hx
  slotsMatch := by intro x; simp [initialCheckState, initialRunState]
  freshAbove := by intro g _ e he; cases he
  unbornAbove := by intro c _ e he; cases he
  childPos := Nat.le_refl 1
  bufLive := by intro x g v h; simp [initialRunState] at h
  handleLive := by intro x c w g v h; simp [initialRunState] at h
  bufUnique := by intro x y g v1 v2 h; simp [initialRunState] at h
  handleUnique := by intro x y c w1 g1 v1 w2 g2 v2 h; simp [initialRunState] at h
  handleBufUnique := by intro x y c1 w1 g v1 c2 w2 v2 h; simp [initialRunState] at h
  bufDisjointHandle := by intro x y g v1 c w v2 h; simp [initialRunState] at h
  allocatedAccounted := by intro k g v h; cases h
  spawnedAccounted := by intro c w h; cases h

private theorem reads_monitored {t : List Event} {c g v : Nat} (mon : Monitored t)
    (hlive : Live t g v) (hact : Acting t c) :
    ∀ (bufs : List BufferedEvent),
      (∀ ev ∈ bufs, ev.kind = .read ∧ ev.generation = g ∧ ev.payload = v) →
      Monitored (t ++ bufs.map (logBufferEvent c)) := by
  intro bufs
  induction bufs generalizing t with
  | nil => intro _; simpa using mon
  | cons ev rest ih =>
      intro hall
      have hev := hall ev List.mem_cons_self
      have hevEq : logBufferEvent c ev = .read c g v := by
        rcases ev with ⟨k, gg, pp⟩
        rcases hev with ⟨rfl, rfl, rfl⟩
        rfl
      have hmon1 : Monitored (t ++ [.read c g v]) :=
        monitored_snoc mon ⟨hlive, hact⟩
      have hlive1 : Live (t ++ [.read c g v]) g v :=
        live_append hlive (by intro k h; simp at h)
      have hact1 : Acting (t ++ [.read c g v]) c := fun hc =>
        running_append (hact hc) (by simp)
      have hmon2 := ih hmon1 hlive1 hact1 (fun e he => hall e (List.mem_cons_of_mem _ he))
      simpa [hevEq, List.append_assoc] using hmon2

private theorem checkEntryInstr_trace_step {workers : List WorkerFn} {sigs : List WorkerSig}
    (hw : checkWorkers workers = some sigs)
    {cst cst' : CheckState} {rst : RunState} {t : List Event} {ins : TaskInstr}
    (inv : ModuleTraceInv sigs cst rst t)
    (hchk : checkEntryInstr cst ins = some cst') :
    ∃ rst' es, runEntryInstr workers rst ins = some (rst', es) ∧
      ModuleTraceInv sigs cst' rst' (t ++ es) := by
  cases ins with
  | readBuffer dst src =>
      simp only [checkEntryInstr] at hchk
      cases hsrc : cst.env src with
      | buffer =>
          simp only [hsrc] at hchk
          split at hchk
          · rename_i hdst
            cases hchk
            have hsrcM := inv.slotsMatch src; rw [hsrc] at hsrcM
            rcases hsrcM with ⟨g, v, hsrcR⟩
            have hdstM := inv.slotsMatch dst; rw [hdst] at hdstM
            have hlive := (inv.bufLive src g v hsrcR).1
            refine ⟨⟨bindRun rst.env dst (.int v), rst.nextGeneration, rst.nextChild⟩,
              [.read 0 g v], ?_, ?_⟩
            · simp [runEntryInstr, hsrcR, hdstM]
            · have hne : ∀ x, rst.env x = .buffer g v → x ≠ dst := by
                intro x hx heq; subst heq; rw [hdstM] at hx; cases hx
              have hdst_not_buf : ∀ g' v', rst.env dst ≠ .buffer g' v' := by
                intro g' v' h; rw [hdstM] at h; cases h
              have hdst_not_h : ∀ c' w' g' v', rst.env dst ≠ .handle c' w' g' v' := by
                intro c' w' g' v' h; rw [hdstM] at h; cases h
              refine
                { monitored := monitored_snoc inv.monitored ⟨hlive, root_acts t⟩
                  noRootComplete := fun o h => by
                    simp only [List.mem_append, List.mem_singleton] at h
                    rcases h with h | h; exact inv.noRootComplete o h; cases h
                  boundInNames := fun x hx => by
                    by_cases hxd : x = dst
                    · subst hxd; simp
                    · simp only [bindCheck, hxd, ↓reduceIte] at hx
                      exact List.mem_cons_of_mem _ (inv.boundInNames x hx)
                  slotsMatch := fun x => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindCheck, bindRun]
                    · simp only [bindCheck, bindRun, hxd, ↓reduceIte]
                      exact inv.slotsMatch x
                  freshAbove := fun g' hg' => fresh_append (inv.freshAbove g' hg') (by
                    intro e he; simp at he; subst he
                    have hlt := (inv.bufLive src g v hsrcR).2
                    dsimp only at hg'
                    simp [bufferOf, Option.some.injEq]; omega)
                  unbornAbove := fun c' hc' => unborn_append (inv.unbornAbove c' hc') (by
                    intro e he; simp at he; subst he; simp [subjectOf])
                  childPos := inv.childPos
                  bufLive := fun x g' v' hx => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindRun] at hx
                    · simp only [bindRun, hxd, ↓reduceIte] at hx
                      exact ⟨live_append (inv.bufLive x g' v' hx).1 (by intro k h; simp at h),
                        (inv.bufLive x g' v' hx).2⟩
                  handleLive := fun x c' w' g' v' hx => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindRun] at hx
                    · simp only [bindRun, hxd, ↓reduceIte] at hx
                      have hl := inv.handleLive x c' w' g' v' hx
                      exact ⟨hl.1, hl.2.1, running_append hl.2.2.1 (by simp),
                        (fun o h => by
                          simp only [List.mem_append, List.mem_singleton] at h
                          rcases h with h | h
                          · exact hl.2.2.2.1 o h
                          · cases h),
                        live_append hl.2.2.2.2.1 (by intro k h; simp at h), hl.2.2.2.2.2⟩
                  bufUnique := fun x y g' v1 v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindRun] at hx
                    · by_cases hyd : y = dst
                      · subst hyd; simp [bindRun] at hy
                      · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                        exact inv.bufUnique x y g' v1 v2 hx hy
                  handleUnique := fun x y c' w1 g1 v1 w2 g2 v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindRun] at hx
                    · by_cases hyd : y = dst
                      · subst hyd; simp [bindRun] at hy
                      · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                        exact inv.handleUnique x y c' w1 g1 v1 w2 g2 v2 hx hy
                  handleBufUnique := fun x y c1 w1 g' v1 c2 w2 v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindRun] at hx
                    · by_cases hyd : y = dst
                      · subst hyd; simp [bindRun] at hy
                      · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                        exact inv.handleBufUnique x y c1 w1 g' v1 c2 w2 v2 hx hy
                  bufDisjointHandle := fun x y g' v1 c' w' v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst hxd; simp [bindRun] at hx
                    · by_cases hyd : y = dst
                      · subst hyd; simp [bindRun] at hy
                      · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                        exact inv.bufDisjointHandle x y g' v1 c' w' v2 hx hy
                  allocatedAccounted := fun k g' v' hmem => by
                    simp only [List.mem_append, List.mem_singleton] at hmem
                    rcases hmem with hmem | hmem
                    · rcases inv.allocatedAccounted k g' v' hmem with ⟨k', hk'⟩ | ⟨x, hx⟩ | ⟨x, c', w', hx⟩
                      · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
                      · exact Or.inr (Or.inl ⟨x, by
                          have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_buf g' v' hx
                          simp [bindRun, hxd, hx]⟩)
                      · exact Or.inr (Or.inr ⟨x, c', w', by
                          have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_h c' w' g' v' hx
                          simp [bindRun, hxd, hx]⟩)
                    · cases hmem
                  spawnedAccounted := fun c' w' hmem => by
                    simp only [List.mem_append, List.mem_singleton] at hmem
                    rcases hmem with hmem | hmem
                    · rcases inv.spawnedAccounted c' w' hmem with hj | ⟨x, g', v', hx⟩
                      · exact Or.inl (List.mem_append_left _ hj)
                      · exact Or.inr ⟨x, g', v', by
                          have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_h c' w' g' v' hx
                          simp [bindRun, hxd, hx]⟩
                    · cases hmem }
          · cases hchk
      | unbound | spent | unit | int | handle _ => simp [hsrc] at hchk
  | dropBuffer src =>
      simp only [checkEntryInstr] at hchk
      cases hsrc : cst.env src with
      | buffer =>
          simp only [hsrc, Option.some.injEq] at hchk
          subst hchk
          have hsrcM := inv.slotsMatch src; rw [hsrc] at hsrcM
          rcases hsrcM with ⟨g, v, hsrcR⟩
          have hlive := (inv.bufLive src g v hsrcR).1
          refine ⟨⟨bindRun rst.env src .spent, rst.nextGeneration, rst.nextChild⟩,
            [.dropped 0 g], ?_, ?_⟩
          · simp [runEntryInstr, hsrcR]
          · refine
              { monitored := monitored_snoc inv.monitored ⟨⟨v, hlive⟩, root_acts t⟩
                noRootComplete := fun o h => by
                  simp only [List.mem_append, List.mem_singleton] at h
                  rcases h with h | h
                  · exact inv.noRootComplete o h
                  · cases h
                boundInNames := fun x hx => by
                  by_cases hxs : x = src
                  · subst x; exact inv.boundInNames src (by simp [hsrc])
                  · simp only [bindCheck, hxs, ↓reduceIte] at hx
                    exact inv.boundInNames x hx
                slotsMatch := fun x => by
                  by_cases hxs : x = src
                  · subst x; simp [bindCheck, bindRun]
                  · simp only [bindCheck, bindRun, hxs, ↓reduceIte]
                    exact inv.slotsMatch x
                freshAbove := fun g' hg' => fresh_append (inv.freshAbove g' hg') (by
                  intro e he; simp at he; subst he
                  have hlt := (inv.bufLive src g v hsrcR).2
                  dsimp only at hg'
                  simp [bufferOf, Option.some.injEq]; omega)
                unbornAbove := fun c' hc' => unborn_append (inv.unbornAbove c' hc') (by
                  intro e he; simp at he; subst he; simp [subjectOf])
                childPos := inv.childPos
                bufLive := fun x g' v' hx => by
                  by_cases hxs : x = src
                  · subst x; simp [bindRun] at hx
                  · simp only [bindRun, hxs, ↓reduceIte] at hx
                    have hneq : g' ≠ g := fun heq => by
                      subst heq; exact hxs (inv.bufUnique x src g' v' v hx hsrcR)
                    exact ⟨live_append (inv.bufLive x g' v' hx).1 (by
                      intro k h; simp at h; exact hneq h.2),
                      (inv.bufLive x g' v' hx).2⟩
                handleLive := fun x c' w' g' v' hx => by
                  by_cases hxs : x = src
                  · subst x; simp [bindRun] at hx
                  · simp only [bindRun, hxs, ↓reduceIte] at hx
                    have hneq : g' ≠ g := fun heq => by
                      subst heq; exact inv.bufDisjointHandle src x g' v c' w' v' hsrcR hx
                    have hl := inv.handleLive x c' w' g' v' hx
                    exact ⟨hl.1, hl.2.1, running_append hl.2.2.1 (by simp),
                      (fun o h => by
                        simp only [List.mem_append, List.mem_singleton] at h
                        rcases h with h | h
                        · exact hl.2.2.2.1 o h
                        · cases h),
                      live_append hl.2.2.2.2.1 (by intro k h; simp at h; exact hneq h.2),
                      hl.2.2.2.2.2⟩
                bufUnique := fun x y g' v1 v2 hx hy => by
                  by_cases hxs : x = src
                  · subst hxs; simp [bindRun] at hx
                  · by_cases hys : y = src
                    · subst hys; simp [bindRun] at hy
                    · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                      exact inv.bufUnique x y g' v1 v2 hx hy
                handleUnique := fun x y c' w1 g1 v1 w2 g2 v2 hx hy => by
                  by_cases hxs : x = src
                  · subst hxs; simp [bindRun] at hx
                  · by_cases hys : y = src
                    · subst hys; simp [bindRun] at hy
                    · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                      exact inv.handleUnique x y c' w1 g1 v1 w2 g2 v2 hx hy
                handleBufUnique := fun x y c1 w1 g' v1 c2 w2 v2 hx hy => by
                  by_cases hxs : x = src
                  · subst hxs; simp [bindRun] at hx
                  · by_cases hys : y = src
                    · subst hys; simp [bindRun] at hy
                    · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                      exact inv.handleBufUnique x y c1 w1 g' v1 c2 w2 v2 hx hy
                bufDisjointHandle := fun x y g' v1 c' w' v2 hx hy => by
                  by_cases hxs : x = src
                  · subst hxs; simp [bindRun] at hx
                  · by_cases hys : y = src
                    · subst hys; simp [bindRun] at hy
                    · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                      exact inv.bufDisjointHandle x y g' v1 c' w' v2 hx hy
                allocatedAccounted := fun k g' v' hmem => by
                  simp only [List.mem_append, List.mem_singleton] at hmem
                  rcases hmem with hmem | hmem
                  · rcases inv.allocatedAccounted k g' v' hmem with ⟨k', hk'⟩ | ⟨x, hx⟩ | ⟨x, c', w', hx⟩
                    · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
                    · by_cases hxs : x = src
                      · subst hxs
                        rw [hsrcR] at hx; cases hx
                        exact Or.inl ⟨0, by simp⟩
                      · exact Or.inr (Or.inl ⟨x, by simp [bindRun, hxs, hx]⟩)
                    · exact Or.inr (Or.inr ⟨x, c', w', by
                        have hxs : x ≠ src := fun e => by
                          subst e; rw [hsrcR] at hx; cases hx
                        simp [bindRun, hxs, hx]⟩)
                  · cases hmem
                spawnedAccounted := fun c' w' hmem => by
                  simp only [List.mem_append, List.mem_singleton] at hmem
                  rcases hmem with hmem | hmem
                  · rcases inv.spawnedAccounted c' w' hmem with hj | ⟨x, g', v', hx⟩
                    · exact Or.inl (List.mem_append_left _ hj)
                    · exact Or.inr ⟨x, g', v', by
                        have hxs : x ≠ src := fun e => by
                          subst e; rw [hsrcR] at hx; cases hx
                        simp [bindRun, hxs, hx]⟩
                  · cases hmem }
      | unbound | spent | unit | int | handle _ => simp [hsrc] at hchk
  | joinChild dst h =>
      simp only [checkEntryInstr] at hchk
      cases hh : cst.env h with
      | handle sig =>
          simp only [hh] at hchk
          split at hchk
          · rename_i hdst
            cases hchk
            have hhM := inv.slotsMatch h; rw [hh] at hhM
            rcases hhM with ⟨c, widx, g, v, hhR, hsigw⟩
            have hdstM := inv.slotsMatch dst; rw [hdst] at hdstM
            have hne_dh : dst ≠ h := by
              intro e; subst e; rw [hh] at hdst; cases hdst
            obtain ⟨wfn, hwfn, hchkW⟩ := checkWorkers_getElem? hw widx sig hsigw
            obtain ⟨bufs, res, hrunW, _, hkeepW, hrelW, hyieldW⟩ :=
              checked_worker_sound (child := c) (gen := g) (val := v) hchkW
            have hhl := inv.handleLive h c widx g v hhR
            rcases hhl with ⟨hc0, hclt, hrunC, hnoCompC, hliveG, hglt⟩
            have hactC : Acting t c := fun _ => hrunC
            let wEvs := bufs.map (logBufferEvent c) ++ [logResult c res]
            let es := wEvs ++ [.joined c]
            -- Prove `Monitored (t ++ es)` and properties of `wEvs` by cases on `sig`.
            have hbufEvs : ∀ ev ∈ bufs, ev.generation = g ∧
                ((ev.kind = .read ∧ ev.payload = v) ∨ ev.kind = .release) := by
              cases sig with
              | keep =>
                  intro ev hev
                  have hk := (hkeepW rfl).2 ev hev
                  exact ⟨hk.2.1, Or.inl ⟨hk.1, hk.2.2⟩⟩
              | release =>
                  obtain ⟨pre, hbuf, hpre⟩ := (hrelW rfl).2
                  intro ev hev
                  rw [hbuf] at hev
                  simp only [List.mem_append, List.mem_singleton] at hev
                  rcases hev with hev | rfl
                  · have hp := hpre ev hev
                    exact ⟨hp.2.1, Or.inl ⟨hp.1, hp.2.2⟩⟩
                  · exact ⟨rfl, Or.inr rfl⟩
              | yield =>
                  obtain ⟨pre, hbuf, hpre⟩ := (hyieldW rfl).2
                  intro ev hev
                  rw [hbuf] at hev
                  simp only [List.mem_append, List.mem_singleton] at hev
                  rcases hev with hev | rfl
                  · have hp := hpre ev hev
                    exact ⟨hp.2.1, Or.inl ⟨hp.1, hp.2.2⟩⟩
                  · exact ⟨rfl, Or.inr rfl⟩
            have hmonW : Monitored (t ++ wEvs) := by
              cases sig with
              | keep =>
                  rcases hkeepW rfl with ⟨rfl, hreads⟩
                  have h1 := reads_monitored inv.monitored hliveG hactC bufs hreads
                  have hnoC1 : ∀ o, Event.completed c o ∉ t ++ bufs.map (logBufferEvent c) := by
                    intro o hm
                    simp only [List.mem_append, List.mem_map] at hm
                    rcases hm with hm | ⟨ev, hev, heq⟩
                    · exact hnoCompC o hm
                    · have := (hreads ev hev).1
                      cases ev with | mk k _ _ => cases this; simp [logBufferEvent] at heq
                  have hact1 : Acting (t ++ bufs.map (logBufferEvent c)) c := fun _ =>
                    running_append hrunC (by
                      simp only [List.mem_map]; rintro ⟨ev, hev, heq⟩
                      have := (hreads ev hev).1
                      cases ev with | mk k _ _ => cases this; simp [logBufferEvent] at heq)
                  have hlive1 : Live (t ++ bufs.map (logBufferEvent c)) g v :=
                    live_append hliveG (by
                      intro k hm; simp only [List.mem_map] at hm
                      rcases hm with ⟨ev, hev, heq⟩
                      have := (hreads ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq)
                  have h2 := monitored_snoc h1 (e := .completed c (.buffer g))
                    ⟨hnoC1, hact1, fun b hb => by cases hb; exact ⟨v, hlive1⟩⟩
                  simpa [wEvs, logResult, List.append_assoc] using h2
              | release =>
                  rcases hrelW rfl with ⟨rfl, pre, hbuf, hpre⟩
                  have h1 := reads_monitored inv.monitored hliveG hactC pre hpre
                  have hlive1 : Live (t ++ pre.map (logBufferEvent c)) g v :=
                    live_append hliveG (by
                      intro k hm; simp only [List.mem_map] at hm
                      rcases hm with ⟨ev, hev, heq⟩
                      have := (hpre ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq)
                  have hact1 : Acting (t ++ pre.map (logBufferEvent c)) c := fun _ =>
                    running_append hrunC (by
                      simp only [List.mem_map]; rintro ⟨ev, hev, heq⟩
                      have := (hpre ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq)
                  have h2 := monitored_snoc h1 (e := .dropped c g) ⟨⟨v, hlive1⟩, hact1⟩
                  have hnoC2 : ∀ o, Event.completed c o ∉ t ++ pre.map (logBufferEvent c) ++ [.dropped c g] := by
                    intro o hm
                    simp only [List.mem_append, List.mem_map, List.mem_singleton] at hm
                    rcases hm with (hm | ⟨ev, hev, heq⟩) | hm
                    · exact hnoCompC o hm
                    · have := (hpre ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq
                    · cases hm
                  have hact2 : Acting (t ++ pre.map (logBufferEvent c) ++ [.dropped c g]) c := fun _ =>
                    running_append (hact1 hc0) (by simp)
                  have h3 := monitored_snoc h2 (e := .completed c .unit)
                    ⟨hnoC2, hact2, fun _ hb => by cases hb⟩
                  simpa [wEvs, hbuf, logBufferEvent, logResult, List.append_assoc] using h3
              | yield =>
                  rcases hyieldW rfl with ⟨⟨rv, rfl⟩, pre, hbuf, hpre⟩
                  have h1 := reads_monitored inv.monitored hliveG hactC pre hpre
                  have hlive1 : Live (t ++ pre.map (logBufferEvent c)) g v :=
                    live_append hliveG (by
                      intro k hm; simp only [List.mem_map] at hm
                      rcases hm with ⟨ev, hev, heq⟩
                      have := (hpre ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq)
                  have hact1 : Acting (t ++ pre.map (logBufferEvent c)) c := fun _ =>
                    running_append hrunC (by
                      simp only [List.mem_map]; rintro ⟨ev, hev, heq⟩
                      have := (hpre ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq)
                  have h2 := monitored_snoc h1 (e := .dropped c g) ⟨⟨v, hlive1⟩, hact1⟩
                  have hnoC2 : ∀ o, Event.completed c o ∉ t ++ pre.map (logBufferEvent c) ++ [.dropped c g] := by
                    intro o hm
                    simp only [List.mem_append, List.mem_map, List.mem_singleton] at hm
                    rcases hm with (hm | ⟨ev, hev, heq⟩) | hm
                    · exact hnoCompC o hm
                    · have := (hpre ev hev).1
                      cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq
                    · cases hm
                  have hact2 : Acting (t ++ pre.map (logBufferEvent c) ++ [.dropped c g]) c := fun _ =>
                    running_append (hact1 hc0) (by simp)
                  have h3 := monitored_snoc h2 (e := .completed c (.i32 rv))
                    ⟨hnoC2, hact2, fun _ hb => by cases hb⟩
                  simpa [wEvs, hbuf, logBufferEvent, logResult, List.append_assoc] using h3
            have hrunC_after : Running (t ++ wEvs) c :=
              running_append hrunC (by
                simp only [wEvs, List.mem_append, List.mem_map, List.mem_singleton]
                rintro (⟨ev, hev, heq⟩ | heq)
                · rcases hbufEvs ev hev with ⟨_, ⟨hk, _⟩ | hk⟩ <;>
                    cases ev with | mk k _ _ => cases hk; simp [logBufferEvent] at heq
                · cases res <;> simp [logResult] at heq)
            have hcompC_after : ∃ o, Event.completed c o ∈ t ++ wEvs := by
              cases res with
              | unit => exact ⟨.unit, by simp [wEvs, logResult]⟩
              | i32 rv => exact ⟨.i32 rv, by simp [wEvs, logResult]⟩
              | buffer gg _ => exact ⟨.buffer gg, by simp [wEvs, logResult]⟩
            have hmonAll : Monitored (t ++ es) := by
              simpa [es, List.append_assoc] using
                monitored_snoc hmonW (e := .joined c) ⟨hc0, hrunC_after, hcompC_after⟩
            have hresSlotMatch : match workerResultSlot sig with
                | .buffer => resultToRunSlot res = .buffer g v
                | .unit => resultToRunSlot res = .unit
                | .int => ∃ rv, resultToRunSlot res = .int rv
                | _ => False := by
              cases sig with
              | keep => rcases hkeepW rfl with ⟨rfl, _⟩; rfl
              | release => rcases hrelW rfl with ⟨rfl, _⟩; rfl
              | yield => rcases hyieldW rfl with ⟨⟨rv, rfl⟩, _⟩; exact ⟨rv, rfl⟩
            have hresNoHandle : ∀ c' w' g' v', resultToRunSlot res ≠ .handle c' w' g' v' := by
              cases res <;> simp [resultToRunSlot]
            have hresBufEq : ∀ g' v', resultToRunSlot res = .buffer g' v' → g' = g ∧ v' = v ∧ sig = .keep := by
              cases sig with
              | keep =>
                  rcases hkeepW rfl with ⟨rfl, _⟩
                  intro g' v' hq; simp [resultToRunSlot] at hq; exact ⟨hq.1.symm, hq.2.symm, rfl⟩
              | release =>
                  rcases hrelW rfl with ⟨rfl, _⟩
                  intro g' v' hq; simp [resultToRunSlot] at hq
              | yield =>
                  rcases hyieldW rfl with ⟨⟨rv, rfl⟩, _⟩
                  intro g' v' hq; simp [resultToRunSlot] at hq
            have hes_buf : ∀ e ∈ es, ∀ b, bufferOf e = some b → b = g := by
              intro e he b hb
              simp only [es, wEvs, List.mem_append, List.mem_map, List.mem_singleton] at he
              rcases he with (⟨ev, hev, rfl⟩ | rfl) | rfl
              · rcases hbufEvs ev hev with ⟨hgen, ⟨hk, _⟩ | hk⟩ <;>
                  cases ev with | mk k gg pp =>
                    cases hk; simp only [logBufferEvent, bufferOf, Option.some.injEq] at hb
                    dsimp only at hgen; omega
              · cases sig with
                | keep =>
                    rcases hkeepW rfl with ⟨rfl, _⟩
                    simp [logResult, bufferOf] at hb; exact hb.symm
                | release =>
                    rcases hrelW rfl with ⟨rfl, _⟩
                    simp [logResult, bufferOf] at hb
                | yield =>
                    rcases hyieldW rfl with ⟨⟨rv, rfl⟩, _⟩
                    simp [logResult, bufferOf] at hb
              · simp [bufferOf] at hb
            have hes_subj : ∀ e ∈ es, ∀ c', subjectOf e = some c' → c' = c := by
              intro e he c' hc'
              simp only [es, wEvs, List.mem_append, List.mem_map, List.mem_singleton] at he
              rcases he with (⟨ev, hev, rfl⟩ | rfl) | rfl
              · rcases hbufEvs ev hev with ⟨_, ⟨hk, _⟩ | hk⟩ <;>
                  cases ev with | mk k _ _ => cases hk; simp [logBufferEvent, subjectOf, hc0] at hc'; exact hc'.symm
              · cases res <;> simp [logResult, subjectOf, hc0] at hc' <;> exact hc'.symm
              · simp [subjectOf] at hc'; exact hc'.symm
            have hes_no_drop_ne : ∀ k g', g' ≠ g → Event.dropped k g' ∉ es := by
              intro k g' hne hm
              exact hne (hes_buf _ hm g' rfl)
            have hes_no_join_ne : ∀ c', c' ≠ c → Event.joined c' ∉ es := by
              intro c' hne hm
              exact hne (hes_subj _ hm c' rfl)
            have hes_no_comp_ne : ∀ c' o, c' ≠ c → Event.completed c' o ∉ es := by
              intro c' o hne hm
              simp only [es, wEvs, List.mem_append, List.mem_map, List.mem_singleton] at hm
              rcases hm with (⟨ev, hev, heq⟩ | heq) | heq
              · rcases hbufEvs ev hev with ⟨_, ⟨hk, _⟩ | hk⟩ <;>
                  cases ev with | mk kk _ _ => cases hk; simp [logBufferEvent] at heq
              · cases res with
                | unit => simp only [logResult, Event.completed.injEq] at heq; exact hne heq.1
                | i32 _ => simp only [logResult, Event.completed.injEq] at heq; exact hne heq.1
                | buffer _ _ => simp only [logResult, Event.completed.injEq] at heq; exact hne heq.1
              · cases heq
            have hes_no_alloc : ∀ k g' v', Event.allocated k g' v' ∉ es := by
              intro k g' v' hm
              simp only [es, wEvs, List.mem_append, List.mem_map, List.mem_singleton] at hm
              rcases hm with (⟨ev, hev, heq⟩ | heq) | heq
              · rcases hbufEvs ev hev with ⟨_, ⟨hk, _⟩ | hk⟩ <;>
                  cases ev with | mk kk _ _ => cases hk; simp [logBufferEvent] at heq
              · cases res <;> simp [logResult] at heq
              · cases heq
            have hes_no_spawn : ∀ c' w', Event.spawned c' w' ∉ es := by
              intro c' w' hm
              simp only [es, wEvs, List.mem_append, List.mem_map, List.mem_singleton] at hm
              rcases hm with (⟨ev, hev, heq⟩ | heq) | heq
              · rcases hbufEvs ev hev with ⟨_, ⟨hk, _⟩ | hk⟩ <;>
                  cases ev with | mk kk _ _ => cases hk; simp [logBufferEvent] at heq
              · cases res <;> simp [logResult] at heq
              · cases heq
            have hdst_not_buf : ∀ g' v', rst.env dst ≠ .buffer g' v' := by
              intro g' v' hm; rw [hdstM] at hm; cases hm
            have hdst_not_h : ∀ c' w' g' v', rst.env dst ≠ .handle c' w' g' v' := by
              intro c' w' g' v' hm; rw [hdstM] at hm; cases hm
            let env' := bindRun (bindRun rst.env h .spent) dst (resultToRunSlot res)
            refine ⟨⟨env', rst.nextGeneration, rst.nextChild⟩, es, ?_, ?_⟩
            · simp [runEntryInstr, hhR, hdstM, hwfn, hrunW, es, wEvs, env']
            · refine
                { monitored := hmonAll
                  noRootComplete := fun o hm => by
                    simp only [List.mem_append] at hm
                    rcases hm with hm | hm
                    · exact inv.noRootComplete o hm
                    · exact hes_no_comp_ne 0 o (Ne.symm hc0) hm
                  boundInNames := fun x hx => by
                    by_cases hxd : x = dst
                    · subst x; simp
                    · simp only [bindCheck, hxd, ↓reduceIte] at hx
                      by_cases hxh : x = h
                      · subst x; exact List.mem_cons_of_mem _ (inv.boundInNames h (by simp [hh]))
                      · simp only [hxh, ↓reduceIte] at hx
                        exact List.mem_cons_of_mem _ (inv.boundInNames x hx)
                  slotsMatch := fun x => by
                    by_cases hxd : x = dst
                    · subst x
                      simp only [bindCheck_self, env', bindRun_self]
                      cases sig with
                      | keep =>
                          simp only [workerResultSlot] at hresSlotMatch ⊢
                          exact ⟨g, v, hresSlotMatch⟩
                      | release =>
                          simp only [workerResultSlot] at hresSlotMatch ⊢
                          exact hresSlotMatch
                      | yield =>
                          simp only [workerResultSlot] at hresSlotMatch ⊢
                          exact hresSlotMatch
                    · by_cases hxh : x = h
                      · subst x; simp [bindCheck, env', bindRun, hxd]
                      · simp only [bindCheck, env', bindRun, hxd, hxh, ↓reduceIte]
                        exact inv.slotsMatch x
                  freshAbove := fun g' hg' => fresh_append (inv.freshAbove g' hg') (fun e he hbe => by
                    have := hes_buf e he g' hbe; dsimp only at hg'; omega)
                  unbornAbove := fun c' hc' => unborn_append (inv.unbornAbove c' hc') (fun e he hse => by
                    have := hes_subj e he c' hse; dsimp only at hc'; omega)
                  childPos := inv.childPos
                  bufLive := fun x g' v' hx => by
                    by_cases hxd : x = dst
                    · subst x
                      simp only [env', bindRun_self] at hx
                      obtain ⟨rfl, rfl, hsigK⟩ := hresBufEq g' v' hx
                      subst hsigK
                      refine ⟨live_append hliveG (fun k hm => ?_), hglt⟩
                      simp only [es, wEvs, List.mem_append, List.mem_map, List.mem_singleton] at hm
                      rcases hm with (⟨ev, hev, heq⟩ | heq) | heq
                      · have := ((hkeepW rfl).2 ev hev).1
                        cases ev with | mk kk _ _ => cases this; simp [logBufferEvent] at heq
                      · rcases hkeepW rfl with ⟨rfl, _⟩; simp [logResult] at heq
                      · cases heq
                    · by_cases hxh : x = h
                      · subst x; simp [env', bindRun, hxd] at hx
                      · simp only [env', bindRun, hxd, hxh, ↓reduceIte] at hx
                        have hneq : g' ≠ g := fun e => by
                          subst e; exact inv.bufDisjointHandle x h g' v' c widx v hx hhR
                        exact ⟨live_append (inv.bufLive x g' v' hx).1 (fun k => hes_no_drop_ne k g' hneq),
                          (inv.bufLive x g' v' hx).2⟩
                  handleLive := fun x c' w' g' v' hx => by
                    by_cases hxd : x = dst
                    · subst x; simp only [env', bindRun_self] at hx
                      exact absurd hx (hresNoHandle c' w' g' v')
                    · by_cases hxh : x = h
                      · subst x; simp [env', bindRun, hxd] at hx
                      · simp only [env', bindRun, hxd, hxh, ↓reduceIte] at hx
                        have hneqC : c' ≠ c := fun e => by
                          subst e; exact hxh (inv.handleUnique x h c' w' g' v' widx g v hx hhR)
                        have hneqG : g' ≠ g := fun e => by
                          subst e; exact hxh (inv.handleBufUnique x h c' w' g' v' c widx v hx hhR)
                        have hl := inv.handleLive x c' w' g' v' hx
                        exact ⟨hl.1, hl.2.1,
                          running_append hl.2.2.1 (hes_no_join_ne c' hneqC),
                          (fun o hm => by
                            simp only [List.mem_append] at hm
                            rcases hm with hm | hm
                            · exact hl.2.2.2.1 o hm
                            · exact hes_no_comp_ne c' o hneqC hm),
                          live_append hl.2.2.2.2.1 (fun k => hes_no_drop_ne k g' hneqG),
                          hl.2.2.2.2.2⟩
                  bufUnique := fun x y g' v1 v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst x
                      simp only [env', bindRun_self] at hx
                      obtain ⟨rfl, _, _⟩ := hresBufEq g' v1 hx
                      by_cases hyd : y = dst
                      · exact hyd.symm
                      · by_cases hyh : y = h
                        · subst y; simp [env', bindRun, hyd] at hy
                        · simp only [env', bindRun, hyd, hyh, ↓reduceIte] at hy
                          exact False.elim (inv.bufDisjointHandle y h g' v2 c widx v hy hhR)
                    · by_cases hyd : y = dst
                      · subst y
                        simp only [env', bindRun_self] at hy
                        obtain ⟨rfl, _, _⟩ := hresBufEq g' v2 hy
                        by_cases hxh : x = h
                        · subst x; simp [env', bindRun, hxd] at hx
                        · simp only [env', bindRun, hxd, hxh, ↓reduceIte] at hx
                          exact False.elim (inv.bufDisjointHandle x h g' v1 c widx v hx hhR)
                      · by_cases hxh : x = h
                        · subst hxh; simp [env', bindRun, hxd] at hx
                        · by_cases hyh : y = h
                          · subst hyh; simp [env', bindRun, hyd] at hy
                          · simp only [env', bindRun, hxd, hyd, hxh, hyh, ↓reduceIte] at hx hy
                            exact inv.bufUnique x y g' v1 v2 hx hy
                  handleUnique := fun x y c' w1 g1 v1 w2 g2 v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst hxd; simp only [env', bindRun_self] at hx
                      exact absurd hx (hresNoHandle _ _ _ _)
                    · by_cases hyd : y = dst
                      · subst hyd; simp only [env', bindRun_self] at hy
                        exact absurd hy (hresNoHandle _ _ _ _)
                      · by_cases hxh : x = h
                        · subst hxh; simp [env', bindRun, hxd] at hx
                        · by_cases hyh : y = h
                          · subst hyh; simp [env', bindRun, hyd] at hy
                          · simp only [env', bindRun, hxd, hyd, hxh, hyh, ↓reduceIte] at hx hy
                            exact inv.handleUnique x y c' w1 g1 v1 w2 g2 v2 hx hy
                  handleBufUnique := fun x y c1 w1 g' v1 c2 w2 v2 hx hy => by
                    by_cases hxd : x = dst
                    · subst hxd; simp only [env', bindRun_self] at hx
                      exact absurd hx (hresNoHandle _ _ _ _)
                    · by_cases hyd : y = dst
                      · subst hyd; simp only [env', bindRun_self] at hy
                        exact absurd hy (hresNoHandle _ _ _ _)
                      · by_cases hxh : x = h
                        · subst hxh; simp [env', bindRun, hxd] at hx
                        · by_cases hyh : y = h
                          · subst hyh; simp [env', bindRun, hyd] at hy
                          · simp only [env', bindRun, hxd, hyd, hxh, hyh, ↓reduceIte] at hx hy
                            exact inv.handleBufUnique x y c1 w1 g' v1 c2 w2 v2 hx hy
                  bufDisjointHandle := fun x y g' v1 c' w' v2 hx hy => by
                    by_cases hyd : y = dst
                    · subst hyd; simp only [env', bindRun_self] at hy
                      exact absurd hy (hresNoHandle _ _ _ _)
                    · by_cases hyh : y = h
                      · subst hyh; simp [env', bindRun, hyd] at hy
                      · simp only [env', bindRun, hyd, hyh, ↓reduceIte] at hy
                        by_cases hxd : x = dst
                        · subst hxd; simp only [env', bindRun_self] at hx
                          obtain ⟨rfl, _, _⟩ := hresBufEq g' v1 hx
                          exact hyh (inv.handleBufUnique y h c' w' g' v2 c widx v hy hhR)
                        · by_cases hxh : x = h
                          · subst hxh; simp [env', bindRun, hxd] at hx
                          · simp only [env', bindRun, hxd, hxh, ↓reduceIte] at hx
                            exact inv.bufDisjointHandle x y g' v1 c' w' v2 hx hy
                  allocatedAccounted := fun k g' v' hm => by
                    simp only [List.mem_append] at hm
                    rcases hm with hm | hm
                    · rcases inv.allocatedAccounted k g' v' hm with ⟨k', hk'⟩ | ⟨x, hx⟩ | ⟨x, c', w', hx⟩
                      · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
                      · exact Or.inr (Or.inl ⟨x, by
                          have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_buf g' v' hx
                          have hxh : x ≠ h := fun e => by subst e; rw [hhR] at hx; cases hx
                          simp [env', bindRun, hxd, hxh, hx]⟩)
                      · by_cases hxh : x = h
                        · subst hxh
                          rw [hhR] at hx; cases hx
                          cases sig with
                          | keep =>
                              rcases hkeepW rfl with ⟨rfl, _⟩
                              exact Or.inr (Or.inl ⟨dst, by simp [env', bindRun, resultToRunSlot]⟩)
                          | release =>
                              obtain ⟨_, pre, hbuf, _⟩ := hrelW rfl
                              exact Or.inl ⟨c, by simp [es, wEvs, hbuf, logBufferEvent]⟩
                          | yield =>
                              obtain ⟨_, pre, hbuf, _⟩ := hyieldW rfl
                              exact Or.inl ⟨c, by simp [es, wEvs, hbuf, logBufferEvent]⟩
                        · exact Or.inr (Or.inr ⟨x, c', w', by
                            have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_h c' w' g' v' hx
                            simp [env', bindRun, hxd, hxh, hx]⟩)
                    · exact False.elim (hes_no_alloc k g' v' hm)
                  spawnedAccounted := fun c' w' hm => by
                    simp only [List.mem_append] at hm
                    rcases hm with hm | hm
                    · rcases inv.spawnedAccounted c' w' hm with hj | ⟨x, g', v', hx⟩
                      · exact Or.inl (List.mem_append_left _ hj)
                      · by_cases hxh : x = h
                        · subst hxh; rw [hhR] at hx; cases hx
                          exact Or.inl (by simp [es])
                        · exact Or.inr ⟨x, g', v', by
                            have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_h c' w' g' v' hx
                            simp [env', bindRun, hxd, hxh, hx]⟩
                    · exact False.elim (hes_no_spawn c' w' hm) }
          · cases hchk
      | unbound | spent | unit | int | buffer => simp [hh] at hchk

private theorem checkEntryInstrs_trace_step {workers : List WorkerFn} {sigs : List WorkerSig}
    (hw : checkWorkers workers = some sigs) :
    ∀ (instrs : List TaskInstr) (cst cst' : CheckState) (rst : RunState) (t : List Event),
      ModuleTraceInv sigs cst rst t →
      checkEntryInstrs cst instrs = some cst' →
      ∃ rst' es, runEntryInstrs workers rst instrs = some (rst', es) ∧
        ModuleTraceInv sigs cst' rst' (t ++ es) := by
  intro instrs
  induction instrs with
  | nil =>
      intro cst cst' rst t inv hchk
      simp only [checkEntryInstrs, Option.some.injEq] at hchk
      subst hchk
      exact ⟨rst, [], by simp [runEntryInstrs], by simpa using inv⟩
  | cons ins rest ih =>
      intro cst cst' rst t inv hchk
      simp only [checkEntryInstrs] at hchk
      cases h1 : checkEntryInstr cst ins with
      | none => simp [h1] at hchk
      | some cst1 =>
          simp only [h1] at hchk
          obtain ⟨rst1, es1, hrun1, inv1⟩ := checkEntryInstr_trace_step hw inv h1
          obtain ⟨rst2, es2, hrun2, inv2⟩ := ih cst1 cst' rst1 (t ++ es1) inv1 hchk
          refine ⟨rst2, es1 ++ es2, ?_, ?_⟩
          · simp [runEntryInstrs, hrun1, hrun2]
          · simpa [List.append_assoc] using inv2

private theorem checkBlock_trace_sound {workers : List WorkerFn} {sigs : List WorkerSig}
    {blocks : List TaskBlock} (hw : checkWorkers workers = some sigs) :
    ∀ (fuel bid : Nat) (cst : CheckState) (rst : RunState) (t : List Event),
      ModuleTraceInv sigs cst rst t →
      checkBlock sigs blocks fuel bid cst = true →
      ∃ es, runBlock workers blocks fuel bid rst = some es ∧
        Monitored (t ++ es) ∧ Closed (t ++ es) := by
  intro fuel
  induction fuel with
  | zero => intro bid cst rst t _ h; simp [checkBlock] at h
  | succ fuel ih =>
      intro bid cst rst t inv hchk
      simp only [checkBlock] at hchk
      cases hblk : blocks[bid]? with
      | none => simp [hblk] at hchk
      | some blk =>
          simp only [hblk] at hchk
          cases hins : checkEntryInstrs cst blk.instructions with
          | none => simp [hins] at hchk
          | some cst1 =>
              simp only [hins] at hchk
              obtain ⟨rst1, es1, hrun1, inv1⟩ :=
                checkEntryInstrs_trace_step hw blk.instructions cst cst1 rst t inv hins
              cases hterm : blk.terminator with
              | tryAlloc dst val okBlock errBlock =>
                  simp only [hterm] at hchk
                  split at hchk
                  · rename_i hcond
                    rcases hcond with ⟨hdst, hlim⟩
                    have hok := (Bool.and_eq_true _ _ |>.mp hchk).1
                    have hdstR := inv1.slotsMatch dst; rw [hdst] at hdstR
                    let g := rst1.nextGeneration
                    let t1 := t ++ es1 ++ [.allocated 0 g val]
                    let cst2 : CheckState := ⟨dst :: cst1.names, bindCheck cst1.env dst .buffer⟩
                    let rst2 : RunState := ⟨bindRun rst1.env dst (.buffer g val), g + 1, rst1.nextChild⟩
                    have hdst_not_buf : ∀ g' v', rst1.env dst ≠ .buffer g' v' := by
                      intro g' v' h; rw [hdstR] at h; cases h
                    have hdst_not_h : ∀ c' w' g' v', rst1.env dst ≠ .handle c' w' g' v' := by
                      intro c' w' g' v' h; rw [hdstR] at h; cases h
                    have hfreshG : Fresh (t ++ es1) g := inv1.freshAbove g (Nat.le_refl _)
                    have inv2 : ModuleTraceInv sigs cst2 rst2 t1 :=
                      { monitored := monitored_snoc inv1.monitored ⟨hfreshG, root_acts _⟩
                        noRootComplete := fun o hm => by
                          rcases List.mem_append.mp hm with hm | hm
                          · exact inv1.noRootComplete o hm
                          · simp at hm
                        boundInNames := fun x hx => by
                          by_cases hxd : x = dst
                          · subst hxd; simp [cst2]
                          · simp only [cst2, bindCheck, hxd, ↓reduceIte] at hx
                            exact List.mem_cons_of_mem _ (inv1.boundInNames x hx)
                        slotsMatch := fun x => by
                          by_cases hxd : x = dst
                          · subst hxd; simp [cst2, rst2, bindCheck, bindRun]
                          · simp only [cst2, rst2, bindCheck, bindRun, hxd, ↓reduceIte]
                            exact inv1.slotsMatch x
                        freshAbove := fun g' hg' => fresh_append (inv1.freshAbove g' (by
                          simp only [rst2, g] at hg'; omega)) (by
                          intro e he; simp at he; subst he
                          simp only [rst2, g] at hg'
                          simp [bufferOf, Option.some.injEq]; omega)
                        unbornAbove := fun c' hc' => unborn_append (inv1.unbornAbove c' hc') (by
                          intro e he; simp at he; subst he; simp [subjectOf])
                        childPos := inv1.childPos
                        bufLive := fun x g' v' hx => by
                          by_cases hxd : x = dst
                          · subst x; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hx
                            rcases hx with ⟨rfl, rfl⟩
                            refine ⟨⟨⟨0, by simp [t1]⟩, fun k hm => ?_⟩, Nat.lt_succ_self _⟩
                            rcases List.mem_append.mp hm with hm | hm
                            · exact absurd rfl (hfreshG _ hm)
                            · simp at hm
                          · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                            have hl := inv1.bufLive x g' v' hx
                            exact ⟨live_append hl.1 (by intro k hm; simp at hm),
                              Nat.lt_succ_of_lt hl.2⟩
                        handleLive := fun x c' w' g' v' hx => by
                          by_cases hxd : x = dst
                          · subst x; simp [rst2, bindRun] at hx
                          · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                            have hl := inv1.handleLive x c' w' g' v' hx
                            exact ⟨hl.1, hl.2.1, running_append hl.2.2.1 (by simp),
                              (fun o hm => by
                                rcases List.mem_append.mp hm with hm | hm
                                · exact hl.2.2.2.1 o hm
                                · simp at hm),
                              live_append hl.2.2.2.2.1 (by intro k hm; simp at hm),
                              Nat.lt_succ_of_lt hl.2.2.2.2.2⟩
                        bufUnique := fun x y g' v1 v2 hx hy => by
                          by_cases hxd : x = dst
                          · subst x; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hx
                            rcases hx with ⟨rfl, rfl⟩
                            by_cases hyd : y = dst
                            · exact hyd.symm
                            · simp only [rst2, bindRun, hyd, ↓reduceIte] at hy
                              have := (inv1.bufLive y g v2 hy).2; omega
                          · by_cases hyd : y = dst
                            · subst y; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hy
                              rcases hy with ⟨rfl, rfl⟩
                              simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                              have := (inv1.bufLive x g v1 hx).2; omega
                            · simp only [rst2, bindRun, hxd, hyd, ↓reduceIte] at hx hy
                              exact inv1.bufUnique x y g' v1 v2 hx hy
                        handleUnique := fun x y c' w1 g1 v1 w2 g2 v2 hx hy => by
                          by_cases hxd : x = dst
                          · subst x; simp [rst2, bindRun] at hx
                          · by_cases hyd : y = dst
                            · subst y; simp [rst2, bindRun] at hy
                            · simp only [rst2, bindRun, hxd, hyd, ↓reduceIte] at hx hy
                              exact inv1.handleUnique x y c' w1 g1 v1 w2 g2 v2 hx hy
                        handleBufUnique := fun x y c1 w1 g' v1 c2 w2 v2 hx hy => by
                          by_cases hxd : x = dst
                          · subst x; simp [rst2, bindRun] at hx
                          · by_cases hyd : y = dst
                            · subst y; simp [rst2, bindRun] at hy
                            · simp only [rst2, bindRun, hxd, hyd, ↓reduceIte] at hx hy
                              exact inv1.handleBufUnique x y c1 w1 g' v1 c2 w2 v2 hx hy
                        bufDisjointHandle := fun x y g' v1 c' w' v2 hx hy => by
                          by_cases hyd : y = dst
                          · subst y; simp [rst2, bindRun] at hy
                          · simp only [rst2, bindRun, hyd, ↓reduceIte] at hy
                            by_cases hxd : x = dst
                            · subst x; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hx
                              rcases hx with ⟨rfl, rfl⟩
                              have := (inv1.handleLive y c' w' g v2 hy).2.2.2.2.2; omega
                            · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                              exact inv1.bufDisjointHandle x y g' v1 c' w' v2 hx hy
                        allocatedAccounted := fun k g' v' hm => by
                          rcases List.mem_append.mp hm with hm | hm
                          · rcases inv1.allocatedAccounted k g' v' hm with ⟨k', hk'⟩ | ⟨x, hx⟩ | ⟨x, c', w', hx⟩
                            · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
                            · exact Or.inr (Or.inl ⟨x, by
                                have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_buf g' v' hx
                                simp [rst2, bindRun, hxd, hx]⟩)
                            · exact Or.inr (Or.inr ⟨x, c', w', by
                                have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_h c' w' g' v' hx
                                simp [rst2, bindRun, hxd, hx]⟩)
                          · simp only [List.mem_singleton, Event.allocated.injEq] at hm
                            rcases hm with ⟨rfl, rfl, rfl⟩
                            exact Or.inr (Or.inl ⟨dst, by simp [rst2, bindRun]⟩)
                        spawnedAccounted := fun c' w' hm => by
                          rcases List.mem_append.mp hm with hm | hm
                          · rcases inv1.spawnedAccounted c' w' hm with hj | ⟨x, g', v', hx⟩
                            · exact Or.inl (List.mem_append_left _ hj)
                            · exact Or.inr ⟨x, g', v', by
                                have hxd : x ≠ dst := fun e => by subst e; exact hdst_not_h c' w' g' v' hx
                                simp [rst2, bindRun, hxd, hx]⟩
                          · simp at hm }
                    obtain ⟨es2, hrun2, hmon2, hcl2⟩ := ih okBlock cst2 rst2 t1 inv2 hok
                    refine ⟨es1 ++ .allocated 0 g val :: es2, ?_, ?_, ?_⟩
                    · simp [runBlock, hblk, hrun1, hterm, hdstR, hlim, g, rst2, hrun2]
                    · simpa [t1, List.append_assoc] using hmon2
                    · simpa [t1, List.append_assoc] using hcl2
                  · cases hchk
              | trySpawn h worker arg okBlock errBlock =>
                  simp only [hterm] at hchk
                  cases hsig : sigs[worker]? with
                  | none => simp [hsig] at hchk
                  | some sig =>
                      simp only [hsig] at hchk
                      cases harg : cst1.env arg with
                      | buffer =>
                          simp only [harg] at hchk
                          split at hchk
                          · rename_i hh
                            have hok := (Bool.and_eq_true _ _ |>.mp hchk).1
                            obtain ⟨wfn, hwfn, _⟩ := checkWorkers_getElem? hw worker sig hsig
                            have hargM := inv1.slotsMatch arg; rw [harg] at hargM
                            rcases hargM with ⟨g, v, hargR⟩
                            have hhM := inv1.slotsMatch h; rw [hh] at hhM
                            have hne_ha : h ≠ arg := fun e => by
                              subst e; rw [harg] at hh; cases hh
                            let c := rst1.nextChild
                            have hc0 : c ≠ 0 := by have := inv1.childPos; omega
                            have hunbornC : Unborn (t ++ es1) c := inv1.unbornAbove c (Nat.le_refl _)
                            let t1 := t ++ es1 ++ [.spawned c worker]
                            let cst2 : CheckState :=
                              ⟨h :: cst1.names,
                                bindCheck (bindCheck cst1.env arg .spent) h (.handle sig)⟩
                            let rst2 : RunState :=
                              ⟨bindRun (bindRun rst1.env arg .spent) h (.handle c worker g v),
                                rst1.nextGeneration, c + 1⟩
                            have hh_not_buf : ∀ g' v', rst1.env h ≠ .buffer g' v' := by
                              intro g' v' hm; rw [hhM] at hm; cases hm
                            have hh_not_h : ∀ c' w' g' v', rst1.env h ≠ .handle c' w' g' v' := by
                              intro c' w' g' v' hm; rw [hhM] at hm; cases hm
                            have inv2 : ModuleTraceInv sigs cst2 rst2 t1 :=
                              { monitored := monitored_snoc inv1.monitored ⟨hc0, hunbornC⟩
                                noRootComplete := fun o hm => by
                                  rcases List.mem_append.mp hm with hm | hm
                                  · exact inv1.noRootComplete o hm
                                  · simp at hm
                                boundInNames := fun x hx => by
                                  by_cases hxh : x = h
                                  · subst x; simp [cst2]
                                  · simp only [cst2, bindCheck, hxh, ↓reduceIte] at hx
                                    by_cases hxa : x = arg
                                    · subst x
                                      exact List.mem_cons_of_mem _ (inv1.boundInNames arg (by simp [harg]))
                                    · simp only [hxa, ↓reduceIte] at hx
                                      exact List.mem_cons_of_mem _ (inv1.boundInNames x hx)
                                slotsMatch := fun x => by
                                  by_cases hxh : x = h
                                  · subst x
                                    simp only [cst2, bindCheck_self]
                                    exact ⟨c, worker, g, v, by simp [rst2, bindRun], hsig⟩
                                  · by_cases hxa : x = arg
                                    · subst x; simp [cst2, rst2, bindCheck, bindRun, hxh]
                                    · simp only [cst2, rst2, bindCheck, bindRun, hxh, hxa, ↓reduceIte]
                                      exact inv1.slotsMatch x
                                freshAbove := fun g' hg' => fresh_append (inv1.freshAbove g' hg') (by
                                  intro e he; simp at he; subst he; simp [bufferOf])
                                unbornAbove := fun c' hc' => unborn_append (inv1.unbornAbove c' (by
                                  simp only [rst2, c] at hc'; omega)) (by
                                  intro e he; simp at he; subst he
                                  simp only [rst2, c] at hc'
                                  simp [subjectOf, Option.some.injEq]; omega)
                                childPos := by dsimp only [rst2, c]; omega
                                bufLive := fun x g' v' hx => by
                                  by_cases hxh : x = h
                                  · subst x; simp [rst2, bindRun] at hx
                                  · by_cases hxa : x = arg
                                    · subst x; simp [rst2, bindRun, hxh] at hx
                                    · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                      have hl := inv1.bufLive x g' v' hx
                                      exact ⟨live_append hl.1 (by intro k hm; simp at hm), hl.2⟩
                                handleLive := fun x c' w' g' v' hx => by
                                  by_cases hxh : x = h
                                  · subst x
                                    simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                    rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                    have hbl := inv1.bufLive arg g v hargR
                                    refine ⟨hc0, Nat.lt_succ_self _, ⟨⟨worker, by simp [t1]⟩, ?_⟩, ?_,
                                      live_append hbl.1 (by intro k hm; simp at hm), hbl.2⟩
                                    · intro hm
                                      rcases List.mem_append.mp hm with hm | hm
                                      · exact absurd rfl (hunbornC _ hm)
                                      · simp at hm
                                    · intro o hm
                                      rcases List.mem_append.mp hm with hm | hm
                                      · exact absurd (by simp [subjectOf, hc0]) (hunbornC _ hm)
                                      · simp at hm
                                  · by_cases hxa : x = arg
                                    · subst x; simp [rst2, bindRun, hxh] at hx
                                    · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                      have hl := inv1.handleLive x c' w' g' v' hx
                                      exact ⟨hl.1, Nat.lt_succ_of_lt hl.2.1,
                                        running_append hl.2.2.1 (by simp),
                                        (fun o hm => by
                                          rcases List.mem_append.mp hm with hm | hm
                                          · exact hl.2.2.2.1 o hm
                                          · simp at hm),
                                        live_append hl.2.2.2.2.1 (by intro k hm; simp at hm),
                                        hl.2.2.2.2.2⟩
                                bufUnique := fun x y g' v1 v2 hx hy => by
                                  by_cases hxh : x = h
                                  · subst x; simp [rst2, bindRun] at hx
                                  · by_cases hyh : y = h
                                    · subst y; simp [rst2, bindRun] at hy
                                    · by_cases hxa : x = arg
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · by_cases hya : y = arg
                                        · subst y; simp [rst2, bindRun, hyh] at hy
                                        · simp only [rst2, bindRun, hxh, hyh, hxa, hya, ↓reduceIte] at hx hy
                                          exact inv1.bufUnique x y g' v1 v2 hx hy
                                handleUnique := fun x y c' w1 g1 v1 w2 g2 v2 hx hy => by
                                  by_cases hxh : x = h
                                  · subst x; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                    rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                    by_cases hyh : y = h
                                    · exact hyh.symm
                                    · by_cases hya : y = arg
                                      · subst y; simp [rst2, bindRun, hyh] at hy
                                      · simp only [rst2, bindRun, hyh, hya, ↓reduceIte] at hy
                                        have := (inv1.handleLive y c w2 g2 v2 hy).2.1; omega
                                  · by_cases hyh : y = h
                                    · subst y; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hy
                                      rcases hy with ⟨rfl, rfl, rfl, rfl⟩
                                      by_cases hxa : x = arg
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                        have := (inv1.handleLive x c w1 g1 v1 hx).2.1; omega
                                    · by_cases hxa : x = arg
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · by_cases hya : y = arg
                                        · subst y; simp [rst2, bindRun, hyh] at hy
                                        · simp only [rst2, bindRun, hxh, hyh, hxa, hya, ↓reduceIte] at hx hy
                                          exact inv1.handleUnique x y c' w1 g1 v1 w2 g2 v2 hx hy
                                handleBufUnique := fun x y c1 w1 g' v1 c2 w2 v2 hx hy => by
                                  by_cases hxh : x = h
                                  · subst x; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                    rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                    by_cases hyh : y = h
                                    · exact hyh.symm
                                    · by_cases hya : y = arg
                                      · subst y; simp [rst2, bindRun, hyh] at hy
                                      · simp only [rst2, bindRun, hyh, hya, ↓reduceIte] at hy
                                        exact False.elim (inv1.bufDisjointHandle arg y g v c2 w2 v2 hargR hy)
                                  · by_cases hyh : y = h
                                    · subst y; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hy
                                      rcases hy with ⟨rfl, rfl, rfl, rfl⟩
                                      by_cases hxa : x = arg
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                        exact False.elim (inv1.bufDisjointHandle arg x g v c1 w1 v1 hargR hx)
                                    · by_cases hxa : x = arg
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · by_cases hya : y = arg
                                        · subst y; simp [rst2, bindRun, hyh] at hy
                                        · simp only [rst2, bindRun, hxh, hyh, hxa, hya, ↓reduceIte] at hx hy
                                          exact inv1.handleBufUnique x y c1 w1 g' v1 c2 w2 v2 hx hy
                                bufDisjointHandle := fun x y g' v1 c' w' v2 hx hy => by
                                  by_cases hxh : x = h
                                  · subst x; simp [rst2, bindRun] at hx
                                  · by_cases hxa : x = arg
                                    · subst x; simp [rst2, bindRun, hxh] at hx
                                    · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                      by_cases hyh : y = h
                                      · subst y; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hy
                                        rcases hy with ⟨rfl, rfl, rfl, rfl⟩
                                        exact hxa (inv1.bufUnique x arg g v1 v hx hargR)
                                      · by_cases hya : y = arg
                                        · subst y; simp [rst2, bindRun, hyh] at hy
                                        · simp only [rst2, bindRun, hyh, hya, ↓reduceIte] at hy
                                          exact inv1.bufDisjointHandle x y g' v1 c' w' v2 hx hy
                                allocatedAccounted := fun k g' v' hm => by
                                  rcases List.mem_append.mp hm with hm | hm
                                  · rcases inv1.allocatedAccounted k g' v' hm with ⟨k', hk'⟩ | ⟨x, hx⟩ | ⟨x, c', w', hx⟩
                                    · exact Or.inl ⟨k', List.mem_append_left _ hk'⟩
                                    · by_cases hxa : x = arg
                                      · subst x; rw [hargR] at hx; cases hx
                                        exact Or.inr (Or.inr ⟨h, c, worker, by simp [rst2, bindRun]⟩)
                                      · exact Or.inr (Or.inl ⟨x, by
                                          have hxh : x ≠ h := fun e => by subst e; exact hh_not_buf g' v' hx
                                          simp [rst2, bindRun, hxh, hxa, hx]⟩)
                                    · exact Or.inr (Or.inr ⟨x, c', w', by
                                        have hxh : x ≠ h := fun e => by subst e; exact hh_not_h c' w' g' v' hx
                                        have hxa : x ≠ arg := fun e => by subst e; rw [hargR] at hx; cases hx
                                        simp [rst2, bindRun, hxh, hxa, hx]⟩)
                                  · simp at hm
                                spawnedAccounted := fun c' w' hm => by
                                  rcases List.mem_append.mp hm with hm | hm
                                  · rcases inv1.spawnedAccounted c' w' hm with hj | ⟨x, g', v', hx⟩
                                    · exact Or.inl (List.mem_append_left _ hj)
                                    · exact Or.inr ⟨x, g', v', by
                                        have hxh : x ≠ h := fun e => by subst e; exact hh_not_h c' w' g' v' hx
                                        have hxa : x ≠ arg := fun e => by subst e; rw [hargR] at hx; cases hx
                                        simp [rst2, bindRun, hxh, hxa, hx]⟩
                                  · simp only [List.mem_singleton, Event.spawned.injEq] at hm
                                    rcases hm with ⟨rfl, rfl⟩
                                    exact Or.inr ⟨h, g, v, by simp [rst2, bindRun]⟩ }
                            obtain ⟨es2, hrun2, hmon2, hcl2⟩ := ih okBlock cst2 rst2 t1 inv2 hok
                            refine ⟨es1 ++ .spawned c worker :: es2, ?_, ?_, ?_⟩
                            · simp [runBlock, hblk, hrun1, hterm, hwfn, hargR, hhM, c, rst2, hrun2]
                            · simpa [t1, List.append_assoc] using hmon2
                            · simpa [t1, List.append_assoc] using hcl2
                          · cases hchk
                      | unbound | spent | unit | int | handle _ => simp [harg] at hchk
              | goto target =>
                  simp only [hterm] at hchk
                  obtain ⟨es2, hrun2, hmon2, hcl2⟩ := ih target cst1 rst1 (t ++ es1) inv1 hchk
                  refine ⟨es1 ++ es2, ?_, ?_, ?_⟩
                  · simp [runBlock, hblk, hrun1, hterm, hrun2]
                  · simpa [List.append_assoc] using hmon2
                  · simpa [List.append_assoc] using hcl2
              | ret op =>
                  simp only [hterm] at hchk
                  have hclose : ∀ (v : Nat),
                      cst1.names.all (fun x => !(cst1.env x).live) = true →
                      Monitored (t ++ (es1 ++ [.completed 0 (.i32 v)])) ∧
                      Closed (t ++ (es1 ++ [.completed 0 (.i32 v)])) := by
                    intro v hdead
                    have hnoLive : ∀ x, (cst1.env x).live = false := by
                      intro x
                      cases hx : cst1.env x with
                      | unbound | spent | unit | int => rfl
                      | buffer | handle _ =>
                          have hmem := inv1.boundInNames x (by simp [hx])
                          have := List.all_eq_true.mp hdead x hmem
                          simp [hx, CheckSlot.live] at this
                    have hnoBuf : ∀ x g' v', rst1.env x ≠ .buffer g' v' := by
                      intro x g' v' hm
                      have hsm := inv1.slotsMatch x
                      cases hx : cst1.env x with
                      | buffer => have := hnoLive x; rw [hx] at this; cases this
                      | handle _ =>
                          rw [hx] at hsm; rcases hsm with ⟨_, _, _, _, hr, _⟩; rw [hr] at hm; cases hm
                      | int =>
                          rw [hx] at hsm; rcases hsm with ⟨_, hr⟩; rw [hr] at hm; cases hm
                      | unbound | spent | unit => rw [hx] at hsm; rw [hsm] at hm; cases hm
                    have hnoH : ∀ x c' w' g' v', rst1.env x ≠ .handle c' w' g' v' := by
                      intro x c' w' g' v' hm
                      have hsm := inv1.slotsMatch x
                      cases hx : cst1.env x with
                      | handle _ => have := hnoLive x; rw [hx] at this; cases this
                      | buffer =>
                          rw [hx] at hsm; rcases hsm with ⟨_, _, hr⟩; rw [hr] at hm; cases hm
                      | int =>
                          rw [hx] at hsm; rcases hsm with ⟨_, hr⟩; rw [hr] at hm; cases hm
                      | unbound | spent | unit => rw [hx] at hsm; rw [hsm] at hm; cases hm
                    refine ⟨?_, ?_⟩
                    · simpa [List.append_assoc] using
                        monitored_snoc inv1.monitored (e := .completed 0 (.i32 v))
                          ⟨inv1.noRootComplete, root_acts _, fun _ hb => by cases hb⟩
                    · refine ⟨?_, ?_, t ++ es1, .i32 v, by simp [List.append_assoc]⟩
                      · intro k g' v' hm
                        rw [← List.append_assoc] at hm
                        rcases List.mem_append.mp hm with hm | hm
                        · rcases inv1.allocatedAccounted k g' v' hm with ⟨k', hk'⟩ | ⟨x, hx⟩ | ⟨x, c', w', hx⟩
                          · exact ⟨k', by rw [← List.append_assoc]; exact List.mem_append_left _ hk'⟩
                          · exact absurd hx (hnoBuf x g' v')
                          · exact absurd hx (hnoH x c' w' g' v')
                        · simp at hm
                      · intro c' w' hm
                        rw [← List.append_assoc] at hm
                        rcases List.mem_append.mp hm with hm | hm
                        · rcases inv1.spawnedAccounted c' w' hm with hj | ⟨x, g', v', hx⟩
                          · rw [← List.append_assoc]; exact List.mem_append_left _ hj
                          · exact absurd hx (hnoH x c' w' g' v')
                        · simp at hm
                  cases op with
                  | lit v =>
                      simp only [Bool.and_eq_true, decide_eq_true_eq] at hchk
                      rcases hchk with ⟨hlim, hdead⟩
                      obtain ⟨hm, hc⟩ := hclose v hdead
                      exact ⟨es1 ++ [.completed 0 (.i32 v)],
                        by simp [runBlock, hblk, hrun1, hterm, hlim], hm, hc⟩
                  | slot x =>
                      cases hx : cst1.env x with
                      | int =>
                          simp only [hx] at hchk
                          have hxM := inv1.slotsMatch x; rw [hx] at hxM
                          rcases hxM with ⟨v, hxv⟩
                          obtain ⟨hm, hc⟩ := hclose v hchk
                          exact ⟨es1 ++ [.completed 0 (.i32 v)],
                            by simp [runBlock, hblk, hrun1, hterm, hxv], hm, hc⟩
                      | unbound | spent | unit | buffer | handle _ => simp [hx] at hchk
                  | unit => cases hchk
                  | moveSlot _ => cases hchk

/-- Every accepted `TaskModule` has a total all-success run whose trace is
monitored and closed. -/
theorem accepted_module_is_monitored_and_closed {m : TaskModule} (hacc : moduleAccepted m) :
    ∃ t, runModule m = some t ∧ Monitored t ∧ Closed t := by
  unfold moduleAccepted checkModule at hacc
  cases hw : checkWorkers m.workers with
  | none => simp [hw] at hacc
  | some sigs =>
      simp only [hw] at hacc
      obtain ⟨es, hrun, hmon, hcl⟩ :=
        checkBlock_trace_sound hw m.blocks.length m.entry initialCheckState initialRunState []
          (initial_moduleTraceInv sigs) hacc
      exact ⟨es, hrun, hmon, hcl⟩

/-- Every accepted `TaskModule`'s all-success trace satisfies the F02 order check. -/
theorem accepted_module_run_is_ordered {m : TaskModule} {t : List Event}
    (hacc : moduleAccepted m) (hrun : runModule m = some t) :
    checkOrder t = 0 := by
  obtain ⟨t', hrun', hmon, hcl⟩ := accepted_module_is_monitored_and_closed hacc
  rw [hrun] at hrun'; cases hrun'
  exact monitored_closed_trace_is_ordered hmon hcl

/-- With single reads, every accepted `TaskModule`'s all-success trace is
admitted by the F02 reference check. -/
theorem accepted_module_run_is_declared {m : TaskModule} {t : List Event}
    (hacc : moduleAccepted m) (hrun : runModule m = some t) (single : readsOnce t = true) :
    declare t = 0 := by
  obtain ⟨t', hrun', hmon, hcl⟩ := accepted_module_is_monitored_and_closed hacc
  rw [hrun] at hrun'; cases hrun'
  exact monitored_closed_trace_is_declared hmon hcl single

/-! ## 5. Interleaving simulation, schedule independence, and clean teardown -/

/-- Whether a `StartRecord` currently owns heap buffer `g`. -/
def recordOwnsBuffer (rec : StartRecord) (g : Nat) : Prop :=
  match rec.phase with
  | .running _ _ wenv => ∃ v, wenv 0 = .buffer g v
  | .finished (.buffer g' _) => g' = g
  | .finished _ => False

/-- Invariant on one live `StartRecord`: its private execution deterministically
produces the exact same events and result as `runWorker`, and only slot `0` can
hold its owned buffer. -/
private def RecordMatches (workers : List WorkerFn) (rec : StartRecord)
    (worker gen val : Nat) : Prop :=
  rec.workerId = worker ∧
  ∃ wfn bufs res,
    workers[worker]? = some wfn ∧
    runWorker wfn rec.identity gen val =
      some (bufs.map (logBufferEvent rec.identity) ++ [logResult rec.identity res],
        resultToRunSlot res) ∧
    match rec.phase with
    | .running instrs term wenv =>
        (∀ x g' v', wenv x = .buffer g' v' → x = 0 ∧ g' = gen ∧ v' = val) ∧
        ∃ remBufs,
          evalWorkerFrom wenv instrs term = some (remBufs, res) ∧
          rec.events ++ remBufs = bufs ∧
          (∀ g' v', wenv 0 = .buffer g' v' →
            (∃ ev ∈ remBufs, ev.kind = .release) ∨ res = .buffer g' v')
    | .finished res' =>
        res' = res ∧ rec.events = bufs

/-- Slot-level correspondence between `CheckState`, `RunState`, and `EmittedState`. -/
private def RootEnvMatch (workers : List WorkerFn) (sigs : List WorkerSig)
    (cst : CheckState) (rst : RunState) (s : EmittedState) : Prop :=
  (∀ x, cst.env x ≠ .unbound → x ∈ cst.names) ∧
  (∀ x, match cst.env x with
    | .unbound => rst.env x = .unbound ∧ s.env x = .unbound
    | .spent => rst.env x = .spent ∧ s.env x = .null
    | .unit => rst.env x = .unit ∧ s.env x = .unit
    | .int => ∃ v, rst.env x = .int v ∧ s.env x = .scalar v
    | .buffer => ∃ g v, rst.env x = .buffer g v ∧ s.env x = .buffer g v
    | .handle sig =>
        ∃ c w g v, rst.env x = .handle c w g v ∧ s.env x = .handle c ∧ sigs[w]? = some sig) ∧
  rst.nextGeneration = s.nextGeneration ∧
  rst.nextChild = s.nextChild ∧
  (s.records.map (·.identity)).Nodup ∧
  (∀ rec ∈ s.records, ∃ x w g v,
    rst.env x = .handle rec.identity w g v ∧ RecordMatches workers rec w g v) ∧
  (∀ x c w g v, rst.env x = .handle c w g v → ∃ rec ∈ s.records, rec.identity = c) ∧
  (∀ x g v, rst.env x = .buffer g v → g < s.nextGeneration) ∧
  (∀ x c w g v, rst.env x = .handle c w g v → c < s.nextChild ∧ g < s.nextGeneration) ∧
  (∀ x y g v1 v2, rst.env x = .buffer g v1 → rst.env y = .buffer g v2 → x = y) ∧
  (∀ x y c w1 g1 v1 w2 g2 v2,
    rst.env x = .handle c w1 g1 v1 → rst.env y = .handle c w2 g2 v2 → x = y) ∧
  (∀ x y c1 w1 g v1 c2 w2 v2,
    rst.env x = .handle c1 w1 g v1 → rst.env y = .handle c2 w2 g v2 → x = y) ∧
  (∀ x y g v1 c w v2,
    rst.env x = .buffer g v1 → rst.env y = .handle c w g v2 → False) ∧
  (∀ g, g ∈ s.liveBuffers ↔
    (∃ x v, s.env x = .buffer g v) ∨ (∃ rec ∈ s.records, recordOwnsBuffer rec g))

/-- Run the remaining instructions and terminator of a `TaskBlock` from `(rst, instrs, term)`. -/
private def runFromExec (workers : List WorkerFn) (blocks : List TaskBlock) (fuel : Nat)
    (instrs : List TaskInstr) (term : TaskTerm) (rst : RunState) : Option (List Event) :=
  match runEntryInstrs workers rst instrs with
  | none => none
  | some (rst', es1) =>
      match term with
      | .tryAlloc dst value okBlock _errBlock =>
          if rst'.env dst = .unbound ∧ value < literalLimit then
            let rst'' : RunState :=
              ⟨bindRun rst'.env dst (.buffer rst'.nextGeneration value),
                rst'.nextGeneration + 1, rst'.nextChild⟩
            match runBlock workers blocks fuel okBlock rst'' with
            | none => none
            | some es2 => some (es1 ++ .allocated 0 rst'.nextGeneration value :: es2)
          else none
      | .trySpawn h worker arg okBlock _errBlock =>
          match workers[worker]?, rst'.env arg with
          | some _, .buffer gen val =>
              if rst'.env h = .unbound then
                let rst'' : RunState :=
                  ⟨bindRun (bindRun rst'.env arg .spent) h
                      (.handle rst'.nextChild worker gen val),
                    rst'.nextGeneration, rst'.nextChild + 1⟩
                match runBlock workers blocks fuel okBlock rst'' with
                | none => none
                | some es2 => some (es1 ++ .spawned rst'.nextChild worker :: es2)
              else none
          | _, _ => none
      | .goto target =>
          match runBlock workers blocks fuel target rst' with
          | none => none
          | some es2 => some (es1 ++ es2)
      | .ret (.lit value) =>
          if value < literalLimit then some (es1 ++ [.completed 0 (.i32 value)]) else none
      | .ret (.slot x) =>
          match rst'.env x with
          | .int value => some (es1 ++ [.completed 0 (.i32 value)])
          | _ => none
      | .ret .unit => none
      | .ret (.moveSlot _) => none

/-- Static check counterpart of `runFromExec`. -/
private def checkFromExec (sigs : List WorkerSig) (blocks : List TaskBlock) (fuel : Nat)
    (instrs : List TaskInstr) (term : TaskTerm) (cst : CheckState) : Bool :=
  match checkEntryInstrs cst instrs with
  | none => false
  | some cst' =>
      match term with
      | .tryAlloc dst value okBlock errBlock =>
          if cst'.env dst = .unbound ∧ value < literalLimit then
            let okState : CheckState := ⟨dst :: cst'.names, bindCheck cst'.env dst .buffer⟩
            checkBlock sigs blocks fuel okBlock okState &&
              checkBlock sigs blocks fuel errBlock cst'
          else false
      | .trySpawn h worker arg okBlock errBlock =>
          match sigs[worker]?, cst'.env arg with
          | some sig, .buffer =>
              if cst'.env h = .unbound then
                let okState : CheckState :=
                  ⟨h :: cst'.names, bindCheck (bindCheck cst'.env arg .spent) h (.handle sig)⟩
                checkBlock sigs blocks fuel okBlock okState &&
                  checkBlock sigs blocks fuel errBlock cst'
              else false
          | _, _ => false
      | .goto target => checkBlock sigs blocks fuel target cst'
      | .ret (.lit value) =>
          decide (value < literalLimit) && cst'.names.all (fun x => !(cst'.env x).live)
      | .ret (.slot x) =>
          match cst'.env x with
          | .int => cst'.names.all (fun x => !(cst'.env x).live)
          | _ => false
      | .ret .unit => false
      | .ret (.moveSlot _) => false

/-- Unified simulation invariant connecting any reachable `EmittedState` to the
reference `TaskModule` run `t`. -/
private def SimInv (m : TaskModule) (sigs : List WorkerSig) (t : List Event)
    (s : EmittedState) : Prop :=
  match s.control with
  | .enter fuel bid =>
      ∃ cst rst rem,
        RootEnvMatch m.workers sigs cst rst s ∧
        checkBlock sigs m.blocks fuel bid cst = true ∧
        runBlock m.workers m.blocks fuel bid rst = some rem ∧
        s.log ++ rem = t
  | .exec fuel instrs term =>
      ∃ cst rst rawInstrs rawTerm rem,
        instrs = rawInstrs.map emitInstr ∧
        term = emitTerm rawTerm ∧
        RootEnvMatch m.workers sigs cst rst s ∧
        checkFromExec sigs m.blocks fuel rawInstrs rawTerm cst = true ∧
        runFromExec m.workers m.blocks fuel rawInstrs rawTerm rst = some rem ∧
        s.log ++ rem = t
  | .done =>
      s.log = t ∧ s.records = [] ∧ s.liveBuffers = []

private theorem initial_simInv {m : TaskModule} {sigs : List WorkerSig} {t : List Event}
    (hw : checkWorkers m.workers = some sigs)
    (hacc : moduleAccepted m) (hrun : runModule m = some t) :
    SimInv m sigs t (initialEmittedState (emitModule m)) := by
  unfold moduleAccepted checkModule at hacc
  rw [hw] at hacc
  refine ⟨initialCheckState, initialRunState, t, ?_, ?_, ?_, by simp [initialEmittedState]⟩
  · refine ⟨by intro x hx; simp [initialCheckState] at hx,
      by intro x; simp [initialCheckState, initialRunState, initialEmittedState],
      rfl, rfl, by simp [initialEmittedState],
      by intro rec h; simp [initialEmittedState] at h,
      by intro x c w g v h; simp [initialRunState] at h,
      by intro x g v h; simp [initialRunState] at h,
      by intro x c w g v h; simp [initialRunState] at h,
      by intro x y g v1 v2 h; simp [initialRunState] at h,
      by intro x y c w1 g1 v1 w2 g2 v2 h; simp [initialRunState] at h,
      by intro x y c1 w1 g v1 c2 w2 v2 h; simp [initialRunState] at h,
      by intro x y g v1 c w v2 h; simp [initialRunState] at h,
      by intro g; simp [initialEmittedState]⟩
  · simpa [emitModule] using hacc
  · simpa [emitModule, runModule] using hrun

private theorem nodup_map_replace {before after : List StartRecord} {r r' : StartRecord}
    (hnd : ((before ++ r :: after).map (·.identity)).Nodup) (hid : r'.identity = r.identity) :
    ((before ++ r' :: after).map (·.identity)).Nodup := by
  have heq : (before ++ r' :: after).map (·.identity) = (before ++ r :: after).map (·.identity) := by
    simp [List.map_append, hid]
  rw [heq]; exact hnd

private theorem nodup_map_erase {before after : List StartRecord} {r : StartRecord}
    (hnd : ((before ++ r :: after).map (·.identity)).Nodup) :
    ((before ++ after).map (·.identity)).Nodup ∧
      ∀ rec ∈ before ++ after, rec.identity ≠ r.identity := by
  simp only [List.map_append, List.map_cons] at hnd
  have h1 := List.nodup_append.mp hnd
  have h2 := List.nodup_cons.mp h1.2.1
  refine ⟨?_, ?_⟩
  · rw [List.map_append]
    exact List.nodup_append.mpr ⟨h1.1, h2.2, fun a ha b hb => h1.2.2 a ha b (List.mem_cons_of_mem _ hb)⟩
  · intro rec hrec heq
    rcases List.mem_append.mp hrec with hb | ha
    · exact h1.2.2 rec.identity (List.mem_map_of_mem hb) r.identity List.mem_cons_self heq
    · exact h2.1 (heq ▸ List.mem_map_of_mem ha)

/-- Helper: a worker step preserves `RootEnvMatch` (with `liveBuffers` updated on drop). -/
private theorem worker_step_preserves_env {m : TaskModule} {sigs : List WorkerSig}
    {cst : CheckState} {rst : RunState} {s : EmittedState}
    {before after : List StartRecord} {rec rec' : StartRecord} {live' : List Nat}
    (hmatch : RootEnvMatch m.workers sigs cst rst s)
    (hrecs : s.records = before ++ rec :: after)
    (hid : rec'.identity = rec.identity)
    (hrecMatch : ∀ w g v, RecordMatches m.workers rec w g v → RecordMatches m.workers rec' w g v)
    (hlive : ∀ g, g ∈ live' ↔
      (∃ x v, s.env x = .buffer g v) ∨
      (∃ r ∈ before ++ rec' :: after, recordOwnsBuffer r g)) :
    RootEnvMatch m.workers sigs cst rst
      { s with records := before ++ rec' :: after, liveBuffers := live' } := by
  rcases hmatch with ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
    hbu, hhu, hhbu, hbdh, hlb⟩
  rw [hrecs] at hnd hrecAll hrecEx
  refine ⟨hnames, hslots, hng, hnc, nodup_map_replace hnd hid, ?_, ?_, hblt, hclt,
    hbu, hhu, hhbu, hbdh, hlive⟩
  · intro r hr
    simp only [List.mem_append, List.mem_cons] at hr
    rcases hr with hb | rfl | ha
    · exact hrecAll r (by simp [hb])
    · obtain ⟨x, w, g, v, hx, hrm⟩ := hrecAll rec (by simp)
      exact ⟨x, w, g, v, by rwa [hid], hrecMatch w g v hrm⟩
    · exact hrecAll r (by simp [ha])
  · intro x c w g v hx
    obtain ⟨r, hr, hrid⟩ := hrecEx x c w g v hx
    simp only [List.mem_append, List.mem_cons] at hr
    rcases hr with hb | rfl | ha
    · exact ⟨r, by simp [hb], hrid⟩
    · exact ⟨rec', by simp, by rw [hid, hrid]⟩
    · exact ⟨r, by simp [ha], hrid⟩

/-- Any buffer returned by `runWorker w child g0 v0` has generation `g0`. -/
private theorem runWorker_returns_same_gen {w : WorkerFn} {child g0 v0 g' p' : Nat}
    {es : List Event}
    (hrunW : runWorker w child g0 v0 = some (es, .buffer g' p')) :
    g' = g0 := by
  have hbufG : ∀ (l : List TaskInstr) (e1 e2 : Nat → RunSlot) (evl : List Event),
      (∀ y gg vv, e1 y = .buffer gg vv → gg = g0) →
      runWorkerInstrs child e1 l = some (e2, evl) →
      ∀ y gg vv, e2 y = .buffer gg vv → gg = g0 := by
    intro l
    induction l with
    | nil =>
        intro e1 e2 evl h1 h
        simp only [runWorkerInstrs, Option.some.injEq, Prod.mk.injEq] at h
        rcases h with ⟨rfl, _⟩; exact h1
    | cons a rest ih =>
        intro e1 e2 evl h1 h
        simp only [runWorkerInstrs] at h
        cases ha : runWorkerInstr child e1 a with
        | none => simp [ha] at h
        | some p1 =>
            rcases p1 with ⟨e1', ev1⟩
            simp only [ha] at h
            cases hr : runWorkerInstrs child e1' rest with
            | none => simp [hr] at h
            | some p2 =>
                rcases p2 with ⟨e2', ev2⟩
                simp only [hr, Option.some.injEq, Prod.mk.injEq] at h
                rcases h with ⟨rfl, _⟩
                apply ih e1' e2' ev2 _ hr
                cases a with
                | readBuffer d src =>
                    simp only [runWorkerInstr] at ha
                    cases hes : e1 src with
                    | buffer gg vv =>
                        simp only [hes] at ha
                        split at ha
                        · simp only [Option.some.injEq, Prod.mk.injEq] at ha
                          rcases ha with ⟨rfl, _⟩
                          intro y gg' vv' hy
                          by_cases hyd : y = d
                          · subst hyd; simp [bindRun] at hy
                          · simp only [bindRun, hyd, ↓reduceIte] at hy; exact h1 y gg' vv' hy
                        · simp at ha
                    | unbound | spent | unit | int | handle _ => simp [hes] at ha
                | dropBuffer src =>
                    simp only [runWorkerInstr] at ha
                    cases hes : e1 src with
                    | buffer gg vv =>
                        simp only [hes, Option.some.injEq, Prod.mk.injEq] at ha
                        rcases ha with ⟨rfl, _⟩
                        intro y gg' vv' hy
                        by_cases hys : y = src
                        · subst hys; simp [bindRun] at hy
                        · simp only [bindRun, hys, ↓reduceIte] at hy; exact h1 y gg' vv' hy
                    | unbound | spent | unit | int | handle _ => simp [hes] at ha
                | joinChild _ _ => simp [runWorkerInstr] at ha
  unfold runWorker at hrunW
  cases hwi : runWorkerInstrs child (bindRun (fun _ => .unbound) 0 (.buffer g0 v0)) w.instructions with
  | none => simp [hwi] at hrunW
  | some p =>
      rcases p with ⟨renv, evs⟩
      simp only [hwi] at hrunW
      have hrenvG := hbufG w.instructions _ renv evs
        (fun y gg vv hy => by
          by_cases hy0 : y = 0
          · subst hy0; simp [bindRun] at hy; exact hy.1.symm
          · simp [bindRun, hy0] at hy) hwi
      cases wterm : w.terminator with
      | ret op =>
          simp only [wterm] at hrunW
          cases op with
          | moveSlot src =>
              simp only at hrunW
              cases hsr : renv src with
              | buffer gg vv =>
                  simp only [hsr, Option.some.injEq, Prod.mk.injEq, RunSlot.buffer.injEq] at hrunW
                  rcases hrunW with ⟨_, rfl, rfl⟩
                  exact hrenvG src gg vv hsr
              | unbound | spent | unit | int | handle _ => simp [hsr] at hrunW
          | unit => simp at hrunW
          | slot src =>
              cases hsr : renv src <;> simp [hsr] at hrunW
          | lit vv =>
              by_cases hlim : vv < literalLimit <;> simp [hlim] at hrunW
      | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | goto _ => simp [wterm] at hrunW

/-- Helper: in `RootEnvMatch`, if `rec` owns `g` and `rec` is at `before ++ rec :: after`,
no root slot and no other record in `before ++ after` owns `g`. -/
private theorem owned_by_record_exclusive {workers : List WorkerFn} {sigs : List WorkerSig}
    {cst : CheckState} {rst : RunState} {s : EmittedState}
    {before after : List StartRecord} {rec : StartRecord} {g : Nat}
    (hmatch : RootEnvMatch workers sigs cst rst s)
    (hrecs : s.records = before ++ rec :: after)
    (hown : recordOwnsBuffer rec g) :
    (∀ x v, s.env x ≠ .buffer g v) ∧
    (∀ r ∈ before ++ after, ¬ recordOwnsBuffer r g) := by
  rcases hmatch with ⟨_, hslots, _, _, hnd, hrecAll, _, _, _, _, _, hhbu, hbdh, _⟩
  rw [hrecs] at hnd hrecAll
  have hndE := nodup_map_erase hnd
  obtain ⟨x0, w0, g0, v0, hx0, hrm0⟩ := hrecAll rec (by simp)
  have hg_eq : g = g0 := by
    rcases hrm0 with ⟨_, wfn0, bufs0, res0, hw0, hrun0, hph0⟩
    unfold recordOwnsBuffer at hown
    cases hp : rec.phase with
    | running ins trm wenv =>
        rw [hp] at hown hph0
        rcases hown with ⟨v, hv⟩
        exact (hph0.1 0 g v hv).2.1
    | finished res' =>
        rw [hp] at hown hph0
        rcases hph0 with ⟨rfl, _⟩
        cases res' with
        | buffer g' p' =>
            simp only at hown; subst hown
            exact runWorker_returns_same_gen hrun0
        | unit | i32 _ => cases hown
  subst hg_eq
  refine ⟨?_, ?_⟩
  · intro x v hbuf
    have hsm := hslots x
    cases hcx : cst.env x with
    | buffer =>
        rw [hcx] at hsm; rcases hsm with ⟨g1, v1, hr1, hs1⟩
        rw [hbuf] at hs1; cases hs1
        exact hbdh x x0 g v rec.identity w0 v0 hr1 hx0
    | unbound | spent | unit => rw [hcx] at hsm; rw [hsm.2] at hbuf; cases hbuf
    | int => rw [hcx] at hsm; rcases hsm with ⟨_, _, hs1⟩; rw [hs1] at hbuf; cases hbuf
    | handle _ => rw [hcx] at hsm; rcases hsm with ⟨_, _, _, _, _, hs1, _⟩; rw [hs1] at hbuf; cases hbuf
  · intro r hr hownR
    obtain ⟨xr, wr, gr, vr, hxr, hrmR⟩ := hrecAll r (by
      simp only [List.mem_append] at hr
      rcases hr with hb | ha
      · simp [hb]
      · simp [ha])
    have hgr_eq : g = gr := by
      rcases hrmR with ⟨_, wfnr, bufsr, resr, _, hrunr, hphr⟩
      unfold recordOwnsBuffer at hownR
      cases hp : r.phase with
      | running ins trm wenv =>
          rw [hp] at hownR hphr
          rcases hownR with ⟨v, hv⟩
          exact (hphr.1 0 g v hv).2.1
      | finished res' =>
          rw [hp] at hownR hphr
          rcases hphr with ⟨rfl, _⟩
          cases res' with
          | buffer g' p' =>
              simp only at hownR; subst hownR
              exact runWorker_returns_same_gen hrunr
          | unit | i32 _ => cases hownR
    subst hgr_eq
    have hxeq := hhbu xr x0 r.identity wr g vr rec.identity w0 v0 hxr hx0
    subst hxeq
    rw [hx0] at hxr
    simp only [RunSlot.handle.injEq] at hxr
    exact hndE.2 r hr hxr.1.symm

/-- Stepping one entry instruction factors its emitted events out of `runFromExec`. -/
private theorem runFromExec_cons {workers : List WorkerFn} {blocks : List TaskBlock}
    {fuel : Nat} {ins : TaskInstr} {rest : List TaskInstr} {term : TaskTerm}
    {rst rst1 : RunState} {es1 rem : List Event}
    (hins : runEntryInstr workers rst ins = some (rst1, es1))
    (hrun : runFromExec workers blocks fuel (ins :: rest) term rst = some rem) :
    ∃ rem', rem = es1 ++ rem' ∧ runFromExec workers blocks fuel rest term rst1 = some rem' := by
  simp only [runFromExec, runEntryInstrs, hins] at hrun ⊢
  cases hrr : runEntryInstrs workers rst1 rest with
  | none => simp [hrr] at hrun
  | some p =>
      rcases p with ⟨rst2, es2⟩
      simp only [hrr] at hrun ⊢
      cases term with
      | tryAlloc dst value okBlock errBlock =>
          by_cases hc : rst2.env dst = .unbound ∧ value < literalLimit
          · simp only [hc, and_self, ↓reduceIte] at hrun ⊢
            cases hb : runBlock workers blocks fuel okBlock
                ⟨bindRun rst2.env dst (.buffer rst2.nextGeneration value),
                  rst2.nextGeneration + 1, rst2.nextChild⟩ with
            | none => simp [hb] at hrun
            | some e2 =>
                simp only [hb, Option.some.injEq] at hrun ⊢
                exact ⟨es2 ++ .allocated 0 rst2.nextGeneration value :: e2,
                  by simpa [List.append_assoc] using hrun.symm, rfl⟩
          · simp [hc] at hrun
      | trySpawn h worker arg okBlock errBlock =>
          cases hw : workers[worker]? with
          | none => simp [hw] at hrun
          | some wfn =>
              simp only [hw] at hrun ⊢
              cases ha : rst2.env arg with
              | buffer gen val =>
                  simp only [ha] at hrun ⊢
                  by_cases hh : rst2.env h = .unbound
                  · simp only [hh, ↓reduceIte] at hrun ⊢
                    cases hb : runBlock workers blocks fuel okBlock
                        ⟨bindRun (bindRun rst2.env arg .spent) h
                            (.handle rst2.nextChild worker gen val),
                          rst2.nextGeneration, rst2.nextChild + 1⟩ with
                    | none => simp [hb] at hrun
                    | some e2 =>
                        simp only [hb, Option.some.injEq] at hrun ⊢
                        exact ⟨es2 ++ .spawned rst2.nextChild worker :: e2,
                          by simpa [List.append_assoc] using hrun.symm, rfl⟩
                  · simp [hh] at hrun
              | unbound | spent | unit | int | handle _ => simp [ha] at hrun
      | goto target =>
          cases hb : runBlock workers blocks fuel target rst2 with
          | none => simp [hb] at hrun
          | some e2 =>
              simp only [hb, Option.some.injEq] at hrun ⊢
              exact ⟨es2 ++ e2, by simpa [List.append_assoc] using hrun.symm, rfl⟩
      | ret op =>
          cases op with
          | lit value =>
              by_cases hlim : value < literalLimit
              · simp only [hlim, ↓reduceIte, Option.some.injEq] at hrun ⊢
                exact ⟨es2 ++ [.completed 0 (.i32 value)],
                  by simpa [List.append_assoc] using hrun.symm, rfl⟩
              · simp [hlim] at hrun
          | slot x =>
              cases hx : rst2.env x with
              | int value =>
                  simp only [hx, Option.some.injEq] at hrun ⊢
                  exact ⟨es2 ++ [.completed 0 (.i32 value)],
                    by simpa [List.append_assoc] using hrun.symm, rfl⟩
              | unbound | spent | unit | buffer | handle _ => simp [hx] at hrun
          | unit => simp at hrun
          | moveSlot _ => simp at hrun

/-- **Key step lemma**: every `EmittedStep` preserves `SimInv`. -/
private theorem emitted_step_preserves_simInv {m : TaskModule} {sigs : List WorkerSig}
    {t : List Event} {s s' : EmittedState}
    (hw : checkWorkers m.workers = some sigs)
    (hinv : SimInv m sigs t s) (hstep : EmittedStep (emitModule m) s s') :
    SimInv m sigs t s' := by
  cases hstep with
  | rootEnter hctrl hblk =>
      rename_i fuel bid blk
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rem, hmatch, hchk, hrun, hlog⟩
      simp only [emitModule, List.getElem?_map] at hblk
      cases hraw : m.blocks[bid]? with
      | none => simp [hraw] at hblk
      | some rawBlk =>
          simp only [hraw, Option.map_some, Option.some.injEq] at hblk
          subst hblk
          simp only [checkBlock, hraw] at hchk
          simp only [runBlock, hraw] at hrun
          exact ⟨cst, rst, rawBlk.instructions, rawBlk.terminator, rem,
            rfl, rfl, hmatch, hchk, hrun, hlog⟩
  | rootRead hctrl hsrc hdst =>
      rename_i fuel dst src gen val rest term
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | nil => simp at hinstrs
      | cons rawIns rawRest =>
          simp only [List.map_cons, List.cons.injEq] at hinstrs
          rcases hinstrs with ⟨hinsEq, rfl⟩
          cases rawIns with
          | readBuffer d s0 =>
              simp only [emitInstr, EmittedInstr.bufferRead.injEq] at hinsEq
              rcases hinsEq with ⟨rfl, rfl⟩
              rcases hmatch with ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
                hbu, hhu, hhbu, hbdh, hlb⟩
              simp only [checkFromExec, checkEntryInstrs, checkEntryInstr] at hchk
              cases hcs : cst.env src with
              | buffer =>
                  simp only [hcs] at hchk
                  by_cases hcd : cst.env dst = .unbound
                  · simp only [hcd, ↓reduceIte] at hchk
                    have hsM := hslots src; rw [hcs] at hsM
                    rcases hsM with ⟨g0, v0, hrs0, hss0⟩
                    rw [hsrc] at hss0; cases hss0
                    have hdM := hslots dst; rw [hcd] at hdM
                    obtain ⟨rem', hremEq, hrun'⟩ := runFromExec_cons
                      (rst1 := ⟨bindRun rst.env dst (.int val), rst.nextGeneration, rst.nextChild⟩)
                      (es1 := [.read 0 gen val])
                      (by simp [runEntryInstr, hrs0, hdM.1]) hrun
                    refine ⟨⟨dst :: cst.names, bindCheck cst.env dst .int⟩,
                      ⟨bindRun rst.env dst (.int val), rst.nextGeneration, rst.nextChild⟩,
                      rawRest, rawTerm, rem', rfl, hterm, ?_, hchk, hrun', ?_⟩
                    · have hd_not_h : ∀ c' w' g' v', rst.env dst ≠ .handle c' w' g' v' := by
                        intro c' w' g' v' hm; rw [hdM.1] at hm; cases hm
                      refine ⟨?_, ?_, hng, hnc, hnd, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
                      · intro x hx
                        by_cases hxd : x = dst
                        · subst x; simp
                        · simp only [bindCheck, hxd, ↓reduceIte] at hx
                          exact List.mem_cons_of_mem _ (hnames x hx)
                      · intro x
                        by_cases hxd : x = dst
                        · subst x; simp [bindCheck, bindRun, bindEmitted]
                        · simp only [bindCheck, bindRun, bindEmitted, hxd, ↓reduceIte]
                          exact hslots x
                      · intro rec hrec
                        obtain ⟨x, w, g, v, hx, hrm⟩ := hrecAll rec hrec
                        have hxd : x ≠ dst := fun e => by subst e; exact hd_not_h _ _ _ _ hx
                        exact ⟨x, w, g, v, by simp [bindRun, hxd, hx], hrm⟩
                      · intro x c w g v hx
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · simp only [bindRun, hxd, ↓reduceIte] at hx
                          exact hrecEx x c w g v hx
                      · intro x g v hx
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · simp only [bindRun, hxd, ↓reduceIte] at hx
                          exact hblt x g v hx
                      · intro x c w g v hx
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · simp only [bindRun, hxd, ↓reduceIte] at hx
                          exact hclt x c w g v hx
                      · intro x y g v1 v2 hx hy
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · by_cases hyd : y = dst
                          · subst y; simp [bindRun] at hy
                          · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hbu x y g v1 v2 hx hy
                      · intro x y c w1 g1 v1 w2 g2 v2 hx hy
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · by_cases hyd : y = dst
                          · subst y; simp [bindRun] at hy
                          · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hhu x y c w1 g1 v1 w2 g2 v2 hx hy
                      · intro x y c1 w1 g v1 c2 w2 v2 hx hy
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · by_cases hyd : y = dst
                          · subst y; simp [bindRun] at hy
                          · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hhbu x y c1 w1 g v1 c2 w2 v2 hx hy
                      · intro x y g v1 c w v2 hx hy
                        by_cases hxd : x = dst
                        · subst x; simp [bindRun] at hx
                        · by_cases hyd : y = dst
                          · subst y; simp [bindRun] at hy
                          · simp only [bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hbdh x y g v1 c w v2 hx hy
                      · intro g
                        rw [hlb g]
                        constructor
                        · rintro (⟨x, v, hx⟩ | hrec)
                          · left
                            have hxd : x ≠ dst := fun e => by subst e; rw [hdM.2] at hx; cases hx
                            exact ⟨x, v, by simp [bindEmitted, hxd, hx]⟩
                          · exact Or.inr hrec
                        · rintro (⟨x, v, hx⟩ | hrec)
                          · left
                            by_cases hxd : x = dst
                            · subst x; simp [bindEmitted] at hx
                            · simp only [bindEmitted, hxd, ↓reduceIte] at hx
                              exact ⟨x, v, hx⟩
                          · exact Or.inr hrec
                    · simpa [logBufferEvent, hremEq, List.append_assoc] using hlog
                  · simp [hcd] at hchk
              | unbound | spent | unit | int | handle _ => simp [hcs] at hchk
          | dropBuffer _ => simp [emitInstr] at hinsEq
          | joinChild _ _ => simp [emitInstr] at hinsEq
  | rootDrop hctrl hsrc =>
      rename_i fuel src gen val rest term
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | nil => simp at hinstrs
      | cons rawIns rawRest =>
          simp only [List.map_cons, List.cons.injEq] at hinstrs
          rcases hinstrs with ⟨hinsEq, rfl⟩
          cases rawIns with
          | dropBuffer s0 =>
              simp only [emitInstr, EmittedInstr.bufferDrop.injEq] at hinsEq
              subst src
              rcases hmatch with ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
                hbu, hhu, hhbu, hbdh, hlb⟩
              simp only [checkFromExec, checkEntryInstrs, checkEntryInstr] at hchk
              cases hcs : cst.env s0 with
              | buffer =>
                  simp only [hcs] at hchk
                  have hsM := hslots s0; rw [hcs] at hsM
                  rcases hsM with ⟨g0, v0, hrs0, hss0⟩
                  rw [hsrc] at hss0; cases hss0
                  obtain ⟨rem', hremEq, hrun'⟩ := runFromExec_cons
                    (rst1 := ⟨bindRun rst.env s0 .spent, rst.nextGeneration, rst.nextChild⟩)
                    (es1 := [.dropped 0 gen])
                    (by simp [runEntryInstr, hrs0]) hrun
                  refine ⟨⟨cst.names, bindCheck cst.env s0 .spent⟩,
                    ⟨bindRun rst.env s0 .spent, rst.nextGeneration, rst.nextChild⟩,
                    rawRest, rawTerm, rem', rfl, hterm, ?_, hchk, hrun', ?_⟩
                  · refine ⟨?_, ?_, hng, hnc, hnd, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
                    · intro x hx
                      by_cases hxs : x = s0
                      · subst x; exact hnames s0 (by simp [hcs])
                      · simp only [bindCheck, hxs, ↓reduceIte] at hx
                        exact hnames x hx
                    · intro x
                      by_cases hxs : x = s0
                      · subst x; simp [bindCheck, bindRun, bindEmitted]
                      · simp only [bindCheck, bindRun, bindEmitted, hxs, ↓reduceIte]
                        exact hslots x
                    · intro rec hrec
                      obtain ⟨x, w, g, v, hx, hrm⟩ := hrecAll rec hrec
                      have hxs : x ≠ s0 := fun e => by subst e; rw [hrs0] at hx; cases hx
                      exact ⟨x, w, g, v, by simp [bindRun, hxs, hx], hrm⟩
                    · intro x c w g v hx
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · simp only [bindRun, hxs, ↓reduceIte] at hx
                        exact hrecEx x c w g v hx
                    · intro x g v hx
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · simp only [bindRun, hxs, ↓reduceIte] at hx
                        exact hblt x g v hx
                    · intro x c w g v hx
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · simp only [bindRun, hxs, ↓reduceIte] at hx
                        exact hclt x c w g v hx
                    · intro x y g v1 v2 hx hy
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · by_cases hys : y = s0
                        · subst y; simp [bindRun] at hy
                        · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                          exact hbu x y g v1 v2 hx hy
                    · intro x y c w1 g1 v1 w2 g2 v2 hx hy
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · by_cases hys : y = s0
                        · subst y; simp [bindRun] at hy
                        · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                          exact hhu x y c w1 g1 v1 w2 g2 v2 hx hy
                    · intro x y c1 w1 g v1 c2 w2 v2 hx hy
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · by_cases hys : y = s0
                        · subst y; simp [bindRun] at hy
                        · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                          exact hhbu x y c1 w1 g v1 c2 w2 v2 hx hy
                    · intro x y g v1 c w v2 hx hy
                      by_cases hxs : x = s0
                      · subst x; simp [bindRun] at hx
                      · by_cases hys : y = s0
                        · subst y; simp [bindRun] at hy
                        · simp only [bindRun, hxs, hys, ↓reduceIte] at hx hy
                          exact hbdh x y g v1 c w v2 hx hy
                    · intro g
                      simp only [List.mem_filter, bne_iff_ne, ne_eq]
                      rw [hlb g]
                      constructor
                      · rintro ⟨(⟨x, v, hx⟩ | ⟨rec, hrec, hown⟩), hne⟩
                        · left
                          have hxs : x ≠ s0 := fun e => by
                            subst e; rw [hsrc] at hx; cases hx; exact hne rfl
                          exact ⟨x, v, by simp [bindEmitted, hxs, hx]⟩
                        · exact Or.inr ⟨rec, hrec, hown⟩
                      · rintro (⟨x, v, hx⟩ | ⟨rec, hrec, hown⟩)
                        · by_cases hxs : x = s0
                          · subst x; simp [bindEmitted] at hx
                          · simp only [bindEmitted, hxs, ↓reduceIte] at hx
                            refine ⟨Or.inl ⟨x, v, hx⟩, fun heq => ?_⟩
                            subst heq
                            have hsm := hslots x
                            cases hcx : cst.env x with
                            | buffer =>
                                rw [hcx] at hsm; rcases hsm with ⟨g1, v1, hr1, hs1⟩
                                rw [hx] at hs1; cases hs1
                                exact hxs (hbu x s0 g v val hr1 hrs0)
                            | unbound | spent | unit => rw [hcx] at hsm; rw [hsm.2] at hx; cases hx
                            | int => rw [hcx] at hsm; rcases hsm with ⟨_, _, hs1⟩; rw [hs1] at hx; cases hx
                            | handle _ => rw [hcx] at hsm; rcases hsm with ⟨_, _, _, _, _, hs1, _⟩; rw [hs1] at hx; cases hx
                        · refine ⟨Or.inr ⟨rec, hrec, hown⟩, fun heq => ?_⟩
                          subst heq
                          obtain ⟨before, after, hsplit⟩ := List.append_of_mem hrec
                          have hexcl := owned_by_record_exclusive
                            ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
                              hbu, hhu, hhbu, hbdh, hlb⟩ hsplit hown
                          exact hexcl.1 s0 val hsrc
                  · simpa [logBufferEvent, hremEq, List.append_assoc] using hlog
              | unbound | spent | unit | int | handle _ => simp [hcs] at hchk
          | readBuffer _ _ => simp [emitInstr] at hinsEq
          | joinChild _ _ => simp [emitInstr] at hinsEq
  | rootCollect hctrl hh hdst hrecs hid hfin =>
      rename_i fuel dst h child rest term before after rec res
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | nil => simp at hinstrs
      | cons rawIns rawRest =>
          simp only [List.map_cons, List.cons.injEq] at hinstrs
          rcases hinstrs with ⟨hinsEq, rfl⟩
          cases rawIns with
          | joinChild d h0 =>
              simp only [emitInstr, EmittedInstr.taskCollect.injEq] at hinsEq
              rcases hinsEq with ⟨h1, h2⟩; subst dst h
              have hmatchOrig := hmatch
              rcases hmatch with ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
                hbu, hhu, hhbu, hbdh, hlb⟩
              simp only [checkFromExec, checkEntryInstrs, checkEntryInstr] at hchk
              cases hch : cst.env h0 with
              | handle sig =>
                  simp only [hch] at hchk
                  by_cases hcd : cst.env d = .unbound
                  · simp only [hcd, ↓reduceIte] at hchk
                    have hhM := hslots h0; rw [hch] at hhM
                    rcases hhM with ⟨c0, w0, g0, v0, hrh0, hsh0, hsigw⟩
                    rw [hh] at hsh0; cases hsh0
                    have hdM := hslots d; rw [hcd] at hdM
                    have hrecMem : rec ∈ s.records := by rw [hrecs]; simp
                    obtain ⟨xr, wr, gr, vr, hxr, hrm⟩ := hrecAll rec hrecMem
                    rw [hid] at hxr
                    have hxeq : xr = h0 := hhu xr h0 child wr gr vr w0 g0 v0 hxr hrh0
                    subst xr
                    rw [hrh0] at hxr; cases hxr
                    rcases hrm with ⟨_, wfn, bufs, res0, hwfn, hrunW, hph⟩
                    rw [hfin] at hph
                    rcases hph with ⟨rfl, hbufsEq⟩
                    rw [hid] at hrunW
                    let wEvs := bufs.map (logBufferEvent child) ++ [logResult child res]
                    let rst1 : RunState :=
                      ⟨bindRun (bindRun rst.env h0 .spent) d (resultToRunSlot res),
                        rst.nextGeneration, rst.nextChild⟩
                    have ⟨rem', hremEq, hrun'⟩ := runFromExec_cons
                      (rst1 := rst1) (es1 := wEvs ++ [.joined child])
                      (by simp [runEntryInstr, hrh0, hdM.1, hwfn, hrunW, wEvs, rst1]) hrun
                    obtain ⟨wfn', hwfn', hchkW⟩ := checkWorkers_getElem? hw w0 sig hsigw
                    rw [hwfn] at hwfn'; cases hwfn'
                    obtain ⟨bufs', res', hrunW', _, hkeepW, hrelW, hyieldW⟩ :=
                      checked_worker_sound (child := child) (gen := g0) (val := v0) hchkW
                    rw [hrunW] at hrunW'
                    simp only [Option.some.injEq, Prod.mk.injEq] at hrunW'
                    have hresSlotEq : resultToRunSlot res = resultToRunSlot res' := hrunW'.2
                    have hresEq : res = res' := by
                      cases res <;> cases res' <;> simp [resultToRunSlot] at hresSlotEq <;>
                        first | rfl | (rcases hresSlotEq with ⟨rfl, rfl⟩; rfl) | (subst hresSlotEq; rfl)
                    subst hresEq
                    have hndE := nodup_map_erase (hrecs ▸ hnd)
                    have hresNoHandle : ∀ c' w' g' v', resultToRunSlot res ≠ .handle c' w' g' v' := by
                      cases res <;> simp [resultToRunSlot]
                    have hresBufEq : ∀ g' v', resultToRunSlot res = .buffer g' v' → g' = g0 ∧ v' = v0 := by
                      cases sig with
                      | keep =>
                          rcases hkeepW rfl with ⟨rfl, _⟩
                          intro g' v' hq; simp [resultToRunSlot] at hq; exact ⟨hq.1.symm, hq.2.symm⟩
                      | release => rcases hrelW rfl with ⟨rfl, _⟩; intro g' v' hq; simp [resultToRunSlot] at hq
                      | yield => rcases hyieldW rfl with ⟨⟨_, rfl⟩, _⟩; intro g' v' hq; simp [resultToRunSlot] at hq
                    refine ⟨⟨d :: cst.names, bindCheck (bindCheck cst.env h0 .spent) d (workerResultSlot sig)⟩,
                      rst1, rawRest, rawTerm, rem', rfl, hterm, ?_, hchk, hrun', ?_⟩
                    · refine ⟨?_, ?_, hng, hnc, hndE.1, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
                      · intro x hx
                        by_cases hxd : x = d
                        · subst x; simp
                        · simp only [bindCheck, hxd, ↓reduceIte] at hx
                          by_cases hxh : x = h0
                          · subst x; exact List.mem_cons_of_mem _ (hnames h0 (by simp [hch]))
                          · simp only [hxh, ↓reduceIte] at hx
                            exact List.mem_cons_of_mem _ (hnames x hx)
                      · intro x
                        by_cases hxd : x = d
                        · subst x
                          simp only [bindCheck_self, rst1, bindRun_self, bindEmitted_self]
                          cases sig with
                          | keep =>
                              rcases hkeepW rfl with ⟨rfl, _⟩
                              exact ⟨g0, v0, rfl, rfl⟩
                          | release =>
                              rcases hrelW rfl with ⟨rfl, _⟩
                              exact ⟨rfl, rfl⟩
                          | yield =>
                              rcases hyieldW rfl with ⟨⟨rv, rfl⟩, _⟩
                              exact ⟨rv, rfl, rfl⟩
                        · by_cases hxh : x = h0
                          · subst x; simp [bindCheck, rst1, bindRun, bindEmitted, hxd]
                          · simp only [bindCheck, rst1, bindRun, bindEmitted, hxd, hxh, ↓reduceIte]
                            exact hslots x
                      · intro r hr
                        have hrS : r ∈ s.records := by
                          rw [hrecs]
                          rcases List.mem_append.mp hr with hb | ha
                          · simp [hb]
                          · simp [ha]
                        obtain ⟨x, w, g, v, hx, hrmR⟩ := hrecAll r hrS
                        have hxd : x ≠ d := fun e => by subst e; rw [hdM.1] at hx; cases hx
                        have hxh : x ≠ h0 := fun e => by
                          subst e; rw [hrh0] at hx; cases hx
                          exact hndE.2 r hr hid.symm
                        exact ⟨x, w, g, v, by simp [rst1, bindRun, hxd, hxh, hx], hrmR⟩
                      · intro x c w g v hx
                        by_cases hxd : x = d
                        · subst x; simp only [rst1, bindRun_self] at hx
                          exact absurd hx (hresNoHandle _ _ _ _)
                        · by_cases hxh : x = h0
                          · subst x; simp [rst1, bindRun, hxd] at hx
                          · simp only [rst1, bindRun, hxd, hxh, ↓reduceIte] at hx
                            obtain ⟨r, hr, hrid⟩ := hrecEx x c w g v hx
                            rw [hrecs] at hr
                            simp only [List.mem_append, List.mem_cons] at hr
                            rcases hr with hb | rfl | ha
                            · exact ⟨r, List.mem_append_left _ hb, hrid⟩
                            · rw [hid] at hrid; subst hrid
                              exact absurd (hhu x h0 child w g v w0 g0 v0 hx hrh0) hxh
                            · exact ⟨r, List.mem_append_right _ ha, hrid⟩
                      · intro x g v hx
                        by_cases hxd : x = d
                        · subst x; simp only [rst1, bindRun_self] at hx
                          obtain ⟨rfl, rfl⟩ := hresBufEq g v hx
                          exact (hclt h0 child w0 g v hrh0).2
                        · by_cases hxh : x = h0
                          · subst x; simp [rst1, bindRun, hxd] at hx
                          · simp only [rst1, bindRun, hxd, hxh, ↓reduceIte] at hx
                            exact hblt x g v hx
                      · intro x c w g v hx
                        by_cases hxd : x = d
                        · subst x; simp only [rst1, bindRun_self] at hx
                          exact absurd hx (hresNoHandle _ _ _ _)
                        · by_cases hxh : x = h0
                          · subst x; simp [rst1, bindRun, hxd] at hx
                          · simp only [rst1, bindRun, hxd, hxh, ↓reduceIte] at hx
                            exact hclt x c w g v hx
                      · intro x y g v1 v2 hx hy
                        by_cases hxd : x = d
                        · subst x; simp only [rst1, bindRun_self] at hx
                          obtain ⟨rfl, _⟩ := hresBufEq g v1 hx
                          by_cases hyd : y = d
                          · exact hyd.symm
                          · by_cases hyh : y = h0
                            · subst y; simp [rst1, bindRun, hyd] at hy
                            · simp only [rst1, bindRun, hyd, hyh, ↓reduceIte] at hy
                              exact False.elim (hbdh y h0 g v2 child w0 v0 hy hrh0)
                        · by_cases hyd : y = d
                          · subst y; simp only [rst1, bindRun_self] at hy
                            obtain ⟨rfl, _⟩ := hresBufEq g v2 hy
                            by_cases hxh : x = h0
                            · subst x; simp [rst1, bindRun, hxd] at hx
                            · simp only [rst1, bindRun, hxd, hxh, ↓reduceIte] at hx
                              exact False.elim (hbdh x h0 g v1 child w0 v0 hx hrh0)
                          · by_cases hxh : x = h0
                            · subst x; simp [rst1, bindRun, hxd] at hx
                            · by_cases hyh : y = h0
                              · subst y; simp [rst1, bindRun, hyd] at hy
                              · simp only [rst1, bindRun, hxd, hyd, hxh, hyh, ↓reduceIte] at hx hy
                                exact hbu x y g v1 v2 hx hy
                      · intro x y c w1 g1 v1 w2 g2 v2 hx hy
                        by_cases hxd : x = d
                        · subst x; simp only [rst1, bindRun_self] at hx
                          exact absurd hx (hresNoHandle _ _ _ _)
                        · by_cases hyd : y = d
                          · subst y; simp only [rst1, bindRun_self] at hy
                            exact absurd hy (hresNoHandle _ _ _ _)
                          · by_cases hxh : x = h0
                            · subst x; simp [rst1, bindRun, hxd] at hx
                            · by_cases hyh : y = h0
                              · subst y; simp [rst1, bindRun, hyd] at hy
                              · simp only [rst1, bindRun, hxd, hyd, hxh, hyh, ↓reduceIte] at hx hy
                                exact hhu x y c w1 g1 v1 w2 g2 v2 hx hy
                      · intro x y c1 w1 g v1 c2 w2 v2 hx hy
                        by_cases hxd : x = d
                        · subst x; simp only [rst1, bindRun_self] at hx
                          exact absurd hx (hresNoHandle _ _ _ _)
                        · by_cases hyd : y = d
                          · subst y; simp only [rst1, bindRun_self] at hy
                            exact absurd hy (hresNoHandle _ _ _ _)
                          · by_cases hxh : x = h0
                            · subst x; simp [rst1, bindRun, hxd] at hx
                            · by_cases hyh : y = h0
                              · subst y; simp [rst1, bindRun, hyd] at hy
                              · simp only [rst1, bindRun, hxd, hyd, hxh, hyh, ↓reduceIte] at hx hy
                                exact hhbu x y c1 w1 g v1 c2 w2 v2 hx hy
                      · intro x y g v1 c w v2 hx hy
                        by_cases hyd : y = d
                        · subst y; simp only [rst1, bindRun_self] at hy
                          exact absurd hy (hresNoHandle _ _ _ _)
                        · by_cases hyh : y = h0
                          · subst y; simp [rst1, bindRun, hyd] at hy
                          · simp only [rst1, bindRun, hyd, hyh, ↓reduceIte] at hy
                            by_cases hxd : x = d
                            · subst x; simp only [rst1, bindRun_self] at hx
                              obtain ⟨rfl, _⟩ := hresBufEq g v1 hx
                              exact hyh (hhbu y h0 c w g v2 child w0 v0 hy hrh0)
                            · by_cases hxh : x = h0
                              · subst x; simp [rst1, bindRun, hxd] at hx
                              · simp only [rst1, bindRun, hxd, hxh, ↓reduceIte] at hx
                                exact hbdh x y g v1 c w v2 hx hy
                      · intro g
                        rw [hlb g]
                        constructor
                        · rintro (⟨x, v, hx⟩ | ⟨r, hr, hown⟩)
                          · left
                            have hxd : x ≠ d := fun e => by subst e; rw [hdM.2] at hx; cases hx
                            have hxh : x ≠ h0 := fun e => by subst e; rw [hh] at hx; cases hx
                            exact ⟨x, v, by simp [bindEmitted, hxd, hxh, hx]⟩
                          · rw [hrecs] at hr
                            simp only [List.mem_append, List.mem_cons] at hr
                            rcases hr with hb | rfl | ha
                            · exact Or.inr ⟨r, List.mem_append_left _ hb, hown⟩
                            · unfold recordOwnsBuffer at hown
                              rw [hfin] at hown
                              cases res with
                              | buffer g' p' =>
                                  simp only at hown; subst hown
                                  exact Or.inl ⟨d, p', by simp [bindEmitted, resultToVal]⟩
                              | unit | i32 _ => cases hown
                            · exact Or.inr ⟨r, List.mem_append_right _ ha, hown⟩
                        · rintro (⟨x, v, hx⟩ | ⟨r, hr, hown⟩)
                          · by_cases hxd : x = d
                            · subst x
                              simp only [bindEmitted_self] at hx
                              cases res with
                              | buffer g' p' =>
                                  simp only [resultToVal, EmittedVal.buffer.injEq] at hx
                                  rcases hx with ⟨rfl, rfl⟩
                                  exact Or.inr ⟨rec, hrecMem, by simp [recordOwnsBuffer, hfin]⟩
                              | unit | i32 _ => simp [resultToVal] at hx
                            · by_cases hxh : x = h0
                              · subst x; simp [bindEmitted, hxd] at hx
                              · simp only [bindEmitted, hxd, hxh, ↓reduceIte] at hx
                                exact Or.inl ⟨x, v, hx⟩
                          · refine Or.inr ⟨r, ?_, hown⟩
                            rw [hrecs]
                            rcases List.mem_append.mp hr with hb | ha
                            · simp [hb]
                            · simp [ha]
                    · simpa [hbufsEq, wEvs, hremEq, List.append_assoc] using hlog
                  · simp [hcd] at hchk
              | unbound | spent | unit | int | buffer => simp [hch] at hchk
          | readBuffer _ _ => simp [emitInstr] at hinsEq
          | dropBuffer _ => simp [emitInstr] at hinsEq
  | rootAlloc hctrl hdst hlim =>
      rename_i fuel dst val okBlock errBlock
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | cons _ _ => simp at hinstrs
      | nil =>
          cases rawTerm with
          | tryAlloc d v ok err =>
              simp only [emitTerm, EmittedTerm.bufferNew.injEq] at hterm
              rcases hterm with ⟨h1, h2, h3, h4⟩; subst dst val okBlock errBlock
              rcases hmatch with ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
                hbu, hhu, hhbu, hbdh, hlb⟩
              simp only [checkFromExec, checkEntryInstrs] at hchk
              split at hchk
              · rename_i hcond
                rcases hcond with ⟨hcd, _⟩
                have hok := (Bool.and_eq_true _ _ |>.mp hchk).1
                have hdM := hslots d; rw [hcd] at hdM
                simp only [runFromExec, runEntryInstrs, hdM.1, hlim, and_self, ↓reduceIte] at hrun
                cases hb2 : runBlock m.workers m.blocks fuel ok
                    ⟨bindRun rst.env d (.buffer rst.nextGeneration v),
                      rst.nextGeneration + 1, rst.nextChild⟩ with
                | none => simp [hb2] at hrun
                | some es2 =>
                    simp only [hb2, List.nil_append, Option.some.injEq] at hrun
                    subst hrun
                    let rst2 : RunState :=
                      ⟨bindRun rst.env d (.buffer rst.nextGeneration v),
                        rst.nextGeneration + 1, rst.nextChild⟩
                    refine ⟨⟨d :: cst.names, bindCheck cst.env d .buffer⟩, rst2, es2, ?_, hok, hb2, ?_⟩
                    · refine ⟨?_, ?_, by simp [rst2, hng], hnc, hnd, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
                      · intro x hx
                        by_cases hxd : x = d
                        · subst hxd; simp
                        · simp only [bindCheck, hxd, ↓reduceIte] at hx
                          exact List.mem_cons_of_mem _ (hnames x hx)
                      · intro x
                        by_cases hxd : x = d
                        · subst hxd; simp [rst2, bindCheck, bindRun, bindEmitted, hng]
                        · simp only [rst2, bindCheck, bindRun, bindEmitted, hxd, ↓reduceIte]
                          exact hslots x
                      · intro rec hrec
                        obtain ⟨x, w, g, vv, hx, hrm⟩ := hrecAll rec hrec
                        have hxd : x ≠ d := fun e => by subst e; rw [hdM.1] at hx; cases hx
                        exact ⟨x, w, g, vv, by simp [rst2, bindRun, hxd, hx], hrm⟩
                      · intro x c w g vv hx
                        by_cases hxd : x = d
                        · subst hxd; simp [rst2, bindRun] at hx
                        · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                          exact hrecEx x c w g vv hx
                      · intro x g vv hx
                        by_cases hxd : x = d
                        · subst x; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hx
                          rcases hx with ⟨rfl, rfl⟩; dsimp only; omega
                        · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                          have := hblt x g vv hx; dsimp only; omega
                      · intro x c w g vv hx
                        by_cases hxd : x = d
                        · subst x; simp [rst2, bindRun] at hx
                        · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                          have := hclt x c w g vv hx; exact ⟨this.1, by dsimp only; omega⟩
                      · intro x y g v1 v2 hx hy
                        by_cases hxd : x = d
                        · subst x; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hx
                          rcases hx with ⟨rfl, rfl⟩
                          by_cases hyd : y = d
                          · exact hyd.symm
                          · simp only [rst2, bindRun, hyd, ↓reduceIte] at hy
                            have := hblt y rst.nextGeneration v2 hy; omega
                        · by_cases hyd : y = d
                          · subst y; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hy
                            rcases hy with ⟨rfl, rfl⟩
                            simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                            have := hblt x rst.nextGeneration v1 hx; omega
                          · simp only [rst2, bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hbu x y g v1 v2 hx hy
                      · intro x y c w1 g1 v1 w2 g2 v2 hx hy
                        by_cases hxd : x = d
                        · subst x; simp [rst2, bindRun] at hx
                        · by_cases hyd : y = d
                          · subst y; simp [rst2, bindRun] at hy
                          · simp only [rst2, bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hhu x y c w1 g1 v1 w2 g2 v2 hx hy
                      · intro x y c1 w1 g v1 c2 w2 v2 hx hy
                        by_cases hxd : x = d
                        · subst x; simp [rst2, bindRun] at hx
                        · by_cases hyd : y = d
                          · subst y; simp [rst2, bindRun] at hy
                          · simp only [rst2, bindRun, hxd, hyd, ↓reduceIte] at hx hy
                            exact hhbu x y c1 w1 g v1 c2 w2 v2 hx hy
                      · intro x y g v1 c w v2 hx hy
                        by_cases hyd : y = d
                        · subst y; simp [rst2, bindRun] at hy
                        · simp only [rst2, bindRun, hyd, ↓reduceIte] at hy
                          by_cases hxd : x = d
                          · subst x; simp only [rst2, bindRun_self, RunSlot.buffer.injEq] at hx
                            rcases hx with ⟨rfl, rfl⟩
                            have := (hclt y c w rst.nextGeneration v2 hy).2; omega
                          · simp only [rst2, bindRun, hxd, ↓reduceIte] at hx
                            exact hbdh x y g v1 c w v2 hx hy
                      · intro g
                        simp only [List.mem_cons]
                        rw [hlb g]
                        constructor
                        · rintro (rfl | ⟨x, vv, hx⟩ | hrec)
                          · exact Or.inl ⟨d, v, by simp [bindEmitted]⟩
                          · left
                            have hxd : x ≠ d := fun e => by subst e; rw [hdM.2] at hx; cases hx
                            exact ⟨x, vv, by simp [bindEmitted, hxd, hx]⟩
                          · exact Or.inr hrec
                        · rintro (⟨x, vv, hx⟩ | hrec)
                          · by_cases hxd : x = d
                            · subst hxd; simp only [bindEmitted_self, EmittedVal.buffer.injEq] at hx
                              exact Or.inl hx.1.symm
                            · simp only [bindEmitted, hxd, ↓reduceIte] at hx
                              exact Or.inr (Or.inl ⟨x, vv, hx⟩)
                          · exact Or.inr (Or.inr hrec)
                    · simpa [logBufferEvent, hng, List.append_assoc] using hlog
              · simp at hchk
          | trySpawn _ _ _ _ _ | goto _ | ret _ => simp [emitTerm] at hterm
  | rootStart hctrl hwfnE harg hh =>
      rename_i fuel h worker arg okBlock errBlock gen val wfnE
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | cons _ _ => simp at hinstrs
      | nil =>
          cases rawTerm with
          | trySpawn h0 w0 a0 ok err =>
              simp only [emitTerm, EmittedTerm.taskStart.injEq] at hterm
              rcases hterm with ⟨h1, h2, h3, h4, h5⟩; subst h worker arg okBlock errBlock
              rcases hmatch with ⟨hnames, hslots, hng, hnc, hnd, hrecAll, hrecEx, hblt, hclt,
                hbu, hhu, hhbu, hbdh, hlb⟩
              simp only [checkFromExec, checkEntryInstrs] at hchk
              cases hsig : sigs[w0]? with
              | none => simp [hsig] at hchk
              | some sig =>
                  simp only [hsig] at hchk
                  cases hca : cst.env a0 with
                  | buffer =>
                      simp only [hca] at hchk
                      split at hchk
                      · rename_i hch
                        have hok := (Bool.and_eq_true _ _ |>.mp hchk).1
                        have haM := hslots a0; rw [hca] at haM
                        rcases haM with ⟨g0, v0, hra0, hsa0⟩
                        rw [harg] at hsa0; cases hsa0
                        have hhM := hslots h0; rw [hch] at hhM
                        simp only [emitModule, List.getElem?_map] at hwfnE
                        cases hwfn : m.workers[w0]? with
                        | none => simp [hwfn] at hwfnE
                        | some rawWfn =>
                            simp only [hwfn, Option.map_some, Option.some.injEq] at hwfnE
                            subst hwfnE
                            obtain ⟨wfn', hwfn', hchkW⟩ := checkWorkers_getElem? hw w0 sig hsig
                            rw [hwfn] at hwfn'; cases hwfn'
                            obtain ⟨bufs, res, hrunW, hevalW, hkeepW, hrelW, hyieldW⟩ :=
                              checked_worker_sound (child := s.nextChild) (gen := gen) (val := val) hchkW
                            simp only [runFromExec, runEntryInstrs, hwfn, hra0, hhM.1, ↓reduceIte] at hrun
                            cases hb2 : runBlock m.workers m.blocks fuel ok
                                ⟨bindRun (bindRun rst.env a0 .spent) h0
                                    (.handle rst.nextChild w0 gen val),
                                  rst.nextGeneration, rst.nextChild + 1⟩ with
                            | none => simp [hb2] at hrun
                            | some es2 =>
                                simp only [hb2, List.nil_append, Option.some.injEq] at hrun
                                subst hrun
                                let rst2 : RunState :=
                                  ⟨bindRun (bindRun rst.env a0 .spent) h0
                                      (.handle rst.nextChild w0 gen val),
                                    rst.nextGeneration, rst.nextChild + 1⟩
                                let newRec : StartRecord :=
                                  { identity := s.nextChild
                                    workerId := w0
                                    phase := .running (emitWorker rawWfn).instructions
                                      (emitWorker rawWfn).terminator
                                      (bindEmitted (fun _ => .unbound) 0 (.buffer gen val))
                                    events := [] }
                                have hnewRecMatch : RecordMatches m.workers newRec w0 gen val := by
                                  refine ⟨rfl, rawWfn, bufs, res, hwfn, hrunW, ?_, bufs, hevalW, rfl, ?_⟩
                                  · intro x g' v' hx
                                    by_cases hx0 : x = 0
                                    · subst hx0; simp [bindEmitted] at hx; exact ⟨rfl, hx.1.symm, hx.2.symm⟩
                                    · simp [bindEmitted, hx0] at hx
                                  · intro g' v' h0b
                                    simp only [bindEmitted_self, EmittedVal.buffer.injEq] at h0b
                                    rcases h0b with ⟨rfl, rfl⟩
                                    cases sig with
                                    | keep => exact Or.inr (hkeepW rfl).1
                                    | release =>
                                        obtain ⟨_, pre, hbuf, _⟩ := hrelW rfl
                                        exact Or.inl ⟨⟨.release, gen, 0⟩, by rw [hbuf]; simp, rfl⟩
                                    | yield =>
                                        obtain ⟨_, pre, hbuf, _⟩ := hyieldW rfl
                                        exact Or.inl ⟨⟨.release, gen, 0⟩, by rw [hbuf]; simp, rfl⟩
                                refine ⟨⟨h0 :: cst.names,
                                    bindCheck (bindCheck cst.env a0 .spent) h0 (.handle sig)⟩,
                                  rst2, es2, ?_, hok, hb2, ?_⟩
                                · refine ⟨?_, ?_, hng, by simp [rst2, hnc], ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
                                  · intro x hx
                                    by_cases hxh : x = h0
                                    · subst hxh; simp
                                    · simp only [bindCheck, hxh, ↓reduceIte] at hx
                                      by_cases hxa : x = a0
                                      · subst x; exact List.mem_cons_of_mem _ (hnames a0 (by simp [hca]))
                                      · simp only [hxa, ↓reduceIte] at hx
                                        exact List.mem_cons_of_mem _ (hnames x hx)
                                  · intro x
                                    by_cases hxh : x = h0
                                    · subst x
                                      simp only [bindCheck_self]
                                      exact ⟨s.nextChild, w0, gen, val,
                                        by simp [rst2, bindRun, hnc], by simp [bindEmitted], hsig⟩
                                    · by_cases hxa : x = a0
                                      · subst x; simp [rst2, bindCheck, bindRun, bindEmitted, hxh]
                                      · simp only [rst2, bindCheck, bindRun, bindEmitted, hxh, hxa, ↓reduceIte]
                                        exact hslots x
                                  · simp only [List.map_cons, List.nodup_cons]
                                    refine ⟨?_, hnd⟩
                                    intro hmem
                                    rcases List.mem_map.mp hmem with ⟨r, hr, hrid⟩
                                    obtain ⟨x, w, g, v, hx, _⟩ := hrecAll r hr
                                    have := (hclt x r.identity w g v hx).1
                                    omega
                                  · intro r hr
                                    rcases List.mem_cons.mp hr with rfl | hr
                                    · exact ⟨h0, w0, gen, val, by simp [rst2, bindRun, hnc], hnewRecMatch⟩
                                    · obtain ⟨x, w, g, v, hx, hrm⟩ := hrecAll r hr
                                      have hxh : x ≠ h0 := fun e => by subst e; rw [hhM.1] at hx; cases hx
                                      have hxa : x ≠ a0 := fun e => by subst e; rw [hra0] at hx; cases hx
                                      exact ⟨x, w, g, v, by simp [rst2, bindRun, hxh, hxa, hx], hrm⟩
                                  · intro x c w g v hx
                                    by_cases hxh : x = h0
                                    · subst x; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                      rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                      exact ⟨newRec, List.mem_cons_self, hnc.symm⟩
                                    · by_cases hxa : x = a0
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                        obtain ⟨r, hr, hrid⟩ := hrecEx x c w g v hx
                                        exact ⟨r, List.mem_cons_of_mem _ hr, hrid⟩
                                  · intro x g v hx
                                    by_cases hxh : x = h0
                                    · subst x; simp [rst2, bindRun] at hx
                                    · by_cases hxa : x = a0
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                        exact hblt x g v hx
                                  · intro x c w g v hx
                                    by_cases hxh : x = h0
                                    · subst x; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                      rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                      exact ⟨by dsimp only; omega, hblt a0 gen val hra0⟩
                                    · by_cases hxa : x = a0
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                        have := hclt x c w g v hx; exact ⟨by dsimp only; omega, this.2⟩
                                  · intro x y g v1 v2 hx hy
                                    by_cases hxh : x = h0
                                    · subst x; simp [rst2, bindRun] at hx
                                    · by_cases hyh : y = h0
                                      · subst y; simp [rst2, bindRun] at hy
                                      · by_cases hxa : x = a0
                                        · subst x; simp [rst2, bindRun, hxh] at hx
                                        · by_cases hya : y = a0
                                          · subst y; simp [rst2, bindRun, hyh] at hy
                                          · simp only [rst2, bindRun, hxh, hyh, hxa, hya, ↓reduceIte] at hx hy
                                            exact hbu x y g v1 v2 hx hy
                                  · intro x y c w1 g1 v1 w2 g2 v2 hx hy
                                    by_cases hxh : x = h0
                                    · subst x; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                      rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                      by_cases hyh : y = h0
                                      · exact hyh.symm
                                      · by_cases hya : y = a0
                                        · subst y; simp [rst2, bindRun, hyh] at hy
                                        · simp only [rst2, bindRun, hyh, hya, ↓reduceIte] at hy
                                          have := (hclt y rst.nextChild w2 g2 v2 hy).1; omega
                                    · by_cases hyh : y = h0
                                      · subst y; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hy
                                        rcases hy with ⟨rfl, rfl, rfl, rfl⟩
                                        by_cases hxa : x = a0
                                        · subst x; simp [rst2, bindRun, hxh] at hx
                                        · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                          have := (hclt x rst.nextChild w1 g1 v1 hx).1; omega
                                      · by_cases hxa : x = a0
                                        · subst x; simp [rst2, bindRun, hxh] at hx
                                        · by_cases hya : y = a0
                                          · subst y; simp [rst2, bindRun, hyh] at hy
                                          · simp only [rst2, bindRun, hxh, hyh, hxa, hya, ↓reduceIte] at hx hy
                                            exact hhu x y c w1 g1 v1 w2 g2 v2 hx hy
                                  · intro x y c1 w1 g v1 c2 w2 v2 hx hy
                                    by_cases hxh : x = h0
                                    · subst x; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hx
                                      rcases hx with ⟨rfl, rfl, rfl, rfl⟩
                                      by_cases hyh : y = h0
                                      · exact hyh.symm
                                      · by_cases hya : y = a0
                                        · subst y; simp [rst2, bindRun, hyh] at hy
                                        · simp only [rst2, bindRun, hyh, hya, ↓reduceIte] at hy
                                          exact False.elim (hbdh a0 y gen val c2 w2 v2 hra0 hy)
                                    · by_cases hyh : y = h0
                                      · subst y; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hy
                                        rcases hy with ⟨rfl, rfl, rfl, rfl⟩
                                        by_cases hxa : x = a0
                                        · subst x; simp [rst2, bindRun, hxh] at hx
                                        · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                          exact False.elim (hbdh a0 x gen val c1 w1 v1 hra0 hx)
                                      · by_cases hxa : x = a0
                                        · subst x; simp [rst2, bindRun, hxh] at hx
                                        · by_cases hya : y = a0
                                          · subst y; simp [rst2, bindRun, hyh] at hy
                                          · simp only [rst2, bindRun, hxh, hyh, hxa, hya, ↓reduceIte] at hx hy
                                            exact hhbu x y c1 w1 g v1 c2 w2 v2 hx hy
                                  · intro x y g v1 c w v2 hx hy
                                    by_cases hxh : x = h0
                                    · subst x; simp [rst2, bindRun] at hx
                                    · by_cases hxa : x = a0
                                      · subst x; simp [rst2, bindRun, hxh] at hx
                                      · simp only [rst2, bindRun, hxh, hxa, ↓reduceIte] at hx
                                        by_cases hyh : y = h0
                                        · subst y; simp only [rst2, bindRun_self, RunSlot.handle.injEq] at hy
                                          rcases hy with ⟨rfl, rfl, rfl, rfl⟩
                                          exact hxa (hbu x a0 gen v1 val hx hra0)
                                        · by_cases hya : y = a0
                                          · subst y; simp [rst2, bindRun, hyh] at hy
                                          · simp only [rst2, bindRun, hyh, hya, ↓reduceIte] at hy
                                            exact hbdh x y g v1 c w v2 hx hy
                                  · intro g
                                    rw [hlb g]
                                    constructor
                                    · rintro (⟨x, v, hx⟩ | ⟨r, hr, hown⟩)
                                      · by_cases hxa : x = a0
                                        · subst x; rw [harg] at hx; cases hx
                                          exact Or.inr ⟨newRec, List.mem_cons_self,
                                            ⟨val, by simp [bindEmitted]⟩⟩
                                        · have hxh : x ≠ h0 := fun e => by subst e; rw [hhM.2] at hx; cases hx
                                          exact Or.inl ⟨x, v, by simp [bindEmitted, hxh, hxa, hx]⟩
                                      · exact Or.inr ⟨r, List.mem_cons_of_mem _ hr, hown⟩
                                    · rintro (⟨x, v, hx⟩ | ⟨r, hr, hown⟩)
                                      · by_cases hxh : x = h0
                                        · subst x; simp [bindEmitted] at hx
                                        · by_cases hxa : x = a0
                                          · subst x; simp [bindEmitted, hxh] at hx
                                          · simp only [bindEmitted, hxh, hxa, ↓reduceIte] at hx
                                            exact Or.inl ⟨x, v, hx⟩
                                      · rcases List.mem_cons.mp hr with rfl | hr
                                        · simp only [recordOwnsBuffer, bindEmitted_self,
                                            EmittedVal.buffer.injEq] at hown
                                          rcases hown with ⟨v, rfl, rfl⟩
                                          exact Or.inl ⟨a0, val, harg⟩
                                        · exact Or.inr ⟨r, hr, hown⟩
                                · simpa [hnc, List.append_assoc] using hlog
                      · simp at hchk
                  | unbound | spent | unit | int | handle _ => simp [hca] at hchk
          | tryAlloc _ _ _ _ | goto _ | ret _ => simp [emitTerm] at hterm
  | rootGoto hctrl =>
      rename_i fuel target
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | cons _ _ => simp at hinstrs
      | nil =>
          cases rawTerm with
          | goto tgt =>
              simp only [emitTerm, EmittedTerm.goto.injEq] at hterm
              subst target
              simp only [checkFromExec, checkEntryInstrs] at hchk
              simp only [runFromExec, runEntryInstrs] at hrun
              cases hb2 : runBlock m.workers m.blocks fuel tgt rst with
              | none => simp [hb2] at hrun
              | some es2 =>
                  simp only [hb2, List.nil_append, Option.some.injEq] at hrun
                  subst hrun
                  exact ⟨cst, rst, es2, hmatch, hchk, hb2, hlog⟩
          | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | ret _ => simp [emitTerm] at hterm
  | rootReturnLit hctrl hlim =>
      rename_i fuel val
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | cons _ _ => simp at hinstrs
      | nil =>
          cases rawTerm with
          | ret op =>
              simp only [emitTerm, EmittedTerm.ret.injEq] at hterm
              cases hterm
              simp only [checkFromExec, checkEntryInstrs, Bool.and_eq_true, decide_eq_true_eq] at hchk
              rcases hchk with ⟨_, hdead⟩
              simp only [runFromExec, runEntryInstrs, hlim, ↓reduceIte, List.nil_append,
                Option.some.injEq] at hrun
              subst hrun
              rcases hmatch with ⟨hnames, hslots, _, _, _, hrecAll, _, _, _, _, _, _, _, hlb⟩
              have hnoLive : ∀ x, (cst.env x).live = false := by
                intro x
                cases hx : cst.env x with
                | unbound | spent | unit | int => rfl
                | buffer | handle _ =>
                    have := List.all_eq_true.mp hdead x (hnames x (by simp [hx]))
                    simp [hx, CheckSlot.live] at this
              have hrecsNil : s.records = [] := by
                apply List.eq_nil_iff_forall_not_mem.mpr
                intro rec hrec
                obtain ⟨x, w, g, v, hx, _⟩ := hrecAll rec hrec
                have hsm := hslots x
                cases hcx : cst.env x with
                | handle _ => have := hnoLive x; rw [hcx] at this; cases this
                | buffer => rw [hcx] at hsm; rcases hsm with ⟨_, _, hr, _⟩; rw [hr] at hx; cases hx
                | int => rw [hcx] at hsm; rcases hsm with ⟨_, hr, _⟩; rw [hr] at hx; cases hx
                | unbound | spent | unit => rw [hcx] at hsm; rw [hsm.1] at hx; cases hx
              have hliveNil : s.liveBuffers = [] := by
                apply List.eq_nil_iff_forall_not_mem.mpr
                intro g hg
                rw [hlb g, hrecsNil] at hg
                rcases hg with ⟨x, v, hx⟩ | ⟨_, hm, _⟩
                · have hsm := hslots x
                  cases hcx : cst.env x with
                  | buffer => have := hnoLive x; rw [hcx] at this; cases this
                  | handle _ => rw [hcx] at hsm; rcases hsm with ⟨_, _, _, _, _, hs, _⟩; rw [hs] at hx; cases hx
                  | int => rw [hcx] at hsm; rcases hsm with ⟨_, _, hs⟩; rw [hs] at hx; cases hx
                  | unbound | spent | unit => rw [hcx] at hsm; rw [hsm.2] at hx; cases hx
                · cases hm
              exact ⟨by simpa [logResult] using hlog, hrecsNil, hliveNil⟩
          | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | goto _ => simp [emitTerm] at hterm
  | rootReturnSlot hctrl hx =>
      rename_i fuel x val
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rawInstrs, rawTerm, rem, hinstrs, hterm, hmatch, hchk, hrun, hlog⟩
      cases rawInstrs with
      | cons _ _ => simp at hinstrs
      | nil =>
          cases rawTerm with
          | ret op =>
              simp only [emitTerm, EmittedTerm.ret.injEq] at hterm
              subst hterm
              rcases hmatch with ⟨hnames, hslots, _, _, _, hrecAll, _, _, _, _, _, _, _, hlb⟩
              simp only [checkFromExec, checkEntryInstrs] at hchk
              cases hcx : cst.env x with
              | int =>
                  simp only [hcx] at hchk
                  have hxM := hslots x; rw [hcx] at hxM
                  rcases hxM with ⟨v0, hrx, hsx⟩
                  rw [hx] at hsx; cases hsx
                  simp only [runFromExec, runEntryInstrs, hrx, List.nil_append, Option.some.injEq] at hrun
                  subst hrun
                  have hnoLive : ∀ y, (cst.env y).live = false := by
                    intro y
                    cases hy : cst.env y with
                    | unbound | spent | unit | int => rfl
                    | buffer | handle _ =>
                        have := List.all_eq_true.mp hchk y (hnames y (by simp [hy]))
                        simp [hy, CheckSlot.live] at this
                  have hrecsNil : s.records = [] := by
                    apply List.eq_nil_iff_forall_not_mem.mpr
                    intro rec hrec
                    obtain ⟨y, w, g, v, hy, _⟩ := hrecAll rec hrec
                    have hsm := hslots y
                    cases hcy : cst.env y with
                    | handle _ => have := hnoLive y; rw [hcy] at this; cases this
                    | buffer => rw [hcy] at hsm; rcases hsm with ⟨_, _, hr, _⟩; rw [hr] at hy; cases hy
                    | int => rw [hcy] at hsm; rcases hsm with ⟨_, hr, _⟩; rw [hr] at hy; cases hy
                    | unbound | spent | unit => rw [hcy] at hsm; rw [hsm.1] at hy; cases hy
                  have hliveNil : s.liveBuffers = [] := by
                    apply List.eq_nil_iff_forall_not_mem.mpr
                    intro g hg
                    rw [hlb g, hrecsNil] at hg
                    rcases hg with ⟨y, v, hy⟩ | ⟨_, hm, _⟩
                    · have hsm := hslots y
                      cases hcy : cst.env y with
                      | buffer => have := hnoLive y; rw [hcy] at this; cases this
                      | handle _ => rw [hcy] at hsm; rcases hsm with ⟨_, _, _, _, _, hs, _⟩; rw [hs] at hy; cases hy
                      | int => rw [hcy] at hsm; rcases hsm with ⟨_, _, hs⟩; rw [hs] at hy; cases hy
                      | unbound | spent | unit => rw [hcy] at hsm; rw [hsm.2] at hy; cases hy
                    · cases hm
                  exact ⟨by simpa [logResult] using hlog, hrecsNil, hliveNil⟩
              | unbound | spent | unit | buffer | handle _ => simp [hcx] at hchk
          | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | goto _ => simp [emitTerm] at hterm
  | workerRead hrecs hphase hsrc hdst =>
      rename_i before after rec dst src gen val rest term wenv
      let rec' : StartRecord :=
        { rec with
          phase := .running rest term (bindEmitted wenv dst (.scalar val))
          events := rec.events ++ [⟨.read, gen, val⟩] }
      have hrecStep : ∀ w g v, RecordMatches m.workers rec w g v →
          RecordMatches m.workers rec' w g v := by
        intro w g v hrm
        rcases hrm with ⟨hwId, wfn, bufs, res, hwfn, hrunW, hph⟩
        rw [hphase] at hph
        rcases hph with ⟨honly0, remBufs, heval, hevEq, hbufRel⟩
        simp only [evalWorkerFrom, evalWorkerInstrs, hsrc, hdst, ↓reduceIte] at heval
        cases hrem : evalWorkerInstrs (bindEmitted wenv dst (.scalar val)) rest with
        | none => simp [hrem] at heval
        | some p =>
            rcases p with ⟨wenv', evs'⟩
            simp only [hrem] at heval
            cases term with
            | ret op =>
                simp only at heval
                cases hrt : evalWorkerReturn wenv' op with
                | none => simp [hrt] at heval
                | some res' =>
                    simp only [hrt, Option.some.injEq, Prod.mk.injEq] at heval
                    rcases heval with ⟨rfl, rfl⟩
                    refine ⟨hwId, wfn, bufs, res', hwfn, hrunW, ?_, evs', ?_, ?_, ?_⟩
                    · intro x g' v' hx
                      by_cases hxd : x = dst
                      · subst hxd; simp [bindEmitted] at hx
                      · simp only [bindEmitted, hxd, ↓reduceIte] at hx
                        exact honly0 x g' v' hx
                    · simp [evalWorkerFrom, hrem, hrt]
                    · simpa [rec', List.append_assoc] using hevEq
                    · intro g' v' h0b
                      by_cases hd0 : dst = 0
                      · subst hd0; simp [bindEmitted] at h0b
                      · simp only [bindEmitted, Ne.symm hd0, ↓reduceIte] at h0b
                        rcases hbufRel g' v' h0b with ⟨ev, hev, hkind⟩ | hres
                        · rcases List.mem_cons.mp hev with rfl | hmem
                          · cases hkind
                          · exact Or.inl ⟨ev, hmem, hkind⟩
                        · exact Or.inr hres
            | bufferNew _ _ _ _ | taskStart _ _ _ _ _ | goto _ => simp at heval
      have hownSame : ∀ g, recordOwnsBuffer rec' g ↔ recordOwnsBuffer rec g := by
        intro g
        simp only [recordOwnsBuffer, rec', hphase]
        by_cases hd0 : dst = 0
        · subst hd0; simp [bindEmitted, hdst]
        · simp [bindEmitted, Ne.symm hd0]
      have hlivePres : ∀ (cst : CheckState) (rst : RunState),
          RootEnvMatch m.workers sigs cst rst s →
          RootEnvMatch m.workers sigs cst rst { s with records := before ++ rec' :: after } := by
        intro cst rst hm
        have hlb := hm.2.2.2.2.2.2.2.2.2.2.2.2.2
        exact worker_step_preserves_env hm hrecs rfl hrecStep (fun g => by
          rw [hlb g, hrecs]
          constructor
          · rintro (h | ⟨r, hr, ho⟩)
            · exact Or.inl h
            · simp only [List.mem_append, List.mem_cons] at hr
              rcases hr with hb | rfl | ha
              · exact Or.inr ⟨r, by simp [hb], ho⟩
              · exact Or.inr ⟨rec', by simp, (hownSame g).mpr ho⟩
              · exact Or.inr ⟨r, by simp [ha], ho⟩
          · rintro (h | ⟨r, hr, ho⟩)
            · exact Or.inl h
            · simp only [List.mem_append, List.mem_cons] at hr
              rcases hr with hb | rfl | ha
              · exact Or.inr ⟨r, by simp [hb], ho⟩
              · exact Or.inr ⟨rec, by simp, (hownSame g).mp ho⟩
              · exact Or.inr ⟨r, by simp [ha], ho⟩)
      cases hctrl : s.control with
      | enter fuel bid =>
          simp only [SimInv, hctrl] at hinv ⊢
          rcases hinv with ⟨cst, rst, rem, hm, hchk, hrun, hlog⟩
          exact ⟨cst, rst, rem, hlivePres cst rst hm, hchk, hrun, hlog⟩
      | exec fuel ins trm =>
          simp only [SimInv, hctrl] at hinv ⊢
          rcases hinv with ⟨cst, rst, ri, rt, rem, hi, ht, hm, hchk, hrun, hlog⟩
          exact ⟨cst, rst, ri, rt, rem, hi, ht, hlivePres cst rst hm, hchk, hrun, hlog⟩
      | done =>
          simp only [SimInv, hctrl] at hinv
          rw [hinv.2.1] at hrecs
          have := congrArg List.length hrecs; simp at this
  | workerDrop hrecs hphase hsrc =>
      rename_i before after rec src gen val rest term wenv
      let rec' : StartRecord :=
        { rec with
          phase := .running rest term (bindEmitted wenv src .null)
          events := rec.events ++ [⟨.release, gen, 0⟩] }
      have hrecStep : ∀ w g v, RecordMatches m.workers rec w g v →
          RecordMatches m.workers rec' w g v := by
        intro w g v hrm
        rcases hrm with ⟨hwId, wfn, bufs, res, hwfn, hrunW, hph⟩
        rw [hphase] at hph
        rcases hph with ⟨honly0, remBufs, heval, hevEq, _⟩
        simp only [evalWorkerFrom, evalWorkerInstrs, hsrc] at heval
        cases hrem : evalWorkerInstrs (bindEmitted wenv src .null) rest with
        | none => simp [hrem] at heval
        | some p =>
            rcases p with ⟨wenv', evs'⟩
            simp only [hrem] at heval
            cases term with
            | ret op =>
                simp only at heval
                cases hrt : evalWorkerReturn wenv' op with
                | none => simp [hrt] at heval
                | some res' =>
                    simp only [hrt, Option.some.injEq, Prod.mk.injEq] at heval
                    rcases heval with ⟨rfl, rfl⟩
                    have hsrc0 : src = 0 := (honly0 src gen val hsrc).1
                    refine ⟨hwId, wfn, bufs, res', hwfn, hrunW, ?_, evs', ?_, ?_, ?_⟩
                    · intro x g' v' hx
                      by_cases hxs : x = src
                      · subst hxs; simp [bindEmitted] at hx
                      · simp only [bindEmitted, hxs, ↓reduceIte] at hx
                        exact honly0 x g' v' hx
                    · simp [evalWorkerFrom, hrem, hrt]
                    · simpa [rec', List.append_assoc] using hevEq
                    · intro g' v' h0b
                      rw [hsrc0] at h0b; simp [bindEmitted] at h0b
            | bufferNew _ _ _ _ | taskStart _ _ _ _ _ | goto _ => simp at heval
      have hlivePres : ∀ (cst : CheckState) (rst : RunState),
          RootEnvMatch m.workers sigs cst rst s →
          RootEnvMatch m.workers sigs cst rst
            { s with records := before ++ rec' :: after, liveBuffers := s.liveBuffers.filter (· != gen) } := by
        intro cst rst hm
        have hrecAll := hm.2.2.2.2.2.1
        have hlb := hm.2.2.2.2.2.2.2.2.2.2.2.2.2
        obtain ⟨_, _, _, _, _, hrm0⟩ := hrecAll rec (by rw [hrecs]; simp)
        rcases hrm0 with ⟨_, _, _, _, _, _, hph0⟩
        rw [hphase] at hph0
        have hsrc0 : src = 0 := (hph0.1 src gen val hsrc).1
        subst hsrc0
        have hownRec : recordOwnsBuffer rec gen := by simp [recordOwnsBuffer, hphase, hsrc]
        have hexcl := owned_by_record_exclusive hm hrecs hownRec
        exact worker_step_preserves_env hm hrecs rfl hrecStep (fun g => by
          simp only [List.mem_filter, bne_iff_ne, ne_eq]
          rw [hlb g, hrecs]
          constructor
          · rintro ⟨(h | ⟨r, hr, ho⟩), hne⟩
            · exact Or.inl h
            · simp only [List.mem_append, List.mem_cons] at hr
              rcases hr with hb | rfl | ha
              · exact Or.inr ⟨r, by simp [hb], ho⟩
              · simp only [recordOwnsBuffer, hphase] at ho
                rcases ho with ⟨v, hv⟩; rw [hsrc] at hv; cases hv; exact absurd rfl hne
              · exact Or.inr ⟨r, by simp [ha], ho⟩
          · rintro (⟨x, v, hx⟩ | ⟨r, hr, ho⟩)
            · refine ⟨Or.inl ⟨x, v, hx⟩, fun heq => ?_⟩
              subst heq; exact hexcl.1 x v hx
            · simp only [List.mem_append, List.mem_cons] at hr
              rcases hr with hb | rfl | ha
              · refine ⟨Or.inr ⟨r, by simp [hb], ho⟩, fun heq => ?_⟩
                subst heq; exact hexcl.2 r (List.mem_append_left _ hb) ho
              · simp [recordOwnsBuffer, rec', bindEmitted] at ho
              · refine ⟨Or.inr ⟨r, by simp [ha], ho⟩, fun heq => ?_⟩
                subst heq; exact hexcl.2 r (List.mem_append_right _ ha) ho)
      cases hctrl : s.control with
      | enter fuel bid =>
          simp only [SimInv, hctrl] at hinv ⊢
          rcases hinv with ⟨cst, rst, rem, hm, hchk, hrun, hlog⟩
          exact ⟨cst, rst, rem, hlivePres cst rst hm, hchk, hrun, hlog⟩
      | exec fuel ins trm =>
          simp only [SimInv, hctrl] at hinv ⊢
          rcases hinv with ⟨cst, rst, ri, rt, rem, hi, ht, hm, hchk, hrun, hlog⟩
          exact ⟨cst, rst, ri, rt, rem, hi, ht, hlivePres cst rst hm, hchk, hrun, hlog⟩
      | done =>
          simp only [SimInv, hctrl] at hinv
          rw [hinv.2.1] at hrecs
          have := congrArg List.length hrecs; simp at this
  | workerReturn hrecs hphase hret =>
      rename_i before after rec op wenv res
      let rec' : StartRecord := { rec with phase := .finished res }
      have hrecStep : ∀ w g v, RecordMatches m.workers rec w g v →
          RecordMatches m.workers rec' w g v := by
        intro w g v hrm
        rcases hrm with ⟨hwId, wfn, bufs, res0, hwfn, hrunW, hph⟩
        rw [hphase] at hph
        rcases hph with ⟨_, remBufs, heval, hevEq, _⟩
        simp only [evalWorkerFrom, evalWorkerInstrs, hret, Option.some.injEq, Prod.mk.injEq] at heval
        rcases heval with ⟨rfl, rfl⟩
        exact ⟨hwId, wfn, bufs, res, hwfn, hrunW, rfl, by simpa using hevEq⟩
      have hlivePres : ∀ (cst : CheckState) (rst : RunState),
          RootEnvMatch m.workers sigs cst rst s →
          RootEnvMatch m.workers sigs cst rst { s with records := before ++ rec' :: after } := by
        intro cst rst hm
        have hrecAll := hm.2.2.2.2.2.1
        have hlb := hm.2.2.2.2.2.2.2.2.2.2.2.2.2
        obtain ⟨x0, w0, g0, v0, hx0, hrm0⟩ := hrecAll rec (by rw [hrecs]; simp)
        rcases hrm0 with ⟨_, wfn0, bufs0, res0, hwfn0, hrunW0, hph0⟩
        rw [hphase] at hph0
        rcases hph0 with ⟨honly0, remBufs0, heval0, _, hbufRel0⟩
        simp only [evalWorkerFrom, evalWorkerInstrs, hret, Option.some.injEq, Prod.mk.injEq] at heval0
        rcases heval0 with ⟨rfl, rfl⟩
        have hownSame : ∀ g, recordOwnsBuffer rec' g ↔ recordOwnsBuffer rec g := by
          intro g
          simp only [recordOwnsBuffer, rec', hphase]
          cases op with
          | moveSlot src =>
              simp only [evalWorkerReturn] at hret
              cases hsr : wenv src with
              | buffer g' v' =>
                  simp only [hsr, Option.some.injEq] at hret
                  subst hret
                  have h0 := (honly0 src g' v' hsr).1
                  subst h0
                  simp [hsr]
              | unbound | null | unit | scalar _ | handle _ => simp [hsr] at hret
          | unit =>
              simp only [evalWorkerReturn, Option.some.injEq] at hret
              subst hret
              constructor
              · intro h; cases h
              · rintro ⟨v, hv⟩
                rcases hbufRel0 g v hv with ⟨_, hmem, _⟩ | hres
                · cases hmem
                · cases hres
          | slot src =>
              simp only [evalWorkerReturn] at hret
              cases hsr : wenv src <;> simp [hsr] at hret
              subst hret
              constructor
              · intro h; cases h
              · rintro ⟨v, hv⟩
                rcases hbufRel0 g v hv with ⟨_, hmem, _⟩ | hres
                · cases hmem
                · cases hres
          | lit v =>
              simp only [evalWorkerReturn] at hret
              split at hret <;> simp at hret
              subst hret
              constructor
              · intro h; cases h
              · rintro ⟨v', hv'⟩
                rcases hbufRel0 g v' hv' with ⟨_, hmem, _⟩ | hres
                · cases hmem
                · cases hres
        exact worker_step_preserves_env hm hrecs rfl hrecStep (fun g => by
          rw [hlb g, hrecs]
          constructor
          · rintro (h | ⟨r, hr, ho⟩)
            · exact Or.inl h
            · simp only [List.mem_append, List.mem_cons] at hr
              rcases hr with hb | rfl | ha
              · exact Or.inr ⟨r, by simp [hb], ho⟩
              · exact Or.inr ⟨rec', by simp, (hownSame g).mpr ho⟩
              · exact Or.inr ⟨r, by simp [ha], ho⟩
          · rintro (h | ⟨r, hr, ho⟩)
            · exact Or.inl h
            · simp only [List.mem_append, List.mem_cons] at hr
              rcases hr with hb | rfl | ha
              · exact Or.inr ⟨r, by simp [hb], ho⟩
              · exact Or.inr ⟨rec, by simp, (hownSame g).mp ho⟩
              · exact Or.inr ⟨r, by simp [ha], ho⟩)
      cases hctrl : s.control with
      | enter fuel bid =>
          simp only [SimInv, hctrl] at hinv ⊢
          rcases hinv with ⟨cst, rst, rem, hm, hchk, hrun, hlog⟩
          exact ⟨cst, rst, rem, hlivePres cst rst hm, hchk, hrun, hlog⟩
      | exec fuel ins trm =>
          simp only [SimInv, hctrl] at hinv ⊢
          rcases hinv with ⟨cst, rst, ri, rt, rem, hi, ht, hm, hchk, hrun, hlog⟩
          exact ⟨cst, rst, ri, rt, rem, hi, ht, hlivePres cst rst hm, hchk, hrun, hlog⟩
      | done =>
          simp only [SimInv, hctrl] at hinv
          rw [hinv.2.1] at hrecs
          have := congrArg List.length hrecs; simp at this

private theorem emitted_steps_preserve_simInv {m : TaskModule} {sigs : List WorkerSig}
    {t : List Event} {s1 s2 : EmittedState}
    (hw : checkWorkers m.workers = some sigs)
    (hinv : SimInv m sigs t s1) (hsteps : EmittedSteps (emitModule m) s1 s2) :
    SimInv m sigs t s2 := by
  induction hsteps with
  | refl => exact hinv
  | tail _ hstep ih => exact emitted_step_preserves_simInv hw ih hstep

/-- **Schedule independence (`TASK-TRACE-EMITTED-EVENTS`)**: every complete
interleaving run of an accepted `TaskModule`'s emitted C11 program produces the
exact same observation log as its reference trace `runModule m`. -/
theorem emitted_run_matches_reference {m : TaskModule} {t : List Event} {s : EmittedState}
    (hacc : moduleAccepted m) (hrun : runModule m = some t)
    (herun : EmittedRun (emitModule m) s) :
    s.log = t := by
  have hacc' := hacc
  unfold moduleAccepted checkModule at hacc'
  cases hw : checkWorkers m.workers with
  | none => simp [hw] at hacc'
  | some sigs =>
      have hfin := emitted_steps_preserve_simInv hw (initial_simInv hw hacc hrun) herun.1
      simp only [SimInv, herun.2] at hfin
      exact hfin.1

/-- **Clean teardown (`TASK-TRACE-EMITTED-EVENTS`)**: at termination of any
complete interleaving run of an accepted `TaskModule`'s emitted C11 program,
every `qcore_task_start_record` has been joined and freed (`s.records = []`)
and every `qcore_buffer` has been freed (`s.liveBuffers = []`). -/
theorem emitted_run_clean_teardown {m : TaskModule} {s : EmittedState}
    (hacc : moduleAccepted m) (herun : EmittedRun (emitModule m) s) :
    s.records = [] ∧ s.liveBuffers = [] := by
  obtain ⟨t, hrun, _, _⟩ := accepted_module_is_monitored_and_closed hacc
  have hacc' := hacc
  unfold moduleAccepted checkModule at hacc'
  cases hw : checkWorkers m.workers with
  | none => simp [hw] at hacc'
  | some sigs =>
      have hfin := emitted_steps_preserve_simInv hw (initial_simInv hw hacc hrun) herun.1
      simp only [SimInv, herun.2] at hfin
      exact hfin.2

/-- **F02 order preservation (`TASK-TRACE-EMITTED-EVENTS`)**: every observation
produced by an accepted `TaskModule`'s emitted C11 program satisfies `checkOrder`. -/
theorem emitted_run_preserves_order {m : TaskModule} {s : EmittedState}
    (hacc : moduleAccepted m) (herun : EmittedRun (emitModule m) s) :
    checkOrder s.log = 0 := by
  obtain ⟨t, hrun, hmon, hcl⟩ := accepted_module_is_monitored_and_closed hacc
  rw [emitted_run_matches_reference hacc hrun herun]
  exact monitored_closed_trace_is_ordered hmon hcl

/-- **Main refinement theorem (`TASK-TRACE-EMITTED-EVENTS`)**: for every
accepted `TaskModule` with single reads, every observation produced by its
emitted C11 program under any interleaving relates to its reference trace under
the F02 relation (`relate t s.log = 0`). -/
theorem emitted_run_relates_to_reference {m : TaskModule} {t : List Event} {s : EmittedState}
    (hacc : moduleAccepted m) (hrun : runModule m = some t)
    (herun : EmittedRun (emitModule m) s) (single : readsOnce t = true) :
    relate t s.log = 0 := by
  obtain ⟨t', hrun', hmon, hcl⟩ := accepted_module_is_monitored_and_closed hacc
  rw [hrun] at hrun'; cases hrun'
  rw [emitted_run_matches_reference hacc hrun herun]
  simp [relate, monitored_trace_is_attributable hmon,
    monitored_single_reads_are_distinct hmon single,
    monitored_closed_trace_is_ordered hmon hcl]

/-! ## 6. Progress / Non-vacuity: every accepted `TaskModule` has an `EmittedRun` -/

private theorem worker_can_finish {prog : EmittedProgram} :
    ∀ (instrs : List EmittedInstr) (term : EmittedTerm) (wenv : Nat → EmittedVal)
      (remBufs : List BufferedEvent) (res : EmittedResult)
      (s : EmittedState) (before after : List StartRecord) (rec : StartRecord),
      s.records = before ++ rec :: after →
      rec.phase = .running instrs term wenv →
      evalWorkerFrom wenv instrs term = some (remBufs, res) →
      ∃ s' rec',
        EmittedSteps prog s s' ∧
        s'.control = s.control ∧
        s'.env = s.env ∧
        s'.nextGeneration = s.nextGeneration ∧
        s'.nextChild = s.nextChild ∧
        s'.log = s.log ∧
        s'.records = before ++ rec' :: after ∧
        rec'.identity = rec.identity ∧
        rec'.phase = .finished res := by
  intro instrs
  induction instrs with
  | nil =>
      intro term wenv remBufs res s before after rec hrecs hphase heval
      simp only [evalWorkerFrom, evalWorkerInstrs] at heval
      cases term with
      | ret op =>
          simp only at heval
          cases hret : evalWorkerReturn wenv op with
          | none => simp [hret] at heval
          | some res' =>
              simp only [hret, Option.some.injEq, Prod.mk.injEq] at heval
              rcases heval with ⟨rfl, rfl⟩
              exact ⟨_, { rec with phase := .finished res' },
                .single (.workerReturn hrecs hphase hret),
                rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩
      | bufferNew _ _ _ _ | taskStart _ _ _ _ _ | goto _ => simp at heval
  | cons ins rest ih =>
      intro term wenv remBufs res s before after rec hrecs hphase heval
      unfold evalWorkerFrom at heval
      cases ins with
      | bufferRead dst src =>
          simp only [evalWorkerInstrs] at heval
          cases hsrc : wenv src with
          | buffer gen val =>
              simp only [hsrc] at heval
              by_cases hdst : wenv dst = .unbound
              · simp only [hdst, ↓reduceIte] at heval
                cases hrem : evalWorkerInstrs (bindEmitted wenv dst (.scalar val)) rest with
                | none => simp [hrem] at heval
                | some p =>
                    rcases p with ⟨wenv', evs'⟩
                    simp only [hrem] at heval
                    cases term with
                    | ret op =>
                        simp only at heval
                        cases hret : evalWorkerReturn wenv' op with
                        | none => simp [hret] at heval
                        | some res' =>
                            simp only [hret, Option.some.injEq, Prod.mk.injEq] at heval
                            rcases heval with ⟨rfl, rfl⟩
                            let rec1 : StartRecord :=
                              { rec with
                                phase := .running rest (.ret op) (bindEmitted wenv dst (.scalar val))
                                events := rec.events ++ [⟨.read, gen, val⟩] }
                            let s1 : EmittedState := { s with records := before ++ rec1 :: after }
                            have hstep1 : EmittedStep prog s s1 :=
                              .workerRead hrecs hphase hsrc hdst
                            obtain ⟨s', rec', hsteps2, hctrl, henv, hng, hnc, hlog, hrecs', hid', hfin'⟩ :=
                              ih (.ret op) (bindEmitted wenv dst (.scalar val)) evs' res' s1 before after rec1
                                rfl rfl (by simp [evalWorkerFrom, hrem, hret])
                            exact ⟨s', rec', .trans (.single hstep1) hsteps2,
                              hctrl, henv, hng, hnc, hlog, hrecs', hid', hfin'⟩
                    | bufferNew _ _ _ _ | taskStart _ _ _ _ _ | goto _ => simp at heval
              · simp [hdst] at heval
          | unbound | null | unit | scalar _ | handle _ => simp [hsrc] at heval
      | bufferDrop src =>
          simp only [evalWorkerInstrs] at heval
          cases hsrc : wenv src with
          | buffer gen val =>
              simp only [hsrc] at heval
              cases hrem : evalWorkerInstrs (bindEmitted wenv src .null) rest with
              | none => simp [hrem] at heval
              | some p =>
                  rcases p with ⟨wenv', evs'⟩
                  simp only [hrem] at heval
                  cases term with
                  | ret op =>
                      simp only at heval
                      cases hret : evalWorkerReturn wenv' op with
                      | none => simp [hret] at heval
                      | some res' =>
                          simp only [hret, Option.some.injEq, Prod.mk.injEq] at heval
                          rcases heval with ⟨rfl, rfl⟩
                          let rec1 : StartRecord :=
                            { rec with
                              phase := .running rest (.ret op) (bindEmitted wenv src .null)
                              events := rec.events ++ [⟨.release, gen, 0⟩] }
                          let s1 : EmittedState :=
                            { s with
                              records := before ++ rec1 :: after
                              liveBuffers := s.liveBuffers.filter (· != gen) }
                          have hstep1 : EmittedStep prog s s1 :=
                            .workerDrop hrecs hphase hsrc
                          obtain ⟨s', rec', hsteps2, hctrl, henv, hng, hnc, hlog, hrecs', hid', hfin'⟩ :=
                            ih (.ret op) (bindEmitted wenv src .null) evs' res' s1 before after rec1
                              rfl rfl (by simp [evalWorkerFrom, hrem, hret])
                          exact ⟨s', rec', .trans (.single hstep1) hsteps2,
                            hctrl, henv, hng, hnc, hlog, hrecs', hid', hfin'⟩
                  | bufferNew _ _ _ _ | taskStart _ _ _ _ _ | goto _ => simp at heval
          | unbound | null | unit | scalar _ | handle _ => simp [hsrc] at heval
      | taskCollect _ _ => simp [evalWorkerInstrs] at heval

private theorem exec_can_progress {m : TaskModule} {sigs : List WorkerSig} {t : List Event}
    (hw : checkWorkers m.workers = some sigs) :
    ∀ (fuel : Nat) (rawInstrs : List TaskInstr) (rawTerm : TaskTerm) (s : EmittedState),
      s.control = .exec fuel (rawInstrs.map emitInstr) (emitTerm rawTerm) →
      SimInv m sigs t s →
      ∃ s', EmittedSteps (emitModule m) s s' ∧
        (s'.control = .done ∨ ∃ bid, s'.control = .enter fuel bid) := by
  intro fuel rawInstrs
  induction rawInstrs with
  | nil =>
      intro rawTerm s hctrl hinv
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, ri, rt, rem, hi, ht, hmatch, hchk, hrun, _⟩
      cases ri with
      | cons _ _ => simp at hi
      | nil =>
          cases rawTerm with
          | tryAlloc dst val ok err =>
              cases rt with
              | tryAlloc d v ok' err' =>
                  simp only [emitTerm, EmittedTerm.bufferNew.injEq] at ht
                  rcases ht with ⟨rfl, rfl, rfl, rfl⟩
                  simp only [checkFromExec, checkEntryInstrs] at hchk
                  split at hchk
                  · rename_i hcond
                    rcases hcond with ⟨hdst, hlim⟩
                    have hdM := hmatch.2.1 dst; rw [hdst] at hdM
                    exact ⟨_, .single (.rootAlloc hctrl hdM.2 hlim), Or.inr ⟨ok, rfl⟩⟩
                  · simp at hchk
              | trySpawn _ _ _ _ _ | goto _ | ret _ => simp [emitTerm] at ht
          | trySpawn h worker arg ok err =>
              cases rt with
              | trySpawn h' w' a' ok' err' =>
                  simp only [emitTerm, EmittedTerm.taskStart.injEq] at ht
                  rcases ht with ⟨rfl, rfl, rfl, rfl, rfl⟩
                  simp only [checkFromExec, checkEntryInstrs] at hchk
                  cases hsig : sigs[worker]? with
                  | none => simp [hsig] at hchk
                  | some sig =>
                      simp only [hsig] at hchk
                      cases hca : cst.env arg with
                      | buffer =>
                          simp only [hca] at hchk
                          split at hchk
                          · rename_i hch
                            obtain ⟨wfn, hwfn, _⟩ := checkWorkers_getElem? hw worker sig hsig
                            have haM := hmatch.2.1 arg; rw [hca] at haM
                            rcases haM with ⟨g, v, _, hsa⟩
                            have hhM := hmatch.2.1 h; rw [hch] at hhM
                            have hwE : (emitModule m).workers[worker]? = some (emitWorker wfn) := by
                              simp [emitModule, hwfn]
                            exact ⟨_, .single (.rootStart hctrl hwE hsa hhM.2), Or.inr ⟨ok, rfl⟩⟩
                          · simp at hchk
                      | unbound | spent | unit | int | handle _ => simp [hca] at hchk
              | tryAlloc _ _ _ _ | goto _ | ret _ => simp [emitTerm] at ht
          | goto target =>
              cases rt with
              | goto tgt =>
                  simp only [emitTerm, EmittedTerm.goto.injEq] at ht; subst ht
                  exact ⟨_, .single (.rootGoto hctrl), Or.inr ⟨target, rfl⟩⟩
              | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | ret _ => simp [emitTerm] at ht
          | ret op =>
              cases rt with
              | ret op' =>
                  simp only [emitTerm, EmittedTerm.ret.injEq] at ht; subst ht
                  simp only [checkFromExec, checkEntryInstrs] at hchk
                  cases op with
                  | lit v =>
                      simp only [Bool.and_eq_true, decide_eq_true_eq] at hchk
                      exact ⟨_, .single (.rootReturnLit hctrl hchk.1), Or.inl rfl⟩
                  | slot x =>
                      cases hx : cst.env x with
                      | int =>
                          have hxM := hmatch.2.1 x; rw [hx] at hxM
                          rcases hxM with ⟨v, _, hsx⟩
                          exact ⟨_, .single (.rootReturnSlot hctrl hsx), Or.inl rfl⟩
                      | unbound | spent | unit | buffer | handle _ => simp [hx] at hchk
                  | unit => simp at hchk
                  | moveSlot _ => simp at hchk
              | tryAlloc _ _ _ _ | trySpawn _ _ _ _ _ | goto _ => simp [emitTerm] at ht
  | cons ins rest ih =>
      intro rawTerm s hctrl hinv
      have hinvOrig := hinv
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, ri, rt, rem, hi, ht, hmatch, hchk, hrun, _⟩
      cases ri with
      | nil => simp at hi
      | cons ins' rest' =>
          simp only [List.map_cons, List.cons.injEq] at hi
          rcases hi with ⟨hieq, _⟩
          cases ins with
          | readBuffer dst src =>
              cases ins' with
              | readBuffer d s0 =>
                  simp only [emitInstr, EmittedInstr.bufferRead.injEq] at hieq
                  rcases hieq with ⟨rfl, rfl⟩
                  simp only [checkFromExec, checkEntryInstrs, checkEntryInstr] at hchk
                  cases hcs : cst.env src with
                  | buffer =>
                      simp only [hcs] at hchk
                      by_cases hcd : cst.env dst = .unbound
                      · simp only [hcd, ↓reduceIte] at hchk
                        have hsM := hmatch.2.1 src; rw [hcs] at hsM
                        rcases hsM with ⟨g, v, _, hss⟩
                        have hdM := hmatch.2.1 dst; rw [hcd] at hdM
                        let s1 : EmittedState :=
                          { s with
                            control := .exec fuel (rest.map emitInstr) (emitTerm rawTerm)
                            env := bindEmitted s.env dst (.scalar v)
                            log := s.log ++ [logBufferEvent 0 ⟨.read, g, v⟩] }
                        have hstep1 : EmittedStep (emitModule m) s s1 :=
                          .rootRead hctrl hss hdM.2
                        have hinv1 := emitted_step_preserves_simInv hw hinvOrig hstep1
                        obtain ⟨s', hsteps2, hdone⟩ := ih rawTerm s1 rfl hinv1
                        exact ⟨s', .trans (.single hstep1) hsteps2, hdone⟩
                      · simp [hcd] at hchk
                  | unbound | spent | unit | int | handle _ => simp [hcs] at hchk
              | dropBuffer _ | joinChild _ _ => simp [emitInstr] at hieq
          | dropBuffer src =>
              cases ins' with
              | dropBuffer s0 =>
                  simp only [emitInstr, EmittedInstr.bufferDrop.injEq] at hieq; subst hieq
                  simp only [checkFromExec, checkEntryInstrs, checkEntryInstr] at hchk
                  cases hcs : cst.env src with
                  | buffer =>
                      have hsM := hmatch.2.1 src; rw [hcs] at hsM
                      rcases hsM with ⟨g, v, _, hss⟩
                      let s1 : EmittedState :=
                        { s with
                          control := .exec fuel (rest.map emitInstr) (emitTerm rawTerm)
                          env := bindEmitted s.env src .null
                          liveBuffers := s.liveBuffers.filter (· != g)
                          log := s.log ++ [logBufferEvent 0 ⟨.release, g, 0⟩] }
                      have hstep1 : EmittedStep (emitModule m) s s1 := .rootDrop hctrl hss
                      have hinv1 := emitted_step_preserves_simInv hw hinvOrig hstep1
                      obtain ⟨s', hsteps2, hdone⟩ := ih rawTerm s1 rfl hinv1
                      exact ⟨s', .trans (.single hstep1) hsteps2, hdone⟩
                  | unbound | spent | unit | int | handle _ => simp [hcs] at hchk
              | readBuffer _ _ | joinChild _ _ => simp [emitInstr] at hieq
          | joinChild dst h =>
              cases ins' with
              | joinChild d h0 =>
                  simp only [emitInstr, EmittedInstr.taskCollect.injEq] at hieq
                  rcases hieq with ⟨rfl, rfl⟩
                  simp only [checkFromExec, checkEntryInstrs, checkEntryInstr] at hchk
                  cases hch : cst.env h with
                  | handle sig =>
                      simp only [hch] at hchk
                      by_cases hcd : cst.env dst = .unbound
                      · simp only [hcd, ↓reduceIte] at hchk
                        have hhM := hmatch.2.1 h; rw [hch] at hhM
                        rcases hhM with ⟨c, w, g, v, hrh, hsh, _⟩
                        have hdM := hmatch.2.1 dst; rw [hcd] at hdM
                        obtain ⟨rec, hrecMem, hid⟩ := hmatch.2.2.2.2.2.2.1 h c w g v hrh
                        obtain ⟨before, after, hrecs⟩ := List.append_of_mem hrecMem
                        obtain ⟨x0, w0, g0, v0, hx0, hrm⟩ := hmatch.2.2.2.2.2.1 rec hrecMem
                        rcases hrm with ⟨_, wfn, bufs, res, _, _, hph⟩
                        cases hp : rec.phase with
                        | finished res' =>
                            let s1 : EmittedState :=
                              { s with
                                control := .exec fuel (rest.map emitInstr) (emitTerm rawTerm)
                                env := bindEmitted (bindEmitted s.env h .null) dst (resultToVal res')
                                records := before ++ after
                                log := s.log ++ rec.events.map (logBufferEvent c) ++
                                  [logResult c res', .joined c] }
                            have hstep1 : EmittedStep (emitModule m) s s1 :=
                              .rootCollect hctrl hsh hdM.2 hrecs hid hp
                            have hinv1 := emitted_step_preserves_simInv hw hinvOrig hstep1
                            obtain ⟨s', hsteps2, hdone⟩ := ih rawTerm s1 rfl hinv1
                            exact ⟨s', .trans (.single hstep1) hsteps2, hdone⟩
                        | running wins wterm wenv =>
                            rw [hp] at hph
                            rcases hph with ⟨_, remBufs, heval, _, _⟩
                            obtain ⟨sW, rec', hstepsW, hctrlW, henvW, _, _, _, hrecsW, hid', hfin'⟩ :=
                              worker_can_finish wins wterm wenv remBufs res s before after rec
                                hrecs hp heval
                            have hinvW := emitted_steps_preserve_simInv hw hinvOrig hstepsW
                            let s1 : EmittedState :=
                              { sW with
                                control := .exec fuel (rest.map emitInstr) (emitTerm rawTerm)
                                env := bindEmitted (bindEmitted sW.env h .null) dst (resultToVal res)
                                records := before ++ after
                                log := sW.log ++ rec'.events.map (logBufferEvent c) ++
                                  [logResult c res, .joined c] }
                            have hstep1 : EmittedStep (emitModule m) sW s1 :=
                              .rootCollect (hctrlW.trans hctrl) (henvW ▸ hsh) (henvW ▸ hdM.2)
                                hrecsW (hid'.trans hid) hfin'
                            have hinv1 := emitted_step_preserves_simInv hw hinvW hstep1
                            obtain ⟨s', hsteps2, hdone⟩ := ih rawTerm s1 rfl hinv1
                            exact ⟨s', .trans (.trans hstepsW (.single hstep1)) hsteps2, hdone⟩
                      · simp [hcd] at hchk
                  | unbound | spent | unit | int | buffer => simp [hch] at hchk
              | readBuffer _ _ | dropBuffer _ => simp [emitInstr] at hieq

private theorem enter_can_finish {m : TaskModule} {sigs : List WorkerSig} {t : List Event}
    (hw : checkWorkers m.workers = some sigs) :
    ∀ (fuel bid : Nat) (s : EmittedState),
      s.control = .enter fuel bid →
      SimInv m sigs t s →
      ∃ s', EmittedSteps (emitModule m) s s' ∧ s'.control = .done := by
  intro fuel
  induction fuel with
  | zero =>
      intro bid s hctrl hinv
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨_, _, _, _, hchk, _, _⟩
      simp [checkBlock] at hchk
  | succ fuel ih =>
      intro bid s hctrl hinv
      have hinvOrig := hinv
      simp only [SimInv, hctrl] at hinv
      rcases hinv with ⟨cst, rst, rem, hmatch, hchk, _, _⟩
      simp only [checkBlock] at hchk
      cases hblk : m.blocks[bid]? with
      | none => simp [hblk] at hchk
      | some blk =>
          have hblkE : (emitModule m).blocks[bid]? = some (emitBlock blk) := by
            simp [emitModule, hblk]
          let s1 : EmittedState :=
            { s with control := .exec fuel (emitBlock blk).instructions (emitBlock blk).terminator }
          have hstep1 : EmittedStep (emitModule m) s s1 := .rootEnter hctrl hblkE
          have hinv1 := emitted_step_preserves_simInv hw hinvOrig hstep1
          obtain ⟨s2, hsteps2, hnext⟩ :=
            exec_can_progress hw fuel blk.instructions blk.terminator s1 rfl hinv1
          have hinv2 := emitted_steps_preserve_simInv hw hinv1 hsteps2
          rcases hnext with hdone | ⟨bid2, henter2⟩
          · exact ⟨s2, .trans (.single hstep1) hsteps2, hdone⟩
          · obtain ⟨s3, hsteps3, hdone3⟩ := ih bid2 s2 henter2 hinv2
            exact ⟨s3, .trans (.trans (.single hstep1) hsteps2) hsteps3, hdone3⟩

/-- **Non-vacuity (`TASK-TRACE-EMITTED-EVENTS`)**: every accepted `TaskModule`
has at least one complete interleaving run `EmittedRun (emitModule m) s`. -/
theorem emitted_run_exists {m : TaskModule} (hacc : moduleAccepted m) :
    ∃ s, EmittedRun (emitModule m) s := by
  obtain ⟨t, hrun, _, _⟩ := accepted_module_is_monitored_and_closed hacc
  have hacc' := hacc
  unfold moduleAccepted checkModule at hacc'
  cases hw : checkWorkers m.workers with
  | none => simp [hw] at hacc'
  | some sigs =>
      obtain ⟨s, hsteps, hdone⟩ :=
        enter_can_finish hw (emitModule m).blocks.length m.entry
          (initialEmittedState (emitModule m)) rfl (initial_simInv hw hacc hrun)
      exact ⟨s, hsteps, hdone⟩

/-! ## 7. Computable interleaving schedule runner (for decision vectors) -/

/-- One scheduling decision: advance the root thread or step a named child worker. -/
inductive ScheduleAction where
  | root
  | worker (child : Nat)
  deriving DecidableEq, BEq, Repr

/-- Split `records` at the first record with `identity == child`. -/
def splitRecord (child : Nat) :
    List StartRecord → Option (List StartRecord × StartRecord × List StartRecord)
  | [] => none
  | r :: rest =>
      if r.identity == child then some ([], r, rest)
      else
        match splitRecord child rest with
        | none => none
        | some (before, found, after) => some (r :: before, found, after)

private theorem splitRecord_sound {child : Nat} {recs : List StartRecord}
    {before after : List StartRecord} {rec : StartRecord}
    (h : splitRecord child recs = some (before, rec, after)) :
    recs = before ++ rec :: after ∧ rec.identity = child := by
  induction recs generalizing before with
  | nil => simp [splitRecord] at h
  | cons r rest ih =>
      simp only [splitRecord] at h
      split at h
      · rename_i heq
        simp only [Option.some.injEq, Prod.mk.injEq] at h
        rcases h with ⟨rfl, rfl, rfl⟩
        exact ⟨rfl, beq_iff_eq.mp heq⟩
      · cases hr : splitRecord child rest with
        | none => simp [hr] at h
        | some p =>
            rcases p with ⟨b, f, a⟩
            simp only [hr, Option.some.injEq, Prod.mk.injEq] at h
            rcases h with ⟨rfl, rfl, rfl⟩
            obtain ⟨hs, hid⟩ := ih hr
            exact ⟨by simp [hs], hid⟩

/-- Execute one scheduled interleaving step. Refuses (returns `none`) if the
chosen thread is blocked — in particular, `root` on `taskCollect` returns `none`
if the child is still `.running` (enforcing join-before-read). -/
def stepSchedule (prog : EmittedProgram) (s : EmittedState) :
    ScheduleAction → Option EmittedState
  | .root =>
      match s.control with
      | .enter (fuel + 1) bid =>
          match prog.blocks[bid]? with
          | none => none
          | some blk => some { s with control := .exec fuel blk.instructions blk.terminator }
      | .enter 0 _ => none
      | .exec fuel (.bufferRead dst src :: rest) term =>
          match s.env src, s.env dst with
          | .buffer gen val, .unbound =>
              some
                { s with
                  control := .exec fuel rest term
                  env := bindEmitted s.env dst (.scalar val)
                  log := s.log ++ [logBufferEvent 0 ⟨.read, gen, val⟩] }
          | _, _ => none
      | .exec fuel (.bufferDrop src :: rest) term =>
          match s.env src with
          | .buffer gen _ =>
              some
                { s with
                  control := .exec fuel rest term
                  env := bindEmitted s.env src .null
                  liveBuffers := s.liveBuffers.filter (· != gen)
                  log := s.log ++ [logBufferEvent 0 ⟨.release, gen, 0⟩] }
          | _ => none
      | .exec fuel (.taskCollect dst h :: rest) term =>
          match s.env h, s.env dst with
          | .handle child, .unbound =>
              match splitRecord child s.records with
              | some (before, rec, after) =>
                  match rec.phase with
                  | .finished res =>
                      some
                        { s with
                          control := .exec fuel rest term
                          env := bindEmitted (bindEmitted s.env h .null) dst (resultToVal res)
                          records := before ++ after
                          log := s.log ++ rec.events.map (logBufferEvent child) ++
                            [logResult child res, .joined child] }
                  | .running _ _ _ => none
              | none => none
          | _, _ => none
      | .exec fuel [] (.bufferNew dst val okBlock _errBlock) =>
          if s.env dst = .unbound ∧ val < literalLimit then
            some
              { s with
                control := .enter fuel okBlock
                env := bindEmitted s.env dst (.buffer s.nextGeneration val)
                nextGeneration := s.nextGeneration + 1
                liveBuffers := s.nextGeneration :: s.liveBuffers
                log := s.log ++ [logBufferEvent 0 ⟨.acquire, s.nextGeneration, val⟩] }
          else none
      | .exec fuel [] (.taskStart h worker arg okBlock _errBlock) =>
          match prog.workers[worker]?, s.env arg, s.env h with
          | some wfn, .buffer gen val, .unbound =>
              let sr : StartRecord :=
                { identity := s.nextChild
                  workerId := worker
                  phase := .running wfn.instructions wfn.terminator
                    (bindEmitted (fun _ => .unbound) 0 (.buffer gen val))
                  events := [] }
              some
                { s with
                  control := .enter fuel okBlock
                  env := bindEmitted (bindEmitted s.env arg .null) h (.handle s.nextChild)
                  nextChild := s.nextChild + 1
                  records := sr :: s.records
                  log := s.log ++ [.spawned s.nextChild worker] }
          | _, _, _ => none
      | .exec fuel [] (.goto target) =>
          some { s with control := .enter fuel target }
      | .exec _ [] (.ret (.lit val)) =>
          if val < literalLimit then
            some { s with control := .done, log := s.log ++ [logResult 0 (.i32 val)] }
          else none
      | .exec _ [] (.ret (.slot x)) =>
          match s.env x with
          | .scalar val =>
              some { s with control := .done, log := s.log ++ [logResult 0 (.i32 val)] }
          | _ => none
      | .exec _ [] (.ret .unit) => none
      | .exec _ [] (.ret (.moveSlot _)) => none
      | .done => none
  | .worker child =>
      match splitRecord child s.records with
      | none => none
      | some (before, rec, after) =>
          match rec.phase with
          | .running (.bufferRead dst src :: rest) term wenv =>
              match wenv src, wenv dst with
              | .buffer gen val, .unbound =>
                  let rec' : StartRecord :=
                    { rec with
                      phase := .running rest term (bindEmitted wenv dst (.scalar val))
                      events := rec.events ++ [⟨.read, gen, val⟩] }
                  some { s with records := before ++ rec' :: after }
              | _, _ => none
          | .running (.bufferDrop src :: rest) term wenv =>
              match wenv src with
              | .buffer gen _ =>
                  let rec' : StartRecord :=
                    { rec with
                      phase := .running rest term (bindEmitted wenv src .null)
                      events := rec.events ++ [⟨.release, gen, 0⟩] }
                  some
                    { s with
                      records := before ++ rec' :: after
                      liveBuffers := s.liveBuffers.filter (· != gen) }
              | _ => none
          | .running (.taskCollect _ _ :: _) _ _ => none
          | .running [] (.ret op) wenv =>
              match evalWorkerReturn wenv op with
              | none => none
              | some res =>
                  let rec' : StartRecord := { rec with phase := .finished res }
                  some { s with records := before ++ rec' :: after }
          | .running [] _ _ => none
          | .finished _ => none

def runScheduleFrom (prog : EmittedProgram) (s : EmittedState) :
    List ScheduleAction → Option EmittedState
  | [] => some s
  | act :: rest =>
      match stepSchedule prog s act with
      | none => none
      | some s' => runScheduleFrom prog s' rest

/-- Run a concrete interleaving schedule on `prog`, returning the observed event
log if the schedule reaches root termination (`.done`). -/
def runSchedule (prog : EmittedProgram) (sched : List ScheduleAction) : Option (List Event) :=
  match runScheduleFrom prog (initialEmittedState prog) sched with
  | some s => match s.control with
      | .done => some s.log
      | _ => none
  | none => none

/-- Check that a concrete interleaving schedule reaches termination with clean
teardown (`records.isEmpty && liveBuffers.isEmpty`). -/
def runScheduleClean (prog : EmittedProgram) (sched : List ScheduleAction) : Bool :=
  match runScheduleFrom prog (initialEmittedState prog) sched with
  | some s => match s.control with
      | .done => s.records.isEmpty && s.liveBuffers.isEmpty
      | _ => false
  | none => false

theorem stepSchedule_sound {prog : EmittedProgram} {s s' : EmittedState} {act : ScheduleAction}
    (h : stepSchedule prog s act = some s') :
    EmittedStep prog s s' := by
  cases act with
  | root =>
      simp only [stepSchedule] at h
      cases hctrl : s.control with
      | done => simp [hctrl] at h
      | enter fuel bid =>
          rw [hctrl] at h
          cases fuel with
          | zero => simp at h
          | succ f =>
              cases hblk : prog.blocks[bid]? with
              | none => simp [hblk] at h
              | some blk =>
                  simp only [hblk, Option.some.injEq] at h
                  subst h; exact .rootEnter hctrl hblk
      | exec fuel ins term =>
          rw [hctrl] at h
          cases ins with
          | cons i rest =>
              cases i with
              | bufferRead dst src =>
                  cases hsrc : s.env src <;> cases hdst : s.env dst <;> simp [hsrc, hdst] at h
                  subst h; exact .rootRead hctrl hsrc hdst
              | bufferDrop src =>
                  cases hsrc : s.env src <;> simp [hsrc] at h
                  subst h; exact .rootDrop hctrl hsrc
              | taskCollect dst handle =>
                  cases hh : s.env handle with
                  | handle child =>
                      cases hdst : s.env dst with
                      | unbound =>
                          simp only [hh, hdst] at h
                          cases hsp : splitRecord child s.records with
                          | none => simp [hsp] at h
                          | some p =>
                              rcases p with ⟨before, rec, after⟩
                              simp only [hsp] at h
                              cases hph : rec.phase with
                              | running _ _ _ => simp [hph] at h
                              | finished res =>
                                  simp only [hph, Option.some.injEq] at h
                                  subst h
                                  obtain ⟨hrecs, hid⟩ := splitRecord_sound hsp
                                  exact .rootCollect hctrl hh hdst hrecs hid hph
                      | null | unit | scalar _ | buffer _ _ | handle _ => simp [hh, hdst] at h
                  | unbound | null | unit | scalar _ | buffer _ _ => simp [hh] at h
          | nil =>
              cases term with
              | bufferNew dst val ok err =>
                  simp only at h
                  split at h
                  · rename_i hc; simp only [Option.some.injEq] at h; subst h
                    exact .rootAlloc hctrl hc.1 hc.2
                  · cases h
              | taskStart handle worker arg ok err =>
                  cases hw : prog.workers[worker]? <;> cases ha : s.env arg <;>
                    cases hh : s.env handle <;> simp [hw, ha, hh] at h
                  subst h; exact .rootStart hctrl hw ha hh
              | goto tgt =>
                  simp only [Option.some.injEq] at h; subst h
                  exact .rootGoto hctrl
              | ret op =>
                  cases op with
                  | lit val =>
                      simp only at h
                      split at h
                      · rename_i hlim; simp only [Option.some.injEq] at h; subst h
                        exact .rootReturnLit hctrl hlim
                      · cases h
                  | slot x =>
                      cases hx : s.env x <;> simp [hx] at h
                      subst h; exact .rootReturnSlot hctrl hx
                  | unit => simp at h
                  | moveSlot _ => simp at h
  | worker child =>
      simp only [stepSchedule] at h
      cases hsp : splitRecord child s.records with
      | none => simp [hsp] at h
      | some p =>
          rcases p with ⟨before, rec, after⟩
          simp only [hsp] at h
          obtain ⟨hrecs, _⟩ := splitRecord_sound hsp
          cases hph : rec.phase with
          | finished _ => simp [hph] at h
          | running ins term wenv =>
              simp only [hph] at h
              cases ins with
              | cons i rest =>
                  cases i with
                  | bufferRead dst src =>
                      cases hsrc : wenv src <;> cases hdst : wenv dst <;> simp [hsrc, hdst] at h
                      subst h; exact .workerRead hrecs hph hsrc hdst
                  | bufferDrop src =>
                      cases hsrc : wenv src <;> simp [hsrc] at h
                      subst h; exact .workerDrop hrecs hph hsrc
                  | taskCollect _ _ => simp at h
              | nil =>
                  cases term with
                  | ret op =>
                      cases hret : evalWorkerReturn wenv op with
                      | none => simp [hret] at h
                      | some res =>
                          simp only [hret, Option.some.injEq] at h; subst h
                          exact .workerReturn hrecs hph hret
                  | bufferNew _ _ _ _ | taskStart _ _ _ _ _ | goto _ => simp at h

private theorem runScheduleFrom_sound {prog : EmittedProgram} :
    ∀ (sched : List ScheduleAction) (s s' : EmittedState),
      runScheduleFrom prog s sched = some s' →
      EmittedSteps prog s s' := by
  intro sched
  induction sched with
  | nil =>
      intro s s' h; simp only [runScheduleFrom, Option.some.injEq] at h; subst h; exact .refl
  | cons act rest ih =>
      intro s s' h
      simp only [runScheduleFrom] at h
      cases h1 : stepSchedule prog s act with
      | none => simp [h1] at h
      | some s1 =>
          simp only [h1] at h
          exact .trans (.single (stepSchedule_sound h1)) (ih s1 s' h)

theorem runSchedule_sound {prog : EmittedProgram} {sched : List ScheduleAction}
    {obs : List Event} (h : runSchedule prog sched = some obs) :
    ∃ s, EmittedRun prog s ∧ s.log = obs := by
  unfold runSchedule at h
  cases hf : runScheduleFrom prog (initialEmittedState prog) sched with
  | none => simp [hf] at h
  | some s =>
      simp only [hf] at h
      cases hc : s.control with
      | done =>
          simp only [hc, Option.some.injEq] at h
          exact ⟨s, ⟨runScheduleFrom_sound sched _ _ hf, hc⟩, h⟩
      | enter _ _ | exec _ _ _ => simp [hc] at h

theorem runSchedule_matches_reference {m : TaskModule} {t obs : List Event}
    {sched : List ScheduleAction}
    (hacc : moduleAccepted m) (hrun : runModule m = some t)
    (hsched : runSchedule (emitModule m) sched = some obs) :
    obs = t := by
  obtain ⟨s, herun, rfl⟩ := runSchedule_sound hsched
  exact emitted_run_matches_reference hacc hrun herun

theorem runSchedule_relates_to_reference {m : TaskModule} {t obs : List Event}
    {sched : List ScheduleAction}
    (hacc : moduleAccepted m) (hrun : runModule m = some t)
    (hsched : runSchedule (emitModule m) sched = some obs) (single : readsOnce t = true) :
    relate t obs = 0 := by
  obtain ⟨s, herun, rfl⟩ := runSchedule_sound hsched
  exact emitted_run_relates_to_reference hacc hrun herun single

/-! ## 8. Concrete interleaving witnesses and join-before-read boundary checks -/

/-- Eager-worker interleaving for `concurrentProgram`: worker 1 runs to
completion immediately after `rootStart`, before the root reads or drops its
own buffer 2. -/
def concurrentEagerSchedule : List ScheduleAction :=
  [.root, .root, .root, .root, .root, .root,
   .worker 1, .worker 1,
   .root, .root, .root, .root, .root, .root, .root]

/-- Deferred-worker interleaving for `concurrentProgram`: the root reads and
drops buffer 2 concurrently while worker 1 has not yet stepped, and worker 1
steps only just before `qcore_task_collect`. -/
def concurrentDeferredSchedule : List ScheduleAction :=
  [.root, .root, .root, .root, .root, .root,
   .root, .root, .root,
   .worker 1, .worker 1,
   .root, .root, .root, .root]

/-- Interleaved schedule for `concurrentProgram`: worker 1 reads buffer 1,
then the root reads buffer 2, then worker 1 finishes, then the root drops
buffer 2 and collects worker 1. -/
def concurrentInterleavedSchedule : List ScheduleAction :=
  [.root, .root, .root, .root, .root, .root,
   .worker 1, .root, .root, .worker 1, .root,
   .root, .root, .root, .root]

/-- Premature-collect schedule for `concurrentProgram`: the root attempts
`qcore_task_collect` before worker 1 has finished (must be refused by
join-before-read). -/
def concurrentPrematureCollectSchedule : List ScheduleAction :=
  [.root, .root, .root, .root, .root, .root,
   .root, .root, .root, .root,
   .worker 1, .worker 1, .root, .root, .root]

theorem concurrent_three_schedules_agree :
    concurrentEagerSchedule ≠ concurrentDeferredSchedule ∧
    concurrentDeferredSchedule ≠ concurrentInterleavedSchedule ∧
    runSchedule (emitModule (lowerModule concurrentProgram)) concurrentEagerSchedule = some concurrent ∧
    runSchedule (emitModule (lowerModule concurrentProgram)) concurrentDeferredSchedule = some concurrent ∧
    runSchedule (emitModule (lowerModule concurrentProgram)) concurrentInterleavedSchedule = some concurrent ∧
    runScheduleClean (emitModule (lowerModule concurrentProgram)) concurrentEagerSchedule = true ∧
    runScheduleClean (emitModule (lowerModule concurrentProgram)) concurrentDeferredSchedule = true ∧
    runScheduleClean (emitModule (lowerModule concurrentProgram)) concurrentInterleavedSchedule = true ∧
    relate concurrent concurrent = 0 := by
  decide

theorem premature_collect_is_refused :
    runSchedule (emitModule (lowerModule concurrentProgram)) concurrentPrematureCollectSchedule = none ∧
    runScheduleClean (emitModule (lowerModule concurrentProgram)) concurrentPrematureCollectSchedule = false := by
  decide

theorem ct01_emitted_schedule_matches_roundTrip :
    let sched : List ScheduleAction :=
      [.root, .root, .root, .root, .worker 1, .root, .root, .root, .root, .root]
    runSchedule (emitModule (lowerModule ct01Program)) sched = some roundTrip ∧
    runScheduleClean (emitModule (lowerModule ct01Program)) sched = true ∧
    relate roundTrip roundTrip = 0 := by
  decide

end QCore.TaskTraceEmittedEvents

