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

/-! Card TASK-TRACE-MODULE-MODEL (Row R02, task route step 3):
a Lean model of the lowered control-flow graph (`TaskModule`) for the
scoped-task fragment of `QCore.SourceTaskTrace`, covering straight-line
instructions and success/failure matches (`tryAlloc`, `trySpawn`), together
with:

* `lowerToModule : Program → Option TaskModule`, lowering a source program and
  its leaf workers into explicit CFG blocks (including failure-arm recovery
  blocks that settle live buffers and handles);
* `checkModule : TaskModule → Bool` and `moduleAccepted : TaskModule → Prop`,
  a fail-closed static CFG acceptance check over all reachable success and
  failure arms;
* `runModule : TaskModule → Option (List Event)`, the all-success CFG run;
* `lower_iff_module`:
  `lower p = some t ↔ ∃ m, lowerToModule p = some m ∧ moduleAccepted m ∧ runModule m = some t`.

This is a theorem about these Lean definitions. That the Rust frontend lowers
to the same CFG shape is outside this proof; decision vectors compare the
lowered module, its acceptance decision, and its all-success run. -/

namespace QCore.TaskTraceModuleModel

open QCore.TaskTraceRelation QCore.TaskTraceMonitor QCore.SourceTaskTrace

/-! ## The lowered `TaskModule` CFG -/

/-- An operand in a lowered `TaskModule` return terminator. -/
inductive TaskOperand where
  | unit
  | lit (value : Nat)
  | slot (x : Nat)
  | moveSlot (x : Nat)
  deriving DecidableEq, BEq, Repr

/-- One straight-line instruction in a `TaskBlock` or `WorkerFn`. -/
inductive TaskInstr where
  | readBuffer (dst src : Nat)
  | dropBuffer (src : Nat)
  | joinChild (dst handle : Nat)
  deriving DecidableEq, BEq, Repr

/-- A basic-block terminator: straight-line return/goto or a success/failure match. -/
inductive TaskTerm where
  | tryAlloc (dst value okBlock errBlock : Nat)
  | trySpawn (handle worker arg okBlock errBlock : Nat)
  | goto (target : Nat)
  | ret (value : TaskOperand)
  deriving DecidableEq, BEq, Repr

/-- A basic block in the entry control-flow graph. -/
structure TaskBlock where
  instructions : List TaskInstr
  terminator : TaskTerm
  deriving DecidableEq, BEq, Repr

/-- A lowered leaf worker function: one owned `Buffer` parameter in slot `0`,
straight-line instructions, and a return terminator. -/
structure WorkerFn where
  instructions : List TaskInstr
  terminator : TaskTerm
  deriving DecidableEq, BEq, Repr

/-- A lowered task module: leaf worker functions and an entry CFG. -/
structure TaskModule where
  workers : List WorkerFn
  entry : Nat
  blocks : List TaskBlock
  deriving DecidableEq, BEq, Repr

/-! ## Static CFG acceptance (`checkModule` / `moduleAccepted`) -/

/-- Checked return signature of a leaf worker. -/
inductive WorkerSig where
  | keep
  | release
  | yield
  deriving DecidableEq, BEq, Repr

/-- Static slot state during CFG checking. -/
inductive CheckSlot where
  | unbound
  | spent
  | unit
  | int
  | buffer
  | handle (sig : WorkerSig)
  deriving DecidableEq, BEq, Repr

def CheckSlot.live : CheckSlot → Bool
  | .buffer => true
  | .handle _ => true
  | _ => false

structure CheckState where
  names : List Nat
  env : Nat → CheckSlot

def bindCheck (env : Nat → CheckSlot) (x : Nat) (v : CheckSlot) : Nat → CheckSlot :=
  fun y => if y = x then v else env y

def initialCheckState : CheckState := ⟨[], fun _ => .unbound⟩

def workerInitialCheckState : CheckState := ⟨[0], bindCheck (fun _ => .unbound) 0 .buffer⟩

def workerResultSlot : WorkerSig → CheckSlot
  | .keep => .buffer
  | .release => .unit
  | .yield => .int

def checkWorkerInstr (st : CheckState) : TaskInstr → Option CheckState
  | .readBuffer dst src =>
      match st.env src with
      | .buffer =>
          if st.env dst = .unbound then
            some ⟨dst :: st.names, bindCheck st.env dst .int⟩
          else none
      | _ => none
  | .dropBuffer src =>
      match st.env src with
      | .buffer => some ⟨st.names, bindCheck st.env src .spent⟩
      | _ => none
  | .joinChild _ _ => none

def checkWorkerInstrs (st : CheckState) : List TaskInstr → Option CheckState
  | [] => some st
  | ins :: rest =>
      match checkWorkerInstr st ins with
      | none => none
      | some st' => checkWorkerInstrs st' rest

/-- Static check of a leaf worker function, returning its ownership signature. -/
def checkWorker (w : WorkerFn) : Option WorkerSig :=
  match checkWorkerInstrs workerInitialCheckState w.instructions with
  | none => none
  | some st =>
      match w.terminator with
      | .ret (.moveSlot src) =>
          match st.env src with
          | .buffer =>
              let env' := bindCheck st.env src .spent
              if st.names.all (fun x => !(env' x).live) then some .keep else none
          | _ => none
      | .ret .unit =>
          if st.names.all (fun x => !(st.env x).live) then some .release else none
      | .ret (.slot src) =>
          match st.env src with
          | .int =>
              if st.names.all (fun x => !(st.env x).live) then some .yield else none
          | _ => none
      | .ret (.lit value) =>
          if value < literalLimit && st.names.all (fun x => !(st.env x).live) then
            some .yield
          else none
      | _ => none

def checkWorkers : List WorkerFn → Option (List WorkerSig)
  | [] => some []
  | w :: rest =>
      match checkWorker w, checkWorkers rest with
      | some sig, some sigs => some (sig :: sigs)
      | _, _ => none

def checkEntryInstr (st : CheckState) : TaskInstr → Option CheckState
  | .readBuffer dst src =>
      match st.env src with
      | .buffer =>
          if st.env dst = .unbound then
            some ⟨dst :: st.names, bindCheck st.env dst .int⟩
          else none
      | _ => none
  | .dropBuffer src =>
      match st.env src with
      | .buffer => some ⟨st.names, bindCheck st.env src .spent⟩
      | _ => none
  | .joinChild dst h =>
      match st.env h with
      | .handle sig =>
          if st.env dst = .unbound then
            some ⟨dst :: st.names,
              bindCheck (bindCheck st.env h .spent) dst (workerResultSlot sig)⟩
          else none
      | _ => none

def checkEntryInstrs (st : CheckState) : List TaskInstr → Option CheckState
  | [] => some st
  | ins :: rest =>
      match checkEntryInstr st ins with
      | none => none
      | some st' => checkEntryInstrs st' rest

/-- Fail-closed static check of an entry CFG block and every reachable arm.
Exhausting `fuel` refuses cyclic or overly deep control flow. -/
def checkBlock (sigs : List WorkerSig) (blocks : List TaskBlock) :
    Nat → Nat → CheckState → Bool
  | 0, _, _ => false
  | fuel + 1, bid, st =>
      match blocks[bid]? with
      | none => false
      | some blk =>
          match checkEntryInstrs st blk.instructions with
          | none => false
          | some st' =>
              match blk.terminator with
              | .tryAlloc dst value okBlock errBlock =>
                  if st'.env dst = .unbound ∧ value < literalLimit then
                    let okState : CheckState :=
                      ⟨dst :: st'.names, bindCheck st'.env dst .buffer⟩
                    checkBlock sigs blocks fuel okBlock okState &&
                      checkBlock sigs blocks fuel errBlock st'
                  else false
              | .trySpawn h worker arg okBlock errBlock =>
                  match sigs[worker]?, st'.env arg with
                  | some sig, .buffer =>
                      if st'.env h = .unbound then
                        let okState : CheckState :=
                          ⟨h :: st'.names,
                            bindCheck (bindCheck st'.env arg .spent) h (.handle sig)⟩
                        checkBlock sigs blocks fuel okBlock okState &&
                          checkBlock sigs blocks fuel errBlock st'
                      else false
                  | _, _ => false
              | .goto target =>
                  checkBlock sigs blocks fuel target st'
              | .ret (.lit value) =>
                  decide (value < literalLimit) &&
                    st'.names.all (fun x => !(st'.env x).live)
              | .ret (.slot x) =>
                  match st'.env x with
                  | .int => st'.names.all (fun x => !(st'.env x).live)
                  | _ => false
              | .ret .unit => false
              | .ret (.moveSlot _) => false

/-- Decidable static acceptance of a `TaskModule`. -/
def checkModule (m : TaskModule) : Bool :=
  match checkWorkers m.workers with
  | none => false
  | some sigs => checkBlock sigs m.blocks m.blocks.length m.entry initialCheckState

/-- Acceptance predicate of a lowered `TaskModule`. -/
def moduleAccepted (m : TaskModule) : Prop :=
  checkModule m = true

instance (m : TaskModule) : Decidable (moduleAccepted m) :=
  inferInstanceAs (Decidable (checkModule m = true))

/-! ## All-success CFG execution (`runModule`) -/

/-- Runtime slot binding during CFG execution. -/
inductive RunSlot where
  | unbound
  | spent
  | unit
  | int (value : Nat)
  | buffer (generation value : Nat)
  | handle (child worker generation value : Nat)
  deriving DecidableEq, BEq, Repr

structure RunState where
  env : Nat → RunSlot
  nextGeneration : Nat
  nextChild : Nat

def bindRun (env : Nat → RunSlot) (x : Nat) (v : RunSlot) : Nat → RunSlot :=
  fun y => if y = x then v else env y

def initialRunState : RunState := ⟨fun _ => .unbound, 1, 1⟩

def runWorkerInstr (child : Nat) (env : Nat → RunSlot) :
    TaskInstr → Option ((Nat → RunSlot) × List Event)
  | .readBuffer dst src =>
      match env src with
      | .buffer gen val =>
          if env dst = .unbound then
            some (bindRun env dst (.int val), [.read child gen val])
          else none
      | _ => none
  | .dropBuffer src =>
      match env src with
      | .buffer gen _ => some (bindRun env src .spent, [.dropped child gen])
      | _ => none
  | .joinChild _ _ => none

def runWorkerInstrs (child : Nat) (env : Nat → RunSlot) :
    List TaskInstr → Option ((Nat → RunSlot) × List Event)
  | [] => some (env, [])
  | ins :: rest =>
      match runWorkerInstr child env ins with
      | none => none
      | some (env', es1) =>
          match runWorkerInstrs child env' rest with
          | none => none
          | some (env'', es2) => some (env'', es1 ++ es2)

/-- Execute a lowered leaf worker on its owned parameter `(gen, val)`. -/
def runWorker (w : WorkerFn) (child gen val : Nat) : Option (List Event × RunSlot) :=
  let initEnv := bindRun (fun _ => .unbound) 0 (.buffer gen val)
  match runWorkerInstrs child initEnv w.instructions with
  | none => none
  | some (env, es) =>
      match w.terminator with
      | .ret (.moveSlot src) =>
          match env src with
          | .buffer g v => some (es ++ [.completed child (.buffer g)], .buffer g v)
          | _ => none
      | .ret .unit =>
          some (es ++ [.completed child .unit], .unit)
      | .ret (.slot src) =>
          match env src with
          | .int v => some (es ++ [.completed child (.i32 v)], .int v)
          | _ => none
      | .ret (.lit v) =>
          if v < literalLimit then
            some (es ++ [.completed child (.i32 v)], .int v)
          else none
      | _ => none

def runEntryInstr (workers : List WorkerFn) (st : RunState) :
    TaskInstr → Option (RunState × List Event)
  | .readBuffer dst src =>
      match st.env src with
      | .buffer gen val =>
          if st.env dst = .unbound then
            some (⟨bindRun st.env dst (.int val), st.nextGeneration, st.nextChild⟩,
              [.read 0 gen val])
          else none
      | _ => none
  | .dropBuffer src =>
      match st.env src with
      | .buffer gen _ =>
          some (⟨bindRun st.env src .spent, st.nextGeneration, st.nextChild⟩,
            [.dropped 0 gen])
      | _ => none
  | .joinChild dst h =>
      match st.env h with
      | .handle child worker gen val =>
          if st.env dst = .unbound then
            match workers[worker]? with
            | none => none
            | some wfn =>
                match runWorker wfn child gen val with
                | none => none
                | some (wEvents, resultSlot) =>
                    some (⟨bindRun (bindRun st.env h .spent) dst resultSlot,
                        st.nextGeneration, st.nextChild⟩,
                      wEvents ++ [.joined child])
          else none
      | _ => none

def runEntryInstrs (workers : List WorkerFn) (st : RunState) :
    List TaskInstr → Option (RunState × List Event)
  | [] => some (st, [])
  | ins :: rest =>
      match runEntryInstr workers st ins with
      | none => none
      | some (st', es1) =>
          match runEntryInstrs workers st' rest with
          | none => none
          | some (st'', es2) => some (st'', es1 ++ es2)

/-- Execute a `TaskModule` along its all-success control-flow path. -/
def runBlock (workers : List WorkerFn) (blocks : List TaskBlock) :
    Nat → Nat → RunState → Option (List Event)
  | 0, _, _ => none
  | fuel + 1, bid, st =>
      match blocks[bid]? with
      | none => none
      | some blk =>
          match runEntryInstrs workers st blk.instructions with
          | none => none
          | some (st', es1) =>
              match blk.terminator with
              | .tryAlloc dst value okBlock _errBlock =>
                  if st'.env dst = .unbound ∧ value < literalLimit then
                    let st'' : RunState :=
                      ⟨bindRun st'.env dst (.buffer st'.nextGeneration value),
                        st'.nextGeneration + 1, st'.nextChild⟩
                    match runBlock workers blocks fuel okBlock st'' with
                    | none => none
                    | some es2 => some (es1 ++ (.allocated 0 st'.nextGeneration value :: es2))
                  else none
              | .trySpawn h worker arg okBlock _errBlock =>
                  match workers[worker]?, st'.env arg with
                  | some _, .buffer gen val =>
                      if st'.env h = .unbound then
                        let st'' : RunState :=
                          ⟨bindRun (bindRun st'.env arg .spent) h
                              (.handle st'.nextChild worker gen val),
                            st'.nextGeneration, st'.nextChild + 1⟩
                        match runBlock workers blocks fuel okBlock st'' with
                        | none => none
                        | some es2 => some (es1 ++ (.spawned st'.nextChild worker :: es2))
                      else none
                  | _, _ => none
              | .goto target =>
                  match runBlock workers blocks fuel target st' with
                  | none => none
                  | some es2 => some (es1 ++ es2)
              | .ret (.lit value) =>
                  if value < literalLimit then
                    some (es1 ++ [.completed 0 (.i32 value)])
                  else none
              | .ret (.slot x) =>
                  match st'.env x with
                  | .int value => some (es1 ++ [.completed 0 (.i32 value)])
                  | _ => none
              | .ret .unit => none
              | .ret (.moveSlot _) => none

/-- All-success execution of a lowered `TaskModule`. -/
def runModule (m : TaskModule) : Option (List Event) :=
  runBlock m.workers m.blocks m.blocks.length m.entry initialRunState

/-! ## Lowering `Program → Option TaskModule` -/

/-- Generate `n` reads of slot `0` into fresh slots `1, ..., n`. -/
def workerReadInstrs : Nat → List TaskInstr
  | 0 => []
  | n + 1 => workerReadInstrs n ++ [.readBuffer (n + 1) 0]

/-- Lower a source `Worker` into a `WorkerFn`. -/
def lowerWorker : Worker → WorkerFn
  | .leaf reads .keep =>
      ⟨workerReadInstrs reads, .ret (.moveSlot 0)⟩
  | .leaf reads .release =>
      ⟨workerReadInstrs reads ++ [.dropBuffer 0], .ret .unit⟩
  | .leaf reads .yield =>
      ⟨workerReadInstrs (reads + 1) ++ [.dropBuffer 0], .ret (.slot (reads + 1))⟩

def lowerRet : Ret → TaskOperand
  | .lit v => .lit v
  | .var x => .slot x

def stmtMaxSlot : Stmt → Nat
  | .alloc x _ => x
  | .spawn h _ x => max h x
  | .join y h => max y h
  | .read y x => max y x
  | .drop x => x

def retMaxSlot : Ret → Nat
  | .lit _ => 0
  | .var x => x

def maxSlot (body : List Stmt) (result : Ret) : Nat :=
  body.foldl (fun acc s => max acc (stmtMaxSlot s)) (retMaxSlot result)

/-- Live resource summary tracked during lowering to synthesize failure-arm
recovery blocks. -/
inductive LiveKind where
  | buffer
  | handle (returnsBuffer : Bool)
  deriving DecidableEq, BEq, Repr

def recoveryInstrs : List (Nat × LiveKind) → Nat → List TaskInstr
  | [], _ => []
  | (x, .buffer) :: rest, fresh =>
      .dropBuffer x :: recoveryInstrs rest fresh
  | (h, .handle false) :: rest, fresh =>
      .joinChild fresh h :: recoveryInstrs rest (fresh + 1)
  | (h, .handle true) :: rest, fresh =>
      .joinChild fresh h :: .dropBuffer fresh :: recoveryInstrs rest (fresh + 1)

def recoveryBlock (live : List (Nat × LiveKind)) (fresh : Nat) : TaskBlock :=
  ⟨recoveryInstrs live fresh, .ret (.lit 0)⟩

def workerReturnsBuffer (workers : List Worker) (idx : Nat) : Bool :=
  match workers[idx]? with
  | some (.leaf _ .keep) => true
  | _ => false

/-- Lower `stmts` into basic blocks starting at block ID `bid`, with straight-line
instructions `acc` already accumulated in block `bid`. Each `alloc` and `spawn`
terminates the current block with a success/failure match whose failure arm
recovers every resource live before the operation. -/
def lowerStmts (workers : List Worker) (fresh : Nat) (result : Ret) :
    Nat → List TaskInstr → List (Nat × LiveKind) → List Stmt → List TaskBlock
  | _, acc, _, [] =>
      [⟨acc, .ret (lowerRet result)⟩]
  | bid, acc, live, .alloc x value :: rest =>
      let errId := bid + 1
      let okId := bid + 2
      let cur : TaskBlock := ⟨acc, .tryAlloc x value okId errId⟩
      let errBlk : TaskBlock := recoveryBlock live fresh
      let live' := (x, .buffer) :: live.filter (fun p => p.1 != x)
      cur :: errBlk :: lowerStmts workers fresh result okId [] live' rest
  | bid, acc, live, .spawn h worker x :: rest =>
      let errId := bid + 1
      let okId := bid + 2
      let cur : TaskBlock := ⟨acc, .trySpawn h worker x okId errId⟩
      let errBlk : TaskBlock := recoveryBlock live fresh
      let retBuf := workerReturnsBuffer workers worker
      let live' := (h, .handle retBuf) :: live.filter (fun p => p.1 != x && p.1 != h)
      cur :: errBlk :: lowerStmts workers fresh result okId [] live' rest
  | bid, acc, live, .join y h :: rest =>
      let retBuf := match live.find? (fun p => p.1 == h) with
        | some (_, .handle true) => true
        | _ => false
      let live1 := live.filter (fun p => p.1 != h && p.1 != y)
      let live' := if retBuf then (y, .buffer) :: live1 else live1
      lowerStmts workers fresh result bid (acc ++ [.joinChild y h]) live' rest
  | bid, acc, live, .read y x :: rest =>
      lowerStmts workers fresh result bid (acc ++ [.readBuffer y x]) live rest
  | bid, acc, live, .drop x :: rest =>
      let live' := live.filter (fun p => p.1 != x)
      lowerStmts workers fresh result bid (acc ++ [.dropBuffer x]) live' rest

/-- Lower a source `Program` to its `TaskModule` CFG. -/
def lowerModule (p : Program) : TaskModule :=
  {
    workers := p.workers.map lowerWorker
    entry := 0
    blocks := lowerStmts p.workers (maxSlot p.body p.result + 1) p.result 0 [] [] p.body
  }

/-- Lower a source `Program` to `Option TaskModule`. -/
def lowerToModule (p : Program) : Option TaskModule :=
  some (lowerModule p)

/-! ## Proof helpers: workers -/

def workerSig : Worker → WorkerSig
  | .leaf _ .keep => .keep
  | .leaf _ .release => .release
  | .leaf _ .yield => .yield

def workerRunOutcome (w : Worker) (gen val : Nat) : RunSlot :=
  match w with
  | .leaf _ .keep => .buffer gen val
  | .leaf _ .release => .unit
  | .leaf _ .yield => .int val

private theorem checkWorkerInstrs_append (st : CheckState) (xs ys : List TaskInstr) :
    checkWorkerInstrs st (xs ++ ys) =
      match checkWorkerInstrs st xs with
      | none => none
      | some st' => checkWorkerInstrs st' ys := by
  induction xs generalizing st with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.cons_append, checkWorkerInstrs]
    cases checkWorkerInstr st x with
    | none => rfl
    | some st' => exact ih st'

private theorem runWorkerInstrs_append (child : Nat) (env : Nat → RunSlot)
    (xs ys : List TaskInstr) :
    runWorkerInstrs child env (xs ++ ys) =
      match runWorkerInstrs child env xs with
      | none => none
      | some (env', es1) =>
          match runWorkerInstrs child env' ys with
          | none => none
          | some (env'', es2) => some (env'', es1 ++ es2) := by
  induction xs generalizing env with
  | nil =>
    simp only [List.nil_append, runWorkerInstrs]
    cases runWorkerInstrs child env ys with
    | none => rfl
    | some p => simp
  | cons x xs ih =>
    simp only [List.cons_append, runWorkerInstrs]
    cases h : runWorkerInstr child env x with
    | none => simp
    | some p =>
      simp only
      rw [ih p.1]
      cases h1 : runWorkerInstrs child p.1 xs with
      | none => simp
      | some q =>
        simp only
        cases h2 : runWorkerInstrs child q.1 ys with
        | none => simp
        | some r => simp [List.append_assoc]

private theorem checkWorkerReadInstrs (n : Nat) :
    ∃ st, checkWorkerInstrs workerInitialCheckState (workerReadInstrs n) = some st ∧
      st.env 0 = .buffer ∧
      (∀ k, 1 ≤ k → k ≤ n → st.env k = .int) ∧
      (∀ k, n < k → st.env k = .unbound) ∧
      (∀ k, k ∈ st.names → k ≠ 0 → (st.env k).live = false) := by
  induction n with
  | zero =>
    refine ⟨workerInitialCheckState, rfl, ?_, ?_, ?_, ?_⟩
    · simp [workerInitialCheckState, bindCheck]
    · intro k h1 h2; omega
    · intro k hk
      have : k ≠ 0 := by omega
      simp [workerInitialCheckState, bindCheck, this]
    · intro k hk hne
      simp [workerInitialCheckState] at hk
      exact absurd hk hne
  | succ n ih =>
    obtain ⟨st, hrun, h0, hle, hgt, hnames⟩ := ih
    have hunb : st.env (n + 1) = .unbound := hgt (n + 1) (by omega)
    refine ⟨⟨(n + 1) :: st.names, bindCheck st.env (n + 1) .int⟩, ?_, ?_, ?_, ?_, ?_⟩
    · rw [workerReadInstrs, checkWorkerInstrs_append, hrun]
      simp [checkWorkerInstrs, checkWorkerInstr, h0, hunb]
    · simp [bindCheck, h0]
    · intro k h1 h2
      by_cases eq : k = n + 1
      · simp [bindCheck, eq]
      · simp only [bindCheck, eq, ite_false]
        exact hle k h1 (by omega)
    · intro k hk
      have ne : k ≠ n + 1 := by omega
      simp only [bindCheck, ne, ite_false]
      exact hgt k (by omega)
    · intro k hk hne
      simp only [List.mem_cons] at hk
      rcases hk with rfl | hk
      · simp [bindCheck, CheckSlot.live]
      · by_cases eq : k = n + 1
        · simp [bindCheck, eq, CheckSlot.live]
        · simp only [bindCheck, eq, ite_false]
          exact hnames k hk hne

private theorem runWorkerReadInstrs (child gen val n : Nat) :
    ∃ env, runWorkerInstrs child (bindRun (fun _ => .unbound) 0 (.buffer gen val))
        (workerReadInstrs n) = some (env, List.replicate n (.read child gen val)) ∧
      env 0 = .buffer gen val ∧
      (∀ k, 1 ≤ k → k ≤ n → env k = .int val) ∧
      (∀ k, n < k → env k = .unbound) := by
  induction n with
  | zero =>
    refine ⟨bindRun (fun _ => .unbound) 0 (.buffer gen val), rfl, ?_, ?_, ?_⟩
    · simp [bindRun]
    · intro k h1 h2; omega
    · intro k hk
      have : k ≠ 0 := by omega
      simp [bindRun, this]
  | succ n ih =>
    obtain ⟨env, hrun, h0, hle, hgt⟩ := ih
    have hunb : env (n + 1) = .unbound := hgt (n + 1) (by omega)
    refine ⟨bindRun env (n + 1) (.int val), ?_, ?_, ?_, ?_⟩
    · rw [workerReadInstrs, runWorkerInstrs_append, hrun]
      simp [runWorkerInstrs, runWorkerInstr, h0, hunb, List.replicate_succ']
    · simp [bindRun, h0]
    · intro k h1 h2
      by_cases eq : k = n + 1
      · simp [bindRun, eq]
      · simp only [bindRun, eq, ite_false]
        exact hle k h1 (by omega)
    · intro k hk
      have ne : k ≠ n + 1 := by omega
      simp only [bindRun, ne, ite_false]
      exact hgt k (by omega)

theorem checkWorker_lowerWorker (w : Worker) :
    checkWorker (lowerWorker w) = some (workerSig w) := by
  cases w with
  | leaf reads finish =>
    cases finish with
    | keep =>
      obtain ⟨st, hrun, h0, _, _, hnames⟩ := checkWorkerReadInstrs reads
      simp only [lowerWorker, workerSig, checkWorker, hrun, h0]
      have hall : st.names.all (fun x => !(bindCheck st.env 0 .spent x).live) = true := by
        rw [List.all_eq_true]
        intro x hx
        by_cases eq : x = 0
        · simp [bindCheck, eq, CheckSlot.live]
        · simp [bindCheck, eq, hnames x hx eq]
      simp [hall]
    | release =>
      obtain ⟨st, hrun, h0, _, _, hnames⟩ := checkWorkerReadInstrs reads
      simp only [lowerWorker, workerSig, checkWorker]
      rw [checkWorkerInstrs_append, hrun]
      simp only [checkWorkerInstrs, checkWorkerInstr, h0]
      have hall : st.names.all (fun x => !(bindCheck st.env 0 .spent x).live) = true := by
        rw [List.all_eq_true]
        intro x hx
        by_cases eq : x = 0
        · simp [bindCheck, eq, CheckSlot.live]
        · simp [bindCheck, eq, hnames x hx eq]
      simp [hall]
    | yield =>
      obtain ⟨st, hrun, h0, hle, _, hnames⟩ := checkWorkerReadInstrs (reads + 1)
      simp only [lowerWorker, workerSig, checkWorker]
      rw [checkWorkerInstrs_append, hrun]
      simp only [checkWorkerInstrs, checkWorkerInstr, h0]
      have hres : bindCheck st.env 0 .spent (reads + 1) = .int := by
        simp [bindCheck, hle (reads + 1) (by omega) (by omega)]
      have hall : st.names.all (fun x => !(bindCheck st.env 0 .spent x).live) = true := by
        rw [List.all_eq_true]
        intro x hx
        by_cases eq : x = 0
        · simp [bindCheck, eq, CheckSlot.live]
        · simp [bindCheck, eq, hnames x hx eq]
      simp [hres, hall]

theorem checkWorkers_map_lowerWorker (ws : List Worker) :
    checkWorkers (ws.map lowerWorker) = some (ws.map workerSig) := by
  induction ws with
  | nil => rfl
  | cons w ws ih =>
    simp [checkWorkers, checkWorker_lowerWorker, ih]

theorem runWorker_lowerWorker (w : Worker) (child gen val : Nat) :
    runWorker (lowerWorker w) child gen val =
      some (workerEvents w child gen val, workerRunOutcome w gen val) := by
  cases w with
  | leaf reads finish =>
    cases finish with
    | keep =>
      obtain ⟨env, hrun, h0, _, _⟩ := runWorkerReadInstrs child gen val reads
      simp [lowerWorker, runWorker, hrun, h0, workerEvents, workerRunOutcome]
    | release =>
      obtain ⟨env, hrun, h0, _, _⟩ := runWorkerReadInstrs child gen val reads
      simp only [lowerWorker, runWorker, workerEvents, workerRunOutcome]
      rw [runWorkerInstrs_append, hrun]
      simp [runWorkerInstrs, runWorkerInstr, h0, List.append_assoc]
    | yield =>
      obtain ⟨env, hrun, h0, hle, _⟩ := runWorkerReadInstrs child gen val (reads + 1)
      simp only [lowerWorker, runWorker, workerEvents, workerRunOutcome]
      rw [runWorkerInstrs_append, hrun]
      have hres : bindRun env 0 .spent (reads + 1) = .int val := by
        simp [bindRun, hle (reads + 1) (by omega) (by omega)]
      simp [runWorkerInstrs, runWorkerInstr, h0, hres, List.append_assoc]

/-! ## Proof helpers: entry instructions, state correspondence, and recovery blocks -/

private theorem checkEntryInstrs_append (st : CheckState) (xs ys : List TaskInstr) :
    checkEntryInstrs st (xs ++ ys) =
      match checkEntryInstrs st xs with
      | none => none
      | some st' => checkEntryInstrs st' ys := by
  induction xs generalizing st with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.cons_append, checkEntryInstrs]
    cases checkEntryInstr st x with
    | none => rfl
    | some st' => exact ih st'

private theorem runEntryInstrs_append (workers : List WorkerFn) (st : RunState)
    (xs ys : List TaskInstr) :
    runEntryInstrs workers st (xs ++ ys) =
      match runEntryInstrs workers st xs with
      | none => none
      | some (st', es1) =>
          match runEntryInstrs workers st' ys with
          | none => none
          | some (st'', es2) => some (st'', es1 ++ es2) := by
  induction xs generalizing st with
  | nil =>
    simp only [List.nil_append, runEntryInstrs]
    cases runEntryInstrs workers st ys with
    | none => rfl
    | some p => simp
  | cons x xs ih =>
    simp only [List.cons_append, runEntryInstrs]
    cases h : runEntryInstr workers st x with
    | none => simp
    | some p =>
      simp only
      rw [ih p.1]
      cases h1 : runEntryInstrs workers p.1 xs with
      | none => simp
      | some q =>
        simp only
        cases h2 : runEntryInstrs workers q.1 ys with
        | none => simp
        | some r => simp [List.append_assoc]

def toCheckSlot : Binding → CheckSlot
  | .unbound => .unbound
  | .spent => .spent
  | .unit => .unit
  | .int _ => .int
  | .buffer _ _ => .buffer
  | .handle _ code _ _ => .handle (workerSig code)

private theorem toCheckSlot_live (b : Binding) : (toCheckSlot b).live = b.live := by
  cases b <;> rfl

/-- Correspondence between a source `Binding` and a runtime `RunSlot`. -/
def SlotMatch (workers : List Worker) : Binding → RunSlot → Prop
  | .unbound, .unbound => True
  | .spent, .spent => True
  | .unit, .unit => True
  | .int v, .int v' => v = v'
  | .buffer g v, .buffer g' v' => g = g' ∧ v = v'
  | .handle c code g v, .handle c' idx g' v' =>
      c = c' ∧ workers[idx]? = some code ∧ g = g' ∧ v = v'
  | _, _ => False

private theorem workerResult_slotMatch (workers : List Worker) (w : Worker) (g v : Nat) :
    SlotMatch workers (workerResult w g v) (workerRunOutcome w g v) := by
  cases w with
  | leaf _ finish =>
    cases finish <;> simp [workerResult, workerRunOutcome, SlotMatch]

private theorem workerResult_toCheckSlot (w : Worker) (g v : Nat) :
    toCheckSlot (workerResult w g v) = workerResultSlot (workerSig w) := by
  cases w with
  | leaf _ finish =>
    cases finish <;> rfl

/-- Correspondence between `SourceTaskTrace.State`, `CheckState`, and `RunState`. -/
structure StatesMatch (workers : List Worker) (st : State)
    (cst : CheckState) (rst : RunState) : Prop where
  namesEq : cst.names = st.names
  genEq : rst.nextGeneration = st.nextGeneration
  childEq : rst.nextChild = st.nextChild
  checkEnv : ∀ x, cst.env x = toCheckSlot (st.env x)
  runEnv : ∀ x, SlotMatch workers (st.env x) (rst.env x)

private theorem initial_statesMatch (workers : List Worker) :
    StatesMatch workers initial initialCheckState initialRunState where
  namesEq := rfl
  genEq := rfl
  childEq := rfl
  checkEnv _ := rfl
  runEnv _ := trivial

/-- Invariant relating the lowering's `live` summary list to `CheckState` so that
every synthesized failure-arm recovery block is statically accepted. -/
structure LiveInv (cst : CheckState) (live : List (Nat × LiveKind)) (fresh : Nat) : Prop where
  nodup : (live.map Prod.fst).Nodup
  sound : ∀ x k, (x, k) ∈ live →
    match k with
    | .buffer => cst.env x = .buffer
    | .handle b => ∃ sig, cst.env x = .handle sig ∧ (sig == .keep) = b
  complete : ∀ x, (cst.env x).live = true → ∃ k, (x, k) ∈ live
  freshUnbound : ∀ z, fresh ≤ z → cst.env z = .unbound

private theorem initial_liveInv (fresh : Nat) :
    LiveInv initialCheckState [] fresh where
  nodup := List.nodup_nil
  sound _ _ h := nomatch h
  complete _ h := by simp [initialCheckState, CheckSlot.live] at h
  freshUnbound _ _ := rfl

private theorem checkRecoveryInstrs {cst : CheckState} {live : List (Nat × LiveKind)}
    {fresh : Nat} (hinv : LiveInv cst live fresh) :
    ∃ cst', checkEntryInstrs cst (recoveryInstrs live fresh) = some cst' ∧
      ∀ x, (cst'.env x).live = false := by
  induction live generalizing cst fresh with
  | nil =>
    refine ⟨cst, rfl, fun x => ?_⟩
    cases h : (cst.env x).live with
    | false => rfl
    | true =>
      obtain ⟨_, hk⟩ := hinv.complete x h
      cases hk
  | cons hd rest ih =>
    rcases hd with ⟨x, k⟩
    have hnd : x ∉ rest.map Prod.fst ∧ (rest.map Prod.fst).Nodup :=
      List.nodup_cons.mp hinv.nodup
    have hmem : (x, k) ∈ (x, k) :: rest := List.mem_cons_self
    cases k with
    | buffer =>
      have hx : cst.env x = .buffer := hinv.sound x .buffer hmem
      let cst1 : CheckState := ⟨cst.names, bindCheck cst.env x .spent⟩
      have hinv1 : LiveInv cst1 rest fresh := {
        nodup := hnd.2
        sound := fun y ky hy => by
          have ne : y ≠ x := fun eq => hnd.1 (eq ▸ List.mem_map_of_mem (f := Prod.fst) hy)
          simpa [cst1, bindCheck, ne] using hinv.sound y ky (List.mem_cons_of_mem _ hy)
        complete := fun y hy => by
          by_cases eq : y = x
          · simp [cst1, bindCheck, eq, CheckSlot.live] at hy
          · simp only [cst1, bindCheck, eq, ite_false] at hy
            obtain ⟨ky, hky⟩ := hinv.complete y hy
            rcases List.mem_cons.mp hky with h | h
            · exact absurd (Prod.mk.inj h).1 eq
            · exact ⟨ky, h⟩
        freshUnbound := fun z hz => by
          have hzu := hinv.freshUnbound z hz
          have ne : z ≠ x := by
            intro eq
            rw [eq, hx] at hzu
            cases hzu
          simp [cst1, bindCheck, ne, hzu]
      }
      obtain ⟨cst', hrun, hdead⟩ := ih hinv1
      refine ⟨cst', ?_, hdead⟩
      simp [recoveryInstrs, checkEntryInstrs, checkEntryInstr, hx, cst1, hrun]
    | handle b =>
      obtain ⟨sig, hx, hsig⟩ := hinv.sound x (.handle b) hmem
      have hfu : cst.env fresh = .unbound := hinv.freshUnbound fresh (Nat.le_refl _)
      have hne_fx : fresh ≠ x := by
        intro eq
        rw [eq, hx] at hfu
        cases hfu
      cases b with
      | false =>
        have hsig_not_keep : sig ≠ .keep := by
          intro eq; subst eq; exact absurd hsig (by decide)
        have hres_dead : (workerResultSlot sig).live = false := by
          cases sig with
          | keep => exact absurd rfl hsig_not_keep
          | release => rfl
          | yield => rfl
        let cst1 : CheckState :=
          ⟨fresh :: cst.names, bindCheck (bindCheck cst.env x .spent) fresh (workerResultSlot sig)⟩
        have hinv1 : LiveInv cst1 rest (fresh + 1) := {
          nodup := hnd.2
          sound := fun y ky hy => by
            have nyx : y ≠ x := fun eq => hnd.1 (eq ▸ List.mem_map_of_mem (f := Prod.fst) hy)
            have nyf : y ≠ fresh := by
              intro eq
              have hy_live := hinv.sound y ky (List.mem_cons_of_mem _ hy)
              subst eq
              cases ky with
              | buffer => rw [hfu] at hy_live; cases hy_live
              | handle b' =>
                obtain ⟨_, h', _⟩ := hy_live
                rw [hfu] at h'; cases h'
            simpa [cst1, bindCheck, nyf, nyx] using hinv.sound y ky (List.mem_cons_of_mem _ hy)
          complete := fun y hy => by
            by_cases ef : y = fresh
            · subst ef; simp [cst1, bindCheck, hres_dead] at hy
            · by_cases ex : y = x
              · subst ex; simp [cst1, bindCheck, ef, CheckSlot.live] at hy
              · simp only [cst1, bindCheck, ef, ex, ite_false] at hy
                obtain ⟨ky, hky⟩ := hinv.complete y hy
                rcases List.mem_cons.mp hky with h | h
                · exact absurd (Prod.mk.inj h).1 ex
                · exact ⟨ky, h⟩
          freshUnbound := fun z hz => by
            have hzu := hinv.freshUnbound z (by omega)
            have nzf : z ≠ fresh := by omega
            have nzx : z ≠ x := by
              intro eq; rw [eq, hx] at hzu; cases hzu
            simp [cst1, bindCheck, nzf, nzx, hzu]
        }
        obtain ⟨cst', hrun, hdead⟩ := ih hinv1
        refine ⟨cst', ?_, hdead⟩
        simp [recoveryInstrs, checkEntryInstrs, checkEntryInstr, hx, hfu, cst1, hrun]
      | true =>
        have hsig_keep : sig = .keep := by
          cases sig <;> first | rfl | exact absurd hsig (by decide)
        subst hsig_keep
        let cst1 : CheckState :=
          ⟨fresh :: cst.names, bindCheck (bindCheck cst.env x .spent) fresh .buffer⟩
        let cst2 : CheckState :=
          ⟨fresh :: cst.names, bindCheck cst1.env fresh .spent⟩
        have hinv2 : LiveInv cst2 rest (fresh + 1) := {
          nodup := hnd.2
          sound := fun y ky hy => by
            have nyx : y ≠ x := fun eq => hnd.1 (eq ▸ List.mem_map_of_mem (f := Prod.fst) hy)
            have nyf : y ≠ fresh := by
              intro eq
              have hy_live := hinv.sound y ky (List.mem_cons_of_mem _ hy)
              subst eq
              cases ky with
              | buffer => rw [hfu] at hy_live; cases hy_live
              | handle b' =>
                obtain ⟨_, h', _⟩ := hy_live
                rw [hfu] at h'; cases h'
            simpa [cst2, cst1, bindCheck, nyf, nyx] using
              hinv.sound y ky (List.mem_cons_of_mem _ hy)
          complete := fun y hy => by
            by_cases ef : y = fresh
            · subst ef; simp [cst2, bindCheck, CheckSlot.live] at hy
            · by_cases ex : y = x
              · subst ex; simp [cst2, cst1, bindCheck, ef, CheckSlot.live] at hy
              · simp only [cst2, cst1, bindCheck, ef, ex, ite_false] at hy
                obtain ⟨ky, hky⟩ := hinv.complete y hy
                rcases List.mem_cons.mp hky with h | h
                · exact absurd (Prod.mk.inj h).1 ex
                · exact ⟨ky, h⟩
          freshUnbound := fun z hz => by
            have hzu := hinv.freshUnbound z (by omega)
            have nzf : z ≠ fresh := by omega
            have nzx : z ≠ x := by
              intro eq; rw [eq, hx] at hzu; cases hzu
            simp [cst2, cst1, bindCheck, nzf, nzx, hzu]
        }
        obtain ⟨cst', hrun, hdead⟩ := ih hinv2
        refine ⟨cst', ?_, hdead⟩
        have hstep1 : checkEntryInstr cst (.joinChild fresh x) = some cst1 := by
          simp [checkEntryInstr, hx, hfu, workerResultSlot, cst1]
        have hstep2 : checkEntryInstr cst1 (.dropBuffer fresh) = some cst2 := by
          simp [checkEntryInstr, cst1, cst2, bindCheck]
        simp [recoveryInstrs, checkEntryInstrs, hstep1, hstep2, hrun]

private theorem checkRecoveryBlock {sigs : List WorkerSig} {blocks : List TaskBlock}
    {fuel bid fresh : Nat} {cst : CheckState} {live : List (Nat × LiveKind)}
    (hblk : blocks[bid]? = some (recoveryBlock live fresh))
    (hinv : LiveInv cst live fresh) :
    checkBlock sigs blocks (fuel + 1) bid cst = true := by
  obtain ⟨cst', hrun, hdead⟩ := checkRecoveryInstrs hinv
  simp only [checkBlock, hblk, recoveryBlock, hrun]
  have hlit : (0 : Nat) < literalLimit := by decide
  have hall : cst'.names.all (fun x => !(cst'.env x).live) = true := by
    rw [List.all_eq_true]
    intro x _
    simp [hdead x]
  simp [hlit, hall]

/-! ## Slot-bound helpers for `maxSlot` -/

private theorem foldl_max_ge (init : Nat) (xs : List Stmt) :
    init ≤ xs.foldl (fun acc s => max acc (stmtMaxSlot s)) init := by
  induction xs generalizing init with
  | nil => exact Nat.le_refl _
  | cons s rest ih =>
    exact Nat.le_trans (Nat.le_max_left _ _) (ih _)

private theorem foldl_max_mem (init : Nat) (xs : List Stmt) {s : Stmt} (hs : s ∈ xs) :
    stmtMaxSlot s ≤ xs.foldl (fun acc s => max acc (stmtMaxSlot s)) init := by
  induction xs generalizing init with
  | nil => cases hs
  | cons hd rest ih =>
    rcases List.mem_cons.mp hs with rfl | hs
    · exact Nat.le_trans (Nat.le_max_right _ _) (foldl_max_ge _ rest)
    · exact ih _ hs

private theorem maxSlot_stmt {body : List Stmt} {result : Ret} {s : Stmt} (hs : s ∈ body) :
    stmtMaxSlot s ≤ maxSlot body result :=
  foldl_max_mem (retMaxSlot result) body hs

private theorem filter_nodup_fst (live : List (Nat × LiveKind)) (p : Nat × LiveKind → Bool)
    (h : (live.map Prod.fst).Nodup) : ((live.filter p).map Prod.fst).Nodup := by
  induction live with
  | nil => exact List.nodup_nil
  | cons hd rest ih =>
    obtain ⟨hnot, hrest⟩ := List.nodup_cons.mp h
    simp only [List.filter]
    cases p hd with
    | false => exact ih hrest
    | true =>
      refine List.nodup_cons.mpr ⟨?_, ih hrest⟩
      intro hmem
      obtain ⟨q, hq, heq⟩ := List.mem_map.mp hmem
      have hq' := (List.mem_filter.mp hq).1
      exact hnot (heq ▸ List.mem_map_of_mem (f := Prod.fst) hq')

private theorem find_eq_of_mem_nodup {live : List (Nat × LiveKind)}
    (hnd : (live.map Prod.fst).Nodup) {x : Nat} {k : LiveKind} (hm : (x, k) ∈ live) :
    live.find? (fun p => p.1 == x) = some (x, k) := by
  induction live with
  | nil => cases hm
  | cons hd rest ih =>
    obtain ⟨hnot, hrest⟩ := List.nodup_cons.mp hnd
    rcases List.mem_cons.mp hm with rfl | hm
    · simp [List.find?]
    · have hne : hd.1 ≠ x := fun eq => hnot (eq ▸ List.mem_map_of_mem (f := Prod.fst) hm)
      have hbeq : (hd.1 == x) = false := beq_false_of_ne hne
      simp [List.find?, hbeq, ih hrest hm]

/-! ## Forward and backward CFG-lowering refinement -/

private theorem lowerStmts_ne_nil (workers : List Worker) (fresh : Nat) (result : Ret)
    (stmts : List Stmt) :
    ∀ bid acc live, lowerStmts workers fresh result bid acc live stmts ≠ [] := by
  induction stmts with
  | nil => intro bid acc live; simp [lowerStmts]
  | cons s rest ih =>
    intro bid acc live
    cases s with
    | alloc _ _ => simp [lowerStmts]
    | spawn _ _ _ => simp [lowerStmts]
    | join _ _ => exact ih _ _ _
    | read _ _ => exact ih _ _ _
    | drop _ => exact ih _ _ _

/-- Forward direction over a statement suffix: if `lowerBody` succeeds from `st`
and returns `value`, then both `checkBlock` (including all failure arms) and
`runBlock` succeed on the lowered blocks and produce the exact same trace. -/
private theorem lowerStmts_forward {workers : List Worker} {fresh : Nat} {result : Ret}
    {blocks : List TaskBlock} :
    ∀ (stmts : List Stmt) (bid : Nat) (acc : List TaskInstr) (live : List (Nat × LiveKind))
      (fuel : Nat) (cst0 : CheckState) (rst0 : RunState)
      (st : State) (cst : CheckState) (rst : RunState) (es0 : List Event)
      (stEnd : State) (esBody : List Event) (retVal : Nat),
      (∀ s ∈ stmts, stmtMaxSlot s < fresh) →
      (∃ pref, blocks = pref ++ lowerStmts workers fresh result bid acc live stmts ∧
        pref.length = bid) →
      (lowerStmts workers fresh result bid acc live stmts).length ≤ fuel →
      checkEntryInstrs cst0 acc = some cst →
      runEntryInstrs (workers.map lowerWorker) rst0 acc = some (rst, es0) →
      StatesMatch workers st cst rst →
      LiveInv cst live fresh →
      lowerBody workers st stmts = some (stEnd, esBody) →
      stEnd.names.all (fun x => !(stEnd.env x).live) = true →
      resultValue stEnd result = some retVal →
      checkBlock (workers.map workerSig) blocks fuel bid cst0 = true ∧
        runBlock (workers.map lowerWorker) blocks fuel bid rst0 =
          some (es0 ++ esBody ++ [.completed 0 (.i32 retVal)]) := by
  intro stmts
  induction stmts with
  | nil =>
    intro bid acc live fuel cst0 rst0 st cst rst es0 stEnd esBody retVal
      _ hblocks hfuel hchkAcc hrunAcc hmatch _ hbody hsettled hres
    obtain ⟨pref, rfl, hplen⟩ := hblocks
    simp only [lowerStmts, List.length_singleton] at hfuel
    obtain ⟨fuel', rfl⟩ : ∃ f, fuel = f + 1 := ⟨fuel - 1, by omega⟩
    simp only [lowerBody] at hbody
    cases hbody
    have hget : (pref ++ lowerStmts workers fresh result bid acc live [])[bid]? =
        some ⟨acc, .ret (lowerRet result)⟩ := by
      rw [← hplen]; simp [lowerStmts]
    have hall : cst.names.all (fun x => !(cst.env x).live) = true := by
      rw [hmatch.namesEq, List.all_eq_true]
      intro x hx
      rw [hmatch.checkEnv x, toCheckSlot_live]
      exact List.all_eq_true.mp hsettled x hx
    cases result with
    | lit v =>
      simp only [resultValue] at hres
      split at hres
      · rename_i hlt
        cases hres
        simp [checkBlock, runBlock, hget, hchkAcc, hrunAcc, lowerRet, hlt, hall]
      · cases hres
    | var x =>
      simp only [resultValue] at hres
      cases hx : st.env x <;> simp [hx] at hres
      cases hres
      have hcx : cst.env x = .int := by rw [hmatch.checkEnv x, hx]; rfl
      have hrx : rst.env x = .int retVal := by
        have hm := hmatch.runEnv x
        rw [hx] at hm
        cases hr : rst.env x <;> simp [hr, SlotMatch] at hm
        exact congrArg RunSlot.int hm.symm
      simp [checkBlock, runBlock, hget, hchkAcc, hrunAcc, lowerRet, hcx, hrx, hall]
  | cons stmt rest ih =>
    intro bid acc live fuel cst0 rst0 st cst rst es0 stEnd esBody retVal
      hbound hblocks hfuel hchkAcc hrunAcc hmatch hlive hbody hsettled hres
    have hstmt_bound : stmtMaxSlot stmt < fresh := hbound stmt List.mem_cons_self
    have hrest_bound : ∀ s ∈ rest, stmtMaxSlot s < fresh :=
      fun s hs => hbound s (List.mem_cons_of_mem _ hs)
    simp only [lowerBody] at hbody
    cases hstep : lowerStmt workers st stmt with
    | none => simp [hstep] at hbody
    | some p =>
      rcases p with ⟨st1, es1⟩
      simp only [hstep] at hbody
      cases hrest : lowerBody workers st1 rest with
      | none => simp [hrest] at hbody
      | some q =>
        rcases q with ⟨stEnd', esRest⟩
        simp only [hrest] at hbody
        cases hbody
        cases stmt with
        | alloc x value =>
          simp only [lowerStmt] at hstep
          split at hstep
          · rename_i hok
            cases hstep
            obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
            simp only [lowerStmts] at hpref_eq hfuel
            obtain ⟨fuel', rfl⟩ : ∃ f, fuel = f + 1 := by
              refine ⟨fuel - 1, ?_⟩
              simp at hfuel; omega
            have hcur : blocks[bid]? = some ⟨acc, .tryAlloc x value (bid + 2) (bid + 1)⟩ := by
              rw [hpref_eq, ← hplen]; simp
            have herr : blocks[bid + 1]? = some (recoveryBlock live fresh) := by
              rw [hpref_eq, ← hplen]; simp
            have hcx : cst.env x = .unbound := by rw [hmatch.checkEnv x, hok.1]; rfl
            have hrx : rst.env x = .unbound := by
              have hm := hmatch.runEnv x
              rw [hok.1] at hm
              cases hr : rst.env x <;> simp [hr, SlotMatch] at hm
              rfl
            let cst1 : CheckState := ⟨x :: cst.names, bindCheck cst.env x .buffer⟩
            let rst1 : RunState :=
              ⟨bindRun rst.env x (.buffer rst.nextGeneration value),
                rst.nextGeneration + 1, rst.nextChild⟩
            let live1 := (x, .buffer) :: live.filter (fun p => p.1 != x)
            have hmatch1 : StatesMatch workers
                ⟨x :: st.names, bind st.env x (.buffer st.nextGeneration value),
                  st.nextGeneration + 1, st.nextChild⟩ cst1 rst1 := {
              namesEq := congrArg (x :: ·) hmatch.namesEq
              genEq := congrArg (· + 1) hmatch.genEq
              childEq := hmatch.childEq
              checkEnv := fun y => by
                by_cases eq : y = x
                · simp [cst1, bindCheck, SourceTaskTrace.bind, eq, toCheckSlot]
                · simp [cst1, bindCheck, SourceTaskTrace.bind, eq, hmatch.checkEnv y]
              runEnv := fun y => by
                by_cases eq : y = x
                · simp [rst1, bindRun, SourceTaskTrace.bind, eq, SlotMatch, hmatch.genEq]
                · simp [rst1, bindRun, SourceTaskTrace.bind, eq, hmatch.runEnv y]
            }
            have hlive1 : LiveInv cst1 live1 fresh := {
              nodup := by
                refine List.nodup_cons.mpr ⟨?_, filter_nodup_fst live _ hlive.nodup⟩
                intro hmem
                obtain ⟨q, hq, heq⟩ := List.mem_map.mp hmem
                have hfilt := (List.mem_filter.mp hq).2
                simp [heq] at hfilt
              sound := fun y ky hy => by
                rcases List.mem_cons.mp hy with h | h
                · obtain ⟨rfl, rfl⟩ := Prod.mk.inj h
                  simp [cst1, bindCheck]
                · obtain ⟨hm, hne⟩ := List.mem_filter.mp h
                  have ne : y ≠ x := by simpa using hne
                  simpa [cst1, bindCheck, ne] using hlive.sound y ky hm
              complete := fun y hy => by
                by_cases eq : y = x
                · exact ⟨.buffer, eq ▸ List.mem_cons_self⟩
                · simp only [cst1, bindCheck, eq, ite_false] at hy
                  obtain ⟨ky, hky⟩ := hlive.complete y hy
                  refine ⟨ky, List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨hky, ?_⟩)⟩
                  simpa using eq
              freshUnbound := fun z hz => by
                have ne : z ≠ x := by
                  simp [stmtMaxSlot] at hstmt_bound; omega
                simp [cst1, bindCheck, ne, hlive.freshUnbound z hz]
            }
            have hblocks1 : ∃ pref', blocks =
                pref' ++ lowerStmts workers fresh result (bid + 2) [] live1 rest ∧
                pref'.length = bid + 2 := by
              refine ⟨pref ++ [⟨acc, .tryAlloc x value (bid + 2) (bid + 1)⟩,
                  recoveryBlock live fresh], ?_, ?_⟩
              · rw [hpref_eq]; simp [live1, List.append_assoc]
              · simp [hplen]
            have hfuel1 : (lowerStmts workers fresh result (bid + 2) [] live1 rest).length ≤
                fuel' := by
              simp only [List.length_cons, live1] at hfuel ⊢; omega
            have ⟨hchkOk, hrunOk⟩ := ih (bid + 2) [] live1 fuel' cst1 rst1
              _ cst1 rst1 [] stEnd esRest retVal hrest_bound hblocks1 hfuel1 rfl rfl
              hmatch1 hlive1 hrest hsettled hres
            have hchkErr : checkBlock (workers.map workerSig) blocks fuel' (bid + 1) cst = true := by
              have hpos : 0 < fuel' := by
                have hne := lowerStmts_ne_nil workers fresh result rest (bid + 2) [] live1
                cases hlen : lowerStmts workers fresh result (bid + 2) [] live1 rest with
                | nil => exact absurd hlen hne
                | cons _ _ => rw [hlen] at hfuel1; simp at hfuel1; omega
              obtain ⟨f'', rfl⟩ : ∃ f, fuel' = f + 1 := ⟨fuel' - 1, by omega⟩
              exact checkRecoveryBlock herr hlive
            refine ⟨?_, ?_⟩
            · simp [checkBlock, hcur, hchkAcc, hcx, hok.2, cst1, hchkOk, hchkErr]
            · simp only [runBlock, hcur, hrunAcc, hrx, hok.2, and_self, ↓reduceIte]
              change (match runBlock (workers.map lowerWorker) blocks fuel' (bid + 2) rst1 with
                | none => none
                | some es2 => some (es0 ++ Event.allocated 0 rst.nextGeneration value :: es2)) = _
              rw [hrunOk]
              simp [hmatch.genEq, List.append_assoc]
          · cases hstep
        | spawn h worker x =>
          simp only [lowerStmt] at hstep
          cases hw : workers[worker]? with
          | none => simp [hw] at hstep
          | some code =>
            cases hx : st.env x with
            | buffer gen val =>
              simp only [hw, hx] at hstep
              split at hstep
              · rename_i hunb
                cases hstep
                obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
                simp only [lowerStmts] at hpref_eq hfuel
                obtain ⟨fuel', rfl⟩ : ∃ f, fuel = f + 1 := by
                  refine ⟨fuel - 1, ?_⟩
                  simp at hfuel; omega
                have hcur : blocks[bid]? =
                    some ⟨acc, .trySpawn h worker x (bid + 2) (bid + 1)⟩ := by
                  rw [hpref_eq, ← hplen]; simp
                have herr : blocks[bid + 1]? = some (recoveryBlock live fresh) := by
                  rw [hpref_eq, ← hplen]; simp
                have hsig_at : (workers.map workerSig)[worker]? = some (workerSig code) := by
                  simp [hw]
                have hwfn_at : (workers.map lowerWorker)[worker]? = some (lowerWorker code) := by
                  simp [hw]
                have hcx : cst.env x = .buffer := by rw [hmatch.checkEnv x, hx]; rfl
                have hch : cst.env h = .unbound := by rw [hmatch.checkEnv h, hunb]; rfl
                have hrx : rst.env x = .buffer gen val := by
                  have hm := hmatch.runEnv x
                  rw [hx] at hm
                  cases hr : rst.env x <;> simp [hr, SlotMatch] at hm
                  rw [hm.1, hm.2]
                have hrh : rst.env h = .unbound := by
                  have hm := hmatch.runEnv h
                  rw [hunb] at hm
                  cases hr : rst.env h <;> simp [hr, SlotMatch] at hm
                  rfl
                let cst1 : CheckState :=
                  ⟨h :: cst.names, bindCheck (bindCheck cst.env x .spent) h (.handle (workerSig code))⟩
                let rst1 : RunState :=
                  ⟨bindRun (bindRun rst.env x .spent) h (.handle rst.nextChild worker gen val),
                    rst.nextGeneration, rst.nextChild + 1⟩
                let retBuf := workerReturnsBuffer workers worker
                let live1 := (h, .handle retBuf) :: live.filter (fun p => p.1 != x && p.1 != h)
                have hretBuf : (workerSig code == .keep) = retBuf := by
                  simp only [retBuf, workerReturnsBuffer, hw]
                  cases code with
                  | leaf _ fin => cases fin <;> rfl
                have hmatch1 : StatesMatch workers
                    ⟨h :: st.names,
                      bind (bind st.env x .spent) h (.handle st.nextChild code gen val),
                      st.nextGeneration, st.nextChild + 1⟩ cst1 rst1 := {
                  namesEq := congrArg (h :: ·) hmatch.namesEq
                  genEq := hmatch.genEq
                  childEq := congrArg (· + 1) hmatch.childEq
                  checkEnv := fun y => by
                    by_cases eh : y = h
                    · subst eh; simp [cst1, bindCheck, SourceTaskTrace.bind, toCheckSlot]
                    · by_cases ex : y = x
                      · subst ex; simp [cst1, bindCheck, SourceTaskTrace.bind, eh, toCheckSlot]
                      · simp [cst1, bindCheck, SourceTaskTrace.bind, eh, ex, hmatch.checkEnv y]
                  runEnv := fun y => by
                    by_cases eh : y = h
                    · subst eh; simp [rst1, bindRun, SourceTaskTrace.bind, SlotMatch, hmatch.childEq, hw]
                    · by_cases ex : y = x
                      · subst ex; simp [rst1, bindRun, SourceTaskTrace.bind, eh, SlotMatch]
                      · simp [rst1, bindRun, SourceTaskTrace.bind, eh, ex, hmatch.runEnv y]
                }
                have hlive1 : LiveInv cst1 live1 fresh := {
                  nodup := by
                    refine List.nodup_cons.mpr ⟨?_, filter_nodup_fst live _ hlive.nodup⟩
                    intro hmem
                    obtain ⟨q, hq, heq⟩ := List.mem_map.mp hmem
                    have hfilt := (List.mem_filter.mp hq).2
                    simp [heq] at hfilt
                  sound := fun y ky hy => by
                    rcases List.mem_cons.mp hy with heq | hmem
                    · obtain ⟨rfl, rfl⟩ := Prod.mk.inj heq
                      exact ⟨workerSig code, by simp [cst1, bindCheck], hretBuf⟩
                    · obtain ⟨hm, hfilt⟩ := List.mem_filter.mp hmem
                      have hne : y ≠ x ∧ y ≠ h := by simpa using hfilt
                      simpa [cst1, bindCheck, hne.2, hne.1] using hlive.sound y ky hm
                  complete := fun y hy => by
                    by_cases eh : y = h
                    · exact ⟨.handle retBuf, eh ▸ List.mem_cons_self⟩
                    · by_cases ex : y = x
                      · subst ex; simp [cst1, bindCheck, eh, CheckSlot.live] at hy
                      · simp only [cst1, bindCheck, eh, ex, ite_false] at hy
                        obtain ⟨ky, hky⟩ := hlive.complete y hy
                        refine ⟨ky, List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨hky, ?_⟩)⟩
                        simp [ex, eh]
                  freshUnbound := fun z hz => by
                    simp [stmtMaxSlot] at hstmt_bound
                    have nzh : z ≠ h := by omega
                    have nzx : z ≠ x := by omega
                    simp [cst1, bindCheck, nzh, nzx, hlive.freshUnbound z hz]
                }
                have hblocks1 : ∃ pref', blocks =
                    pref' ++ lowerStmts workers fresh result (bid + 2) [] live1 rest ∧
                    pref'.length = bid + 2 := by
                  refine ⟨pref ++ [⟨acc, .trySpawn h worker x (bid + 2) (bid + 1)⟩,
                      recoveryBlock live fresh], ?_, ?_⟩
                  · rw [hpref_eq]; simp [live1, retBuf, List.append_assoc]
                  · simp [hplen]
                have hfuel1 : (lowerStmts workers fresh result (bid + 2) [] live1 rest).length ≤
                    fuel' := by
                  simp only [List.length_cons, live1, retBuf] at hfuel ⊢; omega
                have ⟨hchkOk, hrunOk⟩ := ih (bid + 2) [] live1 fuel' cst1 rst1
                  _ cst1 rst1 [] stEnd esRest retVal hrest_bound hblocks1 hfuel1 rfl rfl
                  hmatch1 hlive1 hrest hsettled hres
                have hchkErr : checkBlock (workers.map workerSig) blocks fuel' (bid + 1) cst = true := by
                  have hpos : 0 < fuel' := by
                    have hne := lowerStmts_ne_nil workers fresh result rest (bid + 2) [] live1
                    cases hlen : lowerStmts workers fresh result (bid + 2) [] live1 rest with
                    | nil => exact absurd hlen hne
                    | cons _ _ => rw [hlen] at hfuel1; simp at hfuel1; omega
                  obtain ⟨f'', rfl⟩ : ∃ f, fuel' = f + 1 := ⟨fuel' - 1, by omega⟩
                  exact checkRecoveryBlock herr hlive
                refine ⟨?_, ?_⟩
                · simp [checkBlock, hcur, hchkAcc, hsig_at, hcx, hch, cst1, hchkOk, hchkErr]
                · simp only [runBlock, hcur, hrunAcc, hwfn_at, hrx, hrh, ↓reduceIte]
                  change (match runBlock (workers.map lowerWorker) blocks fuel' (bid + 2) rst1 with
                    | none => none
                    | some es2 => some (es0 ++ Event.spawned rst.nextChild worker :: es2)) = _
                  rw [hrunOk]
                  simp [hmatch.childEq, List.append_assoc]
              · cases hstep
            | _ => simp [hw, hx] at hstep
        | join y h =>
          simp only [lowerStmt] at hstep
          cases hh : st.env h with
          | handle child code gen val =>
            simp only [hh] at hstep
            split at hstep
            · rename_i hunb
              cases hstep
              have hch : cst.env h = .handle (workerSig code) := by
                rw [hmatch.checkEnv h, hh]; rfl
              have hcy : cst.env y = .unbound := by rw [hmatch.checkEnv y, hunb]; rfl
              have hrh : ∃ idx, rst.env h = .handle child idx gen val ∧
                  workers[idx]? = some code := by
                have hm := hmatch.runEnv h
                rw [hh] at hm
                cases hr : rst.env h <;> simp [hr, SlotMatch] at hm
                exact ⟨_, by rw [hm.1, hm.2.2.1, hm.2.2.2], hm.2.1⟩
              obtain ⟨idx, hrh_eq, hidx⟩ := hrh
              have hry : rst.env y = .unbound := by
                have hm := hmatch.runEnv y
                rw [hunb] at hm
                cases hr : rst.env y <;> simp [hr, SlotMatch] at hm
                rfl
              let cst1 : CheckState :=
                ⟨y :: cst.names,
                  bindCheck (bindCheck cst.env h .spent) y (workerResultSlot (workerSig code))⟩
              let rst1 : RunState :=
                ⟨bindRun (bindRun rst.env h .spent) y (workerRunOutcome code gen val),
                  rst.nextGeneration, rst.nextChild⟩
              have hchk1 : checkEntryInstrs cst0 (acc ++ [.joinChild y h]) = some cst1 := by
                rw [checkEntryInstrs_append, hchkAcc]
                simp [checkEntryInstrs, checkEntryInstr, hch, hcy, cst1]
              have hrun1 : runEntryInstrs (workers.map lowerWorker) rst0 (acc ++ [.joinChild y h]) =
                  some (rst1, es0 ++ (workerEvents code child gen val ++ [.joined child])) := by
                rw [runEntryInstrs_append, hrunAcc]
                simp [runEntryInstrs, runEntryInstr, hrh_eq, hry, hidx,
                  runWorker_lowerWorker, rst1]
              have hmatch1 : StatesMatch workers
                  ⟨y :: st.names,
                    bind (bind st.env h .spent) y (workerResult code gen val),
                    st.nextGeneration, st.nextChild⟩ cst1 rst1 := {
                namesEq := congrArg (y :: ·) hmatch.namesEq
                genEq := hmatch.genEq
                childEq := hmatch.childEq
                checkEnv := fun z => by
                  by_cases ey : z = y
                  · subst ey; simp [cst1, bindCheck, SourceTaskTrace.bind, workerResult_toCheckSlot]
                  · by_cases eh : z = h
                    · subst eh; simp [cst1, bindCheck, SourceTaskTrace.bind, ey, toCheckSlot]
                    · simp [cst1, bindCheck, SourceTaskTrace.bind, ey, eh, hmatch.checkEnv z]
                runEnv := fun z => by
                  by_cases ey : z = y
                  · subst ey; simp [rst1, bindRun, SourceTaskTrace.bind, workerResult_slotMatch]
                  · by_cases eh : z = h
                    · subst eh; simp [rst1, bindRun, SourceTaskTrace.bind, ey, SlotMatch]
                    · simp [rst1, bindRun, SourceTaskTrace.bind, ey, eh, hmatch.runEnv z]
              }
              -- Match `live.find?` with `workerSig code == .keep`
              have hlive_h : ∃ b, (h, .handle b) ∈ live ∧ (workerSig code == .keep) = b := by
                obtain ⟨k, hk⟩ := hlive.complete h (by simp [hch, CheckSlot.live])
                have hsk := hlive.sound h k hk
                cases k with
                | buffer => rw [hch] at hsk; cases hsk
                | handle b =>
                  obtain ⟨sig', hs', hsb⟩ := hsk
                  rw [hch] at hs'
                  cases hs'
                  exact ⟨b, hk, hsb⟩
              obtain ⟨b, hhb, hsigb⟩ := hlive_h
              have hfind : live.find? (fun p => p.1 == h) = some (h, .handle b) :=
                find_eq_of_mem_nodup hlive.nodup hhb
              let liveBase := live.filter (fun p => p.1 != h && p.1 != y)
              let live1 := if b then (y, .buffer) :: liveBase else liveBase
              have hlive1 : LiveInv cst1 live1 fresh := by
                cases b with
                | true =>
                  have hkeep : workerSig code = .keep := by
                    cases hs : workerSig code <;> rw [hs] at hsigb <;>
                      first | rfl | exact absurd hsigb (by decide)
                  refine {
                    nodup := by
                      refine List.nodup_cons.mpr ⟨?_, filter_nodup_fst live _ hlive.nodup⟩
                      intro hmem
                      obtain ⟨q, hq, heq⟩ := List.mem_map.mp hmem
                      have hfilt := (List.mem_filter.mp hq).2
                      simp [heq] at hfilt
                    sound := fun z kz hz => by
                      rcases List.mem_cons.mp hz with heq | hmem
                      · obtain ⟨rfl, rfl⟩ := Prod.mk.inj heq
                        simp [cst1, bindCheck, hkeep, workerResultSlot]
                      · obtain ⟨hm, hfilt⟩ := List.mem_filter.mp hmem
                        have hne : z ≠ h ∧ z ≠ y := by simpa using hfilt
                        simpa [cst1, bindCheck, hne.2, hne.1] using hlive.sound z kz hm
                    complete := fun z hz => by
                      by_cases ey : z = y
                      · exact ⟨.buffer, ey ▸ List.mem_cons_self⟩
                      · by_cases eh : z = h
                        · subst eh; simp [cst1, bindCheck, ey, CheckSlot.live] at hz
                        · simp only [cst1, bindCheck, ey, eh, ite_false] at hz
                          obtain ⟨kz, hkz⟩ := hlive.complete z hz
                          refine ⟨kz, List.mem_cons_of_mem _ (List.mem_filter.mpr ⟨hkz, ?_⟩)⟩
                          simp [eh, ey]
                    freshUnbound := fun z hz => by
                      simp [stmtMaxSlot] at hstmt_bound
                      have nzy : z ≠ y := by omega
                      have nzh : z ≠ h := by omega
                      simp [cst1, bindCheck, nzy, nzh, hlive.freshUnbound z hz]
                  }
                | false =>
                  have hnotkeep : (workerResultSlot (workerSig code)).live = false := by
                    cases hs : workerSig code <;> rw [hs] at hsigb <;>
                      first | rfl | exact absurd hsigb (by decide)
                  refine {
                    nodup := filter_nodup_fst live _ hlive.nodup
                    sound := fun z kz hz => by
                      obtain ⟨hm, hfilt⟩ := List.mem_filter.mp hz
                      have hne : z ≠ h ∧ z ≠ y := by simpa using hfilt
                      simpa [cst1, bindCheck, hne.2, hne.1] using hlive.sound z kz hm
                    complete := fun z hz => by
                      by_cases ey : z = y
                      · subst ey; simp [cst1, bindCheck, hnotkeep] at hz
                      · by_cases eh : z = h
                        · subst eh; simp [cst1, bindCheck, ey, CheckSlot.live] at hz
                        · simp only [cst1, bindCheck, ey, eh, ite_false] at hz
                          obtain ⟨kz, hkz⟩ := hlive.complete z hz
                          refine ⟨kz, List.mem_filter.mpr ⟨hkz, ?_⟩⟩
                          simp [eh, ey]
                    freshUnbound := fun z hz => by
                      simp [stmtMaxSlot] at hstmt_bound
                      have nzy : z ≠ y := by omega
                      have nzh : z ≠ h := by omega
                      simp [cst1, bindCheck, nzy, nzh, hlive.freshUnbound z hz]
                  }
              have hlower_eq : lowerStmts workers fresh result bid acc live (.join y h :: rest) =
                  lowerStmts workers fresh result bid (acc ++ [.joinChild y h]) live1 rest := by
                simp only [lowerStmts, hfind]
                cases b <;> rfl
              rw [hlower_eq] at hblocks hfuel
              have ⟨hchkOk, hrunOk⟩ := ih bid (acc ++ [.joinChild y h]) live1 fuel cst0 rst0
                _ cst1 rst1 (es0 ++ (workerEvents code child gen val ++ [.joined child]))
                stEnd esRest retVal hrest_bound hblocks hfuel hchk1 hrun1 hmatch1 hlive1
                hrest hsettled hres
              refine ⟨hchkOk, ?_⟩
              simpa [List.append_assoc] using hrunOk
            · cases hstep
          | _ => simp [hh] at hstep
        | read y x =>
          simp only [lowerStmt] at hstep
          cases hx : st.env x with
          | buffer gen val =>
            simp only [hx] at hstep
            split at hstep
            · rename_i hunb
              cases hstep
              have hcx : cst.env x = .buffer := by rw [hmatch.checkEnv x, hx]; rfl
              have hcy : cst.env y = .unbound := by rw [hmatch.checkEnv y, hunb]; rfl
              have hrx : rst.env x = .buffer gen val := by
                have hm := hmatch.runEnv x
                rw [hx] at hm
                cases hr : rst.env x <;> simp [hr, SlotMatch] at hm
                rw [hm.1, hm.2]
              have hry : rst.env y = .unbound := by
                have hm := hmatch.runEnv y
                rw [hunb] at hm
                cases hr : rst.env y <;> simp [hr, SlotMatch] at hm
                rfl
              let cst1 : CheckState := ⟨y :: cst.names, bindCheck cst.env y .int⟩
              let rst1 : RunState :=
                ⟨bindRun rst.env y (.int val), rst.nextGeneration, rst.nextChild⟩
              have hchk1 : checkEntryInstrs cst0 (acc ++ [.readBuffer y x]) = some cst1 := by
                rw [checkEntryInstrs_append, hchkAcc]
                simp [checkEntryInstrs, checkEntryInstr, hcx, hcy, cst1]
              have hrun1 : runEntryInstrs (workers.map lowerWorker) rst0 (acc ++ [.readBuffer y x]) =
                  some (rst1, es0 ++ [.read 0 gen val]) := by
                rw [runEntryInstrs_append, hrunAcc]
                simp [runEntryInstrs, runEntryInstr, hrx, hry, rst1]
              have hmatch1 : StatesMatch workers
                  ⟨y :: st.names, bind st.env y (.int val), st.nextGeneration, st.nextChild⟩
                  cst1 rst1 := {
                namesEq := congrArg (y :: ·) hmatch.namesEq
                genEq := hmatch.genEq
                childEq := hmatch.childEq
                checkEnv := fun z => by
                  by_cases ey : z = y
                  · simp [cst1, bindCheck, SourceTaskTrace.bind, ey, toCheckSlot]
                  · simp [cst1, bindCheck, SourceTaskTrace.bind, ey, hmatch.checkEnv z]
                runEnv := fun z => by
                  by_cases ey : z = y
                  · simp [rst1, bindRun, SourceTaskTrace.bind, ey, SlotMatch]
                  · simp [rst1, bindRun, SourceTaskTrace.bind, ey, hmatch.runEnv z]
              }
              have hlive1 : LiveInv cst1 live fresh := {
                nodup := hlive.nodup
                sound := fun z kz hz => by
                  have nzy : z ≠ y := by
                    intro eq
                    subst eq
                    have hs := hlive.sound z kz hz
                    cases kz with
                    | buffer => rw [hcy] at hs; cases hs
                    | handle b =>
                      obtain ⟨_, h', _⟩ := hs
                      rw [hcy] at h'; cases h'
                  simpa [cst1, bindCheck, nzy] using hlive.sound z kz hz
                complete := fun z hz => by
                  by_cases ey : z = y
                  · simp [cst1, bindCheck, ey, CheckSlot.live] at hz
                  · simp only [cst1, bindCheck, ey, ite_false] at hz
                    exact hlive.complete z hz
                freshUnbound := fun z hz => by
                  simp [stmtMaxSlot] at hstmt_bound
                  have nzy : z ≠ y := by omega
                  simp [cst1, bindCheck, nzy, hlive.freshUnbound z hz]
              }
              simp only [lowerStmts] at hblocks hfuel
              have ⟨hchkOk, hrunOk⟩ := ih bid (acc ++ [.readBuffer y x]) live fuel cst0 rst0
                _ cst1 rst1 (es0 ++ [.read 0 gen val]) stEnd esRest retVal
                hrest_bound hblocks hfuel hchk1 hrun1 hmatch1 hlive1 hrest hsettled hres
              refine ⟨hchkOk, ?_⟩
              simpa [List.append_assoc] using hrunOk
            · cases hstep
          | _ => simp [hx] at hstep
        | drop x =>
          simp only [lowerStmt] at hstep
          cases hx : st.env x with
          | buffer gen val =>
            simp only [hx] at hstep
            cases hstep
            have hcx : cst.env x = .buffer := by rw [hmatch.checkEnv x, hx]; rfl
            have hrx : rst.env x = .buffer gen val := by
              have hm := hmatch.runEnv x
              rw [hx] at hm
              cases hr : rst.env x <;> simp [hr, SlotMatch] at hm
              rw [hm.1, hm.2]
            let cst1 : CheckState := ⟨cst.names, bindCheck cst.env x .spent⟩
            let rst1 : RunState :=
              ⟨bindRun rst.env x .spent, rst.nextGeneration, rst.nextChild⟩
            let live1 := live.filter (fun p => p.1 != x)
            have hchk1 : checkEntryInstrs cst0 (acc ++ [.dropBuffer x]) = some cst1 := by
              rw [checkEntryInstrs_append, hchkAcc]
              simp [checkEntryInstrs, checkEntryInstr, hcx, cst1]
            have hrun1 : runEntryInstrs (workers.map lowerWorker) rst0 (acc ++ [.dropBuffer x]) =
                some (rst1, es0 ++ [.dropped 0 gen]) := by
              rw [runEntryInstrs_append, hrunAcc]
              simp [runEntryInstrs, runEntryInstr, hrx, rst1]
            have hmatch1 : StatesMatch workers
                ⟨st.names, bind st.env x .spent, st.nextGeneration, st.nextChild⟩
                cst1 rst1 := {
              namesEq := hmatch.namesEq
              genEq := hmatch.genEq
              childEq := hmatch.childEq
              checkEnv := fun z => by
                by_cases ex : z = x
                · simp [cst1, bindCheck, SourceTaskTrace.bind, ex, toCheckSlot]
                · simp [cst1, bindCheck, SourceTaskTrace.bind, ex, hmatch.checkEnv z]
              runEnv := fun z => by
                by_cases ex : z = x
                · simp [rst1, bindRun, SourceTaskTrace.bind, ex, SlotMatch]
                · simp [rst1, bindRun, SourceTaskTrace.bind, ex, hmatch.runEnv z]
            }
            have hlive1 : LiveInv cst1 live1 fresh := {
              nodup := filter_nodup_fst live _ hlive.nodup
              sound := fun z kz hz => by
                obtain ⟨hm, hfilt⟩ := List.mem_filter.mp hz
                have nzx : z ≠ x := by simpa using hfilt
                simpa [cst1, bindCheck, nzx] using hlive.sound z kz hm
              complete := fun z hz => by
                by_cases ex : z = x
                · simp [cst1, bindCheck, ex, CheckSlot.live] at hz
                · simp only [cst1, bindCheck, ex, ite_false] at hz
                  obtain ⟨kz, hkz⟩ := hlive.complete z hz
                  refine ⟨kz, List.mem_filter.mpr ⟨hkz, ?_⟩⟩
                  simpa using ex
              freshUnbound := fun z hz => by
                simp [stmtMaxSlot] at hstmt_bound
                have nzx : z ≠ x := by omega
                simp [cst1, bindCheck, nzx, hlive.freshUnbound z hz]
            }
            simp only [lowerStmts] at hblocks hfuel
            have ⟨hchkOk, hrunOk⟩ := ih bid (acc ++ [.dropBuffer x]) live1 fuel cst0 rst0
              _ cst1 rst1 (es0 ++ [.dropped 0 gen]) stEnd esRest retVal
              hrest_bound hblocks hfuel hchk1 hrun1 hmatch1 hlive1 hrest hsettled hres
            refine ⟨hchkOk, ?_⟩
            simpa [List.append_assoc] using hrunOk
          | _ => simp [hx] at hstep

private theorem lowerStmts_head (workers : List Worker) (fresh : Nat) (result : Ret) (bid : Nat) :
    ∀ (ss : List Stmt) (a : List TaskInstr) (lv : List (Nat × LiveKind)),
      ∃ more term tail,
        lowerStmts workers fresh result bid a lv ss = ⟨a ++ more, term⟩ :: tail := by
  intro ss
  induction ss with
  | nil =>
    intro a lv
    exact ⟨[], .ret (lowerRet result), [], by simp [lowerStmts]⟩
  | cons s' rs ihs =>
    intro a lv
    cases s' with
    | alloc x' v' =>
      simp only [lowerStmts]
      exact ⟨[], _, _, by rw [List.append_nil]⟩
    | spawn h' w' x' =>
      simp only [lowerStmts]
      exact ⟨[], _, _, by rw [List.append_nil]⟩
    | join y' h' =>
      obtain ⟨m, t, tl, heq⟩ := ihs (a ++ [.joinChild y' h']) _
      refine ⟨.joinChild y' h' :: m, t, tl, ?_⟩
      simpa [lowerStmts, List.append_assoc] using heq
    | read y' x' =>
      obtain ⟨m, t, tl, heq⟩ := ihs (a ++ [.readBuffer y' x']) _
      refine ⟨.readBuffer y' x' :: m, t, tl, ?_⟩
      simpa [lowerStmts, List.append_assoc] using heq
    | drop x' =>
      obtain ⟨m, t, tl, heq⟩ := ihs (a ++ [.dropBuffer x']) _
      refine ⟨.dropBuffer x' :: m, t, tl, ?_⟩
      simpa [lowerStmts, List.append_assoc] using heq

/-- Backward direction over a statement suffix: if `checkBlock` accepts and
`runBlock` produces `es0 ++ tail` from the lowered blocks, then `lowerBody`
succeeds, all live bindings are settled, and `resultValue` yields the final
completion value. -/
private theorem lowerStmts_backward {workers : List Worker} {fresh : Nat} {result : Ret}
    {blocks : List TaskBlock} :
    ∀ (stmts : List Stmt) (bid : Nat) (acc : List TaskInstr) (live : List (Nat × LiveKind))
      (fuel : Nat) (_st0 : State) (cst0 : CheckState) (rst0 : RunState)
      (st : State) (cst : CheckState) (rst : RunState) (es0 fullTrace : List Event),
      (∃ pref, blocks = pref ++ lowerStmts workers fresh result bid acc live stmts ∧
        pref.length = bid) →
      checkEntryInstrs cst0 acc = some cst →
      runEntryInstrs (workers.map lowerWorker) rst0 acc = some (rst, es0) →
      StatesMatch workers st cst rst →
      checkBlock (workers.map workerSig) blocks fuel bid cst0 = true →
      runBlock (workers.map lowerWorker) blocks fuel bid rst0 = some fullTrace →
      ∃ stEnd esBody retVal,
        lowerBody workers st stmts = some (stEnd, esBody) ∧
        stEnd.names.all (fun x => !(stEnd.env x).live) = true ∧
        resultValue stEnd result = some retVal ∧
        fullTrace = es0 ++ esBody ++ [.completed 0 (.i32 retVal)] := by
  intro stmts
  induction stmts with
  | nil =>
    intro bid acc live fuel st0 cst0 rst0 st cst rst es0 fullTrace
      hblocks hchkAcc hrunAcc hmatch hchk hrun
    obtain ⟨pref, rfl, hplen⟩ := hblocks
    cases fuel with
    | zero => simp [checkBlock] at hchk
    | succ fuel' =>
      have hget : (pref ++ lowerStmts workers fresh result bid acc live [])[bid]? =
          some ⟨acc, .ret (lowerRet result)⟩ := by
        rw [← hplen]; simp [lowerStmts]
      simp only [checkBlock, hget, hchkAcc] at hchk
      simp only [runBlock, hget, hrunAcc] at hrun
      cases result with
      | lit v =>
        simp only [lowerRet, Bool.and_eq_true, decide_eq_true_eq] at hchk
        simp only [lowerRet, hchk.1, ↓reduceIte] at hrun
        cases hrun
        have hsettled : st.names.all (fun x => !(st.env x).live) = true := by
          rw [List.all_eq_true]
          intro x hx
          have := List.all_eq_true.mp hchk.2 x (hmatch.namesEq ▸ hx)
          rw [hmatch.checkEnv x, toCheckSlot_live] at this
          exact this
        exact ⟨st, [], v, rfl, hsettled, by simp [resultValue, hchk.1], by simp⟩
      | var x =>
        simp only [lowerRet] at hchk hrun
        cases hcx : cst.env x <;> simp [hcx] at hchk
        cases hrx : rst.env x <;> simp [hrx] at hrun
        rename_i v
        cases hrun
        have hstx : st.env x = .int v := by
          have hm := hmatch.runEnv x
          rw [hrx] at hm
          cases hsx : st.env x <;> simp [hsx, SlotMatch] at hm
          exact congrArg Binding.int hm
        have hsettled : st.names.all (fun x => !(st.env x).live) = true := by
          rw [List.all_eq_true]
          intro z hz
          have := hchk z (hmatch.namesEq ▸ hz)
          rw [hmatch.checkEnv z, toCheckSlot_live] at this
          simpa using this
        exact ⟨st, [], v, rfl, hsettled, by simp [resultValue, hstx], by simp⟩
  | cons stmt rest ih =>
    intro bid acc live fuel st0 cst0 rst0 st cst rst es0 fullTrace
      hblocks hchkAcc hrunAcc hmatch hchk hrun
    cases stmt with
    | alloc x value =>
      obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
      cases fuel with
      | zero => simp [checkBlock] at hchk
      | succ fuel' =>
        have hcur : blocks[bid]? = some ⟨acc, .tryAlloc x value (bid + 2) (bid + 1)⟩ := by
          rw [hpref_eq, ← hplen]; simp [lowerStmts]
        simp only [checkBlock, hcur, hchkAcc] at hchk
        simp only [runBlock, hcur, hrunAcc] at hrun
        split at hchk
        · rename_i hok
          simp only [Bool.and_eq_true] at hchk
          split at hrun
          · rename_i hrok
            cases hrunOk : runBlock (workers.map lowerWorker) blocks fuel' (bid + 2)
                ⟨bindRun rst.env x (.buffer rst.nextGeneration value),
                  rst.nextGeneration + 1, rst.nextChild⟩ with
            | none => simp [hrunOk] at hrun
            | some es2 =>
              simp only [hrunOk] at hrun
              cases hrun
              have hstx : st.env x = .unbound := by
                have hc := hmatch.checkEnv x
                rw [hok.1] at hc
                cases hs : st.env x <;> simp [hs, toCheckSlot] at hc
                rfl
              let st1 : State :=
                ⟨x :: st.names, bind st.env x (.buffer st.nextGeneration value),
                  st.nextGeneration + 1, st.nextChild⟩
              let cst1 : CheckState := ⟨x :: cst.names, bindCheck cst.env x .buffer⟩
              let rst1 : RunState :=
                ⟨bindRun rst.env x (.buffer rst.nextGeneration value),
                  rst.nextGeneration + 1, rst.nextChild⟩
              let live1 := (x, .buffer) :: live.filter (fun p => p.1 != x)
              have hmatch1 : StatesMatch workers st1 cst1 rst1 := {
                namesEq := congrArg (x :: ·) hmatch.namesEq
                genEq := congrArg (· + 1) hmatch.genEq
                childEq := hmatch.childEq
                checkEnv := fun y => by
                  by_cases eq : y = x
                  · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, eq, toCheckSlot]
                  · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, eq, hmatch.checkEnv y]
                runEnv := fun y => by
                  by_cases eq : y = x
                  · simp [st1, rst1, bindRun, SourceTaskTrace.bind, eq, SlotMatch, hmatch.genEq]
                  · simp [st1, rst1, bindRun, SourceTaskTrace.bind, eq, hmatch.runEnv y]
              }
              have hblocks1 : ∃ pref', blocks =
                  pref' ++ lowerStmts workers fresh result (bid + 2) [] live1 rest ∧
                  pref'.length = bid + 2 := by
                refine ⟨pref ++ [⟨acc, .tryAlloc x value (bid + 2) (bid + 1)⟩,
                    recoveryBlock live fresh], ?_, ?_⟩
                · rw [hpref_eq]; simp [lowerStmts, live1, List.append_assoc]
                · simp [hplen]
              obtain ⟨stEnd, esRest, retVal, hrest, hsettled, hres, hes2⟩ :=
                ih (bid + 2) [] live1 fuel' st1 cst1 rst1 st1 cst1 rst1 [] es2
                  hblocks1 rfl rfl hmatch1 hchk.1 hrunOk
              refine ⟨stEnd, [.allocated 0 st.nextGeneration value] ++ esRest, retVal, ?_,
                hsettled, hres, ?_⟩
              · simp [lowerBody, lowerStmt, hstx, hok.2, st1, hrest]
              · simp [hes2, hmatch.genEq, List.append_assoc]
          · cases hrun
        · cases hchk
    | spawn h worker x =>
      obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
      cases fuel with
      | zero => simp [checkBlock] at hchk
      | succ fuel' =>
        have hcur : blocks[bid]? = some ⟨acc, .trySpawn h worker x (bid + 2) (bid + 1)⟩ := by
          rw [hpref_eq, ← hplen]; simp [lowerStmts]
        simp only [checkBlock, hcur, hchkAcc] at hchk
        simp only [runBlock, hcur, hrunAcc] at hrun
        cases hw : workers[worker]? with
        | none =>
          have hsig_none : (workers.map workerSig)[worker]? = none := by simp [hw]
          simp [hsig_none] at hchk
        | some code =>
          have hsig_some : (workers.map workerSig)[worker]? = some (workerSig code) := by
            simp [hw]
          have hwfn_some : (workers.map lowerWorker)[worker]? = some (lowerWorker code) := by
            simp [hw]
          simp only [hsig_some] at hchk
          simp only [hwfn_some] at hrun
          cases hcx : cst.env x <;> simp [hcx] at hchk
          cases hrx : rst.env x with
          | buffer gen val =>
            simp only [hrx] at hrun
            obtain ⟨hch, hchkOk, _⟩ := hchk
            split at hrun
            · rename_i hrh
              cases hrunOk : runBlock (workers.map lowerWorker) blocks fuel' (bid + 2)
                  ⟨bindRun (bindRun rst.env x .spent) h (.handle rst.nextChild worker gen val),
                    rst.nextGeneration, rst.nextChild + 1⟩ with
              | none => simp [hrunOk] at hrun
              | some es2 =>
                simp only [hrunOk] at hrun
                cases hrun
                have hstx : st.env x = .buffer gen val := by
                  have hm := hmatch.runEnv x
                  rw [hrx] at hm
                  cases hs : st.env x <;> simp [hs, SlotMatch] at hm
                  rw [hm.1, hm.2]
                have hsth : st.env h = .unbound := by
                  have hc := hmatch.checkEnv h
                  rw [hch] at hc
                  cases hs : st.env h <;> simp [hs, toCheckSlot] at hc
                  rfl
                let st1 : State :=
                  ⟨h :: st.names,
                    bind (bind st.env x .spent) h (.handle st.nextChild code gen val),
                    st.nextGeneration, st.nextChild + 1⟩
                let cst1 : CheckState :=
                  ⟨h :: cst.names,
                    bindCheck (bindCheck cst.env x .spent) h (.handle (workerSig code))⟩
                let rst1 : RunState :=
                  ⟨bindRun (bindRun rst.env x .spent) h (.handle rst.nextChild worker gen val),
                    rst.nextGeneration, rst.nextChild + 1⟩
                let retBuf := workerReturnsBuffer workers worker
                let live1 := (h, .handle retBuf) :: live.filter (fun p => p.1 != x && p.1 != h)
                have hmatch1 : StatesMatch workers st1 cst1 rst1 := {
                  namesEq := congrArg (h :: ·) hmatch.namesEq
                  genEq := hmatch.genEq
                  childEq := congrArg (· + 1) hmatch.childEq
                  checkEnv := fun y => by
                    by_cases eh : y = h
                    · subst eh; simp [st1, cst1, bindCheck, SourceTaskTrace.bind, toCheckSlot]
                    · by_cases ex : y = x
                      · subst ex; simp [st1, cst1, bindCheck, SourceTaskTrace.bind, eh, toCheckSlot]
                      · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, eh, ex, hmatch.checkEnv y]
                  runEnv := fun y => by
                    by_cases eh : y = h
                    · subst eh; simp [st1, rst1, bindRun, SourceTaskTrace.bind, SlotMatch, hmatch.childEq, hw]
                    · by_cases ex : y = x
                      · subst ex; simp [st1, rst1, bindRun, SourceTaskTrace.bind, eh, SlotMatch]
                      · simp [st1, rst1, bindRun, SourceTaskTrace.bind, eh, ex, hmatch.runEnv y]
                }
                have hblocks1 : ∃ pref', blocks =
                    pref' ++ lowerStmts workers fresh result (bid + 2) [] live1 rest ∧
                    pref'.length = bid + 2 := by
                  refine ⟨pref ++ [⟨acc, .trySpawn h worker x (bid + 2) (bid + 1)⟩,
                      recoveryBlock live fresh], ?_, ?_⟩
                  · rw [hpref_eq]; simp [lowerStmts, live1, retBuf, List.append_assoc]
                  · simp [hplen]
                obtain ⟨stEnd, esRest, retVal, hrest, hsettled, hres, hes2⟩ :=
                  ih (bid + 2) [] live1 fuel' st1 cst1 rst1 st1 cst1 rst1 [] es2
                    hblocks1 rfl rfl hmatch1 hchkOk hrunOk
                refine ⟨stEnd, [.spawned st.nextChild worker] ++ esRest, retVal, ?_,
                  hsettled, hres, ?_⟩
                · simp [lowerBody, lowerStmt, hw, hstx, hsth, st1, hrest]
                · simp [hes2, hmatch.childEq, List.append_assoc]
            · cases hrun
          | _ => simp [hrx] at hrun
    | join y h =>
      let retBuf := match live.find? (fun p => p.1 == h) with
        | some (_, .handle true) => true
        | _ => false
      let live1 := if retBuf then
          (y, .buffer) :: live.filter (fun p => p.1 != h && p.1 != y)
        else live.filter (fun p => p.1 != h && p.1 != y)
      simp only [lowerStmts] at hblocks
      -- Extract the check/run success of `.joinChild y h` from `acc ++ [.joinChild y h]`
      -- by inspecting the current block's instructions via `hblocks`? Even simpler:
      -- `checkEntryInstrs cst0 (acc ++ [.joinChild y h])` must be `some _` because
      -- `checkBlock` succeeds on `bid` and `lowerStmts` preserves `acc ++ [.joinChild y h]`
      -- as a prefix of block `bid`'s instructions!
      have hhead : ∃ more term, blocks[bid]? = some ⟨acc ++ [.joinChild y h] ++ more, term⟩ := by
        obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
        obtain ⟨more, term, tail, heq⟩ :=
          lowerStmts_head workers fresh result bid rest (acc ++ [.joinChild y h]) live1
        refine ⟨more, term, ?_⟩
        rw [hpref_eq]
        change (pref ++ lowerStmts workers fresh result bid (acc ++ [.joinChild y h]) live1 rest)[bid]? = _
        rw [heq, ← hplen]; simp
      obtain ⟨more, term, hget⟩ := hhead
      cases fuel with
      | zero => simp [checkBlock] at hchk
      | succ fuel' =>
        have hchk_step : checkEntryInstr cst (.joinChild y h) ≠ none := by
          intro hnone
          simp only [checkBlock, hget] at hchk
          rw [checkEntryInstrs_append, checkEntryInstrs_append, hchkAcc] at hchk
          simp [checkEntryInstrs, hnone] at hchk
        have hrun_step : runEntryInstr (workers.map lowerWorker) rst (.joinChild y h) ≠ none := by
          intro hnone
          simp only [runBlock, hget] at hrun
          rw [runEntryInstrs_append, runEntryInstrs_append, hrunAcc] at hrun
          simp [runEntryInstrs, hnone] at hrun
        cases hch : cst.env h <;> simp [checkEntryInstr, hch] at hchk_step
        cases hrh : rst.env h <;> simp [runEntryInstr, hrh] at hrun_step
        rename_i sig child idx gen val
        have hsth_match := hmatch.runEnv h
        rw [hrh] at hsth_match
        cases hsth : st.env h with
        | handle c' code g' v' =>
          simp only [hsth, SlotMatch] at hsth_match
          obtain ⟨rfl, hidx, rfl, rfl⟩ := hsth_match
          have hsig_eq : sig = workerSig code := by
            have hc := hmatch.checkEnv h
            rw [hch, hsth] at hc
            cases hc; rfl
          subst hsig_eq
          have hcy : cst.env y = .unbound := by
            cases hcy' : cst.env y <;> simp [hcy'] at hchk_step ⊢
          have hry : rst.env y = .unbound := by
            cases hry' : rst.env y <;> simp [hry'] at hrun_step ⊢
          have hsty : st.env y = .unbound := by
            have hc := hmatch.checkEnv y
            rw [hcy] at hc
            cases hs : st.env y <;> simp [hs, toCheckSlot] at hc
            rfl
          let st1 : State :=
            ⟨y :: st.names, bind (bind st.env h .spent) y (workerResult code g' v'),
              st.nextGeneration, st.nextChild⟩
          let cst1 : CheckState :=
            ⟨y :: cst.names,
              bindCheck (bindCheck cst.env h .spent) y (workerResultSlot (workerSig code))⟩
          let rst1 : RunState :=
            ⟨bindRun (bindRun rst.env h .spent) y (workerRunOutcome code g' v'),
              rst.nextGeneration, rst.nextChild⟩
          have hchk1 : checkEntryInstrs cst0 (acc ++ [.joinChild y h]) = some cst1 := by
            rw [checkEntryInstrs_append, hchkAcc]
            simp [checkEntryInstrs, checkEntryInstr, hch, hcy, cst1]
          have hrun1 : runEntryInstrs (workers.map lowerWorker) rst0 (acc ++ [.joinChild y h]) =
              some (rst1, es0 ++ (workerEvents code c' g' v' ++ [.joined c'])) := by
            rw [runEntryInstrs_append, hrunAcc]
            simp [runEntryInstrs, runEntryInstr, hrh, hry, hidx, runWorker_lowerWorker, rst1]
          have hmatch1 : StatesMatch workers st1 cst1 rst1 := {
            namesEq := congrArg (y :: ·) hmatch.namesEq
            genEq := hmatch.genEq
            childEq := hmatch.childEq
            checkEnv := fun z => by
              by_cases ey : z = y
              · subst ey; simp [st1, cst1, bindCheck, SourceTaskTrace.bind, workerResult_toCheckSlot]
              · by_cases eh : z = h
                · subst eh; simp [st1, cst1, bindCheck, SourceTaskTrace.bind, ey, toCheckSlot]
                · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, ey, eh, hmatch.checkEnv z]
            runEnv := fun z => by
              by_cases ey : z = y
              · subst ey; simp [st1, rst1, bindRun, SourceTaskTrace.bind, workerResult_slotMatch]
              · by_cases eh : z = h
                · subst eh; simp [st1, rst1, bindRun, SourceTaskTrace.bind, ey, SlotMatch]
                · simp [st1, rst1, bindRun, SourceTaskTrace.bind, ey, eh, hmatch.runEnv z]
          }
          obtain ⟨stEnd, esRest, retVal, hrest, hsettled, hres, hfull⟩ :=
            ih bid (acc ++ [.joinChild y h]) live1 (fuel' + 1) st0 cst0 rst0
              st1 cst1 rst1 (es0 ++ (workerEvents code c' g' v' ++ [.joined c']))
              fullTrace hblocks hchk1 hrun1 hmatch1 hchk hrun
          refine ⟨stEnd, (workerEvents code c' g' v' ++ [.joined c']) ++ esRest, retVal,
            ?_, hsettled, hres, ?_⟩
          · simp [lowerBody, lowerStmt, hsth, hsty, st1, hrest]
          · simpa [List.append_assoc] using hfull
        | _ => simp [hsth, SlotMatch] at hsth_match
    | read y x =>
      simp only [lowerStmts] at hblocks
      have hhead : ∃ more term, blocks[bid]? = some ⟨acc ++ [.readBuffer y x] ++ more, term⟩ := by
        obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
        obtain ⟨more, term, tail, heq⟩ :=
          lowerStmts_head workers fresh result bid rest (acc ++ [.readBuffer y x]) live
        refine ⟨more, term, ?_⟩
        rw [hpref_eq, heq, ← hplen]; simp
      obtain ⟨more, term, hget⟩ := hhead
      cases fuel with
      | zero => simp [checkBlock] at hchk
      | succ fuel' =>
        have hchk_step : checkEntryInstr cst (.readBuffer y x) ≠ none := by
          intro hnone
          simp only [checkBlock, hget] at hchk
          rw [checkEntryInstrs_append, checkEntryInstrs_append, hchkAcc] at hchk
          simp [checkEntryInstrs, hnone] at hchk
        have hrun_step : runEntryInstr (workers.map lowerWorker) rst (.readBuffer y x) ≠ none := by
          intro hnone
          simp only [runBlock, hget] at hrun
          rw [runEntryInstrs_append, runEntryInstrs_append, hrunAcc] at hrun
          simp [runEntryInstrs, hnone] at hrun
        cases hcx : cst.env x <;> simp [checkEntryInstr, hcx] at hchk_step
        cases hrx : rst.env x <;> simp [runEntryInstr, hrx] at hrun_step
        rename_i gen val
        have hstx : st.env x = .buffer gen val := by
          have hm := hmatch.runEnv x
          rw [hrx] at hm
          cases hs : st.env x <;> simp [hs, SlotMatch] at hm
          rw [hm.1, hm.2]
        have hcy : cst.env y = .unbound := by
          cases hcy' : cst.env y <;> simp [hcy'] at hchk_step ⊢
        have hry : rst.env y = .unbound := by
          cases hry' : rst.env y <;> simp [hry'] at hrun_step ⊢
        have hsty : st.env y = .unbound := by
          have hc := hmatch.checkEnv y
          rw [hcy] at hc
          cases hs : st.env y <;> simp [hs, toCheckSlot] at hc
          rfl
        let st1 : State :=
          ⟨y :: st.names, bind st.env y (.int val), st.nextGeneration, st.nextChild⟩
        let cst1 : CheckState := ⟨y :: cst.names, bindCheck cst.env y .int⟩
        let rst1 : RunState :=
          ⟨bindRun rst.env y (.int val), rst.nextGeneration, rst.nextChild⟩
        have hchk1 : checkEntryInstrs cst0 (acc ++ [.readBuffer y x]) = some cst1 := by
          rw [checkEntryInstrs_append, hchkAcc]
          simp [checkEntryInstrs, checkEntryInstr, hcx, hcy, cst1]
        have hrun1 : runEntryInstrs (workers.map lowerWorker) rst0 (acc ++ [.readBuffer y x]) =
            some (rst1, es0 ++ [.read 0 gen val]) := by
          rw [runEntryInstrs_append, hrunAcc]
          simp [runEntryInstrs, runEntryInstr, hrx, hry, rst1]
        have hmatch1 : StatesMatch workers st1 cst1 rst1 := {
          namesEq := congrArg (y :: ·) hmatch.namesEq
          genEq := hmatch.genEq
          childEq := hmatch.childEq
          checkEnv := fun z => by
            by_cases ey : z = y
            · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, ey, toCheckSlot]
            · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, ey, hmatch.checkEnv z]
          runEnv := fun z => by
            by_cases ey : z = y
            · simp [st1, rst1, bindRun, SourceTaskTrace.bind, ey, SlotMatch]
            · simp [st1, rst1, bindRun, SourceTaskTrace.bind, ey, hmatch.runEnv z]
        }
        obtain ⟨stEnd, esRest, retVal, hrest, hsettled, hres, hfull⟩ :=
          ih bid (acc ++ [.readBuffer y x]) live (fuel' + 1) st0 cst0 rst0
            st1 cst1 rst1 (es0 ++ [.read 0 gen val]) fullTrace hblocks hchk1 hrun1 hmatch1
            hchk hrun
        refine ⟨stEnd, [.read 0 gen val] ++ esRest, retVal, ?_, hsettled, hres, ?_⟩
        · simp [lowerBody, lowerStmt, hstx, hsty, st1, hrest]
        · simpa [List.append_assoc] using hfull
    | drop x =>
      let live1 := live.filter (fun p => p.1 != x)
      simp only [lowerStmts] at hblocks
      have hhead : ∃ more term, blocks[bid]? = some ⟨acc ++ [.dropBuffer x] ++ more, term⟩ := by
        obtain ⟨pref, hpref_eq, hplen⟩ := hblocks
        obtain ⟨more, term, tail, heq⟩ :=
          lowerStmts_head workers fresh result bid rest (acc ++ [.dropBuffer x]) live1
        refine ⟨more, term, ?_⟩
        rw [hpref_eq]
        change (pref ++ lowerStmts workers fresh result bid (acc ++ [.dropBuffer x]) live1 rest)[bid]? = _
        rw [heq, ← hplen]; simp
      obtain ⟨more, term, hget⟩ := hhead
      cases fuel with
      | zero => simp [checkBlock] at hchk
      | succ fuel' =>
        have hchk_step : checkEntryInstr cst (.dropBuffer x) ≠ none := by
          intro hnone
          simp only [checkBlock, hget] at hchk
          rw [checkEntryInstrs_append, checkEntryInstrs_append, hchkAcc] at hchk
          simp [checkEntryInstrs, hnone] at hchk
        have hrun_step : runEntryInstr (workers.map lowerWorker) rst (.dropBuffer x) ≠ none := by
          intro hnone
          simp only [runBlock, hget] at hrun
          rw [runEntryInstrs_append, runEntryInstrs_append, hrunAcc] at hrun
          simp [runEntryInstrs, hnone] at hrun
        cases hcx : cst.env x <;> simp [checkEntryInstr, hcx] at hchk_step
        cases hrx : rst.env x <;> simp [runEntryInstr, hrx] at hrun_step
        rename_i gen val
        have hstx : st.env x = .buffer gen val := by
          have hm := hmatch.runEnv x
          rw [hrx] at hm
          cases hs : st.env x <;> simp [hs, SlotMatch] at hm
          rw [hm.1, hm.2]
        let st1 : State :=
          ⟨st.names, bind st.env x .spent, st.nextGeneration, st.nextChild⟩
        let cst1 : CheckState := ⟨cst.names, bindCheck cst.env x .spent⟩
        let rst1 : RunState :=
          ⟨bindRun rst.env x .spent, rst.nextGeneration, rst.nextChild⟩
        have hchk1 : checkEntryInstrs cst0 (acc ++ [.dropBuffer x]) = some cst1 := by
          rw [checkEntryInstrs_append, hchkAcc]
          simp [checkEntryInstrs, checkEntryInstr, hcx, cst1]
        have hrun1 : runEntryInstrs (workers.map lowerWorker) rst0 (acc ++ [.dropBuffer x]) =
            some (rst1, es0 ++ [.dropped 0 gen]) := by
          rw [runEntryInstrs_append, hrunAcc]
          simp [runEntryInstrs, runEntryInstr, hrx, rst1]
        have hmatch1 : StatesMatch workers st1 cst1 rst1 := {
          namesEq := hmatch.namesEq
          genEq := hmatch.genEq
          childEq := hmatch.childEq
          checkEnv := fun z => by
            by_cases ex : z = x
            · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, ex, toCheckSlot]
            · simp [st1, cst1, bindCheck, SourceTaskTrace.bind, ex, hmatch.checkEnv z]
          runEnv := fun z => by
            by_cases ex : z = x
            · simp [st1, rst1, bindRun, SourceTaskTrace.bind, ex, SlotMatch]
            · simp [st1, rst1, bindRun, SourceTaskTrace.bind, ex, hmatch.runEnv z]
        }
        obtain ⟨stEnd, esRest, retVal, hrest, hsettled, hres, hfull⟩ :=
          ih bid (acc ++ [.dropBuffer x]) live1 (fuel' + 1) st0 cst0 rst0
            st1 cst1 rst1 (es0 ++ [.dropped 0 gen]) fullTrace hblocks hchk1 hrun1 hmatch1
            hchk hrun
        refine ⟨stEnd, [.dropped 0 gen] ++ esRest, retVal, ?_, hsettled, hres, ?_⟩
        · simp [lowerBody, lowerStmt, hstx, st1, hrest]
        · simpa [List.append_assoc] using hfull

/-! ## Main refinement theorem and corollaries -/

/-- **Main theorem (`TASK-TRACE-MODULE-MODEL`)**: the direct source-to-trace
lowering `QCore.SourceTaskTrace.lower` agrees with lowering to a `TaskModule`
CFG, checking all reachable success and failure arms via `moduleAccepted`, and
running the all-success path via `runModule`. -/
theorem lower_iff_module (p : Program) (t : List Event) :
    lower p = some t ↔
      ∃ m, lowerToModule p = some m ∧ moduleAccepted m ∧ runModule m = some t := by
  constructor
  · intro hlower
    unfold lower at hlower
    cases hbody : lowerBody p.workers initial p.body with
    | none => simp [hbody] at hlower
    | some q =>
      rcases q with ⟨stEnd, esBody⟩
      simp only [hbody] at hlower
      split at hlower
      · rename_i hsettled
        cases hres : resultValue stEnd p.result with
        | none => simp [hres] at hlower
        | some retVal =>
          simp only [hres] at hlower
          cases hlower
          refine ⟨lowerModule p, rfl, ?_, ?_⟩
          · have hbound : ∀ s ∈ p.body, stmtMaxSlot s < maxSlot p.body p.result + 1 :=
              fun s hs => Nat.lt_succ_of_le (maxSlot_stmt hs)
            have ⟨hchk, _⟩ := lowerStmts_forward p.body 0 [] []
              (lowerModule p).blocks.length initialCheckState initialRunState
              initial initialCheckState initialRunState [] stEnd esBody retVal
              hbound ⟨[], rfl, rfl⟩ (Nat.le_refl _) rfl rfl
              (initial_statesMatch p.workers) (initial_liveInv _) hbody hsettled hres
            simpa [moduleAccepted, checkModule, lowerModule, checkWorkers_map_lowerWorker] using hchk
          · have hbound : ∀ s ∈ p.body, stmtMaxSlot s < maxSlot p.body p.result + 1 :=
              fun s hs => Nat.lt_succ_of_le (maxSlot_stmt hs)
            have ⟨_, hrun⟩ := lowerStmts_forward p.body 0 [] []
              (lowerModule p).blocks.length initialCheckState initialRunState
              initial initialCheckState initialRunState [] stEnd esBody retVal
              hbound ⟨[], rfl, rfl⟩ (Nat.le_refl _) rfl rfl
              (initial_statesMatch p.workers) (initial_liveInv _) hbody hsettled hres
            simpa [runModule, lowerModule] using hrun
      · cases hlower
  · rintro ⟨m, hm, hacc, hrun⟩
    simp only [lowerToModule, Option.some.injEq] at hm
    subst hm
    simp only [moduleAccepted, checkModule, lowerModule, checkWorkers_map_lowerWorker] at hacc
    simp only [runModule, lowerModule] at hrun
    obtain ⟨stEnd, esBody, retVal, hbody, hsettled, hres, hfull⟩ :=
      lowerStmts_backward p.body 0 [] []
        (lowerStmts p.workers (maxSlot p.body p.result + 1) p.result 0 [] [] p.body).length
        initial initialCheckState initialRunState
        initial initialCheckState initialRunState [] t
        ⟨[], rfl, rfl⟩ rfl rfl (initial_statesMatch p.workers) hacc hrun
    simp [lower, hbody, hsettled, hres, hfull]

/-- Every accepted lowered module's all-success run satisfies the F02 order check. -/
theorem lowered_module_run_is_ordered {p : Program} {m : TaskModule} {t : List Event}
    (hm : lowerToModule p = some m) (hacc : moduleAccepted m) (hrun : runModule m = some t) :
    checkOrder t = 0 :=
  accepted_program_trace_is_ordered ((lower_iff_module p t).mpr ⟨m, hm, hacc, hrun⟩)

/-- With single reads, every accepted lowered module's all-success run is
admitted by the whole F02 reference check. -/
theorem lowered_module_run_is_declared {p : Program} {m : TaskModule} {t : List Event}
    (hm : lowerToModule p = some m) (hacc : moduleAccepted m) (hrun : runModule m = some t)
    (single : readsOnce t = true) : declare t = 0 :=
  accepted_program_trace_is_declared ((lower_iff_module p t).mpr ⟨m, hm, hacc, hrun⟩) single

/-- With single reads, every accepted lowered module's all-success run relates
to itself under F02. -/
theorem lowered_module_run_relates_to_itself {p : Program} {m : TaskModule} {t : List Event}
    (hm : lowerToModule p = some m) (hacc : moduleAccepted m) (hrun : runModule m = some t)
    (single : readsOnce t = true) : relate t t = 0 :=
  accepted_program_trace_relates_to_itself ((lower_iff_module p t).mpr ⟨m, hm, hacc, hrun⟩) single

/-! ## Non-vacuity and CFG-level checks -/

theorem ct01_module_accepted_and_runs :
    moduleAccepted (lowerModule ct01Program) ∧
      runModule (lowerModule ct01Program) = some roundTrip := by
  exact ⟨by decide, by decide⟩

theorem concurrent_module_accepted_and_runs :
    moduleAccepted (lowerModule concurrentProgram) ∧
      runModule (lowerModule concurrentProgram) = some concurrent := by
  exact ⟨by decide, by decide⟩

/-- A module whose failure arm leaks a live buffer is refused by `checkModule`
even though its all-success path would succeed. -/
def leakyFailureArmModule : TaskModule :=
  {
    workers := []
    entry := 0
    blocks := [
      ⟨[], .tryAlloc 0 5 2 1⟩,
      ⟨[], .ret (.lit 0)⟩,
      ⟨[], .tryAlloc 1 6 4 3⟩,
      ⟨[], .ret (.lit 0)⟩, -- leaks slot 0 on second alloc failure
      ⟨[.dropBuffer 1, .dropBuffer 0], .ret (.lit 0)⟩
    ]
  }

theorem leaky_failure_arm_is_refused :
    checkModule leakyFailureArmModule = false ∧
      runModule leakyFailureArmModule =
        some [.allocated 0 1 5, .allocated 0 2 6, .dropped 0 2, .dropped 0 1,
          .completed 0 (.i32 0)] := by
  decide

/-- A cyclic CFG is refused fail-closed by `checkModule` and `runModule`. -/
def cyclicModule : TaskModule :=
  {
    workers := []
    entry := 0
    blocks := [⟨[], .goto 0⟩]
  }

theorem cyclic_module_is_refused :
    checkModule cyclicModule = false ∧ runModule cyclicModule = none := by
  decide

end QCore.TaskTraceModuleModel
