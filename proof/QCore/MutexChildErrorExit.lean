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

/-!
# Child typed-error exit at the fork/join boundary (`MUTEX-SHARE-CROSS-EMISSION-CHILD-ERROR-EXIT`)

Card `MUTEX-SHARE-CROSS-EMISSION` (wave 36) admitted non-nested fork/join mutex
traces and refused any child segment carrying `MutexInvariantEvent::ErrorExit`,
because the model gave a child's error exit status no meaning at the join point.

This module formalizes the discharge:
* A child `errorExit` requires the named guard to be live, held by that child,
  and in the `closed` invariant phase; it releases the guard and records the
  child's exit status.
* `errorExit` with an open invariant or on an already-released (dead) guard is
  refused fail-closed (`none`).
* `join` requires the child to hold **no** live guards (fail-closed if any lock
  is still held after `errorExit`), preserves the mutex/guard invariant, and
  records `(parent, child, exit)` in `joinedErrorExits`.
* Fork/join classification (`classify`) admits a child segment containing
  `errorExit` while keeping nested `spawn`, mismatched `join`, and interleaved
  parent events refused (`outside`).
* Emission (`emit`) renders `errorExit` as `mtxUnlock` followed immediately by
  its log line, propagates the child's exit status at `thrdJoin`, and agrees
  with the reference observation (`run`).
-/

namespace QCore.MutexChildErrorExit

/-- Invariant phase of a live guard. -/
inductive InvPhase where
  | closed
  | openInv
deriving DecidableEq, Repr

/-- Live guard state: which mutex it locks, which task holds it, and its phase. -/
structure GuardInfo where
  mutex : Nat
  holder : Nat
  phase : InvPhase
deriving DecidableEq, Repr

/-- Events of the fork/join mutex model with child typed-error exit. -/
inductive Event where
  | spawn (parent child : Nat)
  | join (parent child : Nat)
  | lock (task mutex guard : Nat)
  | openInv (task guard : Nat)
  | access (task guard : Nat)
  | closeInv (task guard : Nat)
  | unlock (task mutex guard : Nat)
  | errorExit (task mutex guard exitCode : Nat)
  | quiet (task : Nat)
  | foreign
deriving DecidableEq, Repr

/-- Checker state tracking active tasks, live guards, per-task recorded error
exit statuses, and join-observed child error exits `(parent, child, exit)`. -/
structure CheckState where
  active : List Nat
  guards : List (Nat × GuardInfo)
  taskErrorExits : List (Nat × Nat)
  joinedErrorExits : List (Nat × Nat × Nat)
deriving DecidableEq, Repr

def initState : CheckState :=
  { active := [0], guards := [], taskErrorExits := [], joinedErrorExits := [] }

def lookupGuard (guards : List (Nat × GuardInfo)) (g : Nat) : Option GuardInfo :=
  (guards.find? (fun entry => entry.1 == g)).map Prod.snd

def removeGuard (guards : List (Nat × GuardInfo)) (g : Nat) : List (Nat × GuardInfo) :=
  guards.filter (fun entry => entry.1 != g)

def setGuardPhase (guards : List (Nat × GuardInfo)) (g : Nat) (p : InvPhase) :
    List (Nat × GuardInfo) :=
  guards.map (fun entry =>
    if entry.1 == g then (entry.1, { entry.2 with phase := p }) else entry)

def taskHoldsAnyGuard (guards : List (Nat × GuardInfo)) (task : Nat) : Bool :=
  guards.any (fun entry => entry.2.holder == task)

def mutexIsHeld (guards : List (Nat × GuardInfo)) (m : Nat) : Bool :=
  guards.any (fun entry => entry.2.mutex == m)

def lookupExit (exits : List (Nat × Nat)) (task : Nat) : Option Nat :=
  (exits.find? (fun entry => entry.1 == task)).map Prod.snd

def recordExit (exits : List (Nat × Nat)) (task exitCode : Nat) : List (Nat × Nat) :=
  (task, exitCode) :: exits.filter (fun entry => entry.1 != task)

/-- Single-step fail-closed checker transition. -/
def step (st : CheckState) : Event → Option CheckState
  | .spawn parent child =>
    if st.active.contains parent && !st.active.contains child then
      some { st with active := child :: st.active }
    else
      none
  | .lock task mutex guard =>
    if st.active.contains task && !mutexIsHeld st.guards mutex &&
        (lookupGuard st.guards guard).isNone then
      some { st with guards := (guard, { mutex := mutex, holder := task, phase := .closed }) :: st.guards }
    else
      none
  | .openInv task guard =>
    match lookupGuard st.guards guard with
    | some info =>
      if info.holder == task && info.phase == .closed then
        some { st with guards := setGuardPhase st.guards guard .openInv }
      else
        none
    | none => none
  | .access task guard =>
    match lookupGuard st.guards guard with
    | some info =>
      if info.holder == task then some st else none
    | none => none
  | .closeInv task guard =>
    match lookupGuard st.guards guard with
    | some info =>
      if info.holder == task && info.phase == .openInv then
        some { st with guards := setGuardPhase st.guards guard .closed }
      else
        none
    | none => none
  | .unlock task mutex guard =>
    match lookupGuard st.guards guard with
    | some info =>
      if info.holder == task && info.mutex == mutex && info.phase == .closed then
        some { st with guards := removeGuard st.guards guard }
      else
        none
    | none => none
  | .errorExit task mutex guard exitCode =>
    match lookupGuard st.guards guard with
    | some info =>
      if info.holder == task && info.mutex == mutex && info.phase == .closed then
        some { st with
          guards := removeGuard st.guards guard
          taskErrorExits := recordExit st.taskErrorExits task exitCode }
      else
        none
    | none => none
  | .join parent child =>
    if st.active.contains parent && st.active.contains child &&
        !taskHoldsAnyGuard st.guards child && !taskHoldsAnyGuard st.guards parent then
      let newJoined :=
        match lookupExit st.taskErrorExits child with
        | some exitCode => (parent, child, exitCode) :: st.joinedErrorExits
        | none => st.joinedErrorExits
      some { st with
        active := st.active.filter (fun t => t != child)
        joinedErrorExits := newJoined }
    else
      none
  | .quiet task =>
    if st.active.contains task then some st else none
  | .foreign => none

/-- Run the checker over a whole trace. -/
def checkTrace (st : CheckState) : List Event → Option CheckState
  | [] => if st.guards.isEmpty then some st else none
  | e :: rest =>
    match step st e with
    | none => none
    | some st' => checkTrace st' rest

/-! ## Core checker theorems -/

/-- A valid `errorExit` on a closed guard releases the guard and records the
task's exit status. -/
theorem errorExit_releases_guard_and_records_status
    (st : CheckState) (task mutex guard exitCode : Nat)
    (h : lookupGuard st.guards guard = some { mutex := mutex, holder := task, phase := .closed }) :
    step st (.errorExit task mutex guard exitCode) =
      some { st with
        guards := removeGuard st.guards guard
        taskErrorExits := recordExit st.taskErrorExits task exitCode } := by
  simp [step, h]

/-- Fail-closed: `errorExit` while the guard's invariant is open is refused. -/
theorem errorExit_open_invariant_refused
    (st : CheckState) (task mutex guard exitCode : Nat)
    (h : lookupGuard st.guards guard = some { mutex := mutex, holder := task, phase := .openInv }) :
    step st (.errorExit task mutex guard exitCode) = none := by
  simp [step, h]

/-- Fail-closed: `errorExit` on a dead (already released) guard is refused. -/
theorem errorExit_dead_guard_refused
    (st : CheckState) (task mutex guard exitCode : Nat)
    (h : lookupGuard st.guards guard = none) :
    step st (.errorExit task mutex guard exitCode) = none := by
  simp [step, h]

/-- Fail-closed: `join` while the child still holds any lock is refused. -/
theorem join_while_child_holds_lock_refused
    (st : CheckState) (parent child : Nat)
    (h : taskHoldsAnyGuard st.guards child = true) :
    step st (.join parent child) = none := by
  simp [step, h]

/-- When a child holds no locks and has recorded an error exit, `join` succeeds,
preserves `guards` unchanged, and records `(parent, child, exitCode)` at the
join point. -/
theorem join_records_child_error_exit_when_quiescent
    (st : CheckState) (parent child exitCode : Nat)
    (hp : parent ∈ st.active)
    (hc : child ∈ st.active)
    (hchild : taskHoldsAnyGuard st.guards child = false)
    (hparent : taskHoldsAnyGuard st.guards parent = false)
    (hexit : lookupExit st.taskErrorExits child = some exitCode) :
    step st (.join parent child) =
      some { st with
        active := st.active.filter (fun t => t != child)
        joinedErrorExits := (parent, child, exitCode) :: st.joinedErrorExits } := by
  simp [step, hp, hc, hchild, hparent, hexit]

/-! ## Classification and emission with child `errorExit` -/

def eventTask : Event → Option Nat
  | .lock task _ _ => some task
  | .openInv task _ => some task
  | .access task _ => some task
  | .closeInv task _ => some task
  | .unlock task _ _ => some task
  | .errorExit task _ _ _ => some task
  | .quiet task => some task
  | .spawn _ _ => none
  | .join _ _ => none
  | .foreign => none

structure Segment where
  parent : Nat
  child : Nat
  spawn : Nat
  join : Nat
  childExit : Option Nat
deriving DecidableEq, Repr

inductive Shape where
  | singleTask
  | forkJoin (children : List Segment)
  | outside (event : Nat)
deriving DecidableEq, Repr

def isTaskStructure : Event → Bool
  | .spawn _ _ => true
  | .join _ _ => true
  | .foreign => true
  | _ => false

def isSingleTask (events : List Event) : Bool :=
  events.all (fun e => !isTaskStructure e)

/-- Scan a child segment, admitting `errorExit` belonging to `child` and
recording its exit code, while still refusing nested `spawn`, mismatched `join`,
or any event belonging to another task. -/
def segmentEnd (events : List Event) (parent child cursor : Nat)
    (exitAcc : Option Nat) : Nat → Option (Nat × Option Nat)
  | 0 => none
  | fuel + 1 =>
    match events[cursor]? with
    | none => none
    | some event =>
      match event with
      | .join p c => if p = parent ∧ c = child then some (cursor, exitAcc) else none
      | .spawn _ _ => none
      | .errorExit t _ _ code =>
        if t = child then
          segmentEnd events parent child (cursor + 1) (some code) fuel
        else
          none
      | other =>
        if eventTask other = some child then
          segmentEnd events parent child (cursor + 1) exitAcc fuel
        else
          none

def classifyFrom (events : List Event) (root : Option Nat) (index : Nat) :
    Nat → List Segment → Shape
  | 0, acc => .forkJoin acc.reverse
  | fuel + 1, acc =>
    match events[index]? with
    | none => .forkJoin acc.reverse
    | some event =>
      match event with
      | .spawn parent child =>
        if root.isSome ∧ root ≠ some parent then .outside index
        else
          match segmentEnd events parent child (index + 1) none (events.length + 1) with
          | none => .outside index
          | some (stop, childExit) =>
            classifyFrom events (some parent) (stop + 1) fuel
              ({ parent := parent, child := child, spawn := index, join := stop,
                 childExit := childExit } :: acc)
      | .join _ _ => .outside index
      | .foreign => .outside index
      | other =>
        match eventTask other with
        | none => .outside index
        | some task =>
          if root.isSome ∧ root ≠ some task then .outside index
          else classifyFrom events (some (root.getD task)) (index + 1) fuel acc

def classify (events : List Event) : Shape :=
  if isSingleTask events then .singleTask
  else classifyFrom events none 0 (events.length + 1) []

inductive Stmt where
  | mtxLock (mutex : Nat)
  | mtxUnlock (mutex : Nat)
  | touch (task : Nat)
  | thrdCreate (child : Nat)
  | thrdJoin (child : Nat) (exitCode : Option Nat)
  | log (line : String)
deriving DecidableEq, Repr

def observe : Stmt → Option String
  | .log line => some line
  | _ => none

def stepStatements : Event → List Stmt
  | .lock _ mutex guard => [.mtxLock mutex, .log s!"lock {mutex} {guard}"]
  | .openInv _ guard => [.log s!"open {guard}"]
  | .access task guard => [.touch task, .log s!"access {task} {guard}"]
  | .closeInv _ guard => [.log s!"close {guard}"]
  | .unlock _ mutex guard => [.mtxUnlock mutex, .log s!"unlock {guard}"]
  | .errorExit _ mutex guard code => [.mtxUnlock mutex, .log s!"error-exit {guard} {code}"]
  | .quiet task => [.log s!"quiet {task}"]
  | .spawn _ _ => []
  | .join _ _ => []
  | .foreign => []

def segmentEvents (events : List Event) (segment : Segment) : List Event :=
  (events.drop (segment.spawn + 1)).take (segment.join - segment.spawn - 1)

structure Emission where
  main : List Stmt
  children : List (Nat × List Stmt)
deriving DecidableEq, Repr

def renderMain (events : List Event) (children : List Segment) (index : Nat) :
    Nat → List Stmt
  | 0 => []
  | fuel + 1 =>
    match children.find? (fun s => s.spawn == index) with
    | some segment =>
      let joinLine :=
        match segment.childExit with
        | some code => s!"join {segment.parent} {segment.child} exit {code}"
        | none => s!"join {segment.parent} {segment.child}"
      [.log s!"spawn {segment.parent} {segment.child}",
       .thrdCreate segment.child,
       .thrdJoin segment.child segment.childExit,
       .log joinLine] ++ renderMain events children (segment.join + 1) fuel
    | none =>
      match events[index]? with
      | none => []
      | some event => stepStatements event ++ renderMain events children (index + 1) fuel

def emit (events : List Event) : Option Emission :=
  match classify events with
  | .outside _ => none
  | .singleTask => some { main := events.flatMap stepStatements, children := [] }
  | .forkJoin children =>
    some
      { main := renderMain events children 0 (events.length + 1)
        children := children.map fun segment =>
          (segment.child, (segmentEvents events segment).flatMap stepStatements) }

def runStatements (emission : Emission) : List Stmt → List Stmt
  | [] => []
  | .thrdCreate child :: rest =>
    (match emission.children.find? (fun entry => entry.1 == child) with
      | some entry => entry.2
      | none => []) ++ runStatements emission rest
  | .thrdJoin _ _ :: rest => runStatements emission rest
  | stmt :: rest => stmt :: runStatements emission rest

def run (emission : Emission) : List String :=
  (runStatements emission emission.main).filterMap observe

/-- Every `errorExit` statement list releases its mutex immediately before
logging the error exit. -/
theorem an_error_exit_in_child_still_releases (task mutex guard code : Nat) :
    stepStatements (.errorExit task mutex guard code) =
      [.mtxUnlock mutex, .log s!"error-exit {guard} {code}"] :=
  rfl

/-- Concrete fork/join trace with a child `errorExit` (exit code 3). -/
def childErrorExitTrace : List Event :=
  [ .spawn 0 1
  , .lock 1 1 1
  , .openInv 1 1
  , .access 1 1
  , .closeInv 1 1
  , .errorExit 1 1 1 3
  , .join 0 1
  , .lock 0 1 2
  , .access 0 2
  , .unlock 0 1 2
  ]

/-- The child error-exit trace checks cleanly, leaves zero held guards, and
records `(0, 1, 3)` at the join point. -/
theorem child_error_exit_preserves_mutex_invariant :
    checkTrace initState childErrorExitTrace =
      some { active := [0], guards := [], taskErrorExits := [(1, 3)],
             joinedErrorExits := [(0, 1, 3)] } := by
  decide

/-- Negative control: child `errorExit` while still holding a second lock is
refused fail-closed. -/
def childErrorExitStillHoldingLockTrace : List Event :=
  [ .spawn 0 1
  , .lock 1 1 1
  , .lock 1 2 2
  , .errorExit 1 2 2 3
  , .join 0 1
  ]

theorem child_error_exit_while_holding_lock_is_refused :
    checkTrace initState childErrorExitStillHoldingLockTrace = none := by
  decide

/-- Negative control: child `errorExit` after double unlock is refused
fail-closed. -/
def childErrorExitAfterDoubleUnlockTrace : List Event :=
  [ .spawn 0 1
  , .lock 1 1 1
  , .access 1 1
  , .unlock 1 1 1
  , .unlock 1 1 1
  , .errorExit 1 1 1 3
  , .join 0 1
  ]

theorem child_error_exit_after_double_unlock_is_refused :
    checkTrace initState childErrorExitAfterDoubleUnlockTrace = none := by
  decide

/-- `classify` admits `childErrorExitTrace` as a fork/join trace with
`childExit = some 3`. -/
theorem child_error_exit_classifies_as_fork_join :
    classify childErrorExitTrace =
      .forkJoin [{ parent := 0, child := 1, spawn := 0, join := 6, childExit := some 3 }] := by
  decide

/-- Negative control: a nested `spawn` inside a child segment with `errorExit`
is still refused (`outside 0`). -/
def nestedSpawnWithErrorExitTrace : List Event :=
  [ .spawn 0 1
  , .spawn 1 2
  , .errorExit 1 1 1 3
  , .join 0 1
  ]

theorem nested_spawn_with_error_exit_refused :
    classify nestedSpawnWithErrorExitTrace = .outside 0 := by
  decide

/-- Running the emitted program for `childErrorExitTrace` reproduces the exact
reference observation, including `error-exit 1 3` and `join 0 1 exit 3`. -/
theorem emitted_child_error_exit_observes_reference :
    (emit childErrorExitTrace).map run =
      some [ "spawn 0 1"
           , "lock 1 1"
           , "open 1"
           , "access 1 1"
           , "close 1"
           , "error-exit 1 3"
           , "join 0 1 exit 3"
           , "lock 1 2"
           , "access 0 2"
           , "unlock 2" ] := by
  decide

end QCore.MutexChildErrorExit
