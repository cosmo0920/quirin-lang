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

import QCore.DerivedResult

/-!
# Exercising the derived-pointer accusing arms (card `W43-RESULT-ALIAS-ACCUSING-UNEXERCISED-IN-CORPUS`)

Card `W43-LIBC-RESULT-ALIAS` introduced the two derived-pointer violation
candidates in `QCore.DerivedResult` and the gateway's settled-state reporter
`report_derived_pointer_violations` (`crates/qcore-c-gateway/src/legacy_transfer.rs`):

* `invalidRelease`: an interior pointer produced by a declared derived result
  handed to a release while its base is still live.
* `useAfterRelease`: a derived pointer used, read, returned, or released on a
  path where its base was released on at least one reaching path.

Neither arm fired on the 185-unit pinned corpus because no corpus function
contained either defect shape. This module formalizes the settled-state
decision surface of `report_derived_pointer_violations` and
`derived_release_is_accusable` (including branch-joined `LIVE | RELEASED` site
status, pointer stepping `Stepped`, alias preservation, and fail-closed
refusal controls) and provides concrete non-vacuity witnesses exercising both
accusing arms alongside safe and fail-closed controls.

## What is proved

* **Accusable-release characterization**: `invalidRelease` fires if and only if
  the operation is a release, the base site has not been released on any
  reaching path, the binding is resolved (`¬unknown ∧ targetCount = 1`),
  derived with `interior` extent, and not `Stepped.any`.
* **Precedence of `useAfterRelease`**: once the base site carries the
  `RELEASED` bit (whether `releasedOnly` or branch-joined `liveAndReleased`),
  every use, read, return, or release of a resolved derived binding yields
  `useAfterRelease`, taking precedence over `invalidRelease`.
* **Refusal boundaries**: releasing an `exact` alias or a `Stepped.any`
  interior pointer while live yields `refuseUnknown`, never `invalidRelease`
  and never `safe`; ambiguous (`unknown` or `targetCount ≠ 1`), `identity`,
  and `mixed` bindings never fire either accusing arm.
* **Safe control**: a borrowed use or scalar read of a resolved derived
  binding while its base is `liveOnly` produces `none` (no accusation).
* **Verdict soundness**: no accusing or refusing outcome ever maps to `.safe`.
* **Non-vacuity**: concrete witnesses reach `invalidRelease` (direct, aliased /
  re-derived, and branch-joined), `useAfterRelease` (direct call, scalar read,
  return, release-after-base-release, and branch-joined), a `safe` control, and
  a fail-closed `indeterminate` control.

## What this is not

A proof about the Rust implementation (the Rust–Lean correspondence premise of
trust boundary 28) or a claim that any provisional `Unsafe` candidate is a
validated upstream defect.
-/

namespace QCore.ResultAliasAccusingArm

open QCore.DerivedResult

/-- Pointer-stepping precision carried by `Derivation::Derived`
(`crates/qcore-c-gateway/src/legacy_transfer.rs`). `any` marks a pointer that
may sit at its object's start, so its release is refused rather than accused. -/
inductive Stepped where
  | no
  | forward
  | any
  deriving DecidableEq, Repr

/-- Settled-state bitmask abstraction of a tracked resource site's status at a
CFG node: `liveOnly` (`LIVE`), `releasedOnly` (`RELEASED`), `liveAndReleased`
(`LIVE | RELEASED` after a branch join), or `untracked`. -/
inductive SettledStatus where
  | liveOnly
  | releasedOnly
  | liveAndReleased
  | untracked
  deriving DecidableEq, Repr

/-- Whether the settled site status carries the `RELEASED` bit
(`status & RELEASED != 0`). -/
def SettledStatus.hasReleased : SettledStatus → Bool
  | .releasedOnly => true
  | .liveAndReleased => true
  | .liveOnly => false
  | .untracked => false

/-- Join of two reaching paths' settled statuses for the same site. -/
def SettledStatus.join : SettledStatus → SettledStatus → SettledStatus
  | .liveOnly, .liveOnly => .liveOnly
  | .releasedOnly, .releasedOnly => .releasedOnly
  | .liveOnly, .releasedOnly => .liveAndReleased
  | .releasedOnly, .liveOnly => .liveAndReleased
  | .liveAndReleased, _ => .liveAndReleased
  | _, .liveAndReleased => .liveAndReleased
  | .untracked, s => s
  | s, .untracked => s

/-- The syntactic/contract use position inspected by
`report_derived_pointer_violations` and `report_indirect_scalar_violations`. -/
inductive UseKind where
  | borrowedUse
  | releaseUse
  | returnUse
  | readAccess
  deriving DecidableEq, Repr

/-- A settled abstract pointer binding at a CFG node. -/
structure SettledBinding where
  derivation : Derivation
  stepped : Stepped
  unknown : Bool
  targetCount : Nat
  siteStatus : SettledStatus
  deriving DecidableEq, Repr

/-- Outcome of the settled-state derived-pointer accusing check. -/
inductive AccuseOutcome where
  | none
  | invalidRelease
  | useAfterRelease
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Exact model of `derived_release_is_accusable`
(`crates/qcore-c-gateway/src/legacy_transfer.rs`). -/
def isAccusableRelease (use : UseKind) (b : SettledBinding) : Bool :=
  match use, b.derivation, b.stepped with
  | .releaseUse, .derived .interior _, .no =>
      !b.unknown && decide (b.targetCount = 1)
  | .releaseUse, .derived .interior _, .forward =>
      !b.unknown && decide (b.targetCount = 1)
  | _, _, _ => false

/-- Settled-state decision of `report_derived_pointer_violations` combined with
`derived_custody_refusal` for a single resolved binding. -/
def decideAccuse (use : UseKind) (b : SettledBinding) : AccuseOutcome :=
  match b.derivation with
  | .derived _ _ =>
      if b.unknown || b.targetCount ≠ 1 then
        .none
      else if b.siteStatus == .untracked then
        .none
      else if b.siteStatus.hasReleased then
        .useAfterRelease
      else if isAccusableRelease use b then
        .invalidRelease
      else if use == .releaseUse then
        .refuseUnknown
      else
        .none
  | .identity => .none
  | .mixed => .none

/-- Mapping from an accusing-arm outcome to the three-value verdict lattice of
`QCore.DerivedResult.Verdict`. -/
def outcomeVerdict : AccuseOutcome → Verdict
  | .none => .safe
  | .invalidRelease => .defect
  | .useAfterRelease => .defect
  | .refuseUnknown => .indeterminate

/-! ### 1. Settled-status join preserves the `RELEASED` bit -/

/-- Joining a released path with any path preserves `hasReleased = true`. -/
theorem join_preserves_released_left (s1 s2 : SettledStatus)
    (h : s1.hasReleased = true) :
    (s1.join s2).hasReleased = true := by
  cases s1 <;> cases s2 <;> simp_all [SettledStatus.hasReleased, SettledStatus.join]

/-- Symmetric form: a release on the right branch also sets `hasReleased = true`. -/
theorem join_preserves_released_right (s1 s2 : SettledStatus)
    (h : s2.hasReleased = true) :
    (s1.join s2).hasReleased = true := by
  cases s1 <;> cases s2 <;> simp_all [SettledStatus.hasReleased, SettledStatus.join]

/-! ### 2. Soundness and precedence of the two accusing arms -/

/-- `invalidRelease` fires only for a release of a resolved, live, interior
derived pointer whose stepping is not `any`. -/
theorem invalid_release_characterization (use : UseKind) (b : SettledBinding)
    (h : decideAccuse use b = .invalidRelease) :
    use = .releaseUse
      ∧ b.siteStatus = .liveOnly
      ∧ b.unknown = false
      ∧ b.targetCount = 1
      ∧ (∃ c, b.derivation = .derived .interior c)
      ∧ b.stepped ≠ .any := by
  obtain ⟨d, st, unk, tc, ss⟩ := b
  cases d with
  | identity => simp [decideAccuse] at h
  | mixed => simp [decideAccuse] at h
  | derived e c =>
      cases unk with
      | true => simp [decideAccuse] at h
      | false =>
          by_cases htc : tc = 1
          · subst htc
            cases ss with
            | untracked => simp [decideAccuse] at h
            | releasedOnly => simp [decideAccuse, SettledStatus.hasReleased] at h
            | liveAndReleased => simp [decideAccuse, SettledStatus.hasReleased] at h
            | liveOnly =>
                cases use with
                | borrowedUse => simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease] at h
                | returnUse => simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease] at h
                | readAccess => simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease] at h
                | releaseUse =>
                    cases e with
                    | exact => simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease] at h
                    | interior =>
                        cases st with
                        | any => simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease] at h
                        | no => exact ⟨rfl, rfl, rfl, rfl, ⟨c, rfl⟩, by simp⟩
                        | forward => exact ⟨rfl, rfl, rfl, rfl, ⟨c, rfl⟩, by simp⟩
          · simp [decideAccuse, htc] at h

/-- `useAfterRelease` takes precedence over `invalidRelease`: releasing an
interior derived pointer after its base was released on at least one path
produces `useAfterRelease`, never `invalidRelease`. -/
theorem use_after_release_takes_precedence_over_invalid_release
    (c : Bool) (st : Stepped) (ss : SettledStatus)
    (hr : ss.hasReleased = true) :
    decideAccuse .releaseUse
      ⟨.derived .interior c, st, false, 1, ss⟩ = .useAfterRelease := by
  cases ss <;> simp_all [decideAccuse, SettledStatus.hasReleased]

/-- Any use, read, return, or release of a resolved derived pointer after a
branch-joined release (`liveAndReleased`) fires `useAfterRelease`. -/
theorem branch_joined_release_accuses_every_use
    (use : UseKind) (e : Extent) (c : Bool) (st : Stepped) :
    decideAccuse use ⟨.derived e c, st, false, 1, .liveAndReleased⟩ = .useAfterRelease := by
  simp [decideAccuse, SettledStatus.hasReleased]

/-! ### 3. Refusal and safe-control boundaries -/

/-- Releasing a live `Stepped.any` interior pointer is refused (`refuseUnknown`),
never falsely accused as `invalidRelease`. -/
theorem stepped_any_interior_release_is_refused (c : Bool) :
    decideAccuse .releaseUse ⟨.derived .interior c, .any, false, 1, .liveOnly⟩ = .refuseUnknown := by
  simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease]

/-- Releasing a live `exact` alias is refused (`refuseUnknown`), never credited
and never accused as `invalidRelease`. -/
theorem exact_alias_live_release_is_refused (c : Bool) (st : Stepped) :
    decideAccuse .releaseUse ⟨.derived .exact c, st, false, 1, .liveOnly⟩ = .refuseUnknown := by
  simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease]

/-- An unknown or non-singleton binding never fires either accusing arm. -/
theorem ambiguous_binding_never_accuses (use : UseKind) (b : SettledBinding)
    (h : b.unknown = true ∨ b.targetCount ≠ 1) :
    decideAccuse use b = .none := by
  obtain ⟨d, st, unk, tc, ss⟩ := b
  cases d with
  | identity => rfl
  | mixed => rfl
  | derived e c =>
      rcases h with hunk | htc
      · simp only at hunk
        simp [decideAccuse, hunk]
      · simp only at htc
        simp [decideAccuse, htc]

/-- Identity and mixed bindings never fire either derived-pointer accusing arm. -/
theorem non_derived_binding_never_accuses (use : UseKind) (b : SettledBinding)
    (h : b.derivation = .identity ∨ b.derivation = .mixed) :
    decideAccuse use b = .none := by
  obtain ⟨d, st, unk, tc, ss⟩ := b
  rcases h with rfl | rfl <;> rfl

/-- Safe control: using or reading a resolved derived pointer while its base
is `liveOnly` produces `none` (no accusation and no refusal). -/
theorem live_borrowed_or_read_use_is_safe_control (e : Extent) (c : Bool) (st : Stepped) :
    decideAccuse .borrowedUse ⟨.derived e c, st, false, 1, .liveOnly⟩ = .none
      ∧ decideAccuse .readAccess ⟨.derived e c, st, false, 1, .liveOnly⟩ = .none := by
  simp [decideAccuse, SettledStatus.hasReleased, isAccusableRelease]

/-- Fail-closed verdict soundness: no accusing or refusing outcome ever maps to
`.safe`. -/
theorem accusing_or_refusing_outcome_is_never_safe (o : AccuseOutcome) (h : o ≠ .none) :
    outcomeVerdict o ≠ .safe := by
  cases o <;> simp_all [outcomeVerdict]

/-! ### 4. Concrete non-vacuity witnesses -/

/-- Direct `InvalidRelease`: `buf = alloc(); p = strchr(buf, ':'); free(p); free(buf);`. -/
def directInvalidReleaseProg : List Instruction :=
  [.acquire 0 0, .derive 1 0 .interior true, .release 1, .release 0]

theorem witness_direct_invalid_release :
    .invalidRelease 0 ∈ (run directInvalidReleaseProg).diagnostics
      ∧ classify (close (run directInvalidReleaseProg) [0]) = .defect := by
  decide

/-- Re-derived / aliased `InvalidRelease`:
`buf = alloc(); p = strchr(buf, ':'); q = memcpy(p, ...); free(q); free(buf);`. -/
def rederivedInvalidReleaseProg : List Instruction :=
  [.acquire 0 0, .derive 1 0 .interior true, .derive 2 1 .exact false, .release 2, .release 0]

theorem witness_rederived_invalid_release :
    .invalidRelease 0 ∈ (run rederivedInvalidReleaseProg).diagnostics
      ∧ classify (close (run rederivedInvalidReleaseProg) [0]) = .defect := by
  decide

/-- Branch-joined `InvalidRelease`: joining an interior-derived path with a
null path preserves `.derived .interior _`, and releasing it while `liveOnly`
fires `invalidRelease`. -/
theorem witness_branch_joined_invalid_release :
    let joined := QCore.DerivedResult.join ⟨some 0, .derived .interior true⟩ ⟨none, .identity⟩
    decideAccuse .releaseUse ⟨joined, .no, false, 1, .liveOnly⟩ = .invalidRelease
      ∧ outcomeVerdict (decideAccuse .releaseUse ⟨joined, .no, false, 1, .liveOnly⟩) = .defect := by
  decide

/-- Direct `UseAfterRelease`: `buf = alloc(); p = strchr(buf, ':'); free(buf); use(p);`. -/
def directUseAfterReleaseProg : List Instruction :=
  [.acquire 0 0, .derive 1 0 .interior true, .release 0, .use 1]

theorem witness_direct_use_after_release :
    .useAfterRelease 0 ∈ (run directUseAfterReleaseProg).diagnostics
      ∧ classify (close (run directUseAfterReleaseProg) [0]) = .defect := by
  decide

/-- Branch-joined `UseAfterRelease` across all four use kinds (borrowed call,
scalar read, return, and release). -/
theorem witness_branch_joined_use_after_release :
    let ss := SettledStatus.join .liveOnly .releasedOnly
    decideAccuse .borrowedUse ⟨.derived .interior true, .no, false, 1, ss⟩ = .useAfterRelease
      ∧ decideAccuse .readAccess ⟨.derived .interior true, .no, false, 1, ss⟩ = .useAfterRelease
      ∧ decideAccuse .returnUse ⟨.derived .interior true, .no, false, 1, ss⟩ = .useAfterRelease
      ∧ decideAccuse .releaseUse ⟨.derived .interior true, .no, false, 1, ss⟩ = .useAfterRelease := by
  decide

/-- Safe control: `buf = alloc(); p = strchr(buf, ':'); use(p); free(buf);`
certifies `.safe`. -/
def safeControlProg : List Instruction :=
  [.acquire 0 0, .derive 1 0 .interior true, .use 1, .release 0]

theorem witness_safe_control :
    classify (close (run safeControlProg) [0]) = .safe := by
  decide

/-- Fail-closed negative control: releasing an exact alias leaves the verdict
`.indeterminate` (never `.safe`). -/
def failClosedExactAliasReleaseProg : List Instruction :=
  [.acquire 0 0, .derive 1 0 .exact false, .release 1]

theorem witness_fail_closed_exact_alias_release :
    classify (run failClosedExactAliasReleaseProg).diagnostics = .indeterminate := by
  decide

end QCore.ResultAliasAccusingArm
