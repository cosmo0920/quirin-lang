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

import QCore.HeldUnitReasonCode
import QCore.ReasonCategory
import QCore.VerdictSemigroup

/-!
# Refuted- and mode-withdrawn-hold unit reason-code classification

Card **W45-REFUTED-HOLD-UNIT-REASON** (`docs/QCORE_SPEC_r0_3.md` §L21.1–§L21.2,
contract spec §C06.4, gateway constraint 8).

Extends the unit projection summary (`QCore.HeldUnitReasonCode.UnitSummary`,
mirroring `unresolved_projection_reason` in
`crates/qcore-c-gateway/src/legacy_c.rs` and `ReasonCategory::classify` in
`crates/qcore-schemas/src/reason.rs`) with a dedicated `refutedHeld` count for
calls held because their callee's declared contract was refuted by its own
analysed body (`contract-refuted-by-body`) or withdrawn by the in-unit mode
gate (`mode-*-contradiction`, `mode-unread-base-no-summary`).

## What is proved

* **Refuted/withdrawn hold classifies as `staleEvidence`.** Whenever
  `refutedHeld > 0`, `classifySummary` returns `.staleEvidence`, ahead of the
  source categories (`.unsupportedSyntax`, `.residualCustody`) and never as a
  human-resolvable category.
* **Refuted/withdrawn hold beats `unsupportedSyntax`.** Even when
  `unsupported > 0` (or `aliases > 0`, `conflicts > 0`, `standing > 0`), a
  nonzero `refutedHeld` classifies as `.staleEvidence`, never
  `.unsupportedSyntax`.
* **Never `Safe`, never `Pending`.** Any summary with `refutedHeld > 0` has
  verdict `.unknown` (never `.safe`, never `.pending`); more generally, any
  summary with any hold (`reviewHeld`, `pinHeld`, `retentionHeld`, or
  `refutedHeld`) nonzero never has verdict `.safe`.
* **Pending-only human-resolvability preserved.** `isHumanResolvable
  (classifySummary s) = true ↔ s.verdict = .pending` holds across the extended
  summary.
* **Non-refuted units unchanged.** Whenever `refutedHeld = 0`, both `verdict`
  and `classifySummary` agree identically with
  `QCore.HeldUnitReasonCode.UnitSummary`.
-/

namespace QCore.RefutedHoldUnitReason

open QCore.ReasonCategory
open QCore.ReasonCategory.Category
open QCore.VerdictSemigroup

/-- Counts carried by a `resource projection unresolved: …` unit summary,
including `refutedHeld` for refuted-contract and mode-withdrawn holds. -/
structure UnitSummary where
  unsupported : Nat
  aliases : Nat
  conflicts : Nat
  reviewHeld : Nat
  pinHeld : Nat
  retentionHeld : Nat
  standing : Nat
  refutedHeld : Nat
  deriving DecidableEq, Repr

namespace UnitSummary

/-- Projection onto the pre-W45-REFUTED-HOLD-UNIT-REASON summary. -/
def toBase (s : UnitSummary) : QCore.HeldUnitReasonCode.UnitSummary where
  unsupported := s.unsupported
  aliases := s.aliases
  conflicts := s.conflicts
  reviewHeld := s.reviewHeld
  pinHeld := s.pinHeld
  retentionHeld := s.retentionHeld
  standing := s.standing

/-- Whether the summary has no non-`Pending` (`Unknown`) reasons open. -/
def noNonHeldOpen (s : UnitSummary) : Bool :=
  s.unsupported == 0 && s.aliases == 0 && s.conflicts == 0 &&
    s.standing == 0 && s.refutedHeld == 0

/-- Whether the summary has at least one human-resolvable (`Pending`) hold. -/
def hasPendingHold (s : UnitSummary) : Bool :=
  s.reviewHeld > 0 || s.pinHeld > 0 || s.retentionHeld > 0

/-- Whether the summary has at least one hold of any kind (human-resolvable or
refuted/mode-withdrawn). -/
def hasAnyHold (s : UnitSummary) : Bool :=
  s.hasPendingHold || s.refutedHeld > 0

/-- The four-value verdict induced by a non-`Unsafe` unit summary (the join of
`Safe < Pending < Unknown < Unsafe` over its counted diagnostics). -/
def verdict (s : UnitSummary) : V :=
  if s.noNonHeldOpen then
    if s.hasPendingHold then .pending else .safe
  else
    .unknown

/-- The closed reason-code classification of a unit summary, mirroring
`ReasonCategory::classify` on `resource projection unresolved: …`. -/
def classifySummary (s : UnitSummary) : Category :=
  if s.noNonHeldOpen then
    if s.reviewHeld > 0 then .awaitingHumanReview
    else if s.pinHeld > 0 then .contractPinMismatch
    else if s.retentionHeld > 0 then .retentionUndecided
    else .residualCustody
  else if s.refutedHeld > 0 then
    .staleEvidence
  else if s.unsupported > 0 || s.standing > 0 || s.retentionHeld > 0 then
    .unsupportedSyntax
  else
    .residualCustody

/-- Totality: every unit summary classifies to a member of the closed
vocabulary. -/
theorem classifySummary_total (s : UnitSummary) :
    ∃ c, classifySummary s = c ∧ c ∈ Category.all := by
  refine ⟨classifySummary s, rfl, QCore.ReasonCategory.all_is_complete _⟩

private theorem noNonHeldOpen_false_of_refuted (s : UnitSummary)
    (hr : s.refutedHeld > 0) : s.noNonHeldOpen = false := by
  have hne : (s.refutedHeld == 0) = false := by
    simp [Nat.ne_of_gt hr]
  simp [noNonHeldOpen, hne]

/-- Any unit with a refuted-contract or mode-withdrawn hold classifies as
`staleEvidence`. -/
theorem refuted_hold_classifies_staleEvidence (s : UnitSummary)
    (hr : s.refutedHeld > 0) :
    classifySummary s = .staleEvidence := by
  have hno := noNonHeldOpen_false_of_refuted s hr
  simp [classifySummary, hno, hr]

/-- Refuted/withdrawn hold precedence: a unit with both a refuted/withdrawn hold
and `unsupported > 0` classifies as `staleEvidence`, never `unsupportedSyntax`. -/
theorem refuted_hold_beats_unsupported_syntax (s : UnitSummary)
    (hr : s.refutedHeld > 0) (_hu : s.unsupported > 0) :
    classifySummary s = .staleEvidence ∧
      classifySummary s ≠ .unsupportedSyntax := by
  have hc := refuted_hold_classifies_staleEvidence s hr
  refine ⟨hc, ?_⟩
  rw [hc]
  decide

/-- A unit whose only open leaves are refuted/withdrawn holds has verdict
`Unknown` and classifies as `staleEvidence`, NOT `unsupportedSyntax`. -/
theorem refuted_hold_only_not_unsupported_syntax (s : UnitSummary)
    (hr : s.refutedHeld > 0)
    (_hu : s.unsupported = 0) (_ha : s.aliases = 0) (_hc : s.conflicts = 0)
    (_hrev : s.reviewHeld = 0) (_hpin : s.pinHeld = 0)
    (_hret : s.retentionHeld = 0) (_hst : s.standing = 0) :
    s.verdict = .unknown ∧
      classifySummary s = .staleEvidence ∧
      classifySummary s ≠ .unsupportedSyntax := by
  have hno := noNonHeldOpen_false_of_refuted s hr
  refine ⟨by simp [verdict, hno], refuted_hold_classifies_staleEvidence s hr, ?_⟩
  rw [refuted_hold_classifies_staleEvidence s hr]
  decide

/-- Any unit with a refuted-contract or mode-withdrawn hold has verdict
`Unknown` (never `Safe`, never `Pending`), is never human-resolvable, and does
not describe the analysed source. -/
theorem refuted_hold_is_unknown_never_pending_or_safe (s : UnitSummary)
    (hr : s.refutedHeld > 0) :
    s.verdict = .unknown ∧
      s.verdict ≠ .safe ∧
      s.verdict ≠ .pending ∧
      isHumanResolvable (classifySummary s) = false ∧
      describesAnalysedSource (classifySummary s) = false := by
  have hno := noNonHeldOpen_false_of_refuted s hr
  have hc := refuted_hold_classifies_staleEvidence s hr
  refine ⟨by simp [verdict, hno], ?_, ?_, ?_, ?_⟩
  · simp [verdict, hno]
  · simp [verdict, hno]
  · simp [hc, isHumanResolvable]
  · simp [hc, describesAnalysedSource, Category.subject]

/-- Fail-closed: `Safe` is never produced when any hold (review, pin,
retention, or refuted/withdrawn) is nonzero. -/
theorem any_hold_never_safe (s : UnitSummary) (hh : s.hasAnyHold = true) :
    s.verdict ≠ .safe := by
  unfold hasAnyHold at hh
  simp only [Bool.or_eq_true, decide_eq_true_eq] at hh
  cases hh with
  | inl hp =>
    unfold verdict
    cases hno : s.noNonHeldOpen <;> simp [hp]
  | inr hr =>
    exact (refuted_hold_is_unknown_never_pending_or_safe s hr).2.1

/-- Non-refuted units are unchanged: when `refutedHeld = 0`, both `verdict` and
`classifySummary` agree identically with `QCore.HeldUnitReasonCode.UnitSummary`. -/
theorem non_refuted_agrees_with_base (s : UnitSummary)
    (hr : s.refutedHeld = 0) :
    s.verdict = s.toBase.verdict ∧
      classifySummary s = s.toBase.classifySummary := by
  have hno : s.noNonHeldOpen = s.toBase.noNonHeldOpen := by
    simp [noNonHeldOpen, QCore.HeldUnitReasonCode.UnitSummary.noNonHeldOpen, toBase, hr]
  have hp : s.hasPendingHold = s.toBase.hasHeld := by
    simp [hasPendingHold, QCore.HeldUnitReasonCode.UnitSummary.hasHeld, toBase]
  constructor
  · unfold verdict QCore.HeldUnitReasonCode.UnitSummary.verdict
    rw [hno, hp]
  · unfold classifySummary QCore.HeldUnitReasonCode.UnitSummary.classifySummary
    rw [hno]
    simp [toBase, hr]

/-- Exact equivalence preserved: a unit summary classifies as human-resolvable
IF AND ONLY IF its verdict is `Pending`. -/
theorem human_resolvable_iff_pending (s : UnitSummary) :
    isHumanResolvable (classifySummary s) = true ↔ s.verdict = .pending := by
  by_cases hr : s.refutedHeld > 0
  · have h := refuted_hold_is_unknown_never_pending_or_safe s hr
    simp [h.1, h.2.2.2.1]
  · have hr0 : s.refutedHeld = 0 := Nat.eq_zero_of_not_pos hr
    have ⟨hv, hc⟩ := non_refuted_agrees_with_base s hr0
    rw [hv, hc]
    exact QCore.HeldUnitReasonCode.UnitSummary.human_resolvable_iff_pending s.toBase

/-- Backward compatibility: a summary with no holds of any kind and no standing
reasons classifies identically to the pre-hold rule (`unsupportedSyntax` if
`unsupported > 0`, else `residualCustody`). -/
theorem no_holds_no_standing_unchanged (s : UnitSummary)
    (hrev : s.reviewHeld = 0) (hpin : s.pinHeld = 0)
    (hret : s.retentionHeld = 0) (hst : s.standing = 0)
    (href : s.refutedHeld = 0) :
    classifySummary s =
      (if s.unsupported > 0 then .unsupportedSyntax else .residualCustody) := by
  have ⟨_, hc⟩ := non_refuted_agrees_with_base s href
  rw [hc]
  exact QCore.HeldUnitReasonCode.UnitSummary.no_holds_no_standing_unchanged
    s.toBase hrev hpin hret hst

end UnitSummary

end QCore.RefutedHoldUnitReason
