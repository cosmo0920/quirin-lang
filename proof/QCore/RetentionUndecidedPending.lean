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
import QCore.ReviewHoldStanding

/-!
# A named undecided retention is `Pending`

Card **FQ-41** (follow-up `RETENTION-UNDECIDED-PENDING`; gateway rule 12t
amended in place; contract specification §C04.14; language specification
§L21.2). USER DECISION 2026-10-05, verbatim from the contract specification:
the caller "must establish that `P`'s object outlives the holder (or the
holder is reset or destroyed first), otherwise Pending or Unknown, never
Safe".

Route G refuses every retention it cannot decide as `retention-undecided`.
This module models which of those refusals is a hold for a named human act
and what that does to a row:

* **The forms.** A call-site refusal naming both the retained object and the
  holder (`callSiteNamed`) is held for one named act, a review that the
  holder does not outlive the object. Every other form (an unread retained
  actual or holder, an exit at which a holder may outlive the frame, a
  poisoned record, a release while held, an overwrite of rules 70 and 116)
  stays an unresolved `Unknown` link. The Rust classifier is
  `retained_by::named_undecided_retention` and `legacy_verdict::is_held_call`;
  `formVectors`, generated from
  `crates/qcore-c-gateway/tests/vectors/retention_undecided_pending.vectors.json`,
  binds the two row by row.
* **The leaf.** A named hold is `Pending`; every other form is `Unknown`; no
  form is `Safe` or `Unsafe`.
* **The row.** By the join (`QCore.VerdictSemigroup`), a row with a named hold
  is never `Safe`; a row with any other `Unknown` leaf is `Unknown`; a row
  with a violation stays `Unsafe`; a row is `Pending` only when every leaf is
  `Safe` or a human-resolvable hold.
* **The standing check.** `QCore.ReviewHoldStanding` publishes a `Pending` row
  joined with the reasons its analysis with every hold accepted records; with
  the retention review among the holds, a reason that would stand makes the
  row `Unknown`, and nothing makes it `Safe` or `Unsafe`.

## What this is not

That the Rust classifier reads exactly these forms is the vectors' and the
gateway tests' claim, not a theorem (constraint 28: the Lean-to-Rust
correspondence is maintained by review). Whether a person's review is right is
outside the model: a `Pending` row is not `Safe` and stays in every
denominator.
-/

namespace QCore.RetentionUndecidedPending

open QCore.ReasonCategory
open QCore.VerdictSemigroup
open QCore.ReviewHoldStanding

/-- The refusal forms of gateway rule 12t's `retention-undecided` family and
its neighbours. -/
inductive Form where
  /-- ``call to `F` retains `P` in `H`, …`` with `P` and `H` both spelled. -/
  | callSiteNamed
  /-- The same refusal with the retained actual unread (`?`). -/
  | callSiteUnreadRetained
  /-- The same refusal with the holder unread (`?`). -/
  | callSiteUnreadHolder
  /-- An exit at which a holder still retaining may outlive the frame. -/
  | exitHolder
  /-- An exit at which a poisoned record is still held. -/
  | exitPoisoned
  /-- A release or transfer of an object a live holder retains. -/
  | releasedWhileHeld
  /-- A derived retention or neutral-init summary's overwrite refusal. -/
  | overwrite
  /-- Card `RETENTION-DESCRIPTOR-UNDECIDED-PENDING` (cards FQ-34 and FQ-41):
  the call-site refusal of a retained descriptor
  (``call to `F` retains descriptor `P` in `H`, …``, contract specification
  §C04.14 "Retained descriptors") with `P` and `H` both spelled. Held for one
  named act, a review that `H` does not outlive the descriptor `P` designates
  (or is reset or destroyed before `P` is closed), so it is `Pending`, never
  `Safe`. -/
  | callSiteDescriptor
  /-- The same descriptor refusal with the retained actual unread (`?`). -/
  | callSiteDescriptorUnreadRetained
  /-- The same descriptor refusal with the holder unread (`?`). -/
  | callSiteDescriptorUnreadHolder
  deriving DecidableEq, Repr

/-- Whether a form is a hold for the named review (the Rust
`named_undecided_retention(..).is_some()`). -/
def isHold : Form → Bool
  | .callSiteNamed => true
  | .callSiteDescriptor => true
  | _ => false

/-- The link a form contributes to its function's chain. -/
def link (f : Form) : Link :=
  if isHold f then .held .retentionUndecided else .unresolved .incompleteObligationCoverage

/-- The verdict one refusal contributes. -/
def leaf (f : Form) : V := (link f).value

theorem the_retention_reason_is_human_resolvable :
    Category.isHumanResolvable .retentionUndecided = true := rfl

theorem the_retention_reason_never_supports_unsafe :
    Category.maySupportUnsafe .retentionUndecided = false := rfl

/-- A named pointer hold is `Pending`. -/
theorem a_named_hold_is_pending : leaf .callSiteNamed = .pending := rfl

/-- Card `RETENTION-DESCRIPTOR-UNDECIDED-PENDING`: a named descriptor hold is
`Pending`, never `Safe`. -/
theorem a_named_descriptor_hold_is_pending : leaf .callSiteDescriptor = .pending := rfl

/-- Exactly the named pointer and named descriptor holds are `Pending`. -/
theorem pending_iff_named (f : Form) :
    leaf f = .pending ↔ f = .callSiteNamed ∨ f = .callSiteDescriptor := by
  cases f <;> decide

/-- Every other form keeps its `Unknown`. -/
theorem every_other_form_is_unknown (f : Form) (other : isHold f = false) :
    leaf f = .unknown := by
  cases f <;> simp_all [isHold, leaf, link, Link.value]

/-- No retention form is `Safe`. -/
theorem no_form_is_safe (f : Form) : leaf f ≠ .safe := by
  cases f <;> decide

/-- No retention form is `Unsafe`: an undecided retention accuses nothing. -/
theorem no_form_is_unsafe (f : Form) : leaf f ≠ .provisionalUnsafe := by
  cases f <;> decide

/-- An unread retained descriptor (`?`) is no hold; it stays `Unknown`. -/
theorem an_unread_descriptor_retained_is_unknown :
    leaf .callSiteDescriptorUnreadRetained = .unknown := rfl

/-- A descriptor refusal with an unread holder (`?`) is no hold; it stays
`Unknown`. -/
theorem an_unread_descriptor_holder_is_unknown :
    leaf .callSiteDescriptorUnreadHolder = .unknown := rfl

/-- A row with a named hold is never `Safe`. -/
theorem a_row_with_a_hold_is_never_safe {xs : List V} (member : leaf .callSiteNamed ∈ xs) :
    fold xs ≠ .safe :=
  pending_never_folds_to_safe member

/-- A row with a named descriptor hold is never `Safe`. -/
theorem a_row_with_a_descriptor_hold_is_never_safe {xs : List V}
    (member : leaf .callSiteDescriptor ∈ xs) :
    fold xs ≠ .safe :=
  pending_never_folds_to_safe member

/-- A row with any `Unknown` leaf (another retention form or any other
unresolved construct) is never `Pending`, nor `Safe`. -/
theorem an_unknown_leaf_keeps_the_row_above_pending {xs : List V}
    (member : V.unknown ∈ xs) : 2 ≤ (fold xs).rank :=
  every_link_is_below_the_fold member

/-- A violation keeps the row `Unsafe`: a hold never lowers it. -/
theorem a_violation_keeps_the_row_unsafe {xs : List V}
    (member : V.provisionalUnsafe ∈ xs) : fold xs = .provisionalUnsafe := by
  have := every_link_is_below_the_fold member
  cases h : fold xs <;> simp_all [V.rank]

/-- A row is `Pending` only when every leaf is `Safe` or `Pending`. -/
theorem pending_only_if_every_leaf_is_a_hold {xs : List V} (pending : fold xs = .pending)
    {x : V} (member : x ∈ xs) : x = .safe ∨ x = .pending := by
  have := every_link_is_below_the_fold member
  rw [pending] at this
  cases x <;> simp_all [V.rank]

/-- The card's shape: a function whose only leaves are named holds is
`Pending`. -/
theorem only_named_holds_make_a_pending_row (n : Nat) (positive : 0 < n) :
    fold ((List.replicate n Form.callSiteNamed).map leaf) = .pending := by
  induction n with
  | zero => contradiction
  | succ k ih =>
    cases k with
    | zero => rfl
    | succ j =>
      simp only [List.replicate_succ, List.map_cons, fold] at ih ⊢
      rw [ih (Nat.succ_pos _)]
      rfl

/-- A named hold beside an exit refusal is `Unknown`, not `Pending`. -/
theorem a_hold_beside_an_exit_refusal_is_unknown :
    fold [leaf .callSiteNamed, leaf .exitHolder] = .unknown := rfl

/-- A named descriptor hold beside an exit refusal is `Unknown`, not `Pending`. -/
theorem a_descriptor_hold_beside_an_exit_refusal_is_unknown :
    fold [leaf .callSiteDescriptor, leaf .exitHolder] = .unknown := rfl

/-- The standing check: a row held only for the retention review whose
analysis with the review accepted records another refusal is `Unknown`. -/
theorem a_hold_beside_a_standing_refusal_is_unknown (refusal : Category) :
    (Row.mk [link .callSiteNamed] [Link.unresolved refusal]).published = .unknown :=
  (Row.a_held_call_beside_a_standing_refusal_is_unknown .retentionUndecided refusal rfl).2

/-- The standing check for a named descriptor hold: another refusal recorded
with the review accepted makes the row `Unknown`. -/
theorem a_descriptor_hold_beside_a_standing_refusal_is_unknown (refusal : Category) :
    (Row.mk [link .callSiteDescriptor] [Link.unresolved refusal]).published = .unknown :=
  (Row.a_held_call_beside_a_standing_refusal_is_unknown .retentionUndecided refusal rfl).2

/-- The standing check never publishes a violation the accepted review would
let the analysis see as `Unsafe`: it is `Unknown`. -/
theorem an_alleged_violation_behind_a_hold_is_unknown :
    (Row.mk [link .callSiteNamed] [Link.violation]).published = .unknown :=
  Row.an_alleged_violation_is_unknown .retentionUndecided rfl

/-- The standing check never publishes a violation behind a descriptor hold as
`Unsafe`: it is `Unknown`. -/
theorem an_alleged_violation_behind_a_descriptor_hold_is_unknown :
    (Row.mk [link .callSiteDescriptor] [Link.violation]).published = .unknown :=
  Row.an_alleged_violation_is_unknown .retentionUndecided rfl

/-- The standing check never lowers the held verdict, so a held row is never
published `Safe`. -/
theorem a_held_row_is_never_published_safe (resolved : List Link) :
    (Row.mk [link .callSiteNamed] resolved).published ≠ .safe := by
  intro safe
  have low := Row.never_lowers_the_held_verdict (Row.mk [link .callSiteNamed] resolved)
  rw [safe] at low
  simp [Row.heldVerdict, fold, link, isHold, Link.value, join_safe, V.rank,
    Category.isHumanResolvable] at low

/-- The standing check never publishes a descriptor-held row `Safe`. -/
theorem a_descriptor_held_row_is_never_published_safe (resolved : List Link) :
    (Row.mk [link .callSiteDescriptor] resolved).published ≠ .safe := by
  intro safe
  have low := Row.never_lowers_the_held_verdict (Row.mk [link .callSiteDescriptor] resolved)
  rw [safe] at low
  simp [Row.heldVerdict, fold, link, isHold, Link.value, join_safe, V.rank,
    Category.isHumanResolvable] at low

end QCore.RetentionUndecidedPending
