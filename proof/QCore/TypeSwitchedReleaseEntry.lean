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
# Formal-identity entry seeding for type-switched releases (card RK-OP-DESTROY-FORMAL-IDENTITY)

Abstract model of rule 12o's self-body entry seeding
(`RetainingContract::is_type_switched_release_entry` in
`crates/qcore-schemas/src/retained_by.rs`,
`CustodyDerivation::entry_contract` / `has_type_switched_release_entry` in
`crates/qcore-c-gateway/src/legacy_summary.rs`, and
`analyze_defined_function_unscoped` in `crates/qcore-c-gateway/src/legacy_c.rs`).

A declared wrapper around a type-switched release (such as
`rd_kafka_op_err_destroy(rko)` calling `if (rko) rd_kafka_op_destroy(rko);`)
carries `resource_discriminant`, `resource_arm_*` with `otherwise`, and
optionally `resource_callback_member_invoked` on that same formal, so it lives
in `ResourceContracts::retaining` rather than `ResourceContracts::functions`.

* **Eligibility (`isTypeSwitchedReleaseEntry`).** Entry seeding is admitted
  only when the declaration has a discriminant, a total arm table (`otherwise`
  present), a `Released` mode on the discriminated formal, unwithdrawn
  callbacks restricted to `MemberInvoked` on that formal, and no other
  side-table clauses. `armsWithdrawn` (set when a delegating wrapper has no
  `switch` in its own body) continues to refuse callers fail-closed without
  blocking self-body entry seeding.
* **Verdict preservation (`decideEntryVerdict`).** A body that matches every
  exit under its declared entry discharges (`safe`); a validated violation
  under that entry (double release, use-after-release, unchecked null release)
  stays `unsafe_` rather than falling back to the unbound analysis and
  downgrading to `unknown`; an unmatched exit (leaking on a branch) or
  unresolved operand (unrelated pointer / union alias) falls back fail-closed
  and is never `safe`.
-/

namespace QCore.TypeSwitchedReleaseEntry

/-- Abstract parameter custody mode at the discriminated formal. -/
inductive EntryParamMode where
  | releasedNonNull
  | releasedNullable
  | borrowed
  | other
  deriving DecidableEq, Repr

/-- Whether a parameter mode is a declared `Released` formal. -/
def EntryParamMode.isReleased : EntryParamMode → Bool
  | .releasedNonNull => true
  | .releasedNullable => true
  | .borrowed => false
  | .other => false

/-- Abstract shape of a `RetainingContract` for entry-seeding eligibility. -/
structure RetainingShape where
  hasDiscriminant : Bool
  hasArms : Bool
  hasOtherwise : Bool
  discriminatedParam : EntryParamMode
  callbacksWithdrawn : Bool
  callbacksOnlySameParamMember : Bool
  hasOtherSideClauses : Bool
  armsWithdrawn : Bool
  deriving DecidableEq, Repr

/-- Matches `RetainingContract::is_type_switched_release_entry`. -/
def isTypeSwitchedReleaseEntry (s : RetainingShape) : Bool :=
  s.hasDiscriminant &&
  s.hasArms &&
  s.hasOtherwise &&
  s.discriminatedParam.isReleased &&
  !s.callbacksWithdrawn &&
  s.callbacksOnlySameParamMember &&
  !s.hasOtherSideClauses

/-- Abstract gateway analysis verdict. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Matches `analyze_defined_function_unscoped` for a type-switched release
entry contract: a matching `safe` run discharges; an `unsafe_` run under the
declared entry stays `unsafe_`; everything else falls back to the unbound
contract-free analysis. -/
def decideEntryVerdict
    (eligible : Bool)
    (candidateStatus : Verdict)
    (observationsMatch : Bool)
    (fallbackStatus : Verdict) : Verdict :=
  if !eligible then
    fallbackStatus
  else if candidateStatus == .safe && observationsMatch then
    .safe
  else if candidateStatus == .unsafe_ then
    .unsafe_
  else
    fallbackStatus

/-! ## Eligibility theorems -/

theorem borrowed_formal_never_eligible (s : RetainingShape)
    (h : s.discriminatedParam = .borrowed) :
    isTypeSwitchedReleaseEntry s = false := by
  unfold isTypeSwitchedReleaseEntry
  simp [h, EntryParamMode.isReleased]

theorem missing_otherwise_never_eligible (s : RetainingShape)
    (h : s.hasOtherwise = false) :
    isTypeSwitchedReleaseEntry s = false := by
  unfold isTypeSwitchedReleaseEntry
  simp [h]

theorem withdrawn_callbacks_never_eligible (s : RetainingShape)
    (h : s.callbacksWithdrawn = true) :
    isTypeSwitchedReleaseEntry s = false := by
  unfold isTypeSwitchedReleaseEntry
  simp [h]

theorem other_side_clauses_never_eligible (s : RetainingShape)
    (h : s.hasOtherSideClauses = true) :
    isTypeSwitchedReleaseEntry s = false := by
  unfold isTypeSwitchedReleaseEntry
  simp [h]

theorem eligible_implies_released_formal (s : RetainingShape)
    (h : isTypeSwitchedReleaseEntry s = true) :
    s.discriminatedParam = .releasedNonNull ∨ s.discriminatedParam = .releasedNullable := by
  unfold isTypeSwitchedReleaseEntry at h
  cases hm : s.discriminatedParam <;> simp [hm, EntryParamMode.isReleased] at h
  · exact Or.inl rfl
  · exact Or.inr rfl

theorem arms_withdrawn_does_not_block_self_entry (s : RetainingShape) (w : Bool) :
    isTypeSwitchedReleaseEntry { s with armsWithdrawn := w } = isTypeSwitchedReleaseEntry s := by
  unfold isTypeSwitchedReleaseEntry
  rfl

/-! ## Verdict soundness theorems -/

theorem matching_safe_wrapper_discharges (fb : Verdict) :
    decideEntryVerdict true .safe true fb = .safe := by
  rfl

theorem double_release_stays_unsafe (m : Bool) (fb : Verdict) :
    decideEntryVerdict true .unsafe_ m fb = .unsafe_ := by
  rfl

theorem unmatched_exit_never_safe (cs fb : Verdict) (hfb : fb ≠ .safe) :
    decideEntryVerdict true cs false fb ≠ .safe := by
  cases cs <;> simp [decideEntryVerdict, hfb]

theorem unknown_candidate_never_safe (m : Bool) (fb : Verdict) (hfb : fb ≠ .safe) :
    decideEntryVerdict true .unknown m fb ≠ .safe := by
  simp [decideEntryVerdict, hfb]

theorem ineligible_falls_back (cs : Verdict) (m : Bool) (fb : Verdict) :
    decideEntryVerdict false cs m fb = fb := by
  rfl

theorem non_released_formal_never_discharges_via_entry
    (s : RetainingShape) (cs fb : Verdict) (m : Bool)
    (h : s.discriminatedParam = .borrowed) (hfb : fb ≠ .safe) :
    decideEntryVerdict (isTypeSwitchedReleaseEntry s) cs m fb ≠ .safe := by
  rw [borrowed_formal_never_eligible s h]
  exact hfb

/-! ## Concrete decision vectors (checked by Rust unit tests) -/

/-- `(eligible, candidateStatus, observationsMatch, fallbackStatus, expected)`. -/
def entryVerdictVectors : List (Bool × Verdict × Bool × Verdict × Verdict) := [
  -- Wrapper matching every exit discharges cleanly.
  (true,  .safe,    true,  .unknown, .safe),
  -- Double release / use-after-release / unchecked null release stays Unsafe.
  (true,  .unsafe_, false, .unknown, .unsafe_),
  (true,  .unsafe_, true,  .unknown, .unsafe_),
  -- Branch leak: candidate Safe but observations_match_contract is false -> Unknown.
  (true,  .safe,    false, .unknown, .unknown),
  -- Unrelated pointer or union alias -> Unknown.
  (true,  .unknown, false, .unknown, .unknown),
  (true,  .unknown, true,  .unknown, .unknown),
  -- Ineligible (e.g. borrowed formal or missing otherwise) -> fallback.
  (false, .safe,    true,  .unknown, .unknown),
  (false, .unsafe_, false, .unknown, .unknown)
]

theorem entry_verdict_vectors_hold :
    entryVerdictVectors.all (fun (e, cs, m, fb, exp) => decideEntryVerdict e cs m fb == exp) = true := by
  decide

end QCore.TypeSwitchedReleaseEntry
