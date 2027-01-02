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

import QCore.LoopLifetimeSummary

/-!
# Card `FB-EVENT-LOOP-CROSS-FUNCTION-LIFETIME`

Lean 4 parity model for the S3 event-loop cross-function lifetime residuals:
1. **Conditional host-to-record correlation**: a guarded protocol
   (`quant [not] #cond in { quant registered ... }: [[local]]`) is never
   `Validated` and never admitted as a closed footprint; unless contradicted
   (`Withdrawn`), it remains a `DeclaredAssumption` carrying the correlation
   premise (`record.instance == hosting actual`).
2. **Rich cross-unit lifetime replay**: a home with mixed registration and
   removal effects is refused from lifetime export; an exported cross-unit
   lifetime summary is accepted only when its home is `Safe`, clean, and
   replayed with exact agreement on `effects`, `removals`, `holderFrames`,
   and `obligations`.
3. **Threaded teardown and unproven loop-path equality**: releasing a
   registered record requires either an unpoisoned exact-holder removal or a
   proven concrete holder loop destroy (after thread join when threaded);
   an unproven path equality (`coll.evl` vs `coll.instance.config.evl`)
   poisons on unmatched removal, and a poisoned record ends only on concrete
   holder destroy.
4. **Demote-only fold**: unresolved registration roots, open reasons, and
   undischarged requirements demote the function and all transitive callers
   fail-closed (never `Safe`).

Rust counterparts:
- `crates/qcore-c-gateway/src/loop_lifetime_summary.rs`
- `crates/qcore-c-gateway/src/loop_lifetime_source.rs`
- `crates/qcore-c-gateway/src/legacy_cross_unit.rs`
- `crates/qcore-c-gateway/src/legacy_summary.rs`
-/

namespace QCore.FbEventLoopCrossFunctionLifetime

open QCore.LoopLifetimeSummary

/-- Four-value verdict ordering used for fail-closed lifetime boundaries. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Standing of a declared S3 lifetime protocol (`loop_lifetime_summary::Standing`). -/
inductive ProtocolStanding where
  | validated
  | declaredAssumption (premiseId : Nat)
  | withdrawn
  deriving DecidableEq, Repr

/-- A declared protocol together with whether it carries a condition guard. -/
structure GuardedProtocol where
  protocolId : Nat
  hasGuard : Bool
  baseStanding : ProtocolStanding
  correlationPremise : Nat
  deriving DecidableEq, Repr

/-- Effective standing of a protocol in `run_evidence`.
    A conditional protocol (`hasGuard = true`) never becomes `validated`:
    if contradicted it stays `withdrawn`, otherwise it becomes
    `declaredAssumption` carrying the host-to-record correlation premise. -/
def effectiveStanding (p : GuardedProtocol) : ProtocolStanding :=
  if p.hasGuard then
    match p.baseStanding with
    | .withdrawn => .withdrawn
    | _ => .declaredAssumption p.correlationPremise
  else
    p.baseStanding

/-- Whether a protocol may supply a closed footprint for lifting.
    Mirrors `p.guard.is_none() && matches!(p.standing, Standing::Validated)`. -/
def closedFootprintEligible (p : GuardedProtocol) : Bool :=
  !p.hasGuard && (effectiveStanding p == .validated)

theorem conditional_protocol_never_validated (p : GuardedProtocol)
    (hGuard : p.hasGuard = true) :
    effectiveStanding p ≠ .validated := by
  simp only [effectiveStanding, hGuard, ite_true]
  cases p.baseStanding <;> simp

theorem conditional_protocol_preserves_withdrawn (p : GuardedProtocol)
    (hGuard : p.hasGuard = true)
    (hWithdrawn : p.baseStanding = .withdrawn) :
    effectiveStanding p = .withdrawn := by
  simp [effectiveStanding, hGuard, hWithdrawn]

theorem conditional_protocol_non_withdrawn_is_declared_assumption (p : GuardedProtocol)
    (hGuard : p.hasGuard = true)
    (hNotWithdrawn : p.baseStanding ≠ .withdrawn) :
    effectiveStanding p = .declaredAssumption p.correlationPremise := by
  rcases p with ⟨id, guard, base, prem⟩
  simp only [effectiveStanding] at *
  subst hGuard
  cases base with
  | withdrawn => exact absurd rfl hNotWithdrawn
  | validated => rfl
  | declaredAssumption _ => rfl

theorem conditional_protocol_never_closed_footprint (p : GuardedProtocol)
    (hGuard : p.hasGuard = true) :
    closedFootprintEligible p = false := by
  simp [closedFootprintEligible, hGuard]

theorem unconditional_validated_protocol_is_closed_footprint (p : GuardedProtocol)
    (hNoGuard : p.hasGuard = false)
    (hVal : p.baseStanding = .validated) :
    closedFootprintEligible p = true := by
  simp [closedFootprintEligible, effectiveStanding, hNoGuard, hVal]

/-! ## Cross-unit lifetime export and independent replay -/

/-- Abstract cross-unit lifetime summary for one external home. -/
structure CrossUnitLifetimeSummary where
  homeId : Nat
  homeSafe : Bool
  homeClean : Bool
  effects : List Nat
  removals : List Nat
  holderFrames : List Nat
  obligations : List Nat
  deriving DecidableEq, Repr

/-- Whether a home is eligible to export a lifetime summary.
    Mirrors `legacy_summary.rs` (mixed effects+removals refused; non-Safe or
    unclean home withheld; empty effects+removals produces no lifetime export). -/
def exportableLifetimeHome (s : CrossUnitLifetimeSummary) : Bool :=
  s.homeSafe && s.homeClean &&
    !(s.effects.isEmpty && s.removals.isEmpty) &&
    !( !s.effects.isEmpty && !s.removals.isEmpty )

/-- Exact cross-unit replay check (`legacy_cross_unit::check_imports`). -/
def replayLifetimeAgrees (claimed replayed : CrossUnitLifetimeSummary) : Bool :=
  exportableLifetimeHome replayed &&
    (claimed.homeId == replayed.homeId) &&
    (claimed.effects == replayed.effects) &&
    (claimed.removals == replayed.removals) &&
    (claimed.holderFrames == replayed.holderFrames) &&
    (claimed.obligations == replayed.obligations)

/-- Verdict gate for a caller relying on a cross-unit lifetime import. -/
def crossUnitLifetimeVerdict (claimed : CrossUnitLifetimeSummary)
    (replayed : Option CrossUnitLifetimeSummary) : Verdict :=
  match replayed with
  | none => .unknown
  | some r => if replayLifetimeAgrees claimed r then .safe else .unknown

theorem mixed_effects_and_removals_never_export (s : CrossUnitLifetimeSummary)
    (hEff : s.effects.isEmpty = false)
    (hRem : s.removals.isEmpty = false) :
    exportableLifetimeHome s = false := by
  simp [exportableLifetimeHome, hEff, hRem]

theorem non_safe_or_unclean_home_never_exports (s : CrossUnitLifetimeSummary)
    (h : s.homeSafe = false ∨ s.homeClean = false) :
    exportableLifetimeHome s = false := by
  rcases h with hSafe | hClean
  · simp [exportableLifetimeHome, hSafe]
  · simp [exportableLifetimeHome, hClean]

theorem missing_replay_home_is_unknown (claimed : CrossUnitLifetimeSummary) :
    crossUnitLifetimeVerdict claimed none = .unknown := rfl

theorem tampered_effects_refused_fail_closed (claimed replayed : CrossUnitLifetimeSummary)
    (hDiff : claimed.effects ≠ replayed.effects) :
    crossUnitLifetimeVerdict claimed (some replayed) = .unknown := by
  have hBeq : (claimed.effects == replayed.effects) = false := beq_false_of_ne hDiff
  simp [crossUnitLifetimeVerdict, replayLifetimeAgrees, hBeq]

theorem tampered_removals_refused_fail_closed (claimed replayed : CrossUnitLifetimeSummary)
    (hDiff : claimed.removals ≠ replayed.removals) :
    crossUnitLifetimeVerdict claimed (some replayed) = .unknown := by
  have hBeq : (claimed.removals == replayed.removals) = false := beq_false_of_ne hDiff
  simp [crossUnitLifetimeVerdict, replayLifetimeAgrees, hBeq]

theorem tampered_obligations_refused_fail_closed (claimed replayed : CrossUnitLifetimeSummary)
    (hDiff : claimed.obligations ≠ replayed.obligations) :
    crossUnitLifetimeVerdict claimed (some replayed) = .unknown := by
  have hBeq : (claimed.obligations == replayed.obligations) = false := beq_false_of_ne hDiff
  simp [crossUnitLifetimeVerdict, replayLifetimeAgrees, hBeq]

theorem accepted_replay_implies_exact_agreement (claimed replayed : CrossUnitLifetimeSummary)
    (hSafe : crossUnitLifetimeVerdict claimed (some replayed) = .safe) :
    exportableLifetimeHome replayed = true ∧
      claimed.homeId = replayed.homeId ∧
      claimed.effects = replayed.effects ∧
      claimed.removals = replayed.removals ∧
      claimed.holderFrames = replayed.holderFrames ∧
      claimed.obligations = replayed.obligations := by
  simp only [crossUnitLifetimeVerdict] at hSafe
  split at hSafe
  · rename_i hAgrees
    simp only [replayLifetimeAgrees, Bool.and_eq_true, beq_iff_eq] at hAgrees
    rcases hAgrees with ⟨⟨⟨⟨⟨hExp, hId⟩, hEff⟩, hRem⟩, hFrm⟩, hObl⟩
    exact ⟨hExp, hId, hEff, hRem, hFrm, hObl⟩
  · cases hSafe

/-! ## Threaded teardown and unproven loop-path equality -/

/-- State of an event-loop registration across threaded teardown. -/
structure ThreadedRecord where
  object : Path
  holder : Path
  poisoned : Bool
  onWorkerThread : Bool
  workerJoined : Bool
  deriving DecidableEq, Repr

/-- Whether a removal at `(obj, hld)` with optional derived path equality
    ends `rec` cleanly, or leaves it alive (poisoned on unmatched removal). -/
def applyRemoval (obj hld : Path) (derivedEqual : Bool) (rec : ThreadedRecord) :
    Option ThreadedRecord :=
  let exactHolder := (hld == rec.holder) || derivedEqual
  if !rec.poisoned && concrete rec.object && concrete rec.holder &&
      (obj == rec.object) && exactHolder then
    none
  else
    some { rec with poisoned := true }

/-- Applying a thread join marks a worker-thread record as joined. -/
def applyJoin (rec : ThreadedRecord) : ThreadedRecord :=
  { rec with workerJoined := true }

/-- Applying a concrete loop destroy at `hld` ends `rec` only if `hld` is
    concrete, matches `rec.holder`, and (when `rec.onWorkerThread`) the worker
    thread has already been joined. -/
def applyThreadedDestroy (hld : Path) (rec : ThreadedRecord) : Option ThreadedRecord :=
  if concrete hld && (hld == rec.holder) && (!rec.onWorkerThread || rec.workerJoined) then
    none
  else
    some rec

/-- Releasing an object while any matching record remains live is refused. -/
def releaseVerdict (live : Option ThreadedRecord) : Verdict :=
  match live with
  | none => .safe
  | some _ => .unknown

theorem unmatched_removal_without_derived_equality_poisons
    (obj hld : Path) (rec : ThreadedRecord)
    (hDiff : hld ≠ rec.holder) :
    applyRemoval obj hld false rec = some { rec with poisoned := true } := by
  have hBeq : (hld == rec.holder) = false := beq_false_of_ne hDiff
  simp [applyRemoval, hBeq]

theorem poisoned_record_survives_exact_removal
    (obj hld : Path) (derivedEqual : Bool) (rec : ThreadedRecord)
    (hPoison : rec.poisoned = true) :
    applyRemoval obj hld derivedEqual rec = some { rec with poisoned := true } := by
  simp [applyRemoval, hPoison]

theorem unjoined_worker_destroy_cannot_end_record
    (hld : Path) (rec : ThreadedRecord)
    (hWorker : rec.onWorkerThread = true)
    (hNotJoined : rec.workerJoined = false) :
    applyThreadedDestroy hld rec = some rec := by
  simp [applyThreadedDestroy, hWorker, hNotJoined]

theorem unjoined_worker_release_is_never_safe
    (hld : Path) (rec : ThreadedRecord)
    (hWorker : rec.onWorkerThread = true)
    (hNotJoined : rec.workerJoined = false) :
    releaseVerdict (applyThreadedDestroy hld rec) = .unknown := by
  simp [unjoined_worker_destroy_cannot_end_record hld rec hWorker hNotJoined, releaseVerdict]

theorem joined_concrete_destroy_ends_poisoned_worker_record
    (rec : ThreadedRecord)
    (hConcrete : concrete rec.holder = true) :
    applyThreadedDestroy rec.holder (applyJoin rec) = none := by
  simp [applyThreadedDestroy, applyJoin, hConcrete]

theorem lifted_holder_destroy_never_ends_record
    (footprint : Nat) (fields : List Nat) (rec : ThreadedRecord) :
    applyThreadedDestroy ⟨.lifted footprint, fields⟩ rec = some rec := by
  simp [applyThreadedDestroy, concrete]

/-! ## Demote-only refusal closure -/

/-- One step of caller demotion: if a callee is refused, its caller becomes refused. -/
def demoteStep (refused : List Nat) (edges : List (Nat × Nat)) : List Nat :=
  let newly := edges.filterMap fun (callee, caller) =>
    if refused.contains callee then some caller else none
  refused ++ newly

theorem demoteStep_preserves_refused (refused : List Nat) (edges : List (Nat × Nat))
    (fnId : Nat) (h : fnId ∈ refused) :
    fnId ∈ demoteStep refused edges := by
  simp [demoteStep, h]

theorem demoteStep_propagates_to_caller (refused : List Nat) (edges : List (Nat × Nat))
    (callee caller : Nat)
    (hCallee : callee ∈ refused)
    (hEdge : (callee, caller) ∈ edges) :
    caller ∈ demoteStep refused edges := by
  simp only [demoteStep, List.mem_append, List.mem_filterMap]
  right
  refine ⟨(callee, caller), hEdge, ?_⟩
  simp [hCallee]

/-! ## Concrete conformance witness -/

def concreteWitness : Bool :=
  let condProto : GuardedProtocol :=
    { protocolId := 1, hasGuard := true, baseStanding := .validated, correlationPremise := 42 }
  let uncondProto : GuardedProtocol :=
    { protocolId := 2, hasGuard := false, baseStanding := .validated, correlationPremise := 0 }
  let cleanHome : CrossUnitLifetimeSummary :=
    { homeId := 10, homeSafe := true, homeClean := true,
      effects := [], removals := [1], holderFrames := [1], obligations := [7] }
  let mixedHome : CrossUnitLifetimeSummary :=
    { homeId := 11, homeSafe := true, homeClean := true,
      effects := [1], removals := [1], holderFrames := [], obligations := [] }
  let tamperedHome : CrossUnitLifetimeSummary :=
    { cleanHome with obligations := [99] }
  let objPath : Path := ⟨.formal 0 0, [0]⟩
  let collEvl : Path := ⟨.formal 0 0, [1]⟩
  let cfgEvl : Path := ⟨.formal 0 1, [1]⟩
  let workerRec : ThreadedRecord :=
    { object := objPath, holder := collEvl, poisoned := false,
      onWorkerThread := true, workerJoined := false }
  -- 1. Conditional protocol never validated / never closed footprint; unconditional validated is.
  (effectiveStanding condProto == .declaredAssumption 42) &&
  !closedFootprintEligible condProto &&
  closedFootprintEligible uncondProto &&
  -- 2. Clean removal-only home exports & replays Safe; mixed home refuses export; tampered refuses.
  exportableLifetimeHome cleanHome &&
  (crossUnitLifetimeVerdict cleanHome (some cleanHome) == .safe) &&
  !exportableLifetimeHome mixedHome &&
  (crossUnitLifetimeVerdict tamperedHome (some cleanHome) == .unknown) &&
  (crossUnitLifetimeVerdict cleanHome none == .unknown) &&
  -- 3. Unproven path equality poisons; unjoined destroy refuses; joined concrete destroy discharges.
  (match applyRemoval objPath cfgEvl false workerRec with
   | some poisonedRec =>
     poisonedRec.poisoned &&
     (releaseVerdict (applyThreadedDestroy collEvl poisonedRec) == .unknown) &&
     (releaseVerdict (applyThreadedDestroy collEvl (applyJoin poisonedRec)) == .safe)
   | none => false)

theorem concrete_fb_event_loop_cross_function_lifetime_witness :
    concreteWitness = true := by
  decide

end QCore.FbEventLoopCrossFunctionLifetime
