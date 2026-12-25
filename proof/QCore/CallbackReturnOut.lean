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
# Callback-Member Invocation with Return-Correlated Out-Param (Card U14, §C04.19.5)

Formalizes the composition of a struct-member callback invocation
(`resource_callback_member_invoked`) with a return-correlated out-parameter
allocation (`resource_on_return(op, k, resource_out(out_buf, nullable|nonnull))`),
matching `crates/qcore-contract/src/callback_return_out.rs`
(`CallbackMemberState`, `ReturnBranchState`, `CallbackReturnOutDecision`,
`Verdict`, `resolve_callback_return_out`, `decide_free_action`,
`decide_drop_without_free`).

The shared decision vectors are single-sourced in
`crates/qcore-c-gateway/tests/vectors/callback_return_out.vectors.json` and
checked by `QCore.Vectors.CallbackReturnOutVectors`.

## Semantics

Functions such as ChunkIO's `cio_chunk_get_content_copy`
(`lib/chunkio/src/cio_chunk.c`) both invoke a closed/inert callback member
(e.g. a logging hook via `resource_callback_member_invoked`) AND conditionally
allocate an out-parameter on the return code
(`resource_on_return(eq, 0, resource_out(out_buf, nonnull))`):

* Callback member proved inert + return matches success branch:
  produces `CallbackReturnOutDecision.outOwned outParam nullable`.
  The caller owns the written out-parameter and must free it before exit;
  freeing before exit is `Verdict.safe`, dropping without free is a leak
  (`Verdict.unsafe_`), double-free or use-after-free is `Verdict.unsafe_`.
* Callback member proved inert + return matches failure branch:
  produces `CallbackReturnOutDecision.outUnwritten outParam`.
  The out-parameter was not written; freeing or using it is `Verdict.unsafe_`
  (`ViolationKind.freeUnwritten` / `ViolationKind.useUnwritten`), and dropping
  without free is `Verdict.safe`.
* Callback member proved inert + return untested:
  refuses fail-closed (`CallbackReturnOutDecision.refuseUnknown`, `Verdict.unknown`).
* Callback member open or unproved/mutating:
  refuses fail-closed (`CallbackReturnOutDecision.refuseUnknown`, `Verdict.unknown`),
  regardless of which return branch is taken.
* Callback member known violating (releases or clobbers the out-slot):
  produces `CallbackReturnOutDecision.unsafeCallback` (`Verdict.unsafe_`,
  `ViolationKind.callbackClobbersOutSlot`), regardless of return branch.
-/

namespace QCore.CallbackReturnOut

abbrev ParamId := Nat
abbrev HandleId := Nat

/-- Abstract effect status of the invoked struct-member callback candidate set. -/
inductive CallbackMemberState where
  | provedInert
  | openCandidateSet
  | unprovedMutating
  | knownViolating
  deriving DecidableEq, Repr

/-- Abstract return-code branch status at the caller's test of the call result. -/
inductive ReturnBranchState where
  | matchesSuccess
  | matchesFailure
  | untested
  deriving DecidableEq, Repr

/-- Resolved custody decision for a callback-member + return-correlated out-param call. -/
inductive CallbackReturnOutDecision where
  | outOwned (outParam : ParamId) (nullable : Bool)
  | outUnwritten (outParam : ParamId)
  | refuseUnknown
  | unsafeCallback
  deriving DecidableEq, Repr

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Fail-closed decision table matching `callback_return_out::resolve_callback_return_out`. -/
def resolveCallbackReturnOut
    (outParam : ParamId)
    (cbState : CallbackMemberState)
    (retState : ReturnBranchState)
    (nullable : Bool) : CallbackReturnOutDecision :=
  match cbState, retState with
  | .provedInert, .matchesSuccess => .outOwned outParam nullable
  | .provedInert, .matchesFailure => .outUnwritten outParam
  | .provedInert, .untested => .refuseUnknown
  | .openCandidateSet, _ => .refuseUnknown
  | .unprovedMutating, _ => .refuseUnknown
  | .knownViolating, _ => .unsafeCallback

/-- Single-action verdict for freeing the out-parameter slot produced by a decision. -/
def decideFreeAction : CallbackReturnOutDecision → Verdict
  | .outOwned _ _ => .safe
  | .outUnwritten _ => .unsafe_
  | .refuseUnknown => .unknown
  | .unsafeCallback => .unsafe_

/-- Single-action verdict for dropping the out-parameter slot without freeing it. -/
def decideDropWithoutFree : CallbackReturnOutDecision → Verdict
  | .outOwned _ _ => .unsafe_
  | .outUnwritten _ => .safe
  | .refuseUnknown => .unknown
  | .unsafeCallback => .unsafe_

/-- Custody kind of a tracked out-parameter handle in the operational model. -/
inductive OutSlotKind where
  | owned
  | unwritten
  deriving DecidableEq, Repr

/-- Lifecycle status of a tracked handle. -/
inductive HandleStatus where
  | live
  | released
  deriving DecidableEq, Repr

/-- Recorded safety violation class. -/
inductive ViolationKind where
  | none
  | doubleFree
  | useAfterFree
  | freeUnwritten
  | useUnwritten
  | callbackClobbersOutSlot
  deriving DecidableEq, Repr

/-- One tracked out-parameter handle entry in the abstract resource state. -/
structure HandleEntry where
  id : HandleId
  outParam : ParamId
  kind : OutSlotKind
  nullable : Bool
  status : HandleStatus
  deriving DecidableEq, Repr

/-- Abstract checker state over out-parameter handles, refusal, and violations. -/
structure State where
  nextId : HandleId
  handles : List HandleEntry
  refused : Bool
  violated : Bool
  violation : ViolationKind
  deriving DecidableEq, Repr

/-- Trace events for callback-plus-return out-param calls and handle lifecycles. -/
inductive Event where
  | callCallbackReturnOut
      (outParam : ParamId)
      (cbState : CallbackMemberState)
      (retState : ReturnBranchState)
      (nullable : Bool)
  | useOutHandle (h : HandleId)
  | freeOutHandle (h : HandleId)
  deriving DecidableEq, Repr

def emptyState : State :=
  { nextId := 0
  , handles := []
  , refused := false
  , violated := false
  , violation := .none }

def findHandle (hs : List HandleEntry) (h : HandleId) : Option HandleEntry :=
  hs.find? (fun e => e.id == h)

def releaseHandleList (hs : List HandleEntry) (h : HandleId) : List HandleEntry :=
  hs.map (fun e => if e.id == h then { e with status := .released } else e)

def hasLiveOwned (s : State) : Bool :=
  s.handles.any (fun e => e.kind == .owned && e.status == .live)

/-- Small-step transition for callback-member + return-correlated out-param operations. -/
def step (s : State) : Event → State
  | .callCallbackReturnOut outParam cbState retState nullable =>
      match resolveCallbackReturnOut outParam cbState retState nullable with
      | .outOwned p n =>
          { s with
            nextId := s.nextId + 1
            handles :=
              { id := s.nextId
              , outParam := p
              , kind := .owned
              , nullable := n
              , status := .live } :: s.handles }
      | .outUnwritten p =>
          { s with
            nextId := s.nextId + 1
            handles :=
              { id := s.nextId
              , outParam := p
              , kind := .unwritten
              , nullable := false
              , status := .live } :: s.handles }
      | .refuseUnknown =>
          { s with refused := true }
      | .unsafeCallback =>
          { s with violated := true, violation := .callbackClobbersOutSlot }
  | .useOutHandle h =>
      match findHandle s.handles h with
      | some { kind := .owned, status := .live, .. } => s
      | some { kind := .unwritten, .. } =>
          { s with violated := true, violation := .useUnwritten }
      | _ =>
          { s with violated := true, violation := .useAfterFree }
  | .freeOutHandle h =>
      match findHandle s.handles h with
      | some { kind := .owned, status := .live, .. } =>
          { s with handles := releaseHandleList s.handles h }
      | some { kind := .unwritten, .. } =>
          { s with violated := true, violation := .freeUnwritten }
      | _ =>
          { s with violated := true, violation := .doubleFree }

/-- Multi-step execution over a finite sequence of events. -/
def run (s : State) (es : List Event) : State :=
  es.foldl step s

/-- Exit verdict following join order `safe < unknown < unsafe_`:
any violation is `unsafe_`, any fail-closed refusal is `unknown`,
any unreleased owned out-parameter handle is `unsafe_` (leak), otherwise `safe`. -/
def exitVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else if hasLiveOwned s then .unsafe_
  else .safe

/-! ## Decision-table soundness and exact characterizations -/

theorem resolve_inert_success_returns_out_owned
    (outParam : ParamId) (nullable : Bool) :
    resolveCallbackReturnOut outParam .provedInert .matchesSuccess nullable =
      .outOwned outParam nullable := rfl

theorem resolve_inert_failure_returns_out_unwritten
    (outParam : ParamId) (nullable : Bool) :
    resolveCallbackReturnOut outParam .provedInert .matchesFailure nullable =
      .outUnwritten outParam := rfl

theorem resolve_inert_untested_refuses_fail_closed
    (outParam : ParamId) (nullable : Bool) :
    resolveCallbackReturnOut outParam .provedInert .untested nullable =
      .refuseUnknown := rfl

theorem resolve_open_callback_refuses_fail_closed
    (outParam : ParamId) (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam .openCandidateSet retState nullable =
      .refuseUnknown := by
  cases retState <;> rfl

theorem resolve_unproved_mutating_refuses_fail_closed
    (outParam : ParamId) (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam .unprovedMutating retState nullable =
      .refuseUnknown := by
  cases retState <;> rfl

theorem resolve_known_violating_is_unsafe_callback
    (outParam : ParamId) (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam .knownViolating retState nullable =
      .unsafeCallback := by
  cases retState <;> rfl

theorem resolve_out_owned_iff
    (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam cbState retState nullable = .outOwned outParam nullable ↔
      cbState = .provedInert ∧ retState = .matchesSuccess := by
  cases cbState <;> cases retState <;> simp [resolveCallbackReturnOut]

theorem resolve_out_unwritten_iff
    (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam cbState retState nullable = .outUnwritten outParam ↔
      cbState = .provedInert ∧ retState = .matchesFailure := by
  cases cbState <;> cases retState <;> simp [resolveCallbackReturnOut]

theorem resolve_unsafe_callback_iff
    (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam cbState retState nullable = .unsafeCallback ↔
      cbState = .knownViolating := by
  cases cbState <;> cases retState <;> simp [resolveCallbackReturnOut]

theorem resolve_refuse_unknown_iff
    (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool) :
    resolveCallbackReturnOut outParam cbState retState nullable = .refuseUnknown ↔
      cbState = .openCandidateSet ∨
      cbState = .unprovedMutating ∨
      (cbState = .provedInert ∧ retState = .untested) := by
  cases cbState <;> cases retState <;> simp [resolveCallbackReturnOut]

theorem free_out_owned_is_safe (outParam : ParamId) (nullable : Bool) :
    decideFreeAction (.outOwned outParam nullable) = .safe := rfl

theorem drop_out_owned_is_unsafe (outParam : ParamId) (nullable : Bool) :
    decideDropWithoutFree (.outOwned outParam nullable) = .unsafe_ := rfl

theorem free_out_unwritten_is_unsafe (outParam : ParamId) :
    decideFreeAction (.outUnwritten outParam) = .unsafe_ := rfl

theorem drop_out_unwritten_is_safe (outParam : ParamId) :
    decideDropWithoutFree (.outUnwritten outParam) = .safe := rfl

theorem free_and_drop_refuse_unknown_are_unknown :
    decideFreeAction .refuseUnknown = .unknown ∧
    decideDropWithoutFree .refuseUnknown = .unknown := ⟨rfl, rfl⟩

theorem free_and_drop_unsafe_callback_are_unsafe :
    decideFreeAction .unsafeCallback = .unsafe_ ∧
    decideDropWithoutFree .unsafeCallback = .unsafe_ := ⟨rfl, rfl⟩

/-! ## Inert-callback gate -/

theorem inert_callback_required_for_out_owned
    (outParam p : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable n : Bool)
    (h : resolveCallbackReturnOut outParam cbState retState nullable = .outOwned p n) :
    cbState = .provedInert ∧ retState = .matchesSuccess ∧ p = outParam ∧ n = nullable := by
  cases cbState <;> cases retState <;> simp [resolveCallbackReturnOut] at h
  exact ⟨rfl, rfl, h.1.symm, h.2.symm⟩

theorem inert_callback_required_for_out_unwritten
    (outParam p : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool)
    (h : resolveCallbackReturnOut outParam cbState retState nullable = .outUnwritten p) :
    cbState = .provedInert ∧ retState = .matchesFailure ∧ p = outParam := by
  cases cbState <;> cases retState <;> simp [resolveCallbackReturnOut] at h
  exact ⟨rfl, rfl, h.symm⟩

/-! ## Monotonicity of fail-closed refusal and safety violation -/

theorem step_preserves_refused (s : State) (e : Event) (h : s.refused = true) :
    (step s e).refused = true := by
  cases e with
  | callCallbackReturnOut outParam cbState retState nullable =>
      cases cbState <;> cases retState <;> simp [step, resolveCallbackReturnOut, h]
  | useOutHandle id =>
      simp only [step]
      cases hfind : findHandle s.handles id with
      | none => simp [h]
      | some entry =>
          cases entry with
          | mk eid ep kind n status =>
              cases kind <;> cases status <;> simp [h]
  | freeOutHandle id =>
      simp only [step]
      cases hfind : findHandle s.handles id with
      | none => simp [h]
      | some entry =>
          cases entry with
          | mk eid ep kind n status =>
              cases kind <;> cases status <;> simp [h]

theorem run_preserves_refused (s : State) (es : List Event) (h : s.refused = true) :
    (run s es).refused = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih =>
      exact ih (step s e) (step_preserves_refused s e h)

theorem step_preserves_violated (s : State) (e : Event) (h : s.violated = true) :
    (step s e).violated = true := by
  cases e with
  | callCallbackReturnOut outParam cbState retState nullable =>
      cases cbState <;> cases retState <;> simp [step, resolveCallbackReturnOut, h]
  | useOutHandle id =>
      simp only [step]
      cases hfind : findHandle s.handles id with
      | none => simp
      | some entry =>
          cases entry with
          | mk eid ep kind n status =>
              cases kind <;> cases status <;> simp [h]
  | freeOutHandle id =>
      simp only [step]
      cases hfind : findHandle s.handles id with
      | none => simp
      | some entry =>
          cases entry with
          | mk eid ep kind n status =>
              cases kind <;> cases status <;> simp [h]

theorem run_preserves_violated (s : State) (es : List Event) (h : s.violated = true) :
    (run s es).violated = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih =>
      exact ih (step s e) (step_preserves_violated s e h)

theorem refused_never_safe (s : State) (h : s.refused = true) :
    exitVerdict s ≠ .safe := by
  unfold exitVerdict
  cases hv : s.violated <;> simp [h]

theorem violated_is_unsafe (s : State) (h : s.violated = true) :
    exitVerdict s = .unsafe_ := by
  simp [exitVerdict, h]

/-! ## Success-branch ownership, leak, double-free, and use-after-free -/

theorem success_branch_mints_live_owned
    (s : State) (outParam : ParamId) (nullable : Bool) :
    hasLiveOwned (step s (.callCallbackReturnOut outParam .provedInert .matchesSuccess nullable)) =
      true := by
  simp [step, resolveCallbackReturnOut, hasLiveOwned]

theorem success_branch_leak_never_safe
    (s : State) (outParam : ParamId) (nullable : Bool) :
    exitVerdict (step s (.callCallbackReturnOut outParam .provedInert .matchesSuccess nullable)) ≠
      .safe := by
  unfold exitVerdict
  have hlive := success_branch_mints_live_owned s outParam nullable
  cases hv : (step s (.callCallbackReturnOut outParam .provedInert .matchesSuccess nullable)).violated <;>
    cases hr : (step s (.callCallbackReturnOut outParam .provedInert .matchesSuccess nullable)).refused <;>
    simp [hlive]

theorem success_branch_leak_from_empty_is_unsafe
    (outParam : ParamId) (nullable : Bool) :
    exitVerdict (run emptyState [.callCallbackReturnOut outParam .provedInert .matchesSuccess nullable]) =
      .unsafe_ := by
  simp [run, emptyState, step, resolveCallbackReturnOut, exitVerdict, hasLiveOwned]

theorem success_branch_free_before_exit_is_safe
    (outParam : ParamId) (nullable : Bool) :
    exitVerdict
      (run emptyState
        [ .callCallbackReturnOut outParam .provedInert .matchesSuccess nullable
        , .useOutHandle 0
        , .freeOutHandle 0 ]) = .safe := by
  simp [run, emptyState, step, resolveCallbackReturnOut, findHandle, releaseHandleList,
    exitVerdict, hasLiveOwned]

theorem success_branch_double_free_is_unsafe
    (outParam : ParamId) (nullable : Bool) :
    let s :=
      run emptyState
        [ .callCallbackReturnOut outParam .provedInert .matchesSuccess nullable
        , .freeOutHandle 0
        , .freeOutHandle 0 ]
    s.violation = .doubleFree ∧ exitVerdict s = .unsafe_ := by
  simp [run, emptyState, step, resolveCallbackReturnOut, findHandle, releaseHandleList, exitVerdict]

theorem success_branch_use_after_free_is_unsafe
    (outParam : ParamId) (nullable : Bool) :
    let s :=
      run emptyState
        [ .callCallbackReturnOut outParam .provedInert .matchesSuccess nullable
        , .freeOutHandle 0
        , .useOutHandle 0 ]
    s.violation = .useAfterFree ∧ exitVerdict s = .unsafe_ := by
  simp [run, emptyState, step, resolveCallbackReturnOut, findHandle, releaseHandleList, exitVerdict]

/-! ## Failure-branch unwritten safety and uninit-free / uninit-use violations -/

theorem failure_branch_mints_no_owned_obligation
    (s : State) (outParam : ParamId) (nullable : Bool) :
    hasLiveOwned (step s (.callCallbackReturnOut outParam .provedInert .matchesFailure nullable)) =
      hasLiveOwned s := by
  simp [step, resolveCallbackReturnOut, hasLiveOwned]

theorem failure_branch_drop_without_free_is_safe
    (outParam : ParamId) (nullable : Bool) :
    exitVerdict
      (run emptyState [.callCallbackReturnOut outParam .provedInert .matchesFailure nullable]) =
      .safe := by
  simp [run, emptyState, step, resolveCallbackReturnOut, exitVerdict, hasLiveOwned]

theorem failure_branch_free_is_unsafe
    (outParam : ParamId) (nullable : Bool) :
    let s :=
      run emptyState
        [ .callCallbackReturnOut outParam .provedInert .matchesFailure nullable
        , .freeOutHandle 0 ]
    s.violation = .freeUnwritten ∧ exitVerdict s = .unsafe_ := by
  simp [run, emptyState, step, resolveCallbackReturnOut, findHandle, exitVerdict]

theorem failure_branch_use_is_unsafe
    (outParam : ParamId) (nullable : Bool) :
    let s :=
      run emptyState
        [ .callCallbackReturnOut outParam .provedInert .matchesFailure nullable
        , .useOutHandle 0 ]
    s.violation = .useUnwritten ∧ exitVerdict s = .unsafe_ := by
  simp [run, emptyState, step, resolveCallbackReturnOut, findHandle, exitVerdict]

theorem failure_branch_free_stays_unsafe_under_continuation
    (outParam : ParamId) (nullable : Bool) (rest : List Event) :
    exitVerdict
      (run emptyState
        (.callCallbackReturnOut outParam .provedInert .matchesFailure nullable ::
         .freeOutHandle 0 :: rest)) = .unsafe_ := by
  have h1 :
      (run emptyState
        [ .callCallbackReturnOut outParam .provedInert .matchesFailure nullable
        , .freeOutHandle 0 ]).violated = true := by
    simp [run, emptyState, step, resolveCallbackReturnOut, findHandle]
  have h2 :
      (run emptyState
        (.callCallbackReturnOut outParam .provedInert .matchesFailure nullable ::
         .freeOutHandle 0 :: rest)).violated = true := by
    exact run_preserves_violated _ rest h1
  exact violated_is_unsafe _ h2

/-! ## Fail-closed refusal and violating-callback soundness -/

theorem fail_closed_sets_refused_and_preserves_owned
    (s : State) (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool)
    (h : resolveCallbackReturnOut outParam cbState retState nullable = .refuseUnknown) :
    let s' := step s (.callCallbackReturnOut outParam cbState retState nullable)
    s'.refused = true ∧ hasLiveOwned s' = hasLiveOwned s := by
  simp [step, h, hasLiveOwned]

theorem fail_closed_never_safe_under_continuation
    (s : State) (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool) (rest : List Event)
    (h : resolveCallbackReturnOut outParam cbState retState nullable = .refuseUnknown) :
    exitVerdict
      (run s (.callCallbackReturnOut outParam cbState retState nullable :: rest)) ≠ .safe := by
  have hr : (step s (.callCallbackReturnOut outParam cbState retState nullable)).refused = true := by
    simp [step, h]
  have hr' : (run s (.callCallbackReturnOut outParam cbState retState nullable :: rest)).refused = true :=
    run_preserves_refused _ rest hr
  exact refused_never_safe _ hr'

theorem untested_return_refuses_unknown_from_empty
    (outParam : ParamId) (nullable : Bool) :
    exitVerdict
      (run emptyState [.callCallbackReturnOut outParam .provedInert .untested nullable]) =
      .unknown := by
  simp [run, emptyState, step, resolveCallbackReturnOut, exitVerdict]

theorem unproved_or_open_callback_refuses_unknown_from_empty
    (outParam : ParamId) (cbState : CallbackMemberState)
    (retState : ReturnBranchState) (nullable : Bool)
    (h : cbState = .openCandidateSet ∨ cbState = .unprovedMutating) :
    exitVerdict
      (run emptyState [.callCallbackReturnOut outParam cbState retState nullable]) =
      .unknown := by
  rcases h with rfl | rfl <;> cases retState <;>
    simp [run, emptyState, step, resolveCallbackReturnOut, exitVerdict]

theorem violating_callback_is_unsafe_under_continuation
    (s : State) (outParam : ParamId) (retState : ReturnBranchState)
    (nullable : Bool) (rest : List Event) :
    let s1 := step s (.callCallbackReturnOut outParam .knownViolating retState nullable)
    s1.violation = .callbackClobbersOutSlot ∧
    exitVerdict
      (run s (.callCallbackReturnOut outParam .knownViolating retState nullable :: rest)) =
      .unsafe_ := by
  have hv :
      (step s (.callCallbackReturnOut outParam .knownViolating retState nullable)).violated = true := by
    cases retState <;> simp [step, resolveCallbackReturnOut]
  have hkind :
      (step s (.callCallbackReturnOut outParam .knownViolating retState nullable)).violation =
        .callbackClobbersOutSlot := by
    cases retState <;> simp [step, resolveCallbackReturnOut]
  exact ⟨hkind, violated_is_unsafe _ (run_preserves_violated _ rest hv)⟩

/-! ## Exhaustive state-space completeness -/

def allCallbackStates : List CallbackMemberState :=
  [.provedInert, .openCandidateSet, .unprovedMutating, .knownViolating]

def allReturnBranchStates : List ReturnBranchState :=
  [.matchesSuccess, .matchesFailure, .untested]

def allBools : List Bool := [false, true]

def allStateInputs : List (CallbackMemberState × ReturnBranchState × Bool) :=
  allCallbackStates.flatMap fun cb =>
    allReturnBranchStates.flatMap fun ret =>
      allBools.map fun n => (cb, ret, n)

theorem all_state_inputs_complete
    (cbState : CallbackMemberState) (retState : ReturnBranchState) (nullable : Bool) :
    (cbState, retState, nullable) ∈ allStateInputs := by
  cases cbState <;> cases retState <;> cases nullable <;> decide

def exhaustiveDecisionTable :
    List (CallbackMemberState × ReturnBranchState × Bool × CallbackReturnOutDecision) :=
  [ (.provedInert, .matchesSuccess, false, .outOwned 1 false)
  , (.provedInert, .matchesSuccess, true, .outOwned 1 true)
  , (.provedInert, .matchesFailure, false, .outUnwritten 1)
  , (.provedInert, .matchesFailure, true, .outUnwritten 1)
  , (.provedInert, .untested, false, .refuseUnknown)
  , (.provedInert, .untested, true, .refuseUnknown)
  , (.openCandidateSet, .matchesSuccess, false, .refuseUnknown)
  , (.openCandidateSet, .matchesSuccess, true, .refuseUnknown)
  , (.openCandidateSet, .matchesFailure, false, .refuseUnknown)
  , (.openCandidateSet, .matchesFailure, true, .refuseUnknown)
  , (.openCandidateSet, .untested, false, .refuseUnknown)
  , (.openCandidateSet, .untested, true, .refuseUnknown)
  , (.unprovedMutating, .matchesSuccess, false, .refuseUnknown)
  , (.unprovedMutating, .matchesSuccess, true, .refuseUnknown)
  , (.unprovedMutating, .matchesFailure, false, .refuseUnknown)
  , (.unprovedMutating, .matchesFailure, true, .refuseUnknown)
  , (.unprovedMutating, .untested, false, .refuseUnknown)
  , (.unprovedMutating, .untested, true, .refuseUnknown)
  , (.knownViolating, .matchesSuccess, false, .unsafeCallback)
  , (.knownViolating, .matchesSuccess, true, .unsafeCallback)
  , (.knownViolating, .matchesFailure, false, .unsafeCallback)
  , (.knownViolating, .matchesFailure, true, .unsafeCallback)
  , (.knownViolating, .untested, false, .unsafeCallback)
  , (.knownViolating, .untested, true, .unsafeCallback)
  ]

theorem exhaustive_table_covers_all_state_inputs :
    exhaustiveDecisionTable.map (fun (cb, ret, n, _) => (cb, ret, n)) = allStateInputs := by
  decide

theorem exhaustive_decision_table_holds :
    exhaustiveDecisionTable.all
      (fun (cb, ret, n, expected) => resolveCallbackReturnOut 1 cb ret n == expected) = true := by
  decide

end QCore.CallbackReturnOut
