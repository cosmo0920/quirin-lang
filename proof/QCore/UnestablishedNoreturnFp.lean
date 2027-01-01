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
# Unestablished No-Return False-Positive Downgrade (`QCore.UnestablishedNoreturnFp`)

Formalizes the fail-closed invariants of card
`FP-PLUG-UNESTABLISHED-NORETURN-DOWNGRADE` (C-19,
`crates/qcore-c-gateway/src/custody_fp_classifier.rs`):

1. When a function carries an `Unsupported` diagnostic for an unestablished
   `no-return` call at some line `nr > 0` strictly before a `DoubleRelease`,
   `UseAfterRelease`, or `ReleaseAfterEscape` diagnostic (`nr < diagLine`),
   downgrading that violation maps `Unsafe -> Unknown` and **never** produces
   `Safe` or `Pending`.
2. `Leak` diagnostics are **never** downgraded by this rule.
3. Diagnostics preceding or at every unestablished no-return call
   (`diagLine ≤ nr`), diagnostics in functions with no unestablished no-return
   call, and unmapped no-return lines (`nr = 0`) never trigger a downgrade.
4. All `Unsupported` leaves are preserved, and non-`Unsafe` verdicts (`Safe`,
   `Pending`, `Unknown`) are preserved unchanged.
-/

namespace QCore.UnestablishedNoreturnFp

inductive FpVerdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

inductive DiagKind where
  | leak
  | doubleRelease
  | useAfterRelease
  | releaseAfterEscape
  | unsupportedNoreturn
  | otherUnsupported
  | otherUnsafe
  deriving DecidableEq, Repr

/-- Only `DoubleRelease`, `UseAfterRelease`, and `ReleaseAfterEscape` are
eligible for the unestablished-noreturn downgrade; `Leak` is never eligible. -/
def isTargetKind : DiagKind → Bool
  | .doubleRelease => true
  | .useAfterRelease => true
  | .releaseAfterEscape => true
  | _ => false

/-- Whether some unestablished no-return call occurred at a mapped line
`0 < nr < diagLine`. -/
def hasPriorUnestablishedNoreturn (diagLine : Nat) (nrLines : List Nat) : Bool :=
  nrLines.any (fun nr => decide (0 < nr ∧ nr < diagLine))

/-- Pure predicate matching
`custody_fp_classifier::unestablished_noreturn_downgrade_reason` restricted to
the three eligible violation kinds. -/
def shouldDowngradePostNoreturn (k : DiagKind) (diagLine : Nat) (nrLines : List Nat) : Bool :=
  isTargetKind k && hasPriorUnestablishedNoreturn diagLine nrLines

/-- Verdict contribution of one diagnostic after the unestablished-noreturn
downgrade pass. -/
def postVerdict (k : DiagKind) (diagLine : Nat) (nrLines : List Nat) : FpVerdict :=
  match k with
  | .unsupportedNoreturn => .unknown
  | .otherUnsupported => .unknown
  | .leak => .unsafe_
  | .otherUnsafe => .unsafe_
  | .doubleRelease | .useAfterRelease | .releaseAfterEscape =>
      if hasPriorUnestablishedNoreturn diagLine nrLines then .unknown else .unsafe_

/-- Function-level verdict after applying the unestablished-noreturn downgrade. -/
def applyNoreturnDowngrade (v : FpVerdict) (allViolationsDowngraded : Bool) : FpVerdict :=
  match v with
  | .unsafe_ => if allViolationsDowngraded then .unknown else .unsafe_
  | other => other

theorem postVerdict_never_safe (k : DiagKind) (diagLine : Nat) (nrLines : List Nat) :
    postVerdict k diagLine nrLines ≠ .safe := by
  cases k <;> simp [postVerdict] <;>
    cases hasPriorUnestablishedNoreturn diagLine nrLines <;> decide

theorem postVerdict_never_pending (k : DiagKind) (diagLine : Nat) (nrLines : List Nat) :
    postVerdict k diagLine nrLines ≠ .pending := by
  cases k <;> simp [postVerdict] <;>
    cases hasPriorUnestablishedNoreturn diagLine nrLines <;> decide

theorem leak_never_downgraded (diagLine : Nat) (nrLines : List Nat) :
    shouldDowngradePostNoreturn .leak diagLine nrLines = false ∧
      postVerdict .leak diagLine nrLines = .unsafe_ := by
  simp [shouldDowngradePostNoreturn, isTargetKind, postVerdict]

theorem doubleRelease_after_noreturn_downgrades (diagLine nr : Nat) (nrLines : List Nat)
    (hmem : nr ∈ nrLines) (hpos : 0 < nr) (hlt : nr < diagLine) :
    postVerdict .doubleRelease diagLine nrLines = .unknown := by
  have hprior : hasPriorUnestablishedNoreturn diagLine nrLines = true := by
    unfold hasPriorUnestablishedNoreturn
    rw [List.any_eq_true]
    exact ⟨nr, hmem, by simp [hpos, hlt]⟩
  simp [postVerdict, hprior]

theorem useAfterRelease_after_noreturn_downgrades (diagLine nr : Nat) (nrLines : List Nat)
    (hmem : nr ∈ nrLines) (hpos : 0 < nr) (hlt : nr < diagLine) :
    postVerdict .useAfterRelease diagLine nrLines = .unknown := by
  have hprior : hasPriorUnestablishedNoreturn diagLine nrLines = true := by
    unfold hasPriorUnestablishedNoreturn
    rw [List.any_eq_true]
    exact ⟨nr, hmem, by simp [hpos, hlt]⟩
  simp [postVerdict, hprior]

theorem releaseAfterEscape_after_noreturn_downgrades (diagLine nr : Nat) (nrLines : List Nat)
    (hmem : nr ∈ nrLines) (hpos : 0 < nr) (hlt : nr < diagLine) :
    postVerdict .releaseAfterEscape diagLine nrLines = .unknown := by
  have hprior : hasPriorUnestablishedNoreturn diagLine nrLines = true := by
    unfold hasPriorUnestablishedNoreturn
    rw [List.any_eq_true]
    exact ⟨nr, hmem, by simp [hpos, hlt]⟩
  simp [postVerdict, hprior]

theorem no_noreturn_preserves_target_unsafe (k : DiagKind) (diagLine : Nat)
    (htarget : isTargetKind k = true) :
    postVerdict k diagLine [] = .unsafe_ := by
  cases k <;> simp [isTargetKind, postVerdict, hasPriorUnestablishedNoreturn] at htarget ⊢

theorem preceding_or_equal_line_stays_unsafe (k : DiagKind) (diagLine : Nat)
    (nrLines : List Nat) (htarget : isTargetKind k = true)
    (hnoPrior : ∀ nr ∈ nrLines, ¬(0 < nr ∧ nr < diagLine)) :
    postVerdict k diagLine nrLines = .unsafe_ := by
  have hfalse : hasPriorUnestablishedNoreturn diagLine nrLines = false := by
    unfold hasPriorUnestablishedNoreturn
    rw [List.any_eq_false]
    intro nr hmem
    simp [hnoPrior nr hmem]
  cases k <;> simp [isTargetKind] at htarget <;> simp [postVerdict, hfalse]

theorem zero_noreturn_line_never_triggers (diagLine : Nat) :
    hasPriorUnestablishedNoreturn diagLine [0] = false := by
  simp [hasPriorUnestablishedNoreturn]

theorem unsupported_leaves_preserved (diagLine : Nat) (nrLines : List Nat) :
    postVerdict .unsupportedNoreturn diagLine nrLines = .unknown ∧
      postVerdict .otherUnsupported diagLine nrLines = .unknown := by
  simp [postVerdict]

theorem applyNoreturnDowngrade_never_promotes_unknown_to_safe (allDowngraded : Bool) :
    applyNoreturnDowngrade .unknown allDowngraded = .unknown := rfl

theorem applyNoreturnDowngrade_never_promotes_unsafe_to_safe (allDowngraded : Bool) :
    applyNoreturnDowngrade .unsafe_ allDowngraded ≠ .safe := by
  unfold applyNoreturnDowngrade
  cases allDowngraded <;> decide

theorem applyNoreturnDowngrade_never_promotes_unsafe_to_pending (allDowngraded : Bool) :
    applyNoreturnDowngrade .unsafe_ allDowngraded ≠ .pending := by
  unfold applyNoreturnDowngrade
  cases allDowngraded <;> decide

theorem applyNoreturnDowngrade_preserves_safe (allDowngraded : Bool) :
    applyNoreturnDowngrade .safe allDowngraded = .safe := rfl

theorem applyNoreturnDowngrade_preserves_pending (allDowngraded : Bool) :
    applyNoreturnDowngrade .pending allDowngraded = .pending := rfl

end QCore.UnestablishedNoreturnFp
