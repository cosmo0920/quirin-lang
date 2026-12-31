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

import QCore.ReasonCategory
import QCore.VerdictSemigroup

/-!
# Held-unit reason-code classification

Card **W45-HELD-UNIT-REASON-CODE-NAMES-HOLD-FIRST** (`docs/QCORE_SPEC_r0_3.md`
§L21.1–§L21.2).

Models the unit projection summary (`unresolved_projection_reason` in
`crates/qcore-c-gateway/src/legacy_c.rs`) and its closed reason-code
classification (`ReasonCategory::classify` in
`crates/qcore-schemas/src/reason.rs`).

## What is proved

* **Verdict of a summary.** A unit summary with no unsafe violation has verdict
  `Safe` when all counts are zero, `Pending` when only held counts (`review`,
  `pin`, `retention`) are positive and all non-held counts (`unsupported`,
  `aliases`, `conflicts`, `standing`) are zero, and `Unknown` whenever any
  non-held count is positive.
* **Pending-only human-resolvability.** `classifySummary` returns a
  human-resolvable category (`awaitingHumanReview`, `contractPinMismatch`, or
  `retentionUndecided`) **if and only if** the unit verdict is `Pending`.
* **Standing reasons never classify as human-resolvable.** Any summary with
  `standing > 0` (even beside review, pin, or retention holds) has verdict
  `Unknown` and classifies as `unsupportedSyntax`, which is not
  human-resolvable.
* **Mixed `Pending` + `Unknown` units never classify as human-resolvable.** Any
  summary with `unsupported > 0`, `aliases > 0`, `conflicts > 0`, or
  `standing > 0` has verdict `Unknown` and classifies as a non-human-resolvable
  analysed-source category (`unsupportedSyntax` or `residualCustody`).
* **Totality.** Every unit summary classifies to a unique category in the
  closed vocabulary `QCore.ReasonCategory.Category.all`.
-/

namespace QCore.HeldUnitReasonCode

open QCore.ReasonCategory
open QCore.ReasonCategory.Category
open QCore.VerdictSemigroup

/-- Counts carried by a `resource projection unresolved: …` unit summary,
mirroring `ProjectionSummary` in `crates/qcore-schemas/src/reason.rs` and
`unresolved_projection_reason` in `crates/qcore-c-gateway/src/legacy_c.rs`. -/
structure UnitSummary where
  unsupported : Nat
  aliases : Nat
  conflicts : Nat
  reviewHeld : Nat
  pinHeld : Nat
  retentionHeld : Nat
  standing : Nat
  deriving DecidableEq, Repr

namespace UnitSummary

/-- Whether the summary has no non-held (`Unknown`) reasons open. -/
def noNonHeldOpen (s : UnitSummary) : Bool :=
  s.unsupported == 0 && s.aliases == 0 && s.conflicts == 0 && s.standing == 0

/-- Whether the summary has at least one held (`Pending`) call or retention. -/
def hasHeld (s : UnitSummary) : Bool :=
  s.reviewHeld > 0 || s.pinHeld > 0 || s.retentionHeld > 0

/-- The four-value verdict induced by a non-`Unsafe` unit summary (the join of
`Safe < Pending < Unknown < Unsafe` over its counted diagnostics). -/
def verdict (s : UnitSummary) : V :=
  if s.noNonHeldOpen then
    if s.hasHeld then .pending else .safe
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
  else
    if s.unsupported > 0 || s.standing > 0 || s.retentionHeld > 0 then
      .unsupportedSyntax
    else
      .residualCustody

/-- Totality: every unit summary classifies to a member of the closed
vocabulary. -/
theorem classifySummary_total (s : UnitSummary) :
    ∃ c, classifySummary s = c ∧ c ∈ Category.all := by
  refine ⟨classifySummary s, rfl, QCore.ReasonCategory.all_is_complete _⟩

/-- A `Pending` unit with review holds classifies as `awaitingHumanReview`
(human-resolvable). -/
theorem pending_review_classifies_awaitingHumanReview (s : UnitSummary)
    (hp : s.verdict = .pending) (hr : s.reviewHeld > 0) :
    classifySummary s = .awaitingHumanReview ∧
      isHumanResolvable (classifySummary s) = true := by
  have hno : s.noNonHeldOpen = true := by
    unfold verdict at hp
    cases h : s.noNonHeldOpen
    · simp [h] at hp
    · rfl
  simp [classifySummary, hno, hr, isHumanResolvable]

/-- A `Pending` unit with pin holds (and no review holds) classifies as
`contractPinMismatch` (human-resolvable). -/
theorem pending_pin_classifies_contractPinMismatch (s : UnitSummary)
    (hp : s.verdict = .pending) (hr : s.reviewHeld = 0) (hpin : s.pinHeld > 0) :
    classifySummary s = .contractPinMismatch ∧
      isHumanResolvable (classifySummary s) = true := by
  have hno : s.noNonHeldOpen = true := by
    unfold verdict at hp
    cases h : s.noNonHeldOpen
    · simp [h] at hp
    · rfl
  simp [classifySummary, hno, hr, hpin, isHumanResolvable]

/-- A `Pending` unit with only retention holds classifies as
`retentionUndecided` (human-resolvable). -/
theorem pending_retention_classifies_retentionUndecided (s : UnitSummary)
    (hp : s.verdict = .pending) (hr : s.reviewHeld = 0) (hpin : s.pinHeld = 0)
    (hret : s.retentionHeld > 0) :
    classifySummary s = .retentionUndecided ∧
      isHumanResolvable (classifySummary s) = true := by
  have hno : s.noNonHeldOpen = true := by
    unfold verdict at hp
    cases h : s.noNonHeldOpen
    · simp [h] at hp
    · rfl
  simp [classifySummary, hno, hr, hpin, hret, isHumanResolvable]

/-- Every `Pending` unit classifies as human-resolvable. -/
theorem pending_unit_is_human_resolvable (s : UnitSummary)
    (hp : s.verdict = .pending) :
    isHumanResolvable (classifySummary s) = true := by
  unfold verdict at hp
  cases hno : s.noNonHeldOpen with
  | false => simp [hno] at hp
  | true =>
    cases hh : s.hasHeld with
    | false => simp [hno, hh] at hp
    | true =>
      unfold classifySummary
      simp only [hno, ↓reduceIte]
      by_cases h1 : s.reviewHeld > 0
      · simp [h1, isHumanResolvable]
      · by_cases h2 : s.pinHeld > 0
        · simp [h1, h2, isHumanResolvable]
        · by_cases h3 : s.retentionHeld > 0
          · simp [h1, h2, h3, isHumanResolvable]
          · unfold hasHeld at hh
            simp [h1, h2, h3] at hh

/-- An `Unknown` unit NEVER classifies as human-resolvable, even when it also
has review, pin, or retention holds. -/
theorem unknown_unit_never_human_resolvable (s : UnitSummary)
    (hu : s.verdict = .unknown) :
    isHumanResolvable (classifySummary s) = false := by
  have hno : s.noNonHeldOpen = false := by
    unfold verdict at hu
    cases h : s.noNonHeldOpen with
    | false => rfl
    | true =>
      cases hh : s.hasHeld <;> simp [h, hh] at hu
  unfold classifySummary
  simp only [hno, Bool.false_eq_true, ↓reduceIte]
  split <;> rfl

/-- Exact equivalence: a unit summary classifies as human-resolvable IF AND ONLY
IF its verdict is `Pending`. -/
theorem human_resolvable_iff_pending (s : UnitSummary) :
    isHumanResolvable (classifySummary s) = true ↔ s.verdict = .pending := by
  constructor
  · intro hhr
    unfold verdict
    cases hno : s.noNonHeldOpen with
    | false =>
      unfold classifySummary at hhr
      simp only [hno, Bool.false_eq_true, ↓reduceIte] at hhr
      split at hhr <;> simp [isHumanResolvable] at hhr
    | true =>
      simp only [↓reduceIte]
      cases hh : s.hasHeld with
      | true => rfl
      | false =>
        unfold hasHeld at hh
        simp only [Bool.or_eq_false_iff, decide_eq_false_iff_not] at hh
        rcases hh with ⟨⟨h1, h2⟩, h3⟩
        unfold classifySummary at hhr
        simp [hno, h1, h2, h3, isHumanResolvable] at hhr
  · exact pending_unit_is_human_resolvable s

/-- Any unit with a standing source reason (`standing > 0`) has verdict
`Unknown` and classifies as `unsupportedSyntax` (never human-resolvable),
regardless of any held calls or retentions. -/
theorem standing_reason_never_human_resolvable (s : UnitSummary)
    (hs : s.standing > 0) :
    s.verdict = .unknown ∧
      classifySummary s = .unsupportedSyntax ∧
      isHumanResolvable (classifySummary s) = false := by
  have hst : (s.standing == 0) = false := by
    simp [Nat.ne_of_gt hs]
  have hno : s.noNonHeldOpen = false := by
    simp [noNonHeldOpen, hst]
  have hcond : (s.unsupported > 0 || s.standing > 0 || s.retentionHeld > 0) = true := by
    simp [hs]
  refine ⟨?_, ?_, ?_⟩
  · simp [verdict, hno]
  · simp [classifySummary, hno, hcond]
  · simp [classifySummary, hno, hcond, isHumanResolvable]

/-- An `Unknown` unit always classifies as an analysed-source category
(`unsupportedSyntax` or `residualCustody`). -/
theorem unknown_unit_describes_analysed_source (s : UnitSummary)
    (hu : s.verdict = .unknown) :
    describesAnalysedSource (classifySummary s) = true := by
  have hno : s.noNonHeldOpen = false := by
    unfold verdict at hu
    cases h : s.noNonHeldOpen with
    | false => rfl
    | true =>
      cases hh : s.hasHeld <;> simp [h, hh] at hu
  unfold classifySummary
  simp only [hno, Bool.false_eq_true, ↓reduceIte]
  split <;> rfl

/-- Backward compatibility: a summary with no held calls and no standing
reasons classifies identically to the pre-hold rule (`unsupportedSyntax` if
`unsupported > 0`, else `residualCustody`). -/
theorem no_holds_no_standing_unchanged (s : UnitSummary)
    (hr : s.reviewHeld = 0) (hpin : s.pinHeld = 0)
    (hret : s.retentionHeld = 0) (hst : s.standing = 0) :
    classifySummary s =
      (if s.unsupported > 0 then .unsupportedSyntax else .residualCustody) := by
  unfold classifySummary
  cases hno : s.noNonHeldOpen with
  | true =>
    have hunsup : s.unsupported = 0 := by
      unfold noNonHeldOpen at hno
      simp only [Bool.and_eq_true, beq_iff_eq] at hno
      exact hno.1.1.1
    simp [hunsup, hr, hpin, hret]
  | false =>
    simp [hst, hret]

end UnitSummary

end QCore.HeldUnitReasonCode
