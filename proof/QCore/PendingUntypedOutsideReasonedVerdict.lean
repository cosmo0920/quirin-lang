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
# Typed `PendingReason` enforcement on read-back and gateway paths

Card **PENDING-UNTYPED-OUTSIDE-REASONEDVERDICT** (language specification §L21.2).

`ReasonedVerdict::pending` requires a closed human-resolvable `PendingReason`.
This module formalizes the same invariant across the gateway diagnostic
classifier (`crates/qcore-c-gateway/src/legacy_verdict.rs`) and every report /
row read-back path (`crates/qcore-schemas/src/verdict.rs`,
`crates/qcore-audit/src/{checkpoint,compose,user_plugins,revision_compare,subcommand_plugins}.rs`):

* Every `Pending` read-back requires a closed human-resolvable `PendingReason`
  category; a bare `"Pending"` with no reason code or a non-human-resolvable
  reason code fails closed to `Unknown`.
* Every gateway `Pending` diagnostic is backed by a typed `PendingReason`; any
  other unsupported diagnostic fails closed to `Unknown`.
* Dropping a reason code never lowers a verdict toward `Safe` (monotone in the
  verdict lattice `Safe < Pending < Unknown < Unsafe`).
-/

namespace QCore.PendingUntypedOutsideReasonedVerdict

open QCore.ReasonCategory
open QCore.VerdictSemigroup

/-- The closed set of human-resolvable `PendingReason` values
(`crates/qcore-schemas/src/verdict.rs`). -/
inductive PendingReason where
  | awaitingHumanReview
  | contractPinMismatch
  | pluginClaimUncertified
  | outerContract
  | retentionUndecided
  deriving DecidableEq, Repr

/-- The §L21.1 `Category` each `PendingReason` maps to. -/
def PendingReason.category : PendingReason → Category
  | .awaitingHumanReview => .awaitingHumanReview
  | .contractPinMismatch => .contractPinMismatch
  | .pluginClaimUncertified => .pluginClaimUncertified
  | .outerContract => .outerContract
  | .retentionUndecided => .retentionUndecided

/-- Parse a §L21.1 `Category` into a `PendingReason` iff it is human-resolvable. -/
def PendingReason.ofCategory : Category → Option PendingReason
  | .awaitingHumanReview => some .awaitingHumanReview
  | .contractPinMismatch => some .contractPinMismatch
  | .pluginClaimUncertified => some .pluginClaimUncertified
  | .outerContract => some .outerContract
  | .retentionUndecided => some .retentionUndecided
  | _ => none

theorem PendingReason.ofCategory_category (r : PendingReason) :
    PendingReason.ofCategory r.category = some r := by
  cases r <;> rfl

theorem PendingReason.category_is_human_resolvable (r : PendingReason) :
    Category.isHumanResolvable r.category = true := by
  cases r <;> rfl

theorem PendingReason.ofCategory_isSome_iff_human_resolvable (c : Category) :
    (PendingReason.ofCategory c).isSome = true ↔ Category.isHumanResolvable c = true := by
  cases c <;> decide

theorem PendingReason.ofCategory_eq_some_implies_category {c : Category} {r : PendingReason}
    (h : PendingReason.ofCategory c = some r) : c = r.category := by
  cases c <;> cases r <;> simp_all [PendingReason.ofCategory, PendingReason.category]

/-- Wire status spellings accepted by audit read-back paths. -/
inductive WireStatus where
  | safe
  | pending
  | unknown
  | provisionalUnsafe
  | dataOnly
  | gatewayFailure
  | unrecognized
  deriving DecidableEq, Repr

/-- Fail-closed read-back of `(status, reason_code)` into the four-value verdict
lattice (`Verdict::from_status_with_reason` / `checkpoint::unit_verdict_with_reason`
/ `subcommand_plugins::host_verdicts`). -/
def readBackVerdict (status : WireStatus) (reason : Option Category) : V :=
  match status with
  | .safe => .safe
  | .dataOnly => .safe
  | .provisionalUnsafe => .provisionalUnsafe
  | .unknown => .unknown
  | .gatewayFailure => .unknown
  | .unrecognized => .unknown
  | .pending =>
    match reason.bind PendingReason.ofCategory with
    | some _ => .pending
    | none => .unknown

/-- A bare `"Pending"` without a reason code fails closed to `Unknown`. -/
theorem unreasoned_pending_fails_closed_to_unknown :
    readBackVerdict .pending none = .unknown := rfl

/-- A `"Pending"` paired with a non-human-resolvable reason code fails closed to
`Unknown`. -/
theorem non_human_resolvable_pending_fails_closed_to_unknown (c : Category)
    (h : Category.isHumanResolvable c = false) :
    readBackVerdict .pending (some c) = .unknown := by
  cases c <;> simp_all [Category.isHumanResolvable, readBackVerdict, PendingReason.ofCategory]

/-- Every typed `PendingReason` is preserved as `Pending` on read-back. -/
theorem typed_pending_reason_preserved (r : PendingReason) :
    readBackVerdict .pending (some r.category) = .pending := by
  cases r <;> rfl

/-- Read-back produces `Pending` if and only if the status is `"Pending"` and
the reason code is a typed `PendingReason`. -/
theorem read_back_pending_iff_typed_reason (s : WireStatus) (oc : Option Category) :
    readBackVerdict s oc = .pending ↔
      s = .pending ∧ ∃ r : PendingReason, oc = some r.category := by
  constructor
  · intro h
    cases s with
    | pending =>
      cases oc with
      | none => simp [readBackVerdict] at h
      | some c =>
        cases hof : PendingReason.ofCategory c with
        | none => simp [readBackVerdict, hof] at h
        | some r =>
          exact ⟨rfl, r, congrArg some (PendingReason.ofCategory_eq_some_implies_category hof)⟩
    | _ => simp [readBackVerdict] at h
  · rintro ⟨rfl, r, rfl⟩
    exact typed_pending_reason_preserved r

/-- Read-back of `"Pending"` is never `Safe`, regardless of reason code. -/
theorem read_back_pending_never_safe (oc : Option Category) :
    readBackVerdict .pending oc ≠ .safe := by
  cases oc with
  | none => decide
  | some c => cases c <;> decide

/-- Dropping a reason code never lowers a verdict toward `Safe`:
`rank (readBackVerdict s (some c)) ≤ rank (readBackVerdict s none)`. -/
theorem dropping_reason_never_lowers_verdict (s : WireStatus) (c : Category) :
    (readBackVerdict s (some c)).rank ≤ (readBackVerdict s none).rank := by
  cases s with
  | pending => cases c <;> decide
  | _ => simp [readBackVerdict]

/-- Folding any list that contains an unreasoned `"Pending"` read-back is never
`Safe` and is at least `Unknown` (`rank ≥ 2`). -/
theorem folded_unreasoned_pending_at_least_unknown (xs : List V)
    (hmem : readBackVerdict .pending none ∈ xs) :
    (V.unknown).rank ≤ (VerdictSemigroup.fold xs).rank := by
  have hle := VerdictSemigroup.every_link_is_below_the_fold hmem
  simpa [unreasoned_pending_fails_closed_to_unknown] using hle

/-- Gateway diagnostic shapes (`crates/qcore-c-gateway/src/legacy_verdict.rs`). -/
inductive GatewayDiagnostic where
  | violation
  | held (reason : PendingReason)
  | otherUnsupported
  | aliasOrConflict
  deriving DecidableEq, Repr

/-- Typed `PendingReason` extracted by `diagnostic_pending_reason`. -/
def gatewayPendingReason : GatewayDiagnostic → Option PendingReason
  | .held r => some r
  | _ => none

/-- Gateway diagnostic verdict backed by `gatewayPendingReason`. -/
def gatewayDiagnosticVerdict : GatewayDiagnostic → V
  | .violation => .provisionalUnsafe
  | .held _ => .pending
  | .otherUnsupported => .unknown
  | .aliasOrConflict => .unknown

/-- A gateway diagnostic produces `Pending` if and only if it carries a typed
`PendingReason`. -/
theorem gateway_pending_iff_typed_reason (d : GatewayDiagnostic) :
    gatewayDiagnosticVerdict d = .pending ↔ (gatewayPendingReason d).isSome = true := by
  cases d <;> simp [gatewayDiagnosticVerdict, gatewayPendingReason]

/-- Concrete witness covering all five `PendingReason` variants, missing reason
code, and non-human-resolvable reason code. -/
theorem concrete_pending_untyped_witness :
    readBackVerdict .pending (some PendingReason.awaitingHumanReview.category) = .pending ∧
    readBackVerdict .pending (some PendingReason.contractPinMismatch.category) = .pending ∧
    readBackVerdict .pending (some PendingReason.pluginClaimUncertified.category) = .pending ∧
    readBackVerdict .pending (some PendingReason.outerContract.category) = .pending ∧
    readBackVerdict .pending (some PendingReason.retentionUndecided.category) = .pending ∧
    readBackVerdict .pending none = .unknown ∧
    readBackVerdict .pending (some .unsupportedSyntax) = .unknown ∧
    gatewayDiagnosticVerdict .otherUnsupported = .unknown ∧
    gatewayDiagnosticVerdict (.held .contractPinMismatch) = .pending := by
  decide

end QCore.PendingUntypedOutsideReasonedVerdict
