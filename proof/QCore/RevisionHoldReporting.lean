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
# Revision-mismatch hold reporting boundary (card `W45-REVISION-HOLD-REPORTING`)

Formalizes the fail-closed conformance boundary for
`W45-REVISION-HOLD-REPORTING`: a contract whose pinned revision does not match
the audited source revision (or whose explicit pin was never evaluated on the
route) is withheld from the active contract environment and every call site
relying on it is held fail-closed:

1. Every pin-mismatch hold emits a diagnostic in the `unsupported` category
   (`LegacyDiagnosticKind::Unsupported`) and returns `Unknown` at the
   unrestricted-unit boundary (`UnrestrictedLegacyResult::Unknown`), never
   `Safe`.
2. Human-resolvable pin mismatches (`no-lock`, `not-in-lock`,
   `contract-changed`, `source-changed`, `tip-unresolved`,
   `library-version-changed`, `dependency-changed`) emit the exact
   `contract-pin-mismatch` refusal, count toward the unit's recorded held-call
   refusal count (a lower bound on textual call sites), attribute the unit
   reason code `contract-pin-mismatch`, and contribute `Pending` to the
   four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`).
3. Non-human-resolvable mismatches (`library-version-out-of-range`,
   `library-version-unreadable`, `library-version-ambiguous`,
   `dependency-unresolved`) and unevaluated explicit pins (`unevaluated-pin`)
   emit non-held `unsupported` diagnostics and contribute `Unknown` (never
   `Pending`, never `Safe`).
4. A source-spelled reserved prefix (`qcore_pin_mismatch__`) is escaped before
   call-site holding and can never forge a `Pending` pin-mismatch hold.
5. Joining a `Pending` pin-mismatch hold with any standing `Unknown` refusal or
   `Unsafe` violation preserves the higher lattice element and never moves
   toward `Safe`.
6. Conversely, when a pinned contract's revision matches (or the contract is
   `flexible` with no pinned clause) and all transfer obligations discharge,
   the call site is admitted and certifies `Safe`.

Corresponds to:
* `crates/qcore-schemas/src/contract_revision.rs`
  (`RevisionMode`, `DeclaredRevision::effective`, `PinMismatchReason`,
  `PinMismatchReason::is_human_resolvable`)
* `crates/qcore-c-gateway/src/legacy_pin_hold.rs`
  (`CONTRACT_PIN_MISMATCH`, `hold_description`, `hold_description_for`,
  `held_call`, `hold_call_sites`)
* `crates/qcore-c-gateway/src/legacy_verdict.rs`
  (`is_held_call`, `diagnostic_verdict`, `classify`, `unit_status`)
* `crates/qcore-c-gateway/src/legacy_c.rs`
  (unit summary refusal tally `"{pin_held} call(s) held for a contract pin mismatch"`)
-/

namespace QCore.RevisionHoldReporting

/-! ## 1. Revision modes, pin mismatch reasons, and pin standing -/

/-- Revision mode of a declared contract or clause (`RevisionMode`). -/
inductive RevisionMode where
  | pinned
  | flexible
  deriving DecidableEq, Repr

/-- Effective revision mode of a declaration given its contract-level marker
    (default `pinned`) and whether any clause carries a `pinned` marker,
    mirroring `DeclaredRevision::effective`. -/
def effectiveRevisionMode (contractMarker : Option RevisionMode) (hasPinnedClause : Bool) :
    RevisionMode :=
  match contractMarker with
  | some .flexible => if hasPinnedClause then .pinned else .flexible
  | _ => .pinned

/-- Why a pinned contract is withheld (`PinMismatchReason`). -/
inductive PinMismatchReason where
  | noLock
  | notInLock
  | contractChanged
  | sourceChanged
  | tipUnresolved
  | libraryVersionChanged
  | libraryVersionOutOfRange
  | libraryVersionUnreadable
  | libraryVersionAmbiguous
  | dependencyChanged
  | dependencyUnresolved
  deriving DecidableEq, Repr

/-- Whether a pin mismatch is resolved by human review and re-pin (`Pending`)
    rather than a tool refusal (`Unknown`), mirroring
    `PinMismatchReason::is_human_resolvable`. -/
def PinMismatchReason.isHumanResolvable : PinMismatchReason → Bool
  | .noLock => true
  | .notInLock => true
  | .contractChanged => true
  | .sourceChanged => true
  | .tipUnresolved => true
  | .libraryVersionChanged => true
  | .dependencyChanged => true
  | .libraryVersionOutOfRange => false
  | .libraryVersionUnreadable => false
  | .libraryVersionAmbiguous => false
  | .dependencyUnresolved => false

/-- Pin evaluation standing of a pinned declaration against the audited source. -/
inductive PinStanding where
  /-- Audited source matches a reviewed identity in the lock. -/
  | matched
  /-- Explicit `pinned` marker was never evaluated on this route. -/
  | unevaluated
  /-- Lock check failed or was withheld for `reason`. -/
  | mismatched (reason : PinMismatchReason)
  deriving DecidableEq, Repr

/-! ## 2. Verdict lattice, diagnostic categories, and unit outcomes -/

/-- Four-value verdict (`Safe < Pending < Unknown < Unsafe`, spec §L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Numeric rank of a verdict in the lattice `Safe < Pending < Unknown < Unsafe`. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join on `Verdict`. -/
def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

/-- Fold of a list of verdicts, starting from `Safe`. -/
def Verdict.fold : List Verdict → Verdict
  | [] => .safe
  | v :: vs => Verdict.join v (Verdict.fold vs)

/-- Diagnostic category published in `diagnostics.json`. -/
inductive DiagnosticCategory where
  | unsupported
  | unknownAlias
  | summaryConflict
  | violation
  deriving DecidableEq, Repr

/-- Attribution of an `unsupported` diagnostic emitted for a call site. -/
inductive RefusalAttribution where
  /-- Exact `contract-pin-mismatch` held-call refusal (`pin_hold::held_call = Some`). -/
  | contractPinMismatch
  /-- Non-human-resolvable library-version or dependency hold (`pin_hold::held_call = None`). -/
  | nonHumanPinHold
  /-- Unevaluated explicit pin on a route that did not run `apply_pins`. -/
  | unevaluatedPinHold
  /-- Uncontracted / escaped reserved-spelling / other unsupported refusal. -/
  | otherUnsupported
  deriving DecidableEq, Repr

/-- One diagnostic emitted by the gateway. -/
structure Diagnostic where
  category : DiagnosticCategory
  attribution : Option RefusalAttribution
  deriving DecidableEq, Repr

/-- Whether a diagnostic is recognized as a human-resolvable pin-mismatch held
    call (`pin_hold::held_call` + `legacy_verdict::is_held_call`). -/
def Diagnostic.isPinMismatchHeldCall (d : Diagnostic) : Bool :=
  d.category == .unsupported && d.attribution == some .contractPinMismatch

/-- Verdict contributed by one diagnostic, mirroring `diagnostic_verdict`. -/
def Diagnostic.verdict (d : Diagnostic) : Verdict :=
  match d.category with
  | .violation => .unsafe_
  | .unsupported =>
      if d.isPinMismatchHeldCall then .pending else .unknown
  | .unknownAlias => .unknown
  | .summaryConflict => .unknown

/-- Top-level `UnrestrictedLegacyResult` variant. -/
inductive UnrestrictedResultKind where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Top-level unrestricted result variant determined by a function/unit verdict.
    Both `Pending` and `Unknown` publish under `UnrestrictedLegacyResult::Unknown`. -/
def unrestrictedResultOf : Verdict → UnrestrictedResultKind
  | .safe => .safe
  | .pending => .unknown
  | .unknown => .unknown
  | .unsafe_ => .unsafe_

/-- Unit-level reason code classification for an unresolved unit. -/
inductive UnitReasonCode where
  | awaitingHumanReview
  | contractPinMismatch
  | unsupportedSource
  deriving DecidableEq, Repr

/-- Classify a unit's reason code from its refusal counts, mirroring
    `ReasonCategory::from_unknown_reason` and `legacy_c.rs`. -/
def classifyUnitReason (reviewHeld pinHeld : Nat) : UnitReasonCode :=
  if reviewHeld > 0 then .awaitingHumanReview
  else if pinHeld > 0 then .contractPinMismatch
  else .unsupportedSource

/-! ## 3. Call-site evaluation and unit hold reporting -/

/-- Outcome of evaluating a single call site against a contract's effective
    revision mode, pin standing, and obligation discharge status. -/
structure CallSiteOutcome where
  admitted : Bool
  diagnostic : Option Diagnostic
  verdict : Verdict
  resultKind : UnrestrictedResultKind
  deriving DecidableEq, Repr

/-- Evaluate a call site whose callee carries `mode` and `standing`.
    `obligationsDischarged` holds when all custody/transfer obligations
    discharge under the admitted contract. -/
def evaluateCallSite
    (mode : RevisionMode)
    (standing : PinStanding)
    (obligationsDischarged : Bool) : CallSiteOutcome :=
  match mode with
  | .flexible =>
      if obligationsDischarged then
        { admitted := true, diagnostic := none, verdict := .safe, resultKind := .safe }
      else
        let d : Diagnostic := { category := .unsupported, attribution := some .otherUnsupported }
        { admitted := true, diagnostic := some d, verdict := d.verdict,
          resultKind := unrestrictedResultOf d.verdict }
  | .pinned =>
      match standing with
      | .matched =>
          if obligationsDischarged then
            { admitted := true, diagnostic := none, verdict := .safe, resultKind := .safe }
          else
            let d : Diagnostic := { category := .unsupported, attribution := some .otherUnsupported }
            { admitted := true, diagnostic := some d, verdict := d.verdict,
              resultKind := unrestrictedResultOf d.verdict }
      | .unevaluated =>
          let d : Diagnostic := { category := .unsupported, attribution := some .unevaluatedPinHold }
          { admitted := false, diagnostic := some d, verdict := d.verdict,
            resultKind := unrestrictedResultOf d.verdict }
      | .mismatched reason =>
          let attr :=
            if reason.isHumanResolvable then RefusalAttribution.contractPinMismatch
            else RefusalAttribution.nonHumanPinHold
          let d : Diagnostic := { category := .unsupported, attribution := some attr }
          { admitted := false, diagnostic := some d, verdict := d.verdict,
            resultKind := unrestrictedResultOf d.verdict }

/-- Evaluate a source-spelled `qcore_pin_mismatch__<name>` call after
    `reserved_spelling::escape`: it is never treated as a held call and stays
    `Unknown` under `otherUnsupported`. -/
def evaluateEscapedReservedCall : CallSiteOutcome :=
  let d : Diagnostic := { category := .unsupported, attribution := some .otherUnsupported }
  { admitted := false, diagnostic := some d, verdict := d.verdict,
    resultKind := unrestrictedResultOf d.verdict }

/-- Recorded pin-mismatch held-call count over a list of diagnostics. -/
def recordedPinHeldCount (ds : List Diagnostic) : Nat :=
  (ds.filter Diagnostic.isPinMismatchHeldCall).length

/-- Unit-level reporting summary over a list of call-site outcomes. -/
structure UnitReport where
  diagnostics : List Diagnostic
  recordedPinHeld : Nat
  verdict : Verdict
  resultKind : UnrestrictedResultKind
  deriving DecidableEq, Repr

/-- Aggregate diagnostics from a list of evaluated call sites. -/
def reportCallSites (outcomes : List CallSiteOutcome) : UnitReport :=
  let ds := outcomes.filterMap CallSiteOutcome.diagnostic
  let v := Verdict.fold (ds.map Diagnostic.verdict)
  { diagnostics := ds
    recordedPinHeld := recordedPinHeldCount ds
    verdict := v
    resultKind := unrestrictedResultOf v }

/-! ## 4. Soundness and reporting theorems -/

/-- Default revision mode (no contract-level marker) is `pinned`. -/
theorem default_revision_mode_is_pinned (hasPinnedClause : Bool) :
    effectiveRevisionMode none hasPinnedClause = .pinned := rfl

/-- Any pinned clause pins the whole contract, even under a flexible
    contract-level marker. -/
theorem pinned_clause_pins_whole_contract (contractMarker : Option RevisionMode) :
    effectiveRevisionMode contractMarker true = .pinned := by
  cases contractMarker with
  | none => rfl
  | some m => cases m <;> rfl

/-- A contract is flexible iff its contract-level marker is `flexible` and no
    clause is marked `pinned`. -/
theorem effective_flexible_iff (contractMarker : Option RevisionMode) (hasPinnedClause : Bool) :
    effectiveRevisionMode contractMarker hasPinnedClause = .flexible ↔
      contractMarker = some .flexible ∧ hasPinnedClause = false := by
  cases contractMarker with
  | none => cases hasPinnedClause <;> simp [effectiveRevisionMode]
  | some m => cases m <;> cases hasPinnedClause <;> simp [effectiveRevisionMode]

/-- Every pin mismatch withholds the contract (`admitted = false`), emits an
    `unsupported` diagnostic, never certifies `Safe`, and publishes under
    `UnrestrictedResultKind.unknown`. -/
theorem pin_mismatch_always_fail_closed
    (reason : PinMismatchReason) (discharged : Bool) :
    let out := evaluateCallSite .pinned (.mismatched reason) discharged
    out.admitted = false ∧
      out.verdict ≠ .safe ∧
      out.resultKind = .unknown ∧
      ∃ attr, out.diagnostic = some { category := .unsupported, attribution := some attr } := by
  cases reason <;> simp [evaluateCallSite, PinMismatchReason.isHumanResolvable,
    Diagnostic.verdict, Diagnostic.isPinMismatchHeldCall, unrestrictedResultOf]

/-- A human-resolvable pin mismatch records an `unsupported` diagnostic with
    `contractPinMismatch` attribution, contributes `Pending`, and publishes
    under `UnrestrictedResultKind.unknown`. -/
theorem human_resolvable_pin_mismatch_reports_held_unsupported
    (reason : PinMismatchReason) (h : reason.isHumanResolvable = true) (discharged : Bool) :
    let out := evaluateCallSite .pinned (.mismatched reason) discharged
    out.admitted = false ∧
      out.diagnostic = some { category := .unsupported, attribution := some .contractPinMismatch } ∧
      out.verdict = .pending ∧
      out.resultKind = .unknown := by
  simp [evaluateCallSite, h, Diagnostic.verdict, Diagnostic.isPinMismatchHeldCall,
    unrestrictedResultOf]

/-- A non-human-resolvable pin mismatch (library version out-of-range,
    unreadable, ambiguous, or unresolved dependency) is strictly `Unknown`,
    never `Pending` and never `Safe`. -/
theorem non_human_pin_mismatch_strictly_unknown
    (reason : PinMismatchReason) (h : reason.isHumanResolvable = false) (discharged : Bool) :
    let out := evaluateCallSite .pinned (.mismatched reason) discharged
    out.admitted = false ∧
      out.diagnostic = some { category := .unsupported, attribution := some .nonHumanPinHold } ∧
      out.verdict = .unknown ∧
      out.verdict ≠ .pending ∧
      out.verdict ≠ .safe ∧
      out.resultKind = .unknown := by
  simp [evaluateCallSite, h, Diagnostic.verdict, Diagnostic.isPinMismatchHeldCall,
    unrestrictedResultOf]

/-- An unevaluated explicit pin is held fail-closed as strictly `Unknown`
    under `unsupported` (`unevaluatedPinHold`), never `Pending` and never `Safe`. -/
theorem unevaluated_pin_strictly_unknown (discharged : Bool) :
    let out := evaluateCallSite .pinned .unevaluated discharged
    out.admitted = false ∧
      out.diagnostic = some { category := .unsupported, attribution := some .unevaluatedPinHold } ∧
      out.verdict = .unknown ∧
      out.verdict ≠ .pending ∧
      out.verdict ≠ .safe ∧
      out.resultKind = .unknown := by
  simp [evaluateCallSite, Diagnostic.verdict, Diagnostic.isPinMismatchHeldCall,
    unrestrictedResultOf]

/-- A source-spelled `qcore_pin_mismatch__` call cannot forge a `Pending`
    pin-mismatch hold: it stays `Unknown` with `isPinMismatchHeldCall = false`. -/
theorem escaped_reserved_spelling_cannot_forge_pin_hold :
    evaluateEscapedReservedCall.admitted = false ∧
      evaluateEscapedReservedCall.verdict = .unknown ∧
      evaluateEscapedReservedCall.resultKind = .unknown ∧
      ∀ d, evaluateEscapedReservedCall.diagnostic = some d →
        d.category = .unsupported ∧ d.isPinMismatchHeldCall = false := by
  simp [evaluateEscapedReservedCall, Diagnostic.verdict, Diagnostic.isPinMismatchHeldCall,
    unrestrictedResultOf]

/-- Positive control: a pinned contract whose revision matches (`matched`) is
    admitted and certifies `Safe` when all transfer obligations discharge. -/
theorem matching_revision_admitted_and_safe :
    let out := evaluateCallSite .pinned .matched true
    out.admitted = true ∧
      out.diagnostic = none ∧
      out.verdict = .safe ∧
      out.resultKind = .safe := by
  simp [evaluateCallSite]

/-- Positive control: a flexible contract is admitted and certifies `Safe`
    when all transfer obligations discharge, regardless of pin standing. -/
theorem flexible_contract_admitted_and_safe (standing : PinStanding) :
    let out := evaluateCallSite .flexible standing true
    out.admitted = true ∧
      out.diagnostic = none ∧
      out.verdict = .safe ∧
      out.resultKind = .safe := by
  simp [evaluateCallSite]

/-- Even when a pinned contract's revision matches, undischarged transfer
    obligations stay `Unknown` fail-closed. -/
theorem matching_revision_undischarged_stays_unknown :
    let out := evaluateCallSite .pinned .matched false
    out.admitted = true ∧
      out.verdict = .unknown ∧
      out.resultKind = .unknown := by
  simp [evaluateCallSite, Diagnostic.verdict, Diagnostic.isPinMismatchHeldCall,
    unrestrictedResultOf]

/-- Lattice join with `Pending` never moves toward `Safe` and preserves any
    higher standing verdict (`Unknown` or `Unsafe`). -/
theorem pending_join_never_safe (other : Verdict) :
    Verdict.join .pending other ≠ .safe := by
  cases other <;> decide

theorem pending_join_unknown_is_unknown :
    Verdict.join .pending .unknown = .unknown := rfl

theorem pending_join_unsafe_is_unsafe :
    Verdict.join .pending .unsafe_ = .unsafe_ := rfl

/-- Helper: `filterMap` length never exceeds the input list length. -/
private theorem length_filterMap_le {α β : Type} (f : α → Option β) (xs : List α) :
    (xs.filterMap f).length ≤ xs.length := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
      cases h : f x with
      | none =>
          simp [List.filterMap, h]
          omega
      | some y =>
          simp [List.filterMap, h]
          omega

/-- Helper: `filter` length never exceeds the input list length. -/
private theorem length_filter_le {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).length ≤ xs.length := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
      cases h : p x with
      | false =>
          simp [List.filter, h]
          omega
      | true =>
          simp [List.filter, h]
          omega

/-- The recorded pin-mismatch held-call count is always a lower bound on the
    number of evaluated textual call sites (`W45-REVISION-HOLD-REPORTING`). -/
theorem recorded_pin_held_le_call_sites (outcomes : List CallSiteOutcome) :
    (reportCallSites outcomes).recordedPinHeld ≤ outcomes.length := by
  dsimp [reportCallSites, recordedPinHeldCount]
  exact Nat.le_trans
    (length_filter_le Diagnostic.isPinMismatchHeldCall
      (outcomes.filterMap CallSiteOutcome.diagnostic))
    (length_filterMap_le CallSiteOutcome.diagnostic outcomes)

/-- When a unit records at least one pin-mismatch held call and no review hold
    precedes it, the unit reason code is `contract-pin-mismatch`. -/
theorem unit_reason_is_contract_pin_mismatch (pinHeld : Nat) (h : pinHeld > 0) :
    classifyUnitReason 0 pinHeld = .contractPinMismatch := by
  simp [classifyUnitReason, h]

/-- Helper: folding a verdict list containing a non-`Safe` element never
    produces `Safe`. -/
private theorem verdict_fold_non_safe_of_mem {vs : List Verdict} {v : Verdict}
    (hmem : v ∈ vs) (hns : v ≠ .safe) : Verdict.fold vs ≠ .safe := by
  induction vs with
  | nil => cases hmem
  | cons x xs ih =>
      simp only [Verdict.fold]
      cases hmem with
      | head =>
          cases v with
          | safe => exact absurd rfl hns
          | pending => cases Verdict.fold xs <;> decide
          | unknown => cases Verdict.fold xs <;> decide
          | unsafe_ => cases Verdict.fold xs <;> decide
      | tail _ htail =>
          have hxs := ih htail
          cases x <;> cases hfold : Verdict.fold xs <;> simp_all [Verdict.join, Verdict.rank]

/-- Any unit containing at least one pin-mismatch held call site never
    certifies `Safe`. -/
theorem unit_with_pin_mismatch_never_safe
    (outcomes : List CallSiteOutcome)
    (reason : PinMismatchReason) (discharged : Bool)
    (hmem : evaluateCallSite .pinned (.mismatched reason) discharged ∈ outcomes) :
    (reportCallSites outcomes).verdict ≠ .safe ∧
      (reportCallSites outcomes).resultKind ≠ .safe := by
  have hfc := pin_mismatch_always_fail_closed reason discharged
  rcases hfc with ⟨_, hvns, _, attr, hdiag⟩
  have hd_mem :
      { category := DiagnosticCategory.unsupported, attribution := some attr } ∈
        outcomes.filterMap CallSiteOutcome.diagnostic := by
    exact List.mem_filterMap.mpr ⟨evaluateCallSite .pinned (.mismatched reason) discharged, hmem, hdiag⟩
  have hv_mem :
      ({ category := DiagnosticCategory.unsupported, attribution := some attr } : Diagnostic).verdict ∈
        (outcomes.filterMap CallSiteOutcome.diagnostic).map Diagnostic.verdict := by
    exact List.mem_map.mpr ⟨_, hd_mem, rfl⟩
  have hd_ns :
      ({ category := DiagnosticCategory.unsupported, attribution := some attr } : Diagnostic).verdict ≠ .safe := by
    cases attr <;> decide
  have hfold_ns : (reportCallSites outcomes).verdict ≠ .safe := by
    exact verdict_fold_non_safe_of_mem hv_mem hd_ns
  refine ⟨hfold_ns, ?_⟩
  dsimp [reportCallSites]
  cases h : Verdict.fold ((outcomes.filterMap CallSiteOutcome.diagnostic).map Diagnostic.verdict) with
  | safe => exact absurd h hfold_ns
  | pending => decide
  | unknown => decide
  | unsafe_ => decide

end QCore.RevisionHoldReporting
