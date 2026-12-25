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

import QCore.RetainedBy
import QCore.ReferenceResult

/-!
# Nullable-result retention (Card U1, §C04.14.2)

Formal model of explicit `resource_retained_by(x, result, nullable)` beside
`resource_return_owned(nullable)` and plain `resource_retained_by(x, result)`
beside `resource_return_owned(nonnull)`:

* Loader admission (`admitsResultHolder`, `admitsNullableQualifier`):
  - `nullable` on `resource_retained_by` is admitted iff the holder is `result`.
  - Plain `resource_retained_by(x, result)` (`clauseNullable = false`) is
    admitted iff the return mode is `owned (nullable := false)`.
  - Explicit `resource_retained_by(x, result, nullable)` (`clauseNullable = true`)
    is admitted iff the return mode is `owned (nullable := true)`.
  - Every mismatch and every non-owned return mode (`none`, `borrowedFrom`,
    `interior`, `alias`, `reallocated`) is rejected.
* Branch-sensitive gateway semantics (`callBranchEvents`):
  - At the call, the retention record `(x, HeldBy.site h)` attaches to the
    fresh result site `h`.
  - On the `result == NULL` branch (`Branch.nullBranch`), `remove_null_site`
    drops every record held by `HeldBy.site h` (`Event.resetSite h`), so no
    retention remains on the `NULL` path and the caller may immediately release
    `x`.
  - On the `result != NULL` branch (`Branch.nonNullBranch`) or without a null
    check (`Branch.unchecked`), the retention record stays active fail-closed:
    releasing `x` before releasing `h` is refused, and exiting while `h` still
    holds `x` is refused.
-/

namespace QCore.NullableResultRetention

open QCore.RetainedBy
open QCore.ReferenceResult

/-- Return modes recognized by the resource contract loader (§C04). -/
inductive ReturnMode where
  | owned (nullable : Bool)
  | none
  | borrowedFrom
  | interior
  | alias
  | reallocated
  deriving DecidableEq, Repr

/-- Holder spellings accepted by `resource_retained_by`. -/
inductive HolderSpelling where
  | parameter
  | global
  | result
  deriving DecidableEq, Repr

/-- The 3rd `nullable` qualifier on `resource_retained_by` is only admitted on
the `result` holder. -/
def admitsNullableQualifier : HolderSpelling → Bool
  | .result => true
  | .parameter => false
  | .global => false

/-- Loader admission rule (§C04.14.2, `contract_retained_by.rs`):
`RetentionHolder::Result { nullable }` is admitted iff the return mode is
`Owned { nullable }` with exact nullability parity. -/
def admitsResultHolder (clauseNullable : Bool) : ReturnMode → Bool
  | .owned modeNullable => clauseNullable == modeNullable
  | .none => false
  | .borrowedFrom => false
  | .interior => false
  | .alias => false
  | .reallocated => false

/-- Control-flow branch after a call returning a nullable `result` holder. -/
inductive Branch where
  | nullBranch
  | nonNullBranch
  | unchecked
  deriving DecidableEq, Repr

/-- Events emitted for `RetentionHolder::Result { nullable }` on `holderSite`
along a control-flow branch:
* At the call, the retention record is attached to `holderSite`.
* On `nullBranch` (when `nullable = true`), `remove_null_site` ends the holder
  (`resetSite holderSite`), canceling any retention by `holderSite`.
* On `nonNullBranch` or `unchecked`, the record remains active. -/
def callBranchEvents (r : Retained) (holderSite : Nat) (nullable : Bool) (b : Branch) :
    List Event :=
  let retainEv := Event.retain (RetainedBy.decide r (resultHolder (some holderSite)))
  match nullable, b with
  | true, .nullBranch => [retainEv, .resetSite holderSite]
  | _, _ => [retainEv]

theorem admits_matching_owned_nullability :
    admitsResultHolder false (.owned false) = true ∧
    admitsResultHolder true (.owned true) = true := by
  decide

theorem rejects_mismatched_owned_nullability :
    admitsResultHolder false (.owned true) = false ∧
    admitsResultHolder true (.owned false) = false := by
  decide

theorem rejects_non_owned_return_modes (b : Bool) (m : ReturnMode)
    (h : ∀ n, m ≠ .owned n) :
    admitsResultHolder b m = false := by
  cases m with
  | owned n => exact absurd rfl (h n)
  | none => rfl
  | borrowedFrom => rfl
  | interior => rfl
  | alias => rfl
  | reallocated => rfl

theorem nullable_qualifier_only_for_result (k : HolderSpelling) (h : k ≠ .result) :
    admitsNullableQualifier k = false := by
  cases k with
  | result => exact absurd rfl h
  | parameter => rfl
  | global => rfl

/-- On the `result == NULL` branch of a nullable constructor, `remove_null_site`
cancels the retention on `holderSite`, leaving no record held by `holderSite`. -/
theorem null_branch_cancels_tracked_retention (s h : Nat) :
    RetainedBy.run [] (callBranchEvents (.tracked s) h true .nullBranch) = some [] := by
  simp [callBranchEvents, resultHolder, RetainedBy.decide, RetainedBy.run, RetainedBy.step,
    RetainedBy.drop]

/-- On the `result == NULL` branch, a caller-formal retention is likewise
canceled so an early `if (!r) return;` is `Safe`. -/
theorem null_branch_cancels_caller_object_retention (n h : Nat) :
    RetainedBy.replay (callBranchEvents (.callerObject n) h true .nullBranch) = true := by
  simp [callBranchEvents, resultHolder, RetainedBy.replay, RetainedBy.decide, RetainedBy.run,
    RetainedBy.step, RetainedBy.drop]

/-- Positive control 1: on `if (!r) { free(x); return; }`, releasing `x`
immediately on the `NULL` branch is `Safe`. -/
theorem null_branch_immediate_release_is_safe (s h : Nat) :
    RetainedBy.replay (callBranchEvents (.tracked s) h true .nullBranch ++ [.release s]) =
      true := by
  simp [callBranchEvents, resultHolder, RetainedBy.replay, RetainedBy.decide, RetainedBy.run,
    RetainedBy.step, RetainedBy.drop, RetainedBy.holds]

/-- Positive control 2: on the non-null branch, releasing the holder `h` first
and then releasing `s` is `Safe`. -/
theorem nonnull_branch_release_after_holder_is_safe (s h : Nat) (hne : s ≠ h) :
    RetainedBy.replay
      (callBranchEvents (.tracked s) h true .nonNullBranch ++ [.release h, .release s]) =
      true := by
  simp [callBranchEvents, resultHolder, RetainedBy.replay, RetainedBy.decide, RetainedBy.run,
    RetainedBy.step, RetainedBy.drop, RetainedBy.holds, hne]

/-- Fail-closed control 1: on the non-null branch, releasing `s` before
releasing the holder `h` is refused (`replay = false`). -/
theorem nonnull_branch_release_before_holder_is_refused (s h : Nat) (post : List Event) :
    RetainedBy.replay
      (callBranchEvents (.tracked s) h true .nonNullBranch ++ .release s :: post) = false := by
  simp [callBranchEvents, resultHolder, RetainedBy.replay, RetainedBy.decide, RetainedBy.run,
    RetainedBy.step, RetainedBy.holds]

/-- Fail-closed control 2: releasing `s` without checking `result == NULL`
(`unchecked`) is refused (`replay = false`). -/
theorem unchecked_release_is_refused (s h : Nat) (post : List Event) :
    RetainedBy.replay
      (callBranchEvents (.tracked s) h true .unchecked ++ .release s :: post) = false := by
  simp [callBranchEvents, resultHolder, RetainedBy.replay, RetainedBy.decide, RetainedBy.run,
    RetainedBy.step, RetainedBy.holds]

/-- Fail-closed control 3: exiting on the non-null branch while `h` still holds
a retained pointer is refused (`replay = false`). -/
theorem nonnull_branch_leaked_holder_is_refused (s h : Nat) :
    RetainedBy.replay (callBranchEvents (.tracked s) h true .nonNullBranch) = false := by
  simp [callBranchEvents, resultHolder, RetainedBy.replay, RetainedBy.decide, RetainedBy.run,
    RetainedBy.step, RetainedBy.tracked?]

/-- Universal safety theorem: on any path where `result` is not proven `NULL`
(`nonNullBranch` or `unchecked`), `replay = true` implies `s` is not held at
any release of `s`. -/
theorem safe_path_never_releases_held_on_active_branch (s h : Nat) (b : Branch)
    (hb : b ≠ .nullBranch) (post : List Event) (rs : Records)
    (hpre : RetainedBy.run [] (callBranchEvents (.tracked s) h true b) = some rs)
    (hsafe : RetainedBy.replay
      (callBranchEvents (.tracked s) h true b ++ .release s :: post) = true) :
    RetainedBy.holds rs s = false := by
  have _ := hb
  exact RetainedBy.a_safe_path_never_releases_a_held_identity _ post s hsafe rs hpre

end QCore.NullableResultRetention
