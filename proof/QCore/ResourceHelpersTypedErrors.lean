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

import QCore.ResourceCalls
import QCore.TypedErrors

/-!
# Card `RESOURCE-HELPERS-TYPED-ERRORS`: resource-helper typed errors and recovery

Formalizes per-error-edge resource obligation preservation and recovery handler
soundness for resource helpers with normal vs typed-error return outcomes,
paired with:

* `QCore.ResourceCalls` (affine `OwnedSlot`, `moveOwned`, `dropOwned`,
  `allocationFailureAdmitted`),
* `QCore.TypedErrors` (path-sensitive normal/error exit maps, `raise`,
  `catchError`, `ZeroLocalObligations`),
* `crates/qcore-core/src/resource_calls.rs` (fail-closed refusal of
  `Effect::Throws(_)` without checked per-error-edge recovery, zero-custody
  allocation-failure guard, and affine drop/move enforcement),
* `crates/qcore-core/tests/resource_helpers_typed_errors.rs` (LLP64-safe
  conformance controls exercising clean recovery vs leaked and double-released
  error-return paths).

## What this module proves

1. **Four-value fail-closed verdict lattice (`Verdict`, `joinVerdict`)**:
   - `safe < pending < unknown < unsafeVerdict` (§L21.2).
   - `joinVerdict_safe_iff`, `joinVerdict_non_safe_left`,
     `joinVerdict_non_safe_right`.
2. **Per-error-edge obligation preservation & affine recovery (`EdgeState`,
   `stepOp`, `runOps`, `tryRecover`, `finalizeBoundary`)**:
   - Fail-closed monotonicity (`stepOp_preserves_non_safe`,
     `runOps_preserves_non_safe`): once an operation faults, no later operation
     or recovery handler can restore `safe`.
   - Typed-error return preservation (`raise_preserves_live_obligations`):
     raising a typed error preserves every live resource obligation in the
     ledger and never silently drops custody.
   - Double-release refusal on recovery
     (`double_release_on_error_recovery_refused`): if a resource is already
     `.dropped` on the error edge, releasing it again in the recovery handler
     transitions the verdict to non-safe (`.unsafeVerdict`).
   - Leaked-obligation refusal (`leaked_obligation_on_exit_refused`):
     finalizing a function or boundary with any `.live` resource remaining is
     never `.safe`.
   - Normal/recovery join discipline
     (`normal_and_error_join_requires_matching_live_ids`): joining a normal
     outcome and a recovered error outcome is `.safe` only when both are
     `.safe` and agree on their surviving live resource obligations.
   - Unhandled typed error refusal at a no-throw boundary
     (`unhandled_typed_error_at_nothrow_boundary_refused`): an unhandled
     typed-error outcome cannot certify `.safe` at a no-throw boundary.
3. **Positive and negative controls**:
   - Clean error recovery releasing live resource (`clean_error_recovery_is_safe`),
   - Clean normal + recovered join (`clean_normal_and_recovered_join_is_safe`),
   - Clean typed-error resource payload handoff and release in recovery
     (`clean_error_payload_handoff_is_safe`),
   - Leaked resource on error recovery (`leaked_error_recovery_is_unsafe`),
   - Double-release on error recovery (`double_release_error_recovery_is_unsafe`),
   - Partial cleanup leak across two resources (`partial_cleanup_leak_is_unsafe`),
   - Dropped error-payload resource (`dropped_error_payload_is_unsafe`),
   - Unhandled typed error at no-throw boundary
     (`unhandled_typed_error_is_non_safe`).
-/

namespace QCore.ResourceHelpersTypedErrors

open QCore.ResourceCalls
open QCore.TypedErrors

/-- Four-value fail-closed verdict lattice (`safe < pending < unknown < unsafeVerdict`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Lattice join in `safe < pending < unknown < unsafeVerdict`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_non_safe_left {a : Verdict} (b : Verdict)
    (h : a ≠ .safe) : joinVerdict a b ≠ .safe := by
  intro hs
  exact h ((joinVerdict_safe_iff a b).mp hs).1

theorem joinVerdict_non_safe_right (a : Verdict) {b : Verdict}
    (h : b ≠ .safe) : joinVerdict a b ≠ .safe := by
  intro hs
  exact h ((joinVerdict_safe_iff a b).mp hs).2

/-- Outcome channel of a resource helper: normal return or typed error. -/
inductive OutcomeTag where
  | normal
  | typedError (err : ErrorName)
  deriving DecidableEq, Repr

/-- Optional owned resource transferred in a typed-error payload. -/
inductive ErrorPayload where
  | none
  | owned (id : ResourceId)
  deriving DecidableEq, Repr

/-- One tracked owned resource entry in the helper ledger. -/
structure SlotEntry where
  id : ResourceId
  slot : OwnedSlot
  deriving DecidableEq, Repr

/-- Resource-helper obligation ledger tracking every acquired/passed resource. -/
abbrev HelperLedger := List SlotEntry

def findSlot (ledger : HelperLedger) (id : ResourceId) : Option OwnedSlot :=
  (ledger.find? (fun e => e.id == id)).map (·.slot)

def setSlot (ledger : HelperLedger) (id : ResourceId) (s : OwnedSlot) : HelperLedger :=
  ledger.map (fun e => if e.id == id then { e with slot := s } else e)

def liveIds (ledger : HelperLedger) : List ResourceId :=
  (ledger.filter (fun e => e.slot == .live)).map (·.id)

def liveCount (ledger : HelperLedger) : Nat :=
  (liveIds ledger).length

/-- Operations along a resource-helper normal or error-recovery path. -/
inductive EdgeOp where
  | acquire (id : ResourceId)
  | release (id : ResourceId)
  | moveOut (id : ResourceId)
  | raiseError (err : ErrorName)
  | raiseWithPayload (err : ErrorName) (id : ResourceId)
  | receivePayload (id : ResourceId)
  | unsupported
  deriving DecidableEq, Repr

/-- Per-edge abstract state during resource-helper typed-error checking. -/
structure EdgeState where
  ledger : HelperLedger
  outcome : OutcomeTag
  payload : ErrorPayload
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Initial clean state with a given initial ledger. -/
def initState (ledger : HelperLedger) : EdgeState :=
  { ledger := ledger
    outcome := .normal
    payload := .none
    verdict := .safe }

/-- Single-step transfer function for resource-helper operations.
    Once a state has exited on a typed error, further normal-path operations
    do not execute (control transfers to the enclosing handler or caller). -/
def stepOp (st : EdgeState) (op : EdgeOp) : EdgeState :=
  match st.outcome with
  | .typedError _ => st
  | .normal =>
    match op with
    | .acquire id =>
      match findSlot st.ledger id with
      | some .live => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
      | some _ => { st with ledger := setSlot st.ledger id .live }
      | none => { st with ledger := { id := id, slot := .live } :: st.ledger }
    | .release id =>
      match findSlot st.ledger id with
      | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
      | some s =>
        match dropOwned s with
        | some s' => { st with ledger := setSlot st.ledger id s' }
        | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .moveOut id =>
      match findSlot st.ledger id with
      | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
      | some s =>
        match moveOwned s with
        | some s' => { st with ledger := setSlot st.ledger id s' }
        | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .raiseError err =>
      { st with outcome := .typedError err, payload := .none }
    | .raiseWithPayload err id =>
      match findSlot st.ledger id with
      | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
      | some s =>
        match moveOwned s with
        | some s' =>
          { st with
            ledger := setSlot st.ledger id s'
            outcome := .typedError err
            payload := .owned id }
        | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .receivePayload id =>
      match st.payload with
      | .owned pid =>
        if pid == id then
          { st with
            ledger :=
              match findSlot st.ledger id with
              | some _ => setSlot st.ledger id .live
              | none => { id := id, slot := .live } :: st.ledger
            payload := .none }
        else
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
      | .none =>
        { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .unsupported =>
      { st with verdict := joinVerdict st.verdict .unknown }

def runOps (st : EdgeState) (ops : List EdgeOp) : EdgeState :=
  ops.foldl stepOp st

theorem stepOp_preserves_non_safe (st : EdgeState) (op : EdgeOp)
    (h : st.verdict ≠ .safe) : (stepOp st op).verdict ≠ .safe := by
  cases hout : st.outcome with
  | typedError err =>
    simpa [stepOp, hout] using h
  | normal =>
    cases op with
    | acquire id =>
      simp only [stepOp, hout]
      cases hfind : findSlot st.ledger id with
      | none => simpa using h
      | some s =>
        cases s with
        | live => exact joinVerdict_non_safe_left .unsafeVerdict h
        | moved => simpa using h
        | dropped => simpa using h
    | release id =>
      simp only [stepOp, hout]
      cases hfind : findSlot st.ledger id with
      | none => exact joinVerdict_non_safe_left .unsafeVerdict h
      | some s =>
        cases s with
        | live => simpa [dropOwned] using h
        | moved => simpa [dropOwned] using joinVerdict_non_safe_left .unsafeVerdict h
        | dropped => simpa [dropOwned] using joinVerdict_non_safe_left .unsafeVerdict h
    | moveOut id =>
      simp only [stepOp, hout]
      cases hfind : findSlot st.ledger id with
      | none => exact joinVerdict_non_safe_left .unsafeVerdict h
      | some s =>
        cases s with
        | live => simpa [moveOwned] using h
        | moved => simpa [moveOwned] using joinVerdict_non_safe_left .unsafeVerdict h
        | dropped => simpa [moveOwned] using joinVerdict_non_safe_left .unsafeVerdict h
    | raiseError err =>
      simpa [stepOp, hout] using h
    | raiseWithPayload err id =>
      simp only [stepOp, hout]
      cases hfind : findSlot st.ledger id with
      | none => exact joinVerdict_non_safe_left .unsafeVerdict h
      | some s =>
        cases s with
        | live => simpa [moveOwned] using h
        | moved => simpa [moveOwned] using joinVerdict_non_safe_left .unsafeVerdict h
        | dropped => simpa [moveOwned] using joinVerdict_non_safe_left .unsafeVerdict h
    | receivePayload id =>
      simp only [stepOp, hout]
      cases hpay : st.payload with
      | none => exact joinVerdict_non_safe_left .unsafeVerdict h
      | owned pid =>
        by_cases heq : (pid == id) = true
        · simp [heq, h]
        · simp [heq, joinVerdict_non_safe_left .unsafeVerdict h]
    | unsupported =>
      simpa [stepOp, hout] using joinVerdict_non_safe_left .unknown h

theorem runOps_preserves_non_safe (st : EdgeState) (ops : List EdgeOp)
    (h : st.verdict ≠ .safe) : (runOps st ops).verdict ≠ .safe := by
  induction ops generalizing st with
  | nil => exact h
  | cons op rest ih =>
    exact ih (stepOp st op) (stepOp_preserves_non_safe st op h)

/-- Raising a typed error never drops live resource obligations from the ledger. -/
theorem raise_preserves_live_obligations (st : EdgeState) (err : ErrorName)
    (hnorm : st.outcome = .normal) :
    liveIds (stepOp st (.raiseError err)).ledger = liveIds st.ledger ∧
    (stepOp st (.raiseError err)).outcome = .typedError err := by
  simp [stepOp, hnorm]

/-- Releasing a resource that is already `.dropped` on the error edge is
    refused fail-closed (`.unsafeVerdict`, never `.safe`). -/
theorem double_release_on_error_recovery_refused (st : EdgeState) (id : ResourceId)
    (hnorm : st.outcome = .normal)
    (hdropped : findSlot st.ledger id = some .dropped) :
    (stepOp st (.release id)).verdict = .unsafeVerdict ∧
    (stepOp st (.release id)).verdict ≠ .safe := by
  have hstep : (stepOp st (.release id)).verdict = joinVerdict st.verdict .unsafeVerdict := by
    simp [stepOp, hnorm, hdropped, dropOwned]
  have huns : joinVerdict st.verdict .unsafeVerdict = .unsafeVerdict := by
    cases st.verdict <;> rfl
  rw [hstep, huns]
  exact ⟨rfl, by decide⟩

/-- Catch/recovery construct: runs `body`; if `body` exits with `typedError err`,
    resumes on the normal channel with the exact error-edge ledger (preserving
    all live obligations and dropped slots) and runs `handler`. Any unconsumed
    error payload left after `handler` finishes is a resource leak (`unsafeVerdict`). -/
def tryRecover (st : EdgeState) (body : List EdgeOp) (err : ErrorName)
    (handler : List EdgeOp) : EdgeState :=
  let afterBody := runOps st body
  match afterBody.outcome with
  | .normal => afterBody
  | .typedError raised =>
    if raised == err then
      let entry := { afterBody with outcome := .normal }
      let afterHandler := runOps entry handler
      match afterHandler.payload with
      | .none => afterHandler
      | .owned _ =>
        { afterHandler with verdict := joinVerdict afterHandler.verdict .unsafeVerdict }
    else
      afterBody

/-- Finalizing a helper at a no-throw boundary:
    - Any unhandled typed error refuses (`unknown` / non-safe).
    - Any unconsumed error payload refuses (`unsafeVerdict`).
    - Any remaining live owned obligation refuses (`unsafeVerdict`). -/
def finalizeNoThrow (st : EdgeState) : Verdict :=
  match st.outcome with
  | .typedError _ => joinVerdict st.verdict .unknown
  | .normal =>
    match st.payload with
    | .owned _ => joinVerdict st.verdict .unsafeVerdict
    | .none =>
      if liveCount st.ledger == 0 then
        st.verdict
      else
        joinVerdict st.verdict .unsafeVerdict

/-- Any live resource obligation remaining at exit refuses fail-closed. -/
theorem leaked_obligation_on_exit_refused (st : EdgeState)
    (hleaked : 0 < liveCount st.ledger) :
    finalizeNoThrow st ≠ .safe := by
  unfold finalizeNoThrow
  cases st.outcome with
  | typedError _ =>
    exact joinVerdict_non_safe_right st.verdict (by decide)
  | normal =>
    cases st.payload with
    | owned _ =>
      exact joinVerdict_non_safe_right st.verdict (by decide)
    | none =>
      have hne : (liveCount st.ledger == 0) = false := by
        simp [Nat.ne_of_gt hleaked]
      simp [hne]
      exact joinVerdict_non_safe_right st.verdict (by decide)

/-- Any unhandled typed error at a no-throw boundary refuses fail-closed. -/
theorem unhandled_typed_error_at_nothrow_boundary_refused (st : EdgeState) (err : ErrorName)
    (herr : st.outcome = .typedError err) :
    finalizeNoThrow st ≠ .safe := by
  simp only [finalizeNoThrow, herr]
  exact joinVerdict_non_safe_right st.verdict (by decide)

/-- Join of a normal branch outcome and a recovered error-path outcome:
    admits `.safe` only when both branches are `.safe` on the normal channel
    with no unconsumed payload and identical surviving live resource ids. -/
def joinNormalAndRecovered (normalBranch recoveredBranch : EdgeState) : Verdict :=
  let base := joinVerdict normalBranch.verdict recoveredBranch.verdict
  match normalBranch.outcome, recoveredBranch.outcome,
        normalBranch.payload, recoveredBranch.payload with
  | .normal, .normal, .none, .none =>
    if liveIds normalBranch.ledger == liveIds recoveredBranch.ledger then
      base
    else
      joinVerdict base .unsafeVerdict
  | _, _, _, _ =>
    joinVerdict base .unknown

theorem normal_and_error_join_requires_matching_live_ids
    (normalBranch recoveredBranch : EdgeState)
    (hsafe : joinNormalAndRecovered normalBranch recoveredBranch = .safe) :
    normalBranch.verdict = .safe ∧
    recoveredBranch.verdict = .safe ∧
    liveIds normalBranch.ledger = liveIds recoveredBranch.ledger := by
  unfold joinNormalAndRecovered at hsafe
  cases hn : normalBranch.outcome <;>
    cases hr : recoveredBranch.outcome <;>
    cases hnp : normalBranch.payload <;>
    cases hrp : recoveredBranch.payload <;>
    simp only [hn, hr, hnp, hrp] at hsafe
  all_goals try exact False.elim (joinVerdict_non_safe_right _ (by decide) hsafe)
  by_cases hlive : (liveIds normalBranch.ledger == liveIds recoveredBranch.ledger) = true
  · simp only [hlive, ↓reduceIte] at hsafe
    have hboth := (joinVerdict_safe_iff normalBranch.verdict recoveredBranch.verdict).mp hsafe
    exact ⟨hboth.1, hboth.2, eq_of_beq hlive⟩
  · simp only [hlive, Bool.false_eq_true, ↓reduceIte] at hsafe
    exact False.elim (joinVerdict_non_safe_right _ (by decide) hsafe)

/-! ## Positive and negative controls -/

/-- Positive control: acquire resource 0, raise error 1, handler cleanly releases 0. -/
def cleanErrorRecoveryVerdict : Verdict :=
  finalizeNoThrow (tryRecover (initState []) [.acquire 0, .raiseError 1] 1 [.release 0])

theorem clean_error_recovery_is_safe : cleanErrorRecoveryVerdict = .safe := by decide

/-- Positive control: normal path acquires+releases 0; error path acquires 0, raises 1,
    and handler releases 0; their join certifies `.safe`. -/
def cleanNormalAndRecoveredJoinVerdict : Verdict :=
  let normalPath := runOps (initState []) [.acquire 0, .release 0]
  let recoveredPath := tryRecover (initState []) [.acquire 0, .raiseError 1] 1 [.release 0]
  joinNormalAndRecovered normalPath recoveredPath

theorem clean_normal_and_recovered_join_is_safe :
    cleanNormalAndRecoveredJoinVerdict = .safe := by decide

/-- Positive control: acquire 0, transfer ownership in typed-error payload,
    caller recovery receives payload and releases 0 cleanly. -/
def cleanErrorPayloadHandoffVerdict : Verdict :=
  finalizeNoThrow
    (tryRecover (initState []) [.acquire 0, .raiseWithPayload 1 0] 1
      [.receivePayload 0, .release 0])

theorem clean_error_payload_handoff_is_safe :
    cleanErrorPayloadHandoffVerdict = .safe := by decide

/-- Negative control: acquire 0, raise error 1, handler forgets to release 0 (leak). -/
def leakedErrorRecoveryVerdict : Verdict :=
  finalizeNoThrow (tryRecover (initState []) [.acquire 0, .raiseError 1] 1 [])

theorem leaked_error_recovery_is_unsafe :
    leakedErrorRecoveryVerdict = .unsafeVerdict ∧ leakedErrorRecoveryVerdict ≠ .safe := by
  decide

/-- Negative control: acquire 0, release 0, raise error 1, handler releases 0 again
    (double-release on recovery). -/
def doubleReleaseErrorRecoveryVerdict : Verdict :=
  finalizeNoThrow
    (tryRecover (initState []) [.acquire 0, .release 0, .raiseError 1] 1 [.release 0])

theorem double_release_error_recovery_is_unsafe :
    doubleReleaseErrorRecoveryVerdict = .unsafeVerdict ∧
    doubleReleaseErrorRecoveryVerdict ≠ .safe := by
  decide

/-- Negative control: acquire 0 and 1, raise error 1, handler releases only 0 (partial leak). -/
def partialCleanupLeakVerdict : Verdict :=
  finalizeNoThrow
    (tryRecover (initState []) [.acquire 0, .acquire 1, .raiseError 1] 1 [.release 0])

theorem partial_cleanup_leak_is_unsafe :
    partialCleanupLeakVerdict = .unsafeVerdict ∧ partialCleanupLeakVerdict ≠ .safe := by
  decide

/-- Negative control: acquire 0, transfer ownership in typed-error payload,
    handler ignores payload (dropped resource payload leak). -/
def droppedErrorPayloadVerdict : Verdict :=
  finalizeNoThrow
    (tryRecover (initState []) [.acquire 0, .raiseWithPayload 1 0] 1 [])

theorem dropped_error_payload_is_unsafe :
    droppedErrorPayloadVerdict = .unsafeVerdict ∧ droppedErrorPayloadVerdict ≠ .safe := by
  decide

/-- Negative control: typed error raised with no matching catch at no-throw boundary. -/
def unhandledTypedErrorVerdict : Verdict :=
  finalizeNoThrow (tryRecover (initState []) [.acquire 0, .release 0, .raiseError 2] 1 [])

theorem unhandled_typed_error_is_non_safe :
    unhandledTypedErrorVerdict = .unknown ∧ unhandledTypedErrorVerdict ≠ .safe := by
  decide

end QCore.ResourceHelpersTypedErrors
