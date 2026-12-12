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

import QCore.TaskExecution
import QCore.TaskTraceJoinFailure

/-!
# CT15 proof leg — backend join failure: no quiescence, no environment reclamation

Case CT15 (`compiler/tests/fixtures/ct/CT15/case.qr`): "Backend join failure —
No quiescence, no environment reclamation."

`TaskEvent` and `TaskExecutionScript` in `qcore-core` model only returning
reference runs (where join succeeds); backend join failure has no returning
transition. Card `CTP-6` binds CT15 directly on route (b) without modifying
production code:

1. **Non-reclamation & non-quiescence state machine** (`EnvState`, `JoinStep`,
   `JoinOutcome`, `step`, `replay`):
   * `step_preserves_join_failure_invariant` and
     `replay_preserves_join_failure_invariant` prove for **all** reachable
     states and step lists that an aborted join failure never establishes
     quiescence, never reclaims the worker environment, and never publishes
     a result.
   * `step_after_abort_is_refused` proves no transition is admitted after
     join-failure abort.
   * `reclaim_without_quiescence_is_refused` and
     `publish_without_quiescence_is_refused` prove neither reclamation nor
     publication can occur without quiescence.
2. **CT15's lowered CFG step sequence** (`ct15Steps := [.spawn 1 0, .join 1, .ret 0]`):
   * `ct15_join_failure_digest`: Lean-kernel-proved digest pin
     (`9017819030837437776`) cross-checked against CT15's lowered `TaskModule`
     by `compiler/tests/ct15_proof_leg.rs` and `compiler/tests/proof_leg_digests.rs`.
   * On `.failed`, `[.spawn 1 0, .join 1]` aborts with `quiescent = false`,
     `envReclaimed = false`, `resultPublished = false`, and the post-join
     `.ret 0` (as well as any `.reclaimEnv` or `.publishResult`) is refused.
   * On `.succeeded` (control), `ct15Steps` reaches quiescence, reclaims the
     environment, and publishes the result.
3. **Emitted-C collect-order decision procedure** (`dischargesJoinCollectOrder`):
   * Models `qcore_task_collect`'s action ordering (`joinCall`, `abortOnJoinFail`,
     `readResult`, `freeEnv`) and proves non-vacuity against reordered or
     missing-abort mutants.

Bound by `compiler/tests/ct15_proof_leg.rs::ct15_artifact_is_the_lean_proved_join_failure_non_reclamation_shape`.
-/

namespace QCore.Ct15JoinFailure

def digestModulus : Nat := 18446744073709551616
def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003

inductive JoinStep where
  | spawn (child worker : Nat)
  | join (child : Nat)
  | ret (task : Nat)
  | reclaimEnv (child : Nat)
  | publishResult (task : Nat)
  deriving DecidableEq, BEq, Repr, Inhabited

inductive JoinOutcome where
  | succeeded
  | failed
  deriving DecidableEq, BEq, Repr, Inhabited

structure EnvState where
  envAllocated : Bool
  childSpawned : Bool
  quiescent : Bool
  envReclaimed : Bool
  resultPublished : Bool
  aborted : Bool
  deriving DecidableEq, BEq, Repr, Inhabited

def initialState : EnvState :=
  { envAllocated := false
  , childSpawned := false
  , quiescent := false
  , envReclaimed := false
  , resultPublished := false
  , aborted := false
  }

def encodeStep : JoinStep → Nat
  | .spawn child worker => 1 + 8 * (child + 64 * worker)
  | .join child => 2 + 8 * child
  | .ret task => 3 + 8 * task
  | .reclaimEnv child => 4 + 8 * child
  | .publishResult task => 5 + 8 * task

def mixSteps (steps : List JoinStep) : Nat :=
  steps.foldl (fun acc st => (acc * digestMul + encodeStep st + 1) % digestModulus) digestSeed

def ct15Steps : List JoinStep :=
  [.spawn 1 0, .join 1, .ret 0]

theorem ct15_join_failure_digest : mixSteps ct15Steps = 9017819030837437776 := by decide

/-! ## Transition relation and invariant -/

def step (outcome : JoinOutcome) (state : EnvState) (action : JoinStep) : Option EnvState :=
  if state.aborted then
    none
  else
    match action with
    | .spawn _ _ =>
        if !state.childSpawned then
          some { state with envAllocated := true, childSpawned := true }
        else
          none
    | .join _ =>
        if state.childSpawned && !state.quiescent then
          match outcome with
          | .succeeded =>
              some { state with quiescent := true, envReclaimed := true }
          | .failed =>
              some { state with
                quiescent := false
                envReclaimed := false
                resultPublished := false
                aborted := true }
        else
          none
    | .ret _ =>
        if !state.childSpawned || state.quiescent then
          some { state with resultPublished := true }
        else
          none
    | .reclaimEnv _ =>
        if state.envAllocated && state.quiescent && !state.envReclaimed then
          some { state with envReclaimed := true }
        else
          none
    | .publishResult _ =>
        if state.quiescent && !state.resultPublished then
          some { state with resultPublished := true }
        else
          none

def replay (outcome : JoinOutcome) (state : EnvState) : List JoinStep → Option EnvState
  | [] => some state
  | action :: rest =>
      match step outcome state action with
      | some next => replay outcome next rest
      | none => none

/-- Invariant: whenever a join failure has aborted execution, quiescence is not
established, the worker environment is not reclaimed, and no result is published. -/
def preservesJoinFailureInvariant (state : EnvState) : Bool :=
  (!state.aborted) || (!state.quiescent && !state.envReclaimed && !state.resultPublished)

theorem step_after_abort_is_refused {state : EnvState} (habort : state.aborted = true)
    (outcome : JoinOutcome) (action : JoinStep) :
    step outcome state action = none := by
  simp [step, habort]

theorem reclaim_without_quiescence_is_refused {state : EnvState}
    (hnoq : state.quiescent = false) (outcome : JoinOutcome) (child : Nat) :
    step outcome state (.reclaimEnv child) = none := by
  unfold step
  cases hab : state.aborted
  · simp [hnoq]
  · simp

theorem publish_without_quiescence_is_refused {state : EnvState}
    (hnoq : state.quiescent = false) (outcome : JoinOutcome) (task : Nat) :
    step outcome state (.publishResult task) = none := by
  unfold step
  cases hab : state.aborted
  · simp [hnoq]
  · simp

theorem join_failure_establishes_no_quiescence_and_reclaims_nothing
    {state next : EnvState} {child : Nat}
    (hstep : step .failed state (.join child) = some next) :
    next.aborted = true
      ∧ next.quiescent = false
      ∧ next.envReclaimed = false
      ∧ next.resultPublished = false := by
  unfold step at hstep
  by_cases hab : state.aborted = true
  · simp [hab] at hstep
  · simp only [hab] at hstep
    by_cases hcond : (state.childSpawned && !state.quiescent) = true
    · simp only [hcond, ↓reduceIte] at hstep
      cases hstep
      exact ⟨rfl, rfl, rfl, rfl⟩
    · simp [hcond] at hstep

theorem step_preserves_join_failure_invariant
    {outcome : JoinOutcome} {state next : EnvState} {action : JoinStep}
    (hstep : step outcome state action = some next) :
    preservesJoinFailureInvariant next = true := by
  unfold step at hstep
  by_cases hab : state.aborted = true
  · simp [hab] at hstep
  · simp only [hab] at hstep
    cases action with
    | spawn c w =>
        by_cases hcond : (!state.childSpawned) = true
        · simp only [hcond, ↓reduceIte] at hstep
          cases hstep; simp [preservesJoinFailureInvariant]
        · simp [hcond] at hstep
    | join c =>
        by_cases hcond : (state.childSpawned && !state.quiescent) = true
        · simp only [hcond, ↓reduceIte] at hstep
          cases outcome with
          | succeeded => cases hstep; simp [preservesJoinFailureInvariant]
          | failed => cases hstep; simp [preservesJoinFailureInvariant]
        · simp [hcond] at hstep
    | ret t =>
        by_cases hcond : (!state.childSpawned || state.quiescent) = true
        · simp only [hcond, ↓reduceIte] at hstep
          cases hstep; simp [preservesJoinFailureInvariant]
        · simp [hcond] at hstep
    | reclaimEnv c =>
        by_cases hcond : (state.envAllocated && state.quiescent && !state.envReclaimed) = true
        · simp only [hcond, ↓reduceIte] at hstep
          cases hstep; simp [preservesJoinFailureInvariant]
        · simp [hcond] at hstep
    | publishResult t =>
        by_cases hcond : (state.quiescent && !state.resultPublished) = true
        · simp only [hcond, ↓reduceIte] at hstep
          cases hstep; simp [preservesJoinFailureInvariant]
        · simp [hcond] at hstep

theorem replay_preserves_join_failure_invariant
    {outcome : JoinOutcome} {state final : EnvState} {steps : List JoinStep}
    (hinv : preservesJoinFailureInvariant state = true)
    (hrep : replay outcome state steps = some final) :
    preservesJoinFailureInvariant final = true := by
  induction steps generalizing state with
  | nil =>
      cases hrep
      exact hinv
  | cons action rest ih =>
      unfold replay at hrep
      cases hstep : step outcome state action with
      | none => rw [hstep] at hrep; contradiction
      | some next =>
          rw [hstep] at hrep
          exact ih (step_preserves_join_failure_invariant hstep) hrep

/-! ## CT15-specific execution and control theorems -/

def ct15FailedState : EnvState :=
  { envAllocated := true
  , childSpawned := true
  , quiescent := false
  , envReclaimed := false
  , resultPublished := false
  , aborted := true
  }

def ct15SucceededState : EnvState :=
  { envAllocated := true
  , childSpawned := true
  , quiescent := true
  , envReclaimed := true
  , resultPublished := true
  , aborted := false
  }

theorem ct15_join_failure_aborts_without_quiescence_or_reclamation :
    replay .failed initialState [.spawn 1 0, .join 1] = some ct15FailedState
      ∧ preservesJoinFailureInvariant ct15FailedState = true := by
  decide

theorem ct15_join_failure_refuses_post_join_return :
    replay .failed initialState ct15Steps = none := by decide

theorem ct15_join_failure_refuses_env_reclamation :
    replay .failed initialState [.spawn 1 0, .join 1, .reclaimEnv 1] = none := by decide

theorem ct15_join_failure_refuses_result_publication :
    replay .failed initialState [.spawn 1 0, .join 1, .publishResult 0] = none := by decide

theorem ct15_join_success_control_reaches_quiescence_and_reclaims :
    replay .succeeded initialState ct15Steps = some ct15SucceededState := by decide

theorem reclaiming_on_join_failure_violates_invariant :
    preservesJoinFailureInvariant { ct15FailedState with envReclaimed := true } = false := by
  decide

theorem quiescence_on_join_failure_violates_invariant :
    preservesJoinFailureInvariant { ct15FailedState with quiescent := true } = false := by
  decide

theorem publication_on_join_failure_violates_invariant :
    preservesJoinFailureInvariant { ct15FailedState with resultPublished := true } = false := by
  decide

/-! ## Emitted-C collect-order decision procedure (`qcore_task_collect`) -/

inductive CollectAction where
  | joinCall
  | abortOnJoinFail
  | readResult
  | freeEnv
  deriving DecidableEq, BEq, Repr, Inhabited

def ct15CollectOrder : List CollectAction :=
  [.joinCall, .abortOnJoinFail, .readResult, .freeEnv]

def firstIndex (actions : List CollectAction) (target : CollectAction) : Option Nat :=
  let rec go (idx : Nat) : List CollectAction → Option Nat
    | [] => none
    | a :: rest => if a == target then some idx else go (idx + 1) rest
  go 0 actions

/-- Total decision procedure for `qcore_task_collect`: the join call precedes
the abort-on-failure guard, and that guard strictly precedes both completion
result reading and environment reclamation. -/
def dischargesJoinCollectOrder (actions : List CollectAction) : Bool :=
  match firstIndex actions .joinCall,
        firstIndex actions .abortOnJoinFail,
        firstIndex actions .readResult,
        firstIndex actions .freeEnv with
  | some j, some a, some r, some f =>
      decide (j < a) && decide (a < r) && decide (a < f)
  | _, _, _, _ => false

theorem ct15_collect_order_discharges :
    dischargesJoinCollectOrder ct15CollectOrder = true := by decide

theorem free_before_abort_is_refused :
    dischargesJoinCollectOrder [.joinCall, .freeEnv, .abortOnJoinFail, .readResult] = false := by
  decide

theorem read_before_abort_is_refused :
    dischargesJoinCollectOrder [.joinCall, .readResult, .abortOnJoinFail, .freeEnv] = false := by
  decide

theorem missing_abort_is_refused :
    dischargesJoinCollectOrder [.joinCall, .readResult, .freeEnv] = false := by
  decide

/-! ## Connection to the extended F02 reference-executor model (`CTP-7`)

Card `CTP-7` adds `TaskExecutionScript.join_outcomes`, `TaskEvent.JoinFailed`,
and `TaskOutcome.JoinAborted` to `qcore-core` and extends F02 conservatively
in `QCore.TaskTraceJoinFailure`. Below we connect CT15's real reference-run
trace (`ct15ReferenceRun`) and successful-join control trace (`ct15ControlRun`)
directly to the `EnvState` state machine above, proving they agree on both
arms and that every F02-admitted rendering of CT15's reference run discharges
non-quiescence / non-reclamation / non-publication. -/

def ct15ReferenceRun : List TaskTraceJoinFailure.JEvent :=
  [.spawned 1 0, .joinFailed 1]

def ct15ControlRun : List TaskTraceJoinFailure.JEvent :=
  [.spawned 1 0, .completed 1 (.i32 42), .joined 1, .completed 0 (.i32 42)]

theorem ct15_reference_run_is_an_admitted_causal_order :
    TaskTraceJoinFailure.declare ct15ReferenceRun = 0 := by decide

theorem ct15_control_run_is_an_admitted_causal_order :
    TaskTraceJoinFailure.declare ct15ControlRun = 0 := by decide

theorem ct15_reference_trace_digest_pin :
    TaskTraceJoinFailure.mixTrace ct15ReferenceRun = 8876998356960765300 := by decide

def isAnyDrop : TaskTraceJoinFailure.JEvent → Bool
  | .dropped _ _ => true
  | _ => false

def isAnyCompletion : TaskTraceJoinFailure.JEvent → Bool
  | .completed _ _ => true
  | _ => false

/-- Total decision procedure for CT15's join-failure F02 trace:
exactly `[.spawned 1 0, .joinFailed 1]`, no `joined` (no quiescence),
no `dropped` (no reclamation), and no `completed` (no result published). -/
def dischargesCt15JoinFailureTrace (trace : List TaskTraceJoinFailure.JEvent) : Bool :=
  trace.length == 2
    && TaskTraceJoinFailure.projection trace 0 == ct15ReferenceRun
    && trace.countP (TaskTraceJoinFailure.isCreationOf 1) == 1
    && trace.countP TaskTraceJoinFailure.isJoinFailed == 1
    && trace.countP (TaskTraceJoinFailure.isJoinOf 1) == 0
    && trace.countP isAnyDrop == 0
    && trace.countP isAnyCompletion == 0

theorem ct15_reference_run_discharges_join_failure_trace :
    dischargesCt15JoinFailureTrace ct15ReferenceRun = true := by decide

/-- Step the `EnvState` machine along one F02 `JEvent`. -/
def stepEvent (state : EnvState) : TaskTraceJoinFailure.JEvent → Option EnvState
  | .spawned child worker => step .succeeded state (.spawn child worker)
  | .joinFailed child => step .failed state (.join child)
  | .joined child => step .succeeded state (.join child)
  | .dropped _ buffer => step .succeeded state (.reclaimEnv buffer)
  | .completed 0 _ => step .succeeded state (.ret 0)
  | .completed _ _ => if state.aborted then none else some state
  | _ => if state.aborted then none else some state

def replayTrace (state : EnvState) : List TaskTraceJoinFailure.JEvent → Option EnvState
  | [] => some state
  | event :: rest =>
      match stepEvent state event with
      | some next => replayTrace next rest
      | none => none

theorem stepEvent_preserves_join_failure_invariant
    {state next : EnvState} {event : TaskTraceJoinFailure.JEvent}
    (hinv : preservesJoinFailureInvariant state = true)
    (hstep : stepEvent state event = some next) :
    preservesJoinFailureInvariant next = true := by
  cases event with
  | spawned child worker =>
      dsimp [stepEvent] at hstep
      exact step_preserves_join_failure_invariant hstep
  | joinFailed child =>
      dsimp [stepEvent] at hstep
      exact step_preserves_join_failure_invariant hstep
  | joined child =>
      dsimp [stepEvent] at hstep
      exact step_preserves_join_failure_invariant hstep
  | dropped _ buffer =>
      dsimp [stepEvent] at hstep
      exact step_preserves_join_failure_invariant hstep
  | completed task _ =>
      cases task with
      | zero =>
          dsimp [stepEvent] at hstep
          exact step_preserves_join_failure_invariant hstep
      | succ _ =>
          unfold stepEvent at hstep
          cases hab : state.aborted
          · simp [hab] at hstep; cases hstep; exact hinv
          · simp [hab] at hstep
  | _ =>
      unfold stepEvent at hstep
      cases hab : state.aborted
      · simp [hab] at hstep; cases hstep; exact hinv
      · simp [hab] at hstep

theorem replayTrace_preserves_join_failure_invariant
    {state final : EnvState} {trace : List TaskTraceJoinFailure.JEvent}
    (hinv : preservesJoinFailureInvariant state = true)
    (hrep : replayTrace state trace = some final) :
    preservesJoinFailureInvariant final = true := by
  induction trace generalizing state with
  | nil => cases hrep; exact hinv
  | cons event rest ih =>
      unfold replayTrace at hrep
      cases hstep : stepEvent state event with
      | none => rw [hstep] at hrep; contradiction
      | some next =>
          rw [hstep] at hrep
          exact ih (stepEvent_preserves_join_failure_invariant hinv hstep) hrep

theorem ct15_reference_trace_agrees_with_state_machine :
    replayTrace initialState ct15ReferenceRun
      = replay .failed initialState [.spawn 1 0, .join 1] := by decide

theorem ct15_control_trace_agrees_with_state_machine :
    replayTrace initialState ct15ControlRun
      = replay .succeeded initialState ct15Steps := by decide

private theorem ct15_ref_all_root :
    ∀ e ∈ ct15ReferenceRun, TaskTraceJoinFailure.actorOf e = some 0 := by
  intro e he
  simp only [ct15ReferenceRun, List.mem_cons, List.not_mem_nil, or_false] at he
  rcases he with rfl | rfl <;> rfl

theorem an_admitted_ct15_rendering_is_the_reference_run
    {observed : List TaskTraceJoinFailure.JEvent}
    (hrel : TaskTraceJoinFailure.relate ct15ReferenceRun observed = 0) :
    observed = ct15ReferenceRun :=
  TaskTraceJoinFailure.single_actor_admitted_rendering_eq hrel ct15_ref_all_root (by decide)

theorem every_admitted_ct15_rendering_discharges_and_agrees
    {observed : List TaskTraceJoinFailure.JEvent}
    (hrel : TaskTraceJoinFailure.relate ct15ReferenceRun observed = 0) :
    dischargesCt15JoinFailureTrace observed = true
      ∧ replayTrace initialState observed = some ct15FailedState := by
  rw [an_admitted_ct15_rendering_is_the_reference_run hrel]
  decide

theorem ct15_control_trace_is_refused_as_join_failure :
    dischargesCt15JoinFailureTrace ct15ControlRun = false := by decide

theorem ct15_reclamation_after_join_failure_trace_is_refused :
    dischargesCt15JoinFailureTrace [.spawned 1 0, .joinFailed 1, .dropped 0 1] = false := by decide

theorem ct15_post_join_return_trace_is_refused :
    dischargesCt15JoinFailureTrace [.spawned 1 0, .joinFailed 1, .completed 0 (.i32 42)] = false := by
  decide

theorem ct15_reclamation_after_join_failure_refused_by_state_machine :
    replayTrace initialState [.spawned 1 0, .joinFailed 1, .dropped 0 1] = none := by decide

end QCore.Ct15JoinFailure
