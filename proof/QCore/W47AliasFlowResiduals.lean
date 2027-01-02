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
# Unknown-alias flow residuals fail closed whenever a required flow fact is absent (card `W47-ALIAS-FLOW-RESIDUALS`)

Formalizes the fail-closed conformance boundary for `W47-ALIAS-FLOW-RESIDUALS`:
whenever an alias leaf lacks a proved flow fact in the projection or an
obligation is unstated in the C source — missing pointer binding, `unknown`
alias flag, ambiguous multi-target join, unguarded nullable binding at a
non-null position, non-identity derivation, non-live or unresolved-effect site,
undischarged peer release, or poisoning by an earlier refusal — the gateway
retains `UnknownAlias` (`AnalysisStatus.unknown`, never `AnalysisStatus.safe`).

Conversely, when the projection establishes exact alias flow (a single live,
non-unknown, identity-derived target that satisfies nullability with no
undischarged peer release and no prior poisoning refusal), the alias leaf
discharges cleanly (`AnalysisStatus.safe`).

Also models `legacy_joined_provenance::{release_site, finish_release}`:
conditional provenance may settle a released site's disposition (preventing a
false `Leak` accusation) only when the provenance facts name the variable at
the site and all seven `SitePremise` checks pass, while **always preserving**
the `UnknownAlias` diagnostic so the enclosing function never falsely promotes
to `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
  (`resource_action`, `require_live_resource`, `require_unaliased_reads`,
   `refine_pointer_null`, `derived_custody_refusal`, `LegacyInstruction::Alias`)
* `crates/qcore-c-gateway/src/legacy_joined_provenance.rs`
  (`Facts::join`, `Facts::step`, `fixed_point`, `release_site`,
   `site_premise_blockers`, `finish_release`)
* `crates/qcore-c-gateway/src/legacy_verdict.rs`
  (`diagnostic_verdict`, `classify`, `unit_status`)
* `crates/qcore-c-gateway/tests/w47_alias_flow_residuals.rs`
-/

namespace QCore.W47AliasFlowResiduals

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

/-- Diagnostic classes relevant to alias-flow classification (`legacy_verdict.rs`). -/
inductive DiagnosticKind where
  | unknownAlias
  | unsupported
  | custodyViolation
  deriving DecidableEq, Repr

/-- Per-diagnostic verdict contribution (`legacy_verdict::diagnostic_verdict`). -/
def diagnosticStatus : DiagnosticKind → AnalysisStatus
  | .unknownAlias => .unknown
  | .unsupported => .unknown
  | .custodyViolation => .unsafe_

/-- Fold of diagnostics into a function status (`legacy_verdict::classify`). -/
def classifyDiagnostics : List DiagnosticKind → AnalysisStatus
  | [] => .safe
  | d :: ds => joinStatus (diagnosticStatus d) (classifyDiagnostics ds)

theorem classifyDiagnostics_unknownAlias_never_safe
    (ds : List DiagnosticKind) (h : DiagnosticKind.unknownAlias ∈ ds) :
    classifyDiagnostics ds ≠ .safe := by
  induction ds with
  | nil => cases h
  | cons d rest ih =>
    simp only [classifyDiagnostics]
    cases h with
    | head =>
      simpa [diagnosticStatus] using joinStatus_unknown_left_never_safe (classifyDiagnostics rest)
    | tail _ hmem =>
      have hne := ih hmem
      cases hd : diagnosticStatus d <;> cases hr : classifyDiagnostics rest <;> simp_all [joinStatus, statusRank]

/-! ## 2. Abstract alias binding and flow facts -/

/-- Cardinality classification of `AbstractPointer.targets` in `legacy_transfer.rs`. -/
inductive TargetSet where
  /-- `targets.is_empty()` -/
  | empty
  /-- `targets.len() == 1` (single exact acquisition identity) -/
  | singleton (site : Nat)
  /-- `targets.len() > 1` (ambiguous join across multiple acquisition identities) -/
  | ambiguous
  deriving DecidableEq, Repr

/-- Mirror of `Derivation` in `legacy_transfer.rs`. -/
inductive Derivation where
  | identity
  | derived
  | mixed
  deriving DecidableEq, Repr

/-- Mirror of `AbstractPointer` plus its target site's liveness/resolution state. -/
structure AliasBinding where
  targets : TargetSet
  unknown : Bool
  mayBeNull : Bool
  derivation : Derivation
  /-- `true` iff every target site is `LIVE`, not in `unresolved_effect_sites`,
      and not in `nullable_sites` (when non-null is required). -/
  siteLive : Bool
  deriving DecidableEq, Repr

/-- Full flow-fact context at an alias leaf in `legacy_transfer.rs`. -/
structure AliasFlowLeaf where
  /-- `state.pointers.get(source)`: `none` when the projection has no binding. -/
  binding : Option AliasBinding
  /-- Whether the contract position accepts a null pointer (`nullable = true`). -/
  nullableContract : Bool
  /-- `true` when `require_unaliased_reads` finds a released peer with no
      provenance, pointer-inequality guard, or released-here discharge. -/
  peerReleasedUndischarged : Bool
  /-- `true` when an earlier unsupported/refused statement poisoned the path
      between a null test and this leaf. -/
  priorRefusalPoisoned : Bool
  deriving DecidableEq, Repr

/-- Outcome of checking an alias leaf. -/
inductive AliasOutcome where
  | discharged
  | unknownAlias
  deriving DecidableEq, Repr

/-- Verdict contribution of an alias-leaf outcome. -/
def outcomeStatus : AliasOutcome → AnalysisStatus
  | .discharged => .safe
  | .unknownAlias => .unknown

/-- Exact flow-fact predicate required for an alias leaf to discharge cleanly. -/
def hasProvedExactAliasFlow (f : AliasFlowLeaf) : Bool :=
  match f.binding with
  | none => false
  | some b =>
    !b.unknown
      && b.derivation == .identity
      && (match b.targets with | .singleton _ => true | _ => false)
      && b.siteLive
      && (f.nullableContract || !b.mayBeNull)
      && !f.peerReleasedUndischarged
      && !f.priorRefusalPoisoned

/-- Fail-closed alias-leaf decision (`resource_action` / `require_live_resource` /
    `require_unaliased_reads`). -/
def evaluateAliasLeaf (f : AliasFlowLeaf) : AliasOutcome :=
  if hasProvedExactAliasFlow f then .discharged else .unknownAlias

/-! ## 3. Core soundness and fail-closed theorems -/

theorem evaluateAliasLeaf_discharged_iff (f : AliasFlowLeaf) :
    evaluateAliasLeaf f = .discharged ↔ hasProvedExactAliasFlow f = true := by
  unfold evaluateAliasLeaf
  cases h : hasProvedExactAliasFlow f <;> simp

theorem evaluateAliasLeaf_unknownAlias_iff (f : AliasFlowLeaf) :
    evaluateAliasLeaf f = .unknownAlias ↔ hasProvedExactAliasFlow f = false := by
  unfold evaluateAliasLeaf
  cases h : hasProvedExactAliasFlow f <;> simp

theorem exact_alias_flow_discharges_safe (f : AliasFlowLeaf)
    (h : hasProvedExactAliasFlow f = true) :
    evaluateAliasLeaf f = .discharged ∧ outcomeStatus (evaluateAliasLeaf f) = .safe := by
  simp [evaluateAliasLeaf, outcomeStatus, h]

theorem unproved_flow_forces_unknownAlias (f : AliasFlowLeaf)
    (h : hasProvedExactAliasFlow f = false) :
    evaluateAliasLeaf f = .unknownAlias
      ∧ outcomeStatus (evaluateAliasLeaf f) = .unknown
      ∧ outcomeStatus (evaluateAliasLeaf f) ≠ .safe := by
  simp [evaluateAliasLeaf, outcomeStatus, h]

theorem missing_binding_forces_unknownAlias (f : AliasFlowLeaf)
    (h : f.binding = none) :
    evaluateAliasLeaf f = .unknownAlias ∧ outcomeStatus (evaluateAliasLeaf f) ≠ .safe := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, outcomeStatus, h]

theorem unknown_flag_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (hu : b.unknown = true) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hu]

theorem ambiguous_targets_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (ht : b.targets = .ambiguous) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, ht]

theorem empty_targets_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (ht : b.targets = .empty) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, ht]

theorem may_be_null_nonnull_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (hn : b.mayBeNull = true) (hc : f.nullableContract = false) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hn, hc]

theorem derived_pointer_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (hd : b.derivation = .derived) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hd]

theorem mixed_derivation_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (hd : b.derivation = .mixed) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hd]

theorem non_live_site_forces_unknownAlias (f : AliasFlowLeaf) (b : AliasBinding)
    (hb : f.binding = some b) (hl : b.siteLive = false) :
    evaluateAliasLeaf f = .unknownAlias := by
  simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hl]

theorem peer_released_undischarged_forces_unknownAlias (f : AliasFlowLeaf)
    (hp : f.peerReleasedUndischarged = true) :
    evaluateAliasLeaf f = .unknownAlias := by
  cases hb : f.binding <;> simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hp]

theorem prior_refusal_poisoned_forces_unknownAlias (f : AliasFlowLeaf)
    (hp : f.priorRefusalPoisoned = true) :
    evaluateAliasLeaf f = .unknownAlias := by
  cases hb : f.binding <;> simp [evaluateAliasLeaf, hasProvedExactAliasFlow, hb, hp]

theorem enclosing_function_with_unproved_leaf_never_safe
    (otherStatus : AnalysisStatus) (f : AliasFlowLeaf)
    (h : hasProvedExactAliasFlow f = false) :
    joinStatus otherStatus (outcomeStatus (evaluateAliasLeaf f)) ≠ .safe := by
  have ⟨_, hs, _⟩ := unproved_flow_forces_unknownAlias f h
  rw [hs]
  exact joinStatus_unknown_never_safe otherStatus

/-! ## 4. Null-test branch refinement (`refine_pointer_null`) -/

/-- Mirror of `PointerRefinement` in `legacy_transfer.rs`. -/
inductive PointerRefinement where
  | refined
  | infeasible
  | unknown
  deriving DecidableEq, Repr

/-- Mirror of `refine_pointer_null` on a tracked binding: mixed derivation,
    `unknown`, or ambiguous multi-target bindings always return `.unknown`,
    causing the work list to mark `unmodeled = true` and emit `UnknownAlias`. -/
def evaluateNullBranch (b : AliasBinding) : PointerRefinement :=
  match b.derivation with
  | .mixed => .unknown
  | .derived => .refined
  | .identity =>
    if b.unknown then .unknown
    else
      match b.targets with
      | .ambiguous => .unknown
      | .singleton _ => .refined
      | .empty => .refined

theorem null_branch_unknown_or_ambiguous_or_mixed (b : AliasBinding)
    (h : b.derivation = .mixed
      ∨ (b.derivation = .identity ∧ (b.unknown = true ∨ b.targets = .ambiguous))) :
    evaluateNullBranch b = .unknown := by
  rcases h with hmix | ⟨hid, hor⟩
  · simp [evaluateNullBranch, hmix]
  · rcases hor with hu | ha
    · simp [evaluateNullBranch, hid, hu]
    · cases hu : b.unknown <;> simp [evaluateNullBranch, hid, hu, ha]

theorem null_branch_exact_identity_refines (b : AliasBinding) (site : Nat)
    (hd : b.derivation = .identity) (hu : b.unknown = false) (ht : b.targets = .singleton site) :
    evaluateNullBranch b = .refined := by
  simp [evaluateNullBranch, hd, hu, ht]

/-! ## 5. Joined-provenance conditional release (`legacy_joined_provenance.rs`) -/

/-- Inputs to `legacy_joined_provenance::{release_site, finish_release}`:
    an `unknown`, non-null, single-target pointer released by a plain shallow call. -/
structure ConditionalReleaseInput where
  pointerUnknown : Bool
  pointerMayBeNull : Bool
  targets : TargetSet
  /-- `facts.get(&site).is_some_and(|names| names.contains(source))` -/
  namedByProvenance : Bool
  /-- Remaining six `SitePremise` checks (`NotLive`, `NullableSite`,
      `UnresolvedEffect`, `Contained`, `FieldLinks`, `ConditionalReplacements`). -/
  otherSixPremisesHold : Bool
  /-- `finish_release` requires the sole local diagnostic to be `UnknownAlias`
      for `source`. -/
  soleUnknownAliasDiagnostic : Bool
  deriving DecidableEq, Repr

/-- Output of `legacy_joined_provenance::finish_release`:
    even when `siteSettledReleased = true`, `unknownAliasRetained` is **always**
    `true`, so the function status stays `.unknown` and never becomes `.safe`. -/
structure ConditionalReleaseResult where
  siteSettledReleased : Bool
  unknownAliasRetained : Bool
  deriving DecidableEq, Repr

/-- Mirror of `release_site` + `finish_release` in `legacy_joined_provenance.rs`. -/
def evaluateConditionalRelease (r : ConditionalReleaseInput) : ConditionalReleaseResult :=
  let singleTarget := match r.targets with | .singleton _ => true | _ => false
  let candidateOk :=
    r.pointerUnknown
      && !r.pointerMayBeNull
      && singleTarget
      && r.namedByProvenance
      && r.otherSixPremisesHold
  { siteSettledReleased := candidateOk && r.soleUnknownAliasDiagnostic
  , unknownAliasRetained := true }

/-- Verdict contributed by a conditional release node (always `.unknown` because
    `finish_release` never removes `UnknownAlias` from `local`). -/
def conditionalReleaseStatus (r : ConditionalReleaseInput) : AnalysisStatus :=
  if (evaluateConditionalRelease r).unknownAliasRetained then .unknown else .safe

theorem conditional_release_always_retains_unknownAlias (r : ConditionalReleaseInput) :
    (evaluateConditionalRelease r).unknownAliasRetained = true
      ∧ conditionalReleaseStatus r = .unknown
      ∧ conditionalReleaseStatus r ≠ .safe := by
  simp [evaluateConditionalRelease, conditionalReleaseStatus]

theorem conditional_release_missing_provenance_does_not_settle (r : ConditionalReleaseInput)
    (h : r.namedByProvenance = false) :
    (evaluateConditionalRelease r).siteSettledReleased = false := by
  simp [evaluateConditionalRelease, h]

theorem conditional_release_failed_premise_does_not_settle (r : ConditionalReleaseInput)
    (h : r.otherSixPremisesHold = false) :
    (evaluateConditionalRelease r).siteSettledReleased = false := by
  simp [evaluateConditionalRelease, h]

/-- Mirror of `Facts::join` on two present predecessors: names are intersected,
    so a flow fact absent on either branch is absent after the join. -/
def joinPresentNames (left right : List Nat) : List Nat :=
  left.filter (fun n => right.contains n)

theorem joinPresentNames_mem_iff (left right : List Nat) (n : Nat) :
    n ∈ joinPresentNames left right ↔ n ∈ left ∧ n ∈ right := by
  simp [joinPresentNames]

theorem joinPresentNames_absent_right (left right : List Nat) (n : Nat)
    (h : n ∉ right) : n ∉ joinPresentNames left right := by
  rw [joinPresentNames_mem_iff]
  intro ⟨_, hr⟩
  exact h hr

/-! ## 6. Concrete conformance witness -/

/-- Positive control: proved exact alias flow discharges cleanly to `.safe`. -/
def exactFlowControl : AliasFlowLeaf :=
  { binding := some
      { targets := .singleton 1
      , unknown := false
      , mayBeNull := false
      , derivation := .identity
      , siteLive := true }
  , nullableContract := false
  , peerReleasedUndischarged := false
  , priorRefusalPoisoned := false }

/-- Negative control 1: flow fact absent from projection (`binding = none`). -/
def missingBindingControl : AliasFlowLeaf :=
  { binding := none
  , nullableContract := false
  , peerReleasedUndischarged := false
  , priorRefusalPoisoned := false }

/-- Negative control 2: ambiguous multi-target join (`targets = .ambiguous`). -/
def ambiguousJoinControl : AliasFlowLeaf :=
  { binding := some
      { targets := .ambiguous
      , unknown := false
      , mayBeNull := false
      , derivation := .identity
      , siteLive := true }
  , nullableContract := false
  , peerReleasedUndischarged := false
  , priorRefusalPoisoned := false }

/-- Negative control 3: unguarded nullable pointer at a non-null contract. -/
def unguardedNullableControl : AliasFlowLeaf :=
  { binding := some
      { targets := .singleton 1
      , unknown := false
      , mayBeNull := true
      , derivation := .identity
      , siteLive := true }
  , nullableContract := false
  , peerReleasedUndischarged := false
  , priorRefusalPoisoned := false }

/-- Negative control 4: undischarged peer release (`require_unaliased_reads`). -/
def peerReleasedControl : AliasFlowLeaf :=
  { binding := some
      { targets := .singleton 1
      , unknown := false
      , mayBeNull := false
      , derivation := .identity
      , siteLive := true }
  , nullableContract := false
  , peerReleasedUndischarged := true
  , priorRefusalPoisoned := false }

/-- Negative control 5: conditional release settles disposition yet preserves
    `UnknownAlias` (`AnalysisStatus.unknown`). -/
def conditionalReleaseControl : ConditionalReleaseInput :=
  { pointerUnknown := true
  , pointerMayBeNull := false
  , targets := .singleton 1
  , namedByProvenance := true
  , otherSixPremisesHold := true
  , soleUnknownAliasDiagnostic := true }

theorem concrete_w47_alias_flow_residuals_witness :
    evaluateAliasLeaf exactFlowControl = .discharged
      ∧ outcomeStatus (evaluateAliasLeaf exactFlowControl) = .safe
      ∧ evaluateAliasLeaf missingBindingControl = .unknownAlias
      ∧ outcomeStatus (evaluateAliasLeaf missingBindingControl) = .unknown
      ∧ evaluateAliasLeaf ambiguousJoinControl = .unknownAlias
      ∧ evaluateAliasLeaf unguardedNullableControl = .unknownAlias
      ∧ evaluateAliasLeaf peerReleasedControl = .unknownAlias
      ∧ (evaluateConditionalRelease conditionalReleaseControl).siteSettledReleased = true
      ∧ conditionalReleaseStatus conditionalReleaseControl = .unknown := by
  decide

end QCore.W47AliasFlowResiduals
