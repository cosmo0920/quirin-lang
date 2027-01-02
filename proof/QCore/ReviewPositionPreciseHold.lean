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
# Clause-level review hold boundary (card `W45-REVIEW-POSITION-PRECISE-HOLD`)

Formalizes the fail-closed conformance boundary for
`W45-REVIEW-POSITION-PRECISE-HOLD`: when any clause of a resource-v1
declaration carries a `resource_review_pending(...)` marker — even a
non-load-bearing scalar `resource_borrowed` clause, a `resource_return_none()`
clause, or a pointer parameter where a particular call site passes `NULL` and
exercises no tracked identity — the loader withholds the **entire** declaration
(never partially applying the remaining clauses), and the gateway rewrites
**every** call site of that callee to the held prefix (`qcore_review_pending__`).

Consequently:
1. No call site of a held declaration can certify `Safe` while any review
   marker is active, even when the call site does not exercise the marked
   position and discharges all other obligations.
2. No call site of a held declaration can certify `ProvisionalUnsafe` through
   the held contract (a pending contract accuses nothing).
3. A `quant variant` declaration carrying a review marker is rejected
   fail-closed at load time and never installed as an active contract.
4. Once all review markers are cleared from the declaration, the loader admits
   it, call sites apply the full contract conjunction, and call sites whose
   obligations discharge certify `Safe`.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs`
  (`review_marker`, `PendingHumanReview`, `quant_variant` review rejection)
* `crates/qcore-c-gateway/src/legacy_review_hold.rs`
  (`hold_call_sites`, `HELD_PREFIX`, `hold_description`)
-/

namespace QCore.ReviewPositionPreciseHold

/-! ## 1. Contract positions, clauses, declarations, and call sites -/

/-- Position in a resource-v1 contract that a clause constrains. -/
inductive PositionKind where
  /-- A tracked pointer parameter (e.g. `resource_released(h, nonnull)`). -/
  | trackedPointerParam (index : Nat)
  /-- An untracked scalar parameter (e.g. `resource_borrowed(n)`). -/
  | scalarParam (index : Nat)
  /-- An auxiliary pointer parameter (e.g. `resource_borrowed(aux)`). -/
  | auxiliaryPointerParam (index : Nat)
  /-- The return-value position (e.g. `resource_return_none()` or
      `resource_return_owned(...)`). -/
  | returnValue
  deriving DecidableEq, Repr

/-- One `ensures normal` clause of a resource-v1 declaration. -/
structure Clause where
  position : PositionKind
  deferred : Bool
  deriving DecidableEq, Repr

/-- A declared resource-v1 contract with its clauses, optional contract-level
    review marker, and whether it carries a `quant variant` block. -/
structure Declaration where
  clauses : List Clause
  contractDeferred : Bool
  isQuantVariant : Bool
  deriving DecidableEq, Repr

/-- One call site invoking a declared callee. -/
structure CallSite where
  /-- Whether this call site passes a tracked identity at a given position. -/
  exercisesPosition : PositionKind → Bool
  /-- Whether all transfer obligations at this call site would discharge
      under the full undeferred contract. -/
  obligationsDischarged : Bool
  /-- Whether the caller exhibits a violation (e.g. leak or double release)
      that the undeferred contract would diagnose. -/
  hasUnsafeViolation : Bool

/-! ## 2. Loader withholding, call-site hold, and verdict evaluation -/

/-- Whether a declaration carries any active review marker (contract-level or
    clause-level). -/
def hasReviewMarker (d : Declaration) : Bool :=
  d.contractDeferred || d.clauses.any (·.deferred)

/-- Loader disposition for a declaration. -/
inductive LoaderOutcome where
  /-- Rejected fail-closed at load time (e.g. `quant variant` combined with
      a review marker). -/
  | rejected
  /-- Validated and withheld in `ResourceContracts::pending_review`. -/
  | heldInPendingReview
  /-- Installed in the active contract map. -/
  | admitted
  deriving DecidableEq, Repr

/-- Loader decision mirroring `contract_loader.rs`:
    * `quant variant` + review marker → rejected fail-closed.
    * plain declaration + review marker → withheld in `pending_review`.
    * no review marker → admitted. -/
def loaderOutcome (d : Declaration) : LoaderOutcome :=
  if hasReviewMarker d then
    if d.isQuantVariant then .rejected else .heldInPendingReview
  else
    .admitted

/-- Gateway call-site rewrite decision mirroring `legacy_review_hold::hold_call_sites`. -/
inductive CallSiteDecision where
  /-- Callee had no contract loaded because the declaration was rejected. -/
  | contractRejectedAtLoad
  /-- Call site rewritten to `qcore_review_pending__<callee>`, regardless of
      which positions the call site exercises. -/
  | rewrittenToHeldPrefix
  /-- Full undeferred contract conjunction applied at this call site. -/
  | contractApplied
  deriving DecidableEq, Repr

/-- Call-site decision depends solely on the declaration's `loaderOutcome`,
    never dropping a deferred clause for a specific call site. -/
def callSiteDecision (d : Declaration) (_site : CallSite) : CallSiteDecision :=
  match loaderOutcome d with
  | .rejected => .contractRejectedAtLoad
  | .heldInPendingReview => .rewrittenToHeldPrefix
  | .admitted => .contractApplied

/-- Four-value verdict (§L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | provisionalUnsafe
  deriving DecidableEq, Repr

/-- Non-`Safe` predicate (every verdict other than `Safe` stays in the
    non-Safe denominator). -/
def Verdict.isNonSafe : Verdict → Bool
  | .safe => false
  | .pending => true
  | .unknown => true
  | .provisionalUnsafe => true

/-- Evaluate one call site under a declaration.
    * Rejected declaration → `Unknown`.
    * Held declaration (`pending_review`) → `Pending` when no violation is
      present and `Unknown` when a violation would otherwise be alleged
      (card `W45-REVIEW-HOLD-PREEMPTS-STATEMENT-REFUSAL`); never `Safe` and
      never `ProvisionalUnsafe`.
    * Admitted declaration → `ProvisionalUnsafe` on violation, `Safe` when
      obligations discharge, else `Unknown`. -/
def evaluateCallSite (d : Declaration) (site : CallSite) : Verdict :=
  match callSiteDecision d site with
  | .contractRejectedAtLoad => .unknown
  | .rewrittenToHeldPrefix =>
      if site.hasUnsafeViolation then .unknown else .pending
  | .contractApplied =>
      if site.hasUnsafeViolation then .provisionalUnsafe
      else if site.obligationsDischarged then .safe
      else .unknown

/-- Clear all review markers from a declaration (human edits the contract to
    remove contract-level and clause-level `resource_review_pending` wrappers). -/
def Declaration.clearMarkers (d : Declaration) : Declaration :=
  { clauses := d.clauses.map (fun c => { c with deferred := false })
    contractDeferred := false
    isQuantVariant := d.isQuantVariant }

/-! ## 3. Core fail-closed hold theorems -/

/-- Any deferred clause activates `hasReviewMarker` on the whole declaration. -/
theorem clause_marker_implies_has_review_marker (d : Declaration) {c : Clause}
    (hmem : c ∈ d.clauses) (hdef : c.deferred = true) :
    hasReviewMarker d = true := by
  simp only [hasReviewMarker, Bool.or_eq_true, List.any_eq_true]
  exact Or.inr ⟨c, hmem, hdef⟩

/-- A contract-level marker activates `hasReviewMarker` on the whole declaration. -/
theorem contract_marker_implies_has_review_marker (d : Declaration)
    (hdef : d.contractDeferred = true) :
    hasReviewMarker d = true := by
  simp [hasReviewMarker, hdef]

/-- A `quant variant` declaration with any review marker is rejected fail-closed
    at load time and never certifies `Safe`. -/
theorem quant_variant_with_review_marker_rejected (d : Declaration) (site : CallSite)
    (hqv : d.isQuantVariant = true) (hmark : hasReviewMarker d = true) :
    loaderOutcome d = .rejected ∧
      callSiteDecision d site = .contractRejectedAtLoad ∧
      evaluateCallSite d site = .unknown ∧
      evaluateCallSite d site ≠ .safe := by
  simp [loaderOutcome, callSiteDecision, evaluateCallSite, hqv, hmark]

/-- Any clause-level review marker on a plain declaration holds every call site
    via `rewrittenToHeldPrefix`, regardless of what the call site exercises. -/
theorem clause_marker_holds_every_call_site (d : Declaration) (site : CallSite) {c : Clause}
    (hplain : d.isQuantVariant = false)
    (hmem : c ∈ d.clauses) (hdef : c.deferred = true) :
    loaderOutcome d = .heldInPendingReview ∧
      callSiteDecision d site = .rewrittenToHeldPrefix := by
  have hmark := clause_marker_implies_has_review_marker d hmem hdef
  simp [loaderOutcome, callSiteDecision, hplain, hmark]

/-- No call site of a declaration carrying any review marker can certify `Safe`,
    even if all obligations would discharge. -/
theorem review_marker_never_safe (d : Declaration) (site : CallSite)
    (hmark : hasReviewMarker d = true) :
    evaluateCallSite d site ≠ .safe ∧ (evaluateCallSite d site).isNonSafe = true := by
  unfold evaluateCallSite callSiteDecision loaderOutcome
  simp only [hmark, ↓reduceIte]
  cases d.isQuantVariant <;> cases site.hasUnsafeViolation <;> simp [Verdict.isNonSafe]

/-- Even when a call site does NOT exercise the deferred clause's position
    (`site.exercisesPosition c.position = false`) and discharges all other
    obligations (`site.obligationsDischarged = true`), the call site stays
    strictly non-`Safe`. -/
theorem clause_marker_never_safe_even_when_position_unexercised
    (d : Declaration) (site : CallSite) {c : Clause}
    (hmem : c ∈ d.clauses) (hdef : c.deferred = true)
    (_hunexercised : site.exercisesPosition c.position = false)
    (_hdischarged : site.obligationsDischarged = true) :
    evaluateCallSite d site ≠ .safe ∧ (evaluateCallSite d site).isNonSafe = true :=
  review_marker_never_safe d site (clause_marker_implies_has_review_marker d hmem hdef)

/-- A held declaration never alleges `ProvisionalUnsafe` at any call site. -/
theorem review_marker_never_provisional_unsafe (d : Declaration) (site : CallSite)
    (hmark : hasReviewMarker d = true) :
    evaluateCallSite d site ≠ .provisionalUnsafe := by
  unfold evaluateCallSite callSiteDecision loaderOutcome
  simp only [hmark, ↓reduceIte]
  cases d.isQuantVariant <;> cases site.hasUnsafeViolation <;> simp

/-- Concrete control: deferring a non-load-bearing scalar `resource_borrowed`
    clause holds a clean call site in `Pending` (never `Safe`). -/
theorem non_load_bearing_scalar_clause_still_holds
    (d : Declaration) (site : CallSite) (idx : Nat)
    (hplain : d.isQuantVariant = false)
    (hmem : Clause.mk (.scalarParam idx) true ∈ d.clauses)
    (_hunexercised : site.exercisesPosition (.scalarParam idx) = false)
    (_hdischarged : site.obligationsDischarged = true)
    (hnoViolation : site.hasUnsafeViolation = false) :
    evaluateCallSite d site = .pending ∧ evaluateCallSite d site ≠ .safe := by
  have ⟨_, hdec⟩ := clause_marker_holds_every_call_site d site hplain hmem rfl
  simp [evaluateCallSite, hdec, hnoViolation]

/-- Concrete control: deferring a non-load-bearing `resource_return_none()`
    clause holds a clean call site in `Pending` (never `Safe`). -/
theorem non_load_bearing_return_none_clause_still_holds
    (d : Declaration) (site : CallSite)
    (hplain : d.isQuantVariant = false)
    (hmem : Clause.mk .returnValue true ∈ d.clauses)
    (_hunexercised : site.exercisesPosition .returnValue = false)
    (_hdischarged : site.obligationsDischarged = true)
    (hnoViolation : site.hasUnsafeViolation = false) :
    evaluateCallSite d site = .pending ∧ evaluateCallSite d site ≠ .safe := by
  have ⟨_, hdec⟩ := clause_marker_holds_every_call_site d site hplain hmem rfl
  simp [evaluateCallSite, hdec, hnoViolation]

/-- Concrete control: deferring an auxiliary pointer `resource_borrowed(aux)`
    clause holds a call site passing `NULL` (no tracked identity at `aux`)
    in `Pending` (never `Safe`). -/
theorem unexercised_auxiliary_pointer_clause_still_holds
    (d : Declaration) (site : CallSite) (idx : Nat)
    (hplain : d.isQuantVariant = false)
    (hmem : Clause.mk (.auxiliaryPointerParam idx) true ∈ d.clauses)
    (_hnull : site.exercisesPosition (.auxiliaryPointerParam idx) = false)
    (_hdischarged : site.obligationsDischarged = true)
    (hnoViolation : site.hasUnsafeViolation = false) :
    evaluateCallSite d site = .pending ∧ evaluateCallSite d site ≠ .safe := by
  have ⟨_, hdec⟩ := clause_marker_holds_every_call_site d site hplain hmem rfl
  simp [evaluateCallSite, hdec, hnoViolation]

/-- Declaration-wide hold across a collection of call sites: if any review
    marker is active, every call site in `sites` stays non-`Safe`. -/
theorem multiple_call_sites_all_held (d : Declaration) (sites : List CallSite)
    (hmark : hasReviewMarker d = true) :
    ∀ s ∈ sites, evaluateCallSite d s ≠ .safe := by
  intro s _
  exact (review_marker_never_safe d s hmark).1

/-- No partial application: a contract is applied at a call site if and only
    if the declaration carries no review marker at all. -/
theorem no_partial_application (d : Declaration) (site : CallSite) :
    callSiteDecision d site = .contractApplied ↔ hasReviewMarker d = false := by
  unfold callSiteDecision loaderOutcome
  cases hmark : hasReviewMarker d
  · simp
  · cases d.isQuantVariant <;> simp

/-! ## 4. Admission once review markers are cleared -/

/-- Clearing review markers leaves no active review marker. -/
theorem clear_markers_has_no_review_marker (d : Declaration) :
    hasReviewMarker d.clearMarkers = false := by
  simp [hasReviewMarker, Declaration.clearMarkers, List.any_map, Function.comp_def]

/-- Clearing review markers admits the declaration and applies its contract
    at every call site. -/
theorem clear_markers_admits_declaration (d : Declaration) (site : CallSite) :
    loaderOutcome d.clearMarkers = .admitted ∧
      callSiteDecision d.clearMarkers site = .contractApplied := by
  simp [loaderOutcome, callSiteDecision, clear_markers_has_no_review_marker]

/-- Positive control: once review markers are cleared, a clean call site whose
    transfer obligations discharge certifies `Safe`. -/
theorem clear_markers_certifies_safe (d : Declaration) (site : CallSite)
    (hdischarged : site.obligationsDischarged = true)
    (hnoViolation : site.hasUnsafeViolation = false) :
    evaluateCallSite d.clearMarkers site = .safe := by
  have ⟨_, hdec⟩ := clear_markers_admits_declaration d site
  simp [evaluateCallSite, hdec, hdischarged, hnoViolation]

/-- Clearing review markers does not fabricate `Safe` when obligations remain
    undischarged: it stays `Unknown`. -/
theorem clear_markers_undischarged_stays_unknown (d : Declaration) (site : CallSite)
    (hundischarged : site.obligationsDischarged = false)
    (hnoViolation : site.hasUnsafeViolation = false) :
    evaluateCallSite d.clearMarkers site = .unknown := by
  have ⟨_, hdec⟩ := clear_markers_admits_declaration d site
  simp [evaluateCallSite, hdec, hundischarged, hnoViolation]

/-- Clearing review markers restores `ProvisionalUnsafe` on a real violation. -/
theorem clear_markers_violation_restores_provisional_unsafe (d : Declaration) (site : CallSite)
    (hviolation : site.hasUnsafeViolation = true) :
    evaluateCallSite d.clearMarkers site = .provisionalUnsafe := by
  have ⟨_, hdec⟩ := clear_markers_admits_declaration d site
  simp [evaluateCallSite, hdec, hviolation]

/-- Clearing markers is idempotent. -/
theorem clear_markers_idempotent (d : Declaration) :
    d.clearMarkers.clearMarkers = d.clearMarkers := by
  cases d
  simp [Declaration.clearMarkers, List.map_map, Function.comp_def]

end QCore.ReviewPositionPreciseHold
