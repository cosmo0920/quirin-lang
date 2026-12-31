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
Card **W45-REVISION-COMPARE-MATCHED-IDENTITY**: `quirin-audit compare`
reports every contract in force whose `matched_reviewed_at` identity differs
between the two runs, stays quiet on identical identities, and preserves all
mode, status and text-digest change detections.

Mirrors `crates/qcore-audit/src/revision_compare.rs`:
- `compare_contract_revision` / `ContractRevisionChange`
-/

namespace QCore.RevisionCompareIdentity

/-- Revision mode of a contract entry in `contract_revision.contracts`. -/
inductive ContractMode where
  | pinned
  | flexible
  deriving DecidableEq, Repr

/-- Status of a contract entry in `contract_revision.contracts`. -/
inductive ContractStatus where
  | pinnedInForce
  | tipInForce
  | flexibleChecked
  | flexibleTrusted
  | flexibleStanding
  | notInForce
  | pendingReview
  deriving DecidableEq, Repr

/-- Whether a contract status means the contract is in force in a run. -/
def ContractStatus.inForce : ContractStatus → Bool
  | .notInForce => false
  | .pendingReview => false
  | _ => true

/-- A single contract snapshot extracted from a run's `contract_revision`
section (its inventory entry plus optional `matched_reviewed_at` identity). -/
structure ContractSnapshot (Digest Identity : Type) where
  mode : ContractMode
  status : ContractStatus
  contractSha256 : Digest
  matchedReviewedAt : Option Identity
  deriving DecidableEq, Repr

/-- Classification produced by `compareContractRevision`. -/
inductive CompareChange where
  | unchanged
  | added
  | removed
  | changed (modeStatusDigestChanged : Bool) (reviewedIdentityChanged : Bool)
  deriving DecidableEq, Repr

/-- Whether `mode`, `status` or `contractSha256` changed between two snapshots. -/
def modeStatusDigestDiffers {Digest Identity : Type}
    [DecidableEq Digest]
    (before after : ContractSnapshot Digest Identity) : Bool :=
  decide (before.mode ≠ after.mode ∨ before.status ≠ after.status ∨
          before.contractSha256 ≠ after.contractSha256)

/-- Whether `matchedReviewedAt` differs between two snapshots. -/
def reviewedIdentityDiffers {Digest Identity : Type}
    [DecidableEq Identity]
    (before after : ContractSnapshot Digest Identity) : Bool :=
  decide (before.matchedReviewedAt ≠ after.matchedReviewedAt)

/-- Compare an optional before/after contract snapshot across two runs,
matching `crates/qcore-audit/src/revision_compare.rs::compare_contract_revision`. -/
def compareContractRevision {Digest Identity : Type}
    [DecidableEq Digest] [DecidableEq Identity]
    (before after : Option (ContractSnapshot Digest Identity)) : CompareChange :=
  let oldIn := match before with
    | some b => b.status.inForce
    | none => false
  let newIn := match after with
    | some a => a.status.inForce
    | none => false
  match oldIn, newIn with
  | false, true => .added
  | true, false => .removed
  | true, true =>
    match before, after with
    | some b, some a =>
      let msd := modeStatusDigestDiffers b a
      let idChg := reviewedIdentityDiffers b a
      if msd || idChg then
        .changed msd idChg
      else
        .unchanged
    | _, _ => .unchanged
  | false, false => .unchanged

/-- Predicate: `compareContractRevision` reports the contract as changed. -/
def CompareChange.isChanged : CompareChange → Bool
  | .changed _ _ => true
  | _ => false

/-- Predicate: `compareContractRevision` reports a reviewed-identity transition. -/
def CompareChange.isIdentityChanged : CompareChange → Bool
  | .changed _ true => true
  | _ => false

/-- Every in-force contract whose `matchedReviewedAt` differs between runs is
flagged as both changed and identity-changed, even when mode, status and text
digest are identical. -/
theorem in_force_identity_transition_is_flagged
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (b a : ContractSnapshot Digest Identity)
    (hb : b.status.inForce = true) (ha : a.status.inForce = true)
    (hdiff : b.matchedReviewedAt ≠ a.matchedReviewedAt) :
    (compareContractRevision (some b) (some a)).isChanged = true ∧
    (compareContractRevision (some b) (some a)).isIdentityChanged = true := by
  have hid : reviewedIdentityDiffers b a = true := by
    simp [reviewedIdentityDiffers, hdiff]
  simp [compareContractRevision, hb, ha, hid, CompareChange.isChanged,
        CompareChange.isIdentityChanged]

/-- Specifically, when a pinned contract stays in force with identical mode,
status and digest but moves between two distinct reviewed identities
(`some id₁ ≠ some id₂`), it is flagged as `changed false true`. -/
theorem same_text_distinct_identities_flagged
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (b a : ContractSnapshot Digest Identity)
    (id₁ id₂ : Identity)
    (hb : b.status.inForce = true) (ha : a.status.inForce = true)
    (hmode : b.mode = a.mode) (hstatus : b.status = a.status)
    (hsha : b.contractSha256 = a.contractSha256)
    (hbid : b.matchedReviewedAt = some id₁)
    (haid : a.matchedReviewedAt = some id₂)
    (hne : id₁ ≠ id₂) :
    compareContractRevision (some b) (some a) = .changed false true := by
  have hmsd : modeStatusDigestDiffers b a = false := by
    simp [modeStatusDigestDiffers, hmode, hstatus, hsha]
  have hid : reviewedIdentityDiffers b a = true := by
    simp [reviewedIdentityDiffers, hbid, haid, hne]
  simp [compareContractRevision, hb, ha, hmsd, hid]

/-- Identical in-force snapshots (including identical `matchedReviewedAt`,
whether `some id` or `none`) are quiet (`unchanged`). -/
theorem identical_identities_are_quiet
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (b a : ContractSnapshot Digest Identity)
    (hb : b.status.inForce = true) (ha : a.status.inForce = true)
    (hmode : b.mode = a.mode) (hstatus : b.status = a.status)
    (hsha : b.contractSha256 = a.contractSha256)
    (hid : b.matchedReviewedAt = a.matchedReviewedAt) :
    compareContractRevision (some b) (some a) = .unchanged := by
  have hmsd : modeStatusDigestDiffers b a = false := by
    simp [modeStatusDigestDiffers, hmode, hstatus, hsha]
  have hidd : reviewedIdentityDiffers b a = false := by
    simp [reviewedIdentityDiffers, hid]
  simp [compareContractRevision, hb, ha, hmsd, hidd]

/-- Every mode, status or text-digest change on an in-force contract is
preserved as changed regardless of whether `matchedReviewedAt` changed. -/
theorem mode_status_digest_change_preserved
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (b a : ContractSnapshot Digest Identity)
    (hb : b.status.inForce = true) (ha : a.status.inForce = true)
    (hdiff : b.mode ≠ a.mode ∨ b.status ≠ a.status ∨
             b.contractSha256 ≠ a.contractSha256) :
    (compareContractRevision (some b) (some a)).isChanged = true := by
  have hmsd : modeStatusDigestDiffers b a = true := by
    simp [modeStatusDigestDiffers, hdiff]
  simp [compareContractRevision, hb, ha, hmsd, CompareChange.isChanged]

/-- Complete characterization of when an in-force contract is flagged as
changed: iff mode, status, digest, or `matchedReviewedAt` differs. -/
theorem in_force_changed_iff
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (b a : ContractSnapshot Digest Identity)
    (hb : b.status.inForce = true) (ha : a.status.inForce = true) :
    (compareContractRevision (some b) (some a)).isChanged = true ↔
      (b.mode ≠ a.mode ∨ b.status ≠ a.status ∨
       b.contractSha256 ≠ a.contractSha256 ∨
       b.matchedReviewedAt ≠ a.matchedReviewedAt) := by
  simp only [compareContractRevision, hb, ha, modeStatusDigestDiffers, reviewedIdentityDiffers]
  by_cases h1 : b.mode ≠ a.mode ∨ b.status ≠ a.status ∨ b.contractSha256 ≠ a.contractSha256
  · simp only [h1, decide_true, Bool.true_or, ↓reduceIte, CompareChange.isChanged, true_iff]
    rcases h1 with h | h | h
    · exact Or.inl h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr (Or.inl h))
  · by_cases h2 : b.matchedReviewedAt ≠ a.matchedReviewedAt
    · simp [h1, h2, CompareChange.isChanged]
    · simp [h1, h2, CompareChange.isChanged]

/-- Adding a contract in force is always reported as `added`. -/
theorem contract_added_in_force
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (a : ContractSnapshot Digest Identity) (ha : a.status.inForce = true) :
    compareContractRevision none (some a) = .added := by
  simp [compareContractRevision, ha]

/-- Removing a contract in force is always reported as `removed`. -/
theorem contract_removed_in_force
    {Digest Identity : Type} [DecidableEq Digest] [DecidableEq Identity]
    (b : ContractSnapshot Digest Identity) (hb : b.status.inForce = true) :
    compareContractRevision (some b) none = .removed := by
  simp [compareContractRevision, hb]

end QCore.RevisionCompareIdentity
