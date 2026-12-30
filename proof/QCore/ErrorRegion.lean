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

namespace QCore.ErrorRegion

abbrev RegionName := Nat
abbrev ErrorName := Nat
abbrev ResourceId := Nat
abbrev Ledger := List ResourceId

/-- The region-local state retained while the region body executes. -/
structure RegionFrame where
  region : RegionName
  baseline : Ledger
  acquisitionLog : List ResourceId
  creditRemainder : Nat
  deriving DecidableEq

/-- An error edge seals one exact, path-specific snapshot of the frame. -/
structure CleanupPack where
  region : RegionName
  error : ErrorName
  baseline : Ledger
  actions : List ResourceId
  creditRemainder : Nat
  deriving DecidableEq

def sealPack (error : ErrorName) (frame : RegionFrame) : CleanupPack :=
  { region := frame.region
    error := error
    baseline := frame.baseline
    actions := frame.acquisitionLog
    creditRemainder := frame.creditRemainder }

theorem seal_is_path_specific (error : ErrorName) (frame : RegionFrame) :
    (sealPack error frame).actions = frame.acquisitionLog ∧
      (sealPack error frame).creditRemainder = frame.creditRemainder := by
  exact ⟨rfl, rfl⟩

/-- Opening changes sealed evidence into a linear capability.  The only other
    state is `consumed`, which deliberately contains no reusable pack. -/
inductive CleanupCapability where
  | opened (pack : CleanupPack)
  | consumed
  deriving DecidableEq

def quantOpen (requested : RegionName) (pack : CleanupPack) :
    Option CleanupCapability :=
  if requested = pack.region then some (.opened pack) else none

theorem quant_open_matching_region (pack : CleanupPack) :
    quantOpen pack.region pack = some (.opened pack) := by
  simp [quantOpen]

theorem quant_open_wrong_region (pack : CleanupPack) (requested : RegionName)
    (wrong : requested ≠ pack.region) : quantOpen requested pack = none := by
  simp [quantOpen, wrong]

structure DischargeResult where
  ledger : Ledger
  cleanupTrace : List ResourceId
  abandonedCredit : Nat
  capability : CleanupCapability
  deriving DecidableEq

/-- Discharge restores the baseline, emits reverse-acquisition (LIFO) cleanup,
    abandons exactly the sealed region-local credit, and consumes the pack. -/
def discharge : CleanupCapability → Option DischargeResult
  | .opened pack => some {
      ledger := pack.baseline
      cleanupTrace := pack.actions.reverse
      abandonedCredit := pack.creditRemainder
      capability := .consumed }
  | .consumed => none

theorem discharge_restores_region_baseline (pack : CleanupPack) :
    ∃ result, discharge (.opened pack) = some result ∧
      result.ledger = pack.baseline := by
  refine ⟨{
    ledger := pack.baseline
    cleanupTrace := pack.actions.reverse
    abandonedCredit := pack.creditRemainder
    capability := .consumed }, rfl, rfl⟩

theorem discharge_is_reverse_acquisition_order (pack : CleanupPack) :
    ∃ result, discharge (.opened pack) = some result ∧
      result.cleanupTrace = pack.actions.reverse := by
  refine ⟨{
    ledger := pack.baseline
    cleanupTrace := pack.actions.reverse
    abandonedCredit := pack.creditRemainder
    capability := .consumed }, rfl, rfl⟩

theorem discharge_releases_exactly_pack_resources (pack : CleanupPack)
    (resource : ResourceId) :
    resource ∈ pack.actions.reverse ↔ resource ∈ pack.actions := by
  simp

theorem discharge_abandons_exactly_region_credit (pack : CleanupPack) :
    ∃ result, discharge (.opened pack) = some result ∧
      result.abandonedCredit = pack.creditRemainder := by
  refine ⟨{
    ledger := pack.baseline
    cleanupTrace := pack.actions.reverse
    abandonedCredit := pack.creditRemainder
    capability := .consumed }, rfl, rfl⟩

theorem cleanup_capability_consumed_exactly_once (pack : CleanupPack) :
    ∃ result, discharge (.opened pack) = some result ∧
      result.capability = .consumed ∧ discharge result.capability = none := by
  refine ⟨{
    ledger := pack.baseline
    cleanupTrace := pack.actions.reverse
    abandonedCredit := pack.creditRemainder
    capability := .consumed }, rfl, rfl, rfl⟩

/-- A cleanup-free catch is legal precisely when neither live actions nor
    strict credit remain in the pack. -/
def CatchWithoutOpen (pack : CleanupPack) : Prop :=
  pack.actions = [] ∧ pack.creditRemainder = 0

theorem live_obligations_cannot_be_abandoned (pack : CleanupPack)
    (live : pack.actions ≠ []) : ¬CatchWithoutOpen pack := by
  intro accepted
  exact live accepted.1

theorem strict_credit_cannot_be_abandoned_on_normal_catch (pack : CleanupPack)
    (credit : pack.creditRemainder ≠ 0) : ¬CatchWithoutOpen pack := by
  intro accepted
  exact credit accepted.2

/-- Moving a resource to an error payload removes it from the cleanup pack. -/
def excludePayload (actions payload : List ResourceId) : List ResourceId :=
  actions.filter fun resource => !payload.contains resource

theorem payload_resource_is_excluded (actions payload : List ResourceId)
    (resource : ResourceId) (moved : resource ∈ payload) :
    resource ∉ excludePayload actions payload := by
  simp [excludePayload, moved]

theorem remaining_cleanup_resource_is_not_in_payload
    (actions payload : List ResourceId) (resource : ResourceId)
    (member : resource ∈ excludePayload actions payload) : resource ∉ payload := by
  simp only [excludePayload, List.mem_filter] at member
  simpa using member.2

/-- A failure after any initialized prefix seals exactly that prefix; resources
    never acquired on the path cannot enter its pack. -/
theorem partial_initialization_is_exact (region : RegionName) (error : ErrorName)
    (baseline initialized : Ledger) (credit : Nat) :
    (sealPack error {
      region := region
      baseline := baseline
      acquisitionLog := initialized
      creditRemainder := credit }).actions = initialized := by
  rfl

/-- Nested propagation discharges the inner pack before the outer pack, while
    preserving LIFO order independently inside each region. -/
def nestedCleanupOrder (inner outer : CleanupPack) : List ResourceId :=
  inner.actions.reverse ++ outer.actions.reverse

theorem nested_cleanup_order_is_deterministic (inner outer : CleanupPack) :
    nestedCleanupOrder inner outer =
      inner.actions.reverse ++ outer.actions.reverse := by
  rfl

/-! ## Q309 unreachability: sealed cleanup packs never overlap the error payload

In `crates/qcore-core/src/error_region.rs`, exiting an error region on an error
edge seals the popped frame into a `CleanupPack` and checks whether any resource
in `pack.cleanup_resources()` is also present in `exit.payload`, returning
`ErrorRegionError::ResourceInPayloadAndCleanupPack` (`Q309`) if so.

Below we formalize the resource-ownership state machine of `error_region.rs`
(`MachineState`, `MachineStep`, `execStep`, `execTrace`, `Reachable`) and prove
that `WellFormed` is an inductive invariant across all reachable states:

1. `payload` and `ledger` are disjoint.
2. Every resource in any active frame's `acquisitionLog` or in an open cleanup
   capability is live in `ledger`.
3. Active frame actions and any open cleanup capability contain no duplicate
   resource identities (`Nodup`), so removing one occurrence removes all and
   releasing one frame or capability never releases another's resource.
4. Any `sealedPack` carried on an uncaught error exit is disjoint from `payload`.

From (1) and (2) it follows immediately that whenever an error exits a region
and seals `pack := sealPack error frame`, no resource in `pack.actions` can be
in `payload`, so `checkQ309 (sealPack error frame) s.payload = false` on every
reachable state (`Q309` is a provably unreachable defensive backstop). -/

/-- Active state of the `error_region.rs` state machine projected onto resource
    ownership. `frames` is stored innermost-first (head = `frames.last()` in
    Rust). Credit/defer operations do not touch resource ownership, and
    `Branch` runs both arms from the same reachable state. -/
structure MachineState where
  ledger : Ledger
  payload : List ResourceId
  frames : List RegionFrame
  openCap : Option CleanupPack
  sealedPack : Option CleanupPack
  deriving DecidableEq

/-- Initial machine state for `analyze_error_regions`. -/
def MachineState.initial (initialLedger : Ledger) : MachineState :=
  { ledger := initialLedger
    payload := []
    frames := []
    openCap := none
    sealedPack := none }

/-- Resource actions across all active region frames (innermost-first). -/
def allFrameActions (frames : List RegionFrame) : List ResourceId :=
  frames.flatMap (fun f => f.acquisitionLog)

/-- Resource actions held by an open cleanup capability, if any. -/
def openCapActions : Option CleanupPack → List ResourceId
  | none => []
  | some pack => pack.actions

/-- Resource actions held by a sealed cleanup pack on an uncaught error exit. -/
def sealedPackActions : Option CleanupPack → List ResourceId
  | none => []
  | some pack => pack.actions

/-- Remove the first occurrence of `r` from a list of resource IDs, mirroring
    `Vec::position` + `Vec::remove` inside `remove_resource_action`. -/
def removeFirst (r : ResourceId) : List ResourceId → Option (List ResourceId)
  | [] => none
  | x :: xs =>
    if x = r then some xs
    else (removeFirst r xs).map (x :: ·)

/-- Remove the innermost cleanup action for `r` across active frames, mirroring
    `Analyzer::remove_resource_action`. -/
def removeFromFrames (r : ResourceId) : List RegionFrame → Option (List RegionFrame)
  | [] => none
  | f :: fs =>
    match removeFirst r f.acquisitionLog with
    | some log' => some ({ f with acquisitionLog := log' } :: fs)
    | none => (removeFromFrames r fs).map (f :: ·)

/-- Release one resource from the ledger, mirroring `ErrorLedger::release_public`. -/
def releaseLedger (r : ResourceId) (ledger : Ledger) : Ledger :=
  ledger.filter (fun x => decide (x ≠ r))

/-- Release a sequence of resources from the ledger, mirroring `Analyzer::run_actions`. -/
def releaseMany (rs : List ResourceId) (ledger : Ledger) : Ledger :=
  rs.foldl (fun l r => releaseLedger r l) ledger

/-- Executable model of the `Q309` defensive check in `error_region.rs`:
    returns `true` iff any resource in `pack.actions` also appears in `payload`. -/
def checkQ309 (pack : CleanupPack) (payload : List ResourceId) : Bool :=
  pack.actions.any (fun r => payload.contains r)

/-- Resource-affecting transitions of `crates/qcore-core/src/error_region.rs`. -/
inductive MachineStep where
  | acquire (resource : ResourceId)
  | drop (resource : ResourceId)
  | moveToErrorPayload (resource : ResourceId)
  | dropPayload (resource : ResourceId)
  | enterRegion (region : RegionName)
  | exitRegionNormal
  | exitRegionErrorUncaught (error : ErrorName)
  | exitRegionErrorCatch (error : ErrorName) (openPack : Bool)
  | discharge
  deriving DecidableEq

/-- Single-step transition function mirroring `Analyzer` in `error_region.rs`.
    Returns `none` when a guard rejects the transition (e.g. `DuplicateResourceIdentity`,
    `ResourceAlreadyLive`, `ResourceHeldByCleanupPack`, `ResourceHasNoCleanupAction`,
    `RethrowWithUndischargedCleanup`, `NestedPackNotDischarged`). -/
def execStep (s : MachineState) (step : MachineStep) : Option MachineState :=
  if s.sealedPack.isSome then
    none
  else
    match step with
    | .acquire r =>
      if s.payload.contains r || (openCapActions s.openCap).contains r || s.ledger.contains r then
        none
      else
        match s.frames with
        | [] => none
        | f :: rest =>
          some { s with
            ledger := s.ledger ++ [r]
            frames := { f with acquisitionLog := f.acquisitionLog ++ [r] } :: rest }
    | .drop r =>
      if (openCapActions s.openCap).contains r || !s.ledger.contains r then
        none
      else
        match removeFromFrames r s.frames with
        | none => none
        | some frames' =>
          some { s with
            ledger := releaseLedger r s.ledger
            frames := frames' }
    | .moveToErrorPayload r =>
      if (openCapActions s.openCap).contains r || !s.ledger.contains r || s.payload.contains r then
        none
      else
        match removeFromFrames r s.frames with
        | none => none
        | some frames' =>
          some { s with
            ledger := releaseLedger r s.ledger
            payload := r :: s.payload
            frames := frames' }
    | .dropPayload r =>
      if !s.payload.contains r then
        none
      else
        some { s with payload := s.payload.filter (fun x => decide (x ≠ r)) }
    | .enterRegion region =>
      some { s with
        frames := {
          region := region
          baseline := s.ledger
          acquisitionLog := []
          creditRemainder := 0 } :: s.frames }
    | .exitRegionNormal =>
      match s.frames with
      | [] => none
      | f :: rest =>
        some { s with
          ledger := releaseMany f.acquisitionLog.reverse s.ledger
          frames := rest }
    | .exitRegionErrorUncaught error =>
      if s.openCap.isSome then
        none
      else
        match s.frames with
        | [] => none
        | f :: rest =>
          some { s with
            frames := rest
            sealedPack := some (sealPack error f) }
    | .exitRegionErrorCatch error openPack =>
      if s.openCap.isSome then
        none
      else
        match s.frames with
        | [] => none
        | f :: rest =>
          let pack := sealPack error f
          if openPack then
            some { s with
              frames := rest
              openCap := some pack }
          else if pack.actions.isEmpty then
            some { s with frames := rest }
          else
            none
    | .discharge =>
      match s.openCap with
      | none => none
      | some pack =>
        some { s with
          ledger := releaseMany pack.actions.reverse s.ledger
          openCap := none }

/-- Execute a finite trace of steps from a starting state. -/
def execTrace (s : MachineState) : List MachineStep → Option MachineState
  | [] => some s
  | step :: rest =>
    match execStep s step with
    | none => none
    | some s' => execTrace s' rest

/-- Reflexive-transitive reachability from `MachineState.initial initialLedger`. -/
inductive Reachable (initialLedger : Ledger) : MachineState → Prop where
  | init : Reachable initialLedger (MachineState.initial initialLedger)
  | step {s s' : MachineState} {op : MachineStep} :
      Reachable initialLedger s →
      execStep s op = some s' →
      Reachable initialLedger s'

/-- Inductive resource-ownership invariant of the `error_region.rs` state machine. -/
structure WellFormed (s : MachineState) : Prop where
  payload_disjoint_ledger : ∀ r, r ∈ s.payload → r ∉ s.ledger
  frames_subset_ledger : ∀ r, r ∈ allFrameActions s.frames → r ∈ s.ledger
  openCap_subset_ledger : ∀ r, r ∈ openCapActions s.openCap → r ∈ s.ledger
  actions_nodup : (allFrameActions s.frames ++ openCapActions s.openCap).Nodup
  sealedPack_disjoint_payload : ∀ r, r ∈ sealedPackActions s.sealedPack → r ∉ s.payload

private theorem removeFirst_sublist {r : ResourceId} {xs ys : List ResourceId}
    (h : removeFirst r xs = some ys) : ys.Sublist xs := by
  induction xs generalizing ys with
  | nil => simp [removeFirst] at h
  | cons x xs ih =>
    unfold removeFirst at h
    split at h
    · cases h
      exact List.sublist_cons_self x xs
    · cases hrec : removeFirst r xs with
      | none => simp [hrec] at h
      | some zs =>
        simp [hrec] at h
        cases h
        exact List.Sublist.cons_cons x (ih hrec)

private theorem removeFirst_mem_source {r : ResourceId} {xs ys : List ResourceId}
    (h : removeFirst r xs = some ys) : r ∈ xs := by
  induction xs generalizing ys with
  | nil => simp [removeFirst] at h
  | cons x xs ih =>
    unfold removeFirst at h
    split at h
    · rename_i heq
      subst heq
      exact List.mem_cons_self
    · cases hrec : removeFirst r xs with
      | none => simp [hrec] at h
      | some zs =>
        exact List.mem_cons_of_mem x (ih hrec)

private theorem removeFirst_none_not_mem {r : ResourceId} {xs : List ResourceId}
    (h : removeFirst r xs = none) : r ∉ xs := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    unfold removeFirst at h
    split at h
    · cases h
    · rename_i hne
      cases hrec : removeFirst r xs with
      | none =>
        intro hmem
        cases hmem with
        | head => exact hne rfl
        | tail _ htail => exact ih hrec htail
      | some zs => simp [hrec] at h

private theorem removeFirst_not_mem_of_nodup {r : ResourceId} {xs ys : List ResourceId}
    (hnd : xs.Nodup) (h : removeFirst r xs = some ys) : r ∉ ys := by
  induction xs generalizing ys with
  | nil => simp [removeFirst] at h
  | cons x xs ih =>
    rw [List.nodup_cons] at hnd
    unfold removeFirst at h
    split at h
    · rename_i heq
      cases h
      subst heq
      exact hnd.1
    · rename_i hne
      cases hrec : removeFirst r xs with
      | none => simp [hrec] at h
      | some zs =>
        simp [hrec] at h
        cases h
        intro hmem
        cases hmem with
        | head => exact hne rfl
        | tail _ htail => exact ih hnd.2 hrec htail

private theorem removeFromFrames_sublist {r : ResourceId} {frames frames' : List RegionFrame}
    (h : removeFromFrames r frames = some frames') :
    (allFrameActions frames').Sublist (allFrameActions frames) := by
  induction frames generalizing frames' with
  | nil => simp [removeFromFrames] at h
  | cons f fs ih =>
    unfold removeFromFrames at h
    cases hrf : removeFirst r f.acquisitionLog with
    | some log' =>
      simp [hrf] at h
      cases h
      simp only [allFrameActions, List.flatMap_cons]
      exact (removeFirst_sublist hrf).append_right (allFrameActions fs)
    | none =>
      simp [hrf] at h
      cases hrec : removeFromFrames r fs with
      | none => simp [hrec] at h
      | some fs' =>
        simp [hrec] at h
        cases h
        simp only [allFrameActions, List.flatMap_cons]
        exact (ih hrec).append_left f.acquisitionLog

private theorem removeFromFrames_not_mem_of_nodup {r : ResourceId}
    {frames frames' : List RegionFrame}
    (hnd : (allFrameActions frames).Nodup)
    (h : removeFromFrames r frames = some frames') :
    r ∉ allFrameActions frames' := by
  induction frames generalizing frames' with
  | nil => simp [removeFromFrames] at h
  | cons f fs ih =>
    simp only [allFrameActions, List.flatMap_cons] at hnd
    rw [List.nodup_append] at hnd
    unfold removeFromFrames at h
    cases hrf : removeFirst r f.acquisitionLog with
    | some log' =>
      simp [hrf] at h
      cases h
      simp only [allFrameActions, List.flatMap_cons, List.mem_append, not_or]
      refine ⟨removeFirst_not_mem_of_nodup hnd.1 hrf, ?_⟩
      exact fun hmem => hnd.2.2 r (removeFirst_mem_source hrf) r hmem rfl
    | none =>
      simp [hrf] at h
      cases hrec : removeFromFrames r fs with
      | none => simp [hrec] at h
      | some fs' =>
        simp [hrec] at h
        cases h
        simp only [allFrameActions, List.flatMap_cons, List.mem_append, not_or]
        exact ⟨removeFirst_none_not_mem hrf, ih hnd.2.1 hrec⟩

private theorem mem_releaseLedger {x r : ResourceId} {ledger : Ledger} :
    x ∈ releaseLedger r ledger ↔ x ∈ ledger ∧ x ≠ r := by
  simp [releaseLedger]

private theorem mem_releaseMany {x : ResourceId} {rs : List ResourceId} {ledger : Ledger} :
    x ∈ releaseMany rs ledger ↔ x ∈ ledger ∧ x ∉ rs := by
  induction rs generalizing ledger with
  | nil => simp [releaseMany]
  | cons r rs ih =>
    simp only [releaseMany, List.foldl_cons] at ih ⊢
    rw [ih, mem_releaseLedger, List.mem_cons, not_or]
    constructor
    · rintro ⟨⟨hl, hne⟩, hnot⟩
      exact ⟨hl, hne, hnot⟩
    · rintro ⟨hl, hne, hnot⟩
      exact ⟨⟨hl, hne⟩, hnot⟩

private theorem mem_allFrameActions_cons {x : ResourceId} {f : RegionFrame} {rest : List RegionFrame} :
    x ∈ allFrameActions (f :: rest) ↔ x ∈ f.acquisitionLog ∨ x ∈ allFrameActions rest := by
  simp [allFrameActions]

private theorem wellFormed_initial (initialLedger : Ledger) :
    WellFormed (MachineState.initial initialLedger) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro r hr; simp [MachineState.initial] at hr
  · intro r hr; simp [MachineState.initial, allFrameActions] at hr
  · intro r hr; simp [MachineState.initial, openCapActions] at hr
  · simp [MachineState.initial, allFrameActions, openCapActions]
  · intro r hr; simp [MachineState.initial, sealedPackActions] at hr

private theorem wellFormed_step {s s' : MachineState} {op : MachineStep}
    (hwf : WellFormed s) (hstep : execStep s op = some s') :
    WellFormed s' := by
  unfold execStep at hstep
  split at hstep
  · contradiction
  · rename_i hNotSealed
    have hSealedNone : s.sealedPack = none := by
      cases hsp : s.sealedPack with
      | none => rfl
      | some _ => simp [hsp] at hNotSealed
    cases op with
    | acquire r =>
      dsimp only at hstep
      split at hstep
      · contradiction
      · rename_i hGuard
        simp only [Bool.or_eq_true, List.contains_eq_mem, decide_eq_true_eq, not_or] at hGuard
        obtain ⟨⟨hNotPayload, hNotOpen⟩, hNotLedger⟩ := hGuard
        cases hFrames : s.frames with
        | nil => simp [hFrames] at hstep
        | cons f rest =>
          simp [hFrames] at hstep
          cases hstep
          have hNotFrames : r ∉ allFrameActions s.frames :=
            fun hmem => hNotLedger (hwf.frames_subset_ledger r hmem)
          have hActionsEq :
              allFrameActions ({ f with acquisitionLog := f.acquisitionLog ++ [r] } :: rest) =
                f.acquisitionLog ++ (r :: allFrameActions rest) := by
            simp [allFrameActions, List.append_assoc]
          refine ⟨?_, ?_, ?_, ?_, ?_⟩
          · intro x hx hmem
            simp only [List.mem_append, List.mem_singleton] at hmem
            cases hmem with
            | inl hl => exact hwf.payload_disjoint_ledger x hx hl
            | inr heq => exact hNotPayload (heq ▸ hx)
          · intro x hx
            rw [hActionsEq] at hx
            simp only [List.mem_append, List.mem_cons] at hx
            rcases hx with hf | rfl | hrest
            · exact List.mem_append_left [r]
                (hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inl hf)))
            · exact List.mem_append_right s.ledger (List.mem_singleton.mpr rfl)
            · exact List.mem_append_left [r]
                (hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inr hrest)))
          · intro x hx
            exact List.mem_append_left [r] (hwf.openCap_subset_ledger x hx)
          · dsimp only
            rw [hActionsEq, List.append_assoc, List.cons_append]
            have hndOrig : (f.acquisitionLog ++ (allFrameActions rest ++ openCapActions s.openCap)).Nodup := by
              have hnd := hwf.actions_nodup
              simp only [hFrames, allFrameActions, List.flatMap_cons, List.append_assoc] at hnd
              exact hnd
            rw [List.nodup_append] at hndOrig ⊢
            refine ⟨hndOrig.1, ?_, ?_⟩
            · rw [List.nodup_cons]
              refine ⟨?_, hndOrig.2.1⟩
              simp only [List.mem_append, not_or]
              exact ⟨fun hmem => hNotFrames (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inr hmem)), hNotOpen⟩
            · intro a ha b hb
              cases hb with
              | head =>
                intro heq
                subst heq
                exact hNotFrames (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inl ha))
              | tail _ htail =>
                exact hndOrig.2.2 a ha b htail
          · intro x hx
            exact hwf.sealedPack_disjoint_payload x hx
    | drop r =>
      dsimp only at hstep
      split at hstep
      · contradiction
      · rename_i hGuard
        simp only [Bool.or_eq_true, Bool.not_eq_true', List.contains_eq_mem,
          decide_eq_true_eq, decide_eq_false_iff_not, not_or] at hGuard
        obtain ⟨hNotOpen, _hInLedger⟩ := hGuard
        cases hrf : removeFromFrames r s.frames with
        | none => simp [hrf] at hstep
        | some frames' =>
          simp [hrf] at hstep
          cases hstep
          have hSub := removeFromFrames_sublist hrf
          have hndFrames : (allFrameActions s.frames).Nodup :=
            (List.nodup_append.mp hwf.actions_nodup).1
          have hNotInFrames' := removeFromFrames_not_mem_of_nodup hndFrames hrf
          refine ⟨?_, ?_, ?_, ?_, ?_⟩
          · intro x hx hmem
            exact hwf.payload_disjoint_ledger x hx (mem_releaseLedger.mp hmem).1
          · intro x hx
            refine mem_releaseLedger.mpr ⟨hwf.frames_subset_ledger x (hSub.subset hx), ?_⟩
            intro heq
            exact hNotInFrames' (heq ▸ hx)
          · intro x hx
            refine mem_releaseLedger.mpr ⟨hwf.openCap_subset_ledger x hx, ?_⟩
            intro heq
            exact hNotOpen (heq ▸ hx)
          · exact hwf.actions_nodup.sublist (hSub.append_right (openCapActions s.openCap))
          · intro x hx
            exact hwf.sealedPack_disjoint_payload x hx
    | moveToErrorPayload r =>
      dsimp only at hstep
      split at hstep
      · contradiction
      · rename_i hGuard
        simp only [Bool.or_eq_true, Bool.not_eq_true', List.contains_eq_mem,
          decide_eq_true_eq, decide_eq_false_iff_not, not_or] at hGuard
        obtain ⟨⟨hNotOpen, _hInLedger⟩, _hNotPayload⟩ := hGuard
        cases hrf : removeFromFrames r s.frames with
        | none => simp [hrf] at hstep
        | some frames' =>
          simp [hrf] at hstep
          cases hstep
          have hSub := removeFromFrames_sublist hrf
          have hndFrames : (allFrameActions s.frames).Nodup :=
            (List.nodup_append.mp hwf.actions_nodup).1
          have hNotInFrames' := removeFromFrames_not_mem_of_nodup hndFrames hrf
          refine ⟨?_, ?_, ?_, ?_, ?_⟩
          · intro x hx hmem
            rw [mem_releaseLedger] at hmem
            cases hx with
            | head => exact hmem.2 rfl
            | tail _ htail => exact hwf.payload_disjoint_ledger x htail hmem.1
          · intro x hx
            refine mem_releaseLedger.mpr ⟨hwf.frames_subset_ledger x (hSub.subset hx), ?_⟩
            intro heq
            exact hNotInFrames' (heq ▸ hx)
          · intro x hx
            refine mem_releaseLedger.mpr ⟨hwf.openCap_subset_ledger x hx, ?_⟩
            intro heq
            exact hNotOpen (heq ▸ hx)
          · exact hwf.actions_nodup.sublist (hSub.append_right (openCapActions s.openCap))
          · intro x hx
            simp [hSealedNone, sealedPackActions] at hx
    | dropPayload r =>
      dsimp only at hstep
      split at hstep
      · contradiction
      · cases hstep
        refine ⟨?_, hwf.frames_subset_ledger, hwf.openCap_subset_ledger, hwf.actions_nodup, ?_⟩
        · intro x hx
          exact hwf.payload_disjoint_ledger x (List.mem_filter.mp hx).1
        · intro x hx
          simp [hSealedNone, sealedPackActions] at hx
    | enterRegion region =>
      cases hstep
      refine ⟨hwf.payload_disjoint_ledger, ?_, hwf.openCap_subset_ledger, ?_,
        hwf.sealedPack_disjoint_payload⟩
      · intro x hx
        simp only [allFrameActions, List.flatMap_cons, List.nil_append] at hx
        exact hwf.frames_subset_ledger x hx
      · simp only [allFrameActions, List.flatMap_cons, List.nil_append]
        exact hwf.actions_nodup
    | exitRegionNormal =>
      cases hFrames : s.frames with
      | nil => simp [hFrames] at hstep
      | cons f rest =>
        simp [hFrames] at hstep
        cases hstep
        have hnd := hwf.actions_nodup
        simp only [hFrames, allFrameActions, List.flatMap_cons, List.append_assoc] at hnd
        rw [List.nodup_append] at hnd
        refine ⟨?_, ?_, ?_, hnd.2.1, hwf.sealedPack_disjoint_payload⟩
        · intro x hx hmem
          exact hwf.payload_disjoint_ledger x hx (mem_releaseMany.mp hmem).1
        · intro x hx
          dsimp only at hx
          refine mem_releaseMany.mpr
            ⟨hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inr hx)), ?_⟩
          rw [List.mem_reverse]
          intro hf
          exact hnd.2.2 x hf x (List.mem_append_left _ hx) rfl
        · intro x hx
          refine mem_releaseMany.mpr ⟨hwf.openCap_subset_ledger x hx, ?_⟩
          rw [List.mem_reverse]
          intro hf
          exact hnd.2.2 x hf x (List.mem_append_right _ hx) rfl
    | exitRegionErrorUncaught error =>
      dsimp only at hstep
      split at hstep
      · contradiction
      · rename_i hNotOpen
        have hOpenNone : s.openCap = none := by
          cases hoc : s.openCap with
          | none => rfl
          | some _ => simp [hoc] at hNotOpen
        cases hFrames : s.frames with
        | nil => simp [hFrames] at hstep
        | cons f rest =>
          simp [hFrames] at hstep
          cases hstep
          have hnd := hwf.actions_nodup
          simp only [hFrames, allFrameActions, List.flatMap_cons, hOpenNone, openCapActions,
            List.append_nil] at hnd
          refine ⟨hwf.payload_disjoint_ledger, ?_, ?_, ?_, ?_⟩
          · intro x hx
            dsimp only at hx
            exact hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inr hx))
          · intro x hx
            simp [hOpenNone, openCapActions] at hx
          · simp only [hOpenNone, openCapActions, List.append_nil]
            exact (List.nodup_append.mp hnd).2.1
          · intro x hx hPayload
            simp only [sealedPackActions, sealPack] at hx
            have hInLedger := hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inl hx))
            exact hwf.payload_disjoint_ledger x hPayload hInLedger
    | exitRegionErrorCatch error openPack =>
      dsimp only at hstep
      split at hstep
      · contradiction
      · rename_i hNotOpen
        have hOpenNone : s.openCap = none := by
          cases hoc : s.openCap with
          | none => rfl
          | some _ => simp [hoc] at hNotOpen
        cases hFrames : s.frames with
        | nil => simp [hFrames] at hstep
        | cons f rest =>
          simp [hFrames] at hstep
          have hnd := hwf.actions_nodup
          simp only [hFrames, allFrameActions, List.flatMap_cons, hOpenNone, openCapActions,
            List.append_nil] at hnd
          cases openPack with
          | true =>
            simp at hstep
            cases hstep
            refine ⟨hwf.payload_disjoint_ledger, ?_, ?_, ?_, ?_⟩
            · intro x hx
              dsimp only at hx
              exact hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inr hx))
            · intro x hx
              simp only [openCapActions, sealPack] at hx
              exact hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inl hx))
            · simp only [openCapActions, sealPack]
              rw [List.nodup_append] at hnd ⊢
              refine ⟨hnd.2.1, hnd.1, ?_⟩
              intro a ha b hb heq
              exact hnd.2.2 b hb a ha heq.symm
            · intro x hx
              simp [hSealedNone, sealedPackActions] at hx
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte] at hstep
            split at hstep
            · cases hstep
              refine ⟨hwf.payload_disjoint_ledger, ?_, ?_, ?_, ?_⟩
              · intro x hx
                dsimp only at hx
                exact hwf.frames_subset_ledger x (by rw [hFrames]; exact mem_allFrameActions_cons.mpr (Or.inr hx))
              · intro x hx
                simp [hOpenNone, openCapActions] at hx
              · simp only [hOpenNone, openCapActions, List.append_nil]
                exact (List.nodup_append.mp hnd).2.1
              · intro x hx
                simp [hSealedNone, sealedPackActions] at hx
            · contradiction
    | discharge =>
      cases hoc : s.openCap with
      | none => simp [hoc] at hstep
      | some pack =>
        simp [hoc] at hstep
        cases hstep
        have hnd := hwf.actions_nodup
        simp only [hoc, openCapActions] at hnd
        rw [List.nodup_append] at hnd
        refine ⟨?_, ?_, ?_, ?_, hwf.sealedPack_disjoint_payload⟩
        · intro x hx hmem
          exact hwf.payload_disjoint_ledger x hx (mem_releaseMany.mp hmem).1
        · intro x hx
          refine mem_releaseMany.mpr ⟨hwf.frames_subset_ledger x hx, ?_⟩
          rw [List.mem_reverse]
          intro hpack
          exact hnd.2.2 x hx x hpack rfl
        · intro x hx
          simp [openCapActions] at hx
        · simp only [openCapActions, List.append_nil]
          exact hnd.1

/-- Every reachable state of the `error_region.rs` state machine is well-formed. -/
theorem reachable_wellFormed {initialLedger : Ledger} {s : MachineState}
    (hReach : Reachable initialLedger s) : WellFormed s := by
  induction hReach with
  | init => exact wellFormed_initial initialLedger
  | step _ hstep ih => exact wellFormed_step ih hstep

/-- Every finite trace starting from `MachineState.initial` reaches a `Reachable` state. -/
theorem execTrace_reachable {initialLedger : Ledger} {s : MachineState}
    {trace : List MachineStep}
    (hTrace : execTrace (MachineState.initial initialLedger) trace = some s) :
    Reachable initialLedger s := by
  suffices ∀ s0 s1 tr, Reachable initialLedger s0 → execTrace s0 tr = some s1 →
      Reachable initialLedger s1 from
    this (MachineState.initial initialLedger) s trace .init hTrace
  intro s0 s1 tr
  induction tr generalizing s0 with
  | nil =>
    intro hR hT
    simp [execTrace] at hT
    exact hT ▸ hR
  | cons op rest ih =>
    intro hR hT
    unfold execTrace at hT
    cases hstep : execStep s0 op with
    | none => simp [hstep] at hT
    | some sMid =>
      simp [hstep] at hT
      exact ih sMid (.step hR hstep) hT

/-- Q309 unreachability (top frame being sealed): in any reachable state whose
    top frame is sealed into a `CleanupPack` on an error exit, no resource in
    the sealed pack is in the error payload. -/
theorem q309_sealed_pack_disjoint_from_payload
    {initialLedger : Ledger} {s : MachineState} {frame : RegionFrame}
    {rest : List RegionFrame} {error : ErrorName}
    (hReach : Reachable initialLedger s)
    (hFrames : s.frames = frame :: rest) :
    ∀ r, r ∈ (sealPack error frame).actions → r ∉ s.payload := by
  have hwf := reachable_wellFormed hReach
  intro r hr hPayload
  simp only [sealPack] at hr
  have hInLedger := hwf.frames_subset_ledger r (by simp [hFrames, allFrameActions, hr])
  exact hwf.payload_disjoint_ledger r hPayload hInLedger

/-- Q309 check unreachability (computable form): `checkQ309` always returns
    `false` when sealing the top frame of any reachable state. -/
theorem q309_check_always_false
    {initialLedger : Ledger} {s : MachineState} {frame : RegionFrame}
    {rest : List RegionFrame} {error : ErrorName}
    (hReach : Reachable initialLedger s)
    (hFrames : s.frames = frame :: rest) :
    checkQ309 (sealPack error frame) s.payload = false := by
  simp only [checkQ309, List.any_eq_false, List.contains_eq_mem, decide_eq_true_eq]
  exact q309_sealed_pack_disjoint_from_payload hReach hFrames

/-- Any sealed cleanup pack carried on an uncaught error exit is disjoint from
    the error payload. -/
theorem reachable_sealed_pack_disjoint_from_payload
    {initialLedger : Ledger} {s : MachineState} {pack : CleanupPack}
    (hReach : Reachable initialLedger s)
    (hPack : s.sealedPack = some pack) :
    ∀ r, r ∈ pack.actions → r ∉ s.payload := by
  have hwf := reachable_wellFormed hReach
  intro r hr
  exact hwf.sealedPack_disjoint_payload r (by simp [hPack, sealedPackActions, hr])

/-- Any open cleanup capability is disjoint from the error payload. -/
theorem reachable_open_cap_disjoint_from_payload
    {initialLedger : Ledger} {s : MachineState} {pack : CleanupPack}
    (hReach : Reachable initialLedger s)
    (hCap : s.openCap = some pack) :
    ∀ r, r ∈ pack.actions → r ∉ s.payload := by
  have hwf := reachable_wellFormed hReach
  intro r hr hPayload
  have hInLedger := hwf.openCap_subset_ledger r (by simp [hCap, openCapActions, hr])
  exact hwf.payload_disjoint_ledger r hPayload hInLedger

/-! ### Rust–Lean binding vectors for `ERROR-REGION-Q309-WITNESS`

These concrete vectors mirror the Rust tests in
`crates/qcore-core/tests/unit/error_region.rs`:
1. Moving resource `1` to payload and attempting re-acquisition is rejected
   before reaching `Q309`.
2. Moving resource `1` to payload, dropping it from payload, re-acquiring it,
   and exiting on error seals `[1]` with empty payload (`checkQ309 = false`).
3. Nested regions where the inner region moves outer resource `1` to payload,
   catches and discharges `2`, and the outer region then exits on error:
   outer's sealed pack is `[]` and payload is `[1]` (`checkQ309 = false`).
4. While a catch handler holds an open capability for resource `1`, moving `1`
   to payload and re-acquiring `1` are both rejected. -/

theorem q309_vector_reacquire_in_payload_rejected :
    execTrace (MachineState.initial [])
      [.enterRegion 1, .acquire 1, .moveToErrorPayload 1, .acquire 1] = none := by
  rfl

theorem q309_vector_drop_payload_then_reacquire_disjoint :
    ∃ s pack,
      execTrace (MachineState.initial [])
        [.enterRegion 1, .acquire 1, .moveToErrorPayload 1, .dropPayload 1,
         .acquire 1, .exitRegionErrorUncaught 10] = some s ∧
      s.sealedPack = some pack ∧
      pack.actions = [1] ∧
      s.payload = [] ∧
      checkQ309 pack s.payload = false := by
  refine ⟨{
    ledger := [1]
    payload := []
    frames := []
    openCap := none
    sealedPack := some {
      region := 1
      error := 10
      baseline := []
      actions := [1]
      creditRemainder := 0 } }, {
    region := 1
    error := 10
    baseline := []
    actions := [1]
    creditRemainder := 0 }, rfl, rfl, rfl, rfl, rfl⟩

theorem q309_vector_nested_outer_move_to_payload_disjoint :
    ∃ s pack,
      execTrace (MachineState.initial [])
        [.enterRegion 1, .acquire 1,
         .enterRegion 2, .acquire 2, .moveToErrorPayload 1,
         .exitRegionErrorCatch 10 true, .discharge,
         .exitRegionErrorUncaught 20] = some s ∧
      s.sealedPack = some pack ∧
      pack.actions = [] ∧
      s.payload = [1] ∧
      checkQ309 pack s.payload = false := by
  refine ⟨{
    ledger := []
    payload := [1]
    frames := []
    openCap := none
    sealedPack := some {
      region := 1
      error := 20
      baseline := []
      actions := []
      creditRemainder := 0 } }, {
    region := 1
    error := 20
    baseline := []
    actions := []
    creditRemainder := 0 }, rfl, rfl, rfl, rfl, rfl⟩

theorem q309_vector_open_cap_blocks_payload_move_and_reacquire :
    execTrace (MachineState.initial [])
      [.enterRegion 1, .acquire 1, .exitRegionErrorCatch 10 true,
       .moveToErrorPayload 1] = none ∧
    execTrace (MachineState.initial [])
      [.enterRegion 1, .acquire 1, .exitRegionErrorCatch 10 true,
       .acquire 1] = none := by
  exact ⟨rfl, rfl⟩

end QCore.ErrorRegion
