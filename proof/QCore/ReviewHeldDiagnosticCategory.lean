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
# Diagnostic category boundary for review-held calls
(card `W45-REVIEW-HELD-DIAGNOSTIC-CATEGORY`)

Formalizes the fail-closed diagnostic categorization boundary for
`W45-REVIEW-HELD-DIAGNOSTIC-CATEGORY`: when a declared contract (or any single
clause of it) carries a `resource_review_pending` marker, every call site of
that callee is refused through the gateway's unmodelled-statement channel:

* it always emits a diagnostic in the `Unsupported` category
  (`LegacyDiagnosticKind::Unsupported`) carrying `awaiting-human-review`
  held-call attribution — never silently dropped and never misattributed as a
  custody violation (`Leak`, `DoubleRelease`, `UseAfterRelease`),
* it never certifies `Safe` (yielding `Pending` when the hold is the sole
  open reason and `Unknown` when joined with any standing reason or other
  unresolved construct, and always publishing under the `Unknown` unit-level
  result variant `UnrestrictedLegacyResult::Unknown`), and
* removing the review hold from the same contracted callee emits no diagnostic
  and certifies `Safe` on a clean path.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_review_hold.rs`
  (`hold_call_sites`, `hold_description`, `held_call`, `AWAITING_HUMAN_REVIEW`)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (review-hold refusal)
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
  (`LegacyInstruction::Unknown` → `LegacyDiagnosticKind::Unsupported`)
* `crates/qcore-c-gateway/src/legacy_verdict.rs`
  (`is_held_call`, `diagnostic_verdict`, `classify`, `UnrestrictedLegacyResult::verdict`)
* `crates/qcore-c-gateway/tests/review_held_diagnostic_category.rs`

Key invariants proved:
1. **Verdict lattice & unit-outcome monotonicity:** `joinStatus` preserves
   non-`Safe` for both `.pending` and `.unknown`, and `unitOutcomeOfStatus`
   maps both `.pending` and `.unknown` to `UnitOutcome.unknown` (never `.safe`).
2. **Held-call diagnostic emission:** every review-held call (contract-level or
   clause-level) emits `some ⟨.unsupported, .awaitingHumanReview⟩`, is never
   silently dropped (`≠ none`), and never emits a violation category.
3. **Fail-closed verdict preservation:** a review-held call never certifies
   `.safe` regardless of prefix status or standing reasons; on a clean prefix
   its unit-level outcome is always `.unknown`, and with a standing reason
   (such as an unreleased live allocation or another unsupported call) its
   function status is `.unknown`.
4. **Positive control:** an unheld contracted call on a clean prefix emits no
   diagnostic (`none`) and certifies `.safe` at both function and unit level.
5. **Sequence soundness:** across a list of calls in a function body, if any
   call is review-held then at least one `Unsupported`-category held-call
   diagnostic is emitted and the body never certifies `.safe`; if every call
   is unheld contracted (with no standing reason), no diagnostics are emitted
   and the body certifies `.safe`.
-/

namespace QCore.ReviewHeldDiagnosticCategory

/-! ## 1. Four-value verdict lattice (`§L21.2`) and unit outcome -/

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

/-- Mirror of the three-variant `UnrestrictedLegacyResult` unit outcome:
    both `Pending` and `Unknown` functions publish under the `Unknown`
    variant, never `Safe`. -/
inductive UnitOutcome where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Projection from `AnalysisStatus` to the published `UnrestrictedLegacyResult`
    variant. -/
def unitOutcomeOfStatus : AnalysisStatus → UnitOutcome
  | .safe => .safe
  | .pending => .unknown
  | .unknown => .unknown
  | .unsafe_ => .unsafe_

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_pending_never_safe (a : AnalysisStatus) :
    joinStatus a .pending ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_pending :
    joinStatus .safe .pending = .pending := rfl

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

theorem joinStatus_pending_unknown :
    joinStatus .pending .unknown = .unknown := rfl

theorem unitOutcome_pending_is_unknown :
    unitOutcomeOfStatus .pending = .unknown := rfl

theorem unitOutcome_unknown_is_unknown :
    unitOutcomeOfStatus .unknown = .unknown := rfl

/-! ## 2. Diagnostic categories and review-hold classification -/

/-- Mirror of `LegacyDiagnosticKind` categories relevant to call sites. -/
inductive DiagnosticCategory where
  | unsupported
  | leak
  | doubleRelease
  | useAfterRelease
  | unknownAlias
  | summaryConflict
  deriving DecidableEq, Repr

/-- Attribution carried in the diagnostic description. -/
inductive AttributionKind where
  | awaitingHumanReview
  | standingReason
  deriving DecidableEq, Repr

/-- A single emitted diagnostic record (category + attribution). -/
structure DiagnosticRecord where
  category : DiagnosticCategory
  attribution : AttributionKind
  deriving DecidableEq, Repr

/-- Whether a diagnostic category represents a custody violation (`Unsafe`). -/
def isViolationCategory : DiagnosticCategory → Bool
  | .leak => true
  | .doubleRelease => true
  | .useAfterRelease => true
  | .unsupported => false
  | .unknownAlias => false
  | .summaryConflict => false

/-- Review-hold state of a contracted callee at a call site. -/
inductive ReviewHoldState where
  | unheldContracted
  | contractLevelReviewHeld
  | clauseLevelReviewHeld
  deriving DecidableEq, Repr

/-- `true` when the callee's declared contract is withheld awaiting human
    review (either contract-level `requires resource_review_pending` or
    clause-level `ensures normal resource_review_pending`). -/
def isReviewHeld : ReviewHoldState → Bool
  | .unheldContracted => false
  | .contractLevelReviewHeld => true
  | .clauseLevelReviewHeld => true

/-- Diagnostic emitted at a call site, mirroring `legacy_classify.rs`
    (`review_hold::held_callee` → `LegacyInstruction::Unknown`) and
    `legacy_transfer.rs` (`LegacyDiagnosticKind::Unsupported`). -/
def emitCallDiagnostic : ReviewHoldState → Option DiagnosticRecord
  | .unheldContracted => none
  | .contractLevelReviewHeld => some ⟨.unsupported, .awaitingHumanReview⟩
  | .clauseLevelReviewHeld => some ⟨.unsupported, .awaitingHumanReview⟩

/-- Function-level status contribution of a single call site, parameterized by
    whether a standing reason (e.g., an unreleased live allocation or another
    unresolved construct) stands beside the call. -/
def callSiteStatus (h : ReviewHoldState) (hasStandingReason : Bool) : AnalysisStatus :=
  match h, hasStandingReason with
  | .unheldContracted, false => .safe
  | .unheldContracted, true => .unknown
  | .contractLevelReviewHeld, false => .pending
  | .contractLevelReviewHeld, true => .unknown
  | .clauseLevelReviewHeld, false => .pending
  | .clauseLevelReviewHeld, true => .unknown

/-- Enclosing function status after executing a call site on top of
    `prefixStatus`. -/
def enclosingStatus (prefixStatus : AnalysisStatus) (h : ReviewHoldState)
    (hasStandingReason : Bool) : AnalysisStatus :=
  joinStatus prefixStatus (callSiteStatus h hasStandingReason)

/-- Enclosing unit-level outcome (`UnrestrictedLegacyResult`) for a call site. -/
def enclosingUnitOutcome (prefixStatus : AnalysisStatus) (h : ReviewHoldState)
    (hasStandingReason : Bool) : UnitOutcome :=
  unitOutcomeOfStatus (enclosingStatus prefixStatus h hasStandingReason)

/-! ## 3. Core soundness theorems -/

theorem isReviewHeld_iff (h : ReviewHoldState) :
    isReviewHeld h = true ↔
      h = .contractLevelReviewHeld ∨ h = .clauseLevelReviewHeld := by
  cases h <;> simp [isReviewHeld]

theorem held_call_emits_unsupported_diagnostic (h : ReviewHoldState)
    (hHeld : isReviewHeld h = true) :
    emitCallDiagnostic h = some ⟨.unsupported, .awaitingHumanReview⟩ := by
  cases h with
  | unheldContracted => cases hHeld
  | contractLevelReviewHeld => rfl
  | clauseLevelReviewHeld => rfl

theorem held_call_never_silently_dropped (h : ReviewHoldState)
    (hHeld : isReviewHeld h = true) :
    emitCallDiagnostic h ≠ none := by
  rw [held_call_emits_unsupported_diagnostic h hHeld]
  decide

theorem held_call_never_emits_violation (h : ReviewHoldState)
    (hHeld : isReviewHeld h = true) :
    match emitCallDiagnostic h with
    | some d => isViolationCategory d.category = false
    | none => False := by
  rw [held_call_emits_unsupported_diagnostic h hHeld]
  rfl

theorem held_call_never_certifies_safe (prefixStatus : AnalysisStatus)
    (h : ReviewHoldState) (hasStandingReason : Bool)
    (hHeld : isReviewHeld h = true) :
    enclosingStatus prefixStatus h hasStandingReason ≠ .safe := by
  unfold enclosingStatus callSiteStatus
  cases h with
  | unheldContracted => cases hHeld
  | contractLevelReviewHeld =>
      cases hasStandingReason
      · exact joinStatus_pending_never_safe prefixStatus
      · exact joinStatus_unknown_never_safe prefixStatus
  | clauseLevelReviewHeld =>
      cases hasStandingReason
      · exact joinStatus_pending_never_safe prefixStatus
      · exact joinStatus_unknown_never_safe prefixStatus

theorem held_call_clean_prefix_unit_outcome_is_unknown (h : ReviewHoldState)
    (hasStandingReason : Bool) (hHeld : isReviewHeld h = true) :
    enclosingUnitOutcome .safe h hasStandingReason = .unknown := by
  unfold enclosingUnitOutcome enclosingStatus callSiteStatus
  cases h with
  | unheldContracted => cases hHeld
  | contractLevelReviewHeld =>
      cases hasStandingReason <;> rfl
  | clauseLevelReviewHeld =>
      cases hasStandingReason <;> rfl

theorem held_call_with_standing_reason_is_unknown (h : ReviewHoldState)
    (hHeld : isReviewHeld h = true) :
    enclosingStatus .safe h true = .unknown := by
  unfold enclosingStatus callSiteStatus
  cases h with
  | unheldContracted => cases hHeld
  | contractLevelReviewHeld => rfl
  | clauseLevelReviewHeld => rfl

theorem unheld_contracted_call_emits_no_diagnostic_and_certifies_safe :
    emitCallDiagnostic .unheldContracted = none ∧
    enclosingStatus .safe .unheldContracted false = .safe ∧
    enclosingUnitOutcome .safe .unheldContracted false = .safe := by
  decide

/-! ## 4. Sequence / body-level soundness -/

/-- All diagnostics emitted by a sequence of call sites in a function body. -/
def bodyDiagnostics : List ReviewHoldState → List DiagnosticRecord
  | [] => []
  | h :: rest =>
      match emitCallDiagnostic h with
      | some d => d :: bodyDiagnostics rest
      | none => bodyDiagnostics rest

/-- Folded status across a sequence of call sites in a function body. -/
def foldCallStatuses (calls : List ReviewHoldState) (hasStandingReason : Bool) :
    AnalysisStatus :=
  calls.foldl (fun acc h => joinStatus acc (callSiteStatus h hasStandingReason)) .safe

theorem foldCallStatuses_non_safe_of_prefix (calls : List ReviewHoldState)
    (init : AnalysisStatus) (hasStandingReason : Bool) (hNotSafe : init ≠ .safe) :
    calls.foldl (fun acc h => joinStatus acc (callSiteStatus h hasStandingReason)) init ≠ .safe := by
  induction calls generalizing init with
  | nil =>
      exact hNotSafe
  | cons h rest ih =>
      apply ih
      intro hJoin
      cases init with
      | safe => exact hNotSafe rfl
      | pending =>
          cases h <;> cases hasStandingReason <;> simp [callSiteStatus, joinStatus, statusRank] at hJoin
      | unknown =>
          cases h <;> cases hasStandingReason <;> simp [callSiteStatus, joinStatus, statusRank] at hJoin
      | unsafe_ =>
          cases h <;> cases hasStandingReason <;> simp [callSiteStatus, joinStatus, statusRank] at hJoin

theorem any_held_call_emits_unsupported_in_body (calls : List ReviewHoldState)
    (h : ReviewHoldState) (hMem : h ∈ calls) (hHeld : isReviewHeld h = true) :
    ⟨.unsupported, .awaitingHumanReview⟩ ∈ bodyDiagnostics calls := by
  induction calls with
  | nil => cases hMem
  | cons x rest ih =>
      rcases List.mem_cons.mp hMem with rfl | hTail
      · simp [bodyDiagnostics, held_call_emits_unsupported_diagnostic h hHeld]
      · simp only [bodyDiagnostics]
        cases emitCallDiagnostic x with
        | none => exact ih hTail
        | some d => exact List.mem_cons_of_mem d (ih hTail)

theorem any_held_call_prevents_safe_body (calls : List ReviewHoldState)
    (h : ReviewHoldState) (hasStandingReason : Bool)
    (hMem : h ∈ calls) (hHeld : isReviewHeld h = true) :
    foldCallStatuses calls hasStandingReason ≠ .safe := by
  unfold foldCallStatuses
  induction calls with
  | nil => cases hMem
  | cons x rest ih =>
      rcases List.mem_cons.mp hMem with rfl | hTail
      · simp only [List.foldl]
        apply foldCallStatuses_non_safe_of_prefix
        exact held_call_never_certifies_safe .safe h hasStandingReason hHeld
      · simp only [List.foldl]
        cases hStep : joinStatus .safe (callSiteStatus x hasStandingReason) with
        | safe =>
            exact ih hTail
        | pending =>
            exact foldCallStatuses_non_safe_of_prefix rest .pending hasStandingReason (by decide)
        | unknown =>
            exact foldCallStatuses_non_safe_of_prefix rest .unknown hasStandingReason (by decide)
        | unsafe_ =>
            exact foldCallStatuses_non_safe_of_prefix rest .unsafe_ hasStandingReason (by decide)

theorem all_unheld_calls_emit_no_diagnostics (calls : List ReviewHoldState)
    (hAll : ∀ h ∈ calls, h = .unheldContracted) :
    bodyDiagnostics calls = [] := by
  induction calls with
  | nil => rfl
  | cons x rest ih =>
      have hx : x = .unheldContracted := hAll x (List.mem_cons_self ..)
      subst hx
      simp only [bodyDiagnostics, emitCallDiagnostic]
      exact ih (fun y hy => hAll y (List.mem_cons_of_mem _ hy))

theorem all_unheld_calls_certify_safe (calls : List ReviewHoldState)
    (hAll : ∀ h ∈ calls, h = .unheldContracted) :
    foldCallStatuses calls false = .safe := by
  unfold foldCallStatuses
  induction calls with
  | nil => rfl
  | cons x rest ih =>
      have hx : x = .unheldContracted := hAll x (List.mem_cons_self ..)
      subst hx
      simp only [List.foldl, callSiteStatus, joinStatus, statusRank]
      exact ih (fun y hy => hAll y (List.mem_cons_of_mem _ hy))

/-! ## 5. Concrete negative and positive control theorems -/

theorem contract_level_hold_standalone_control :
    emitCallDiagnostic .contractLevelReviewHeld = some ⟨.unsupported, .awaitingHumanReview⟩ ∧
    enclosingStatus .safe .contractLevelReviewHeld false = .pending ∧
    enclosingUnitOutcome .safe .contractLevelReviewHeld false = .unknown := by
  decide

theorem clause_level_hold_standalone_control :
    emitCallDiagnostic .clauseLevelReviewHeld = some ⟨.unsupported, .awaitingHumanReview⟩ ∧
    enclosingStatus .safe .clauseLevelReviewHeld false = .pending ∧
    enclosingUnitOutcome .safe .clauseLevelReviewHeld false = .unknown := by
  decide

theorem contract_level_hold_with_standing_reason_control :
    emitCallDiagnostic .contractLevelReviewHeld = some ⟨.unsupported, .awaitingHumanReview⟩ ∧
    enclosingStatus .safe .contractLevelReviewHeld true = .unknown ∧
    enclosingUnitOutcome .safe .contractLevelReviewHeld true = .unknown := by
  decide

theorem clause_level_hold_with_standing_reason_control :
    emitCallDiagnostic .clauseLevelReviewHeld = some ⟨.unsupported, .awaitingHumanReview⟩ ∧
    enclosingStatus .safe .clauseLevelReviewHeld true = .unknown ∧
    enclosingUnitOutcome .safe .clauseLevelReviewHeld true = .unknown := by
  decide

theorem unheld_contracted_positive_control :
    emitCallDiagnostic .unheldContracted = none ∧
    enclosingStatus .safe .unheldContracted false = .safe ∧
    enclosingUnitOutcome .safe .unheldContracted false = .safe := by
  decide

/-! ## 6. Concrete conformance witness -/

theorem concrete_review_held_diagnostic_category_witness :
    bodyDiagnostics [.contractLevelReviewHeld] = [⟨.unsupported, .awaitingHumanReview⟩] ∧
    bodyDiagnostics [.clauseLevelReviewHeld] = [⟨.unsupported, .awaitingHumanReview⟩] ∧
    bodyDiagnostics [.unheldContracted, .contractLevelReviewHeld] =
      [⟨.unsupported, .awaitingHumanReview⟩] ∧
    bodyDiagnostics [.unheldContracted, .unheldContracted] = [] ∧
    unitOutcomeOfStatus (foldCallStatuses [.contractLevelReviewHeld] false) = .unknown ∧
    unitOutcomeOfStatus (foldCallStatuses [.clauseLevelReviewHeld] false) = .unknown ∧
    foldCallStatuses [.contractLevelReviewHeld] true = .unknown ∧
    foldCallStatuses [.unheldContracted, .unheldContracted] false = .safe := by
  decide

end QCore.ReviewHeldDiagnosticCategory
