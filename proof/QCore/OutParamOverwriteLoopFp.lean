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

import QCore.CustodyFpClassifier

/-!
# Out-Parameter Overwrite & Loop-Turnover FP Downgrade (`QCore.OutParamOverwriteLoopFp`)

Formalizes the fail-closed invariants of card
`FP-PLUG-OUT-PARAM-OVERWRITE-AND-LOOP-TURNOVER` in
`crates/qcore-c-gateway/src/custody_fp_classifier.rs`:

1. **Uncontracted out-parameter store downgrade (Part A; C-08, C-10):**
   When a `DoubleRelease` or `UseAfterRelease` (`violationLine > 0`) runs
   after an uncontracted out-parameter store that overwrote an earlier store
   of the same place, that candidate is downgraded from `Unsafe` to `Unknown`
   and **never** promoted to `Safe` or `Pending`. A single store, or stores in
   different branches, downgrade nothing (user decision 2027-01-02). `Leak`
   (TP D-4) and `ReleaseAfterEscape` (TP D-7) are never downgraded by this
   rule.
2. **Loop-back-edge leak downgrade (Part B; C-09):**
   When a `Leak` has `acqLine > leakLine` (loop back-edge) and the function
   already carries an `UnknownAlias` leaf alongside at least one release-site
   `UnknownAlias`, that leak is downgraded from `Unsafe` to `Unknown` and
   **never** promoted to `Safe` or `Pending`. Non-back-edge leaks without a
   prior release-site `UnknownAlias`, closing-brace exits, and leaks lacking a
   release-site `UnknownAlias` or `UnknownAlias` leaf stay `Unsafe`.
-/

namespace QCore.OutParamOverwriteLoopFp

open QCore.CustodyFpClassifier

inductive ViolationKind where
  | leak
  | doubleRelease
  | useAfterRelease
  | releaseAfterEscape
  deriving DecidableEq, Repr

/-- Part A predicate: only `DoubleRelease` and `UseAfterRelease` at a positive
source line that runs after an uncontracted out-parameter store
(`priorStore`) which overwrote an earlier store of the same place
(`overwritten`) are downgraded. `Leak` and `ReleaseAfterEscape` are never
downgraded here. -/
def shouldDowngradeOutParamViolation (kind : ViolationKind) (violationLine : Nat)
    (priorStore overwritten : Bool) : Bool :=
  match kind with
  | .doubleRelease | .useAfterRelease =>
      (violationLine > 0) && priorStore && overwritten
  | .leak | .releaseAfterEscape => false

/-- Verdict contribution of one violation diagnostic under Part A. -/
def outParamViolationPostVerdict (kind : ViolationKind) (violationLine : Nat)
    (priorStore overwritten : Bool) : FpVerdict :=
  if shouldDowngradeOutParamViolation kind violationLine priorStore overwritten then
    .unknown
  else
    .unsafe_

/-- Part B predicate: extends `shouldDowngradeLeak` with the loop-back-edge
clause (`acqLine > leakLine` with `anyReleaseAlias && hasUnknownAliasLeaf`). -/
def shouldDowngradeLoopLeak (leakLine acqLine : Nat)
    (closingBrace priorReleaseAlias anyReleaseAlias hasUnknownAliasLeaf : Bool) : Bool :=
  if leakLine == 0 then
    !closingBrace
  else
    hasUnknownAliasLeaf &&
      (priorReleaseAlias || ((acqLine > leakLine) && anyReleaseAlias))

/-- Verdict contribution of one `Leak` diagnostic under Part B. -/
def loopLeakPostVerdict (leakLine acqLine : Nat)
    (closingBrace priorReleaseAlias anyReleaseAlias hasUnknownAliasLeaf : Bool) : FpVerdict :=
  if shouldDowngradeLoopLeak leakLine acqLine closingBrace priorReleaseAlias
      anyReleaseAlias hasUnknownAliasLeaf then
    .unknown
  else
    .unsafe_

theorem outParamViolationPostVerdict_never_safe (kind : ViolationKind)
    (violationLine : Nat) (priorStore overwritten : Bool) :
    outParamViolationPostVerdict kind violationLine priorStore overwritten ≠ .safe := by
  unfold outParamViolationPostVerdict
  cases shouldDowngradeOutParamViolation kind violationLine priorStore overwritten <;> decide

theorem outParamViolationPostVerdict_never_pending (kind : ViolationKind)
    (violationLine : Nat) (priorStore overwritten : Bool) :
    outParamViolationPostVerdict kind violationLine priorStore overwritten ≠ .pending := by
  unfold outParamViolationPostVerdict
  cases shouldDowngradeOutParamViolation kind violationLine priorStore overwritten <;> decide

theorem doubleRelease_after_overwritten_store_downgrades_to_unknown (n : Nat) :
    outParamViolationPostVerdict .doubleRelease (n + 1) true true = .unknown := by
  simp [outParamViolationPostVerdict, shouldDowngradeOutParamViolation]

theorem useAfterRelease_after_overwritten_store_downgrades_to_unknown (n : Nat) :
    outParamViolationPostVerdict .useAfterRelease (n + 1) true true = .unknown := by
  simp [outParamViolationPostVerdict, shouldDowngradeOutParamViolation]

theorem leak_after_uncontracted_store_stays_unsafe
    (violationLine : Nat) (priorStore overwritten : Bool) :
    outParamViolationPostVerdict .leak violationLine priorStore overwritten = .unsafe_ := by
  simp [outParamViolationPostVerdict, shouldDowngradeOutParamViolation]

theorem releaseAfterEscape_after_uncontracted_store_stays_unsafe
    (violationLine : Nat) (priorStore overwritten : Bool) :
    outParamViolationPostVerdict .releaseAfterEscape violationLine priorStore overwritten = .unsafe_ := by
  simp [outParamViolationPostVerdict, shouldDowngradeOutParamViolation]

/-- User decision 2027-01-02: a store that overwrote nothing hides no
violation, whatever its kind. -/
theorem a_single_store_hides_no_violation (kind : ViolationKind) (violationLine : Nat)
    (priorStore : Bool) :
    outParamViolationPostVerdict kind violationLine priorStore false = .unsafe_ := by
  cases kind <;> simp [outParamViolationPostVerdict, shouldDowngradeOutParamViolation]

theorem genuine_violation_without_store_stays_unsafe (kind : ViolationKind)
    (violationLine : Nat) (overwritten : Bool) :
    outParamViolationPostVerdict kind violationLine false overwritten = .unsafe_ := by
  cases kind <;> simp [outParamViolationPostVerdict, shouldDowngradeOutParamViolation]

theorem loopLeakPostVerdict_never_safe (leakLine acqLine : Nat)
    (closingBrace priorReleaseAlias anyReleaseAlias hasUnknownAliasLeaf : Bool) :
    loopLeakPostVerdict leakLine acqLine closingBrace priorReleaseAlias
      anyReleaseAlias hasUnknownAliasLeaf ≠ .safe := by
  unfold loopLeakPostVerdict
  cases shouldDowngradeLoopLeak leakLine acqLine closingBrace priorReleaseAlias
    anyReleaseAlias hasUnknownAliasLeaf <;> decide

theorem loopLeakPostVerdict_never_pending (leakLine acqLine : Nat)
    (closingBrace priorReleaseAlias anyReleaseAlias hasUnknownAliasLeaf : Bool) :
    loopLeakPostVerdict leakLine acqLine closingBrace priorReleaseAlias
      anyReleaseAlias hasUnknownAliasLeaf ≠ .pending := by
  unfold loopLeakPostVerdict
  cases shouldDowngradeLoopLeak leakLine acqLine closingBrace priorReleaseAlias
    anyReleaseAlias hasUnknownAliasLeaf <;> decide

theorem loop_back_edge_leak_with_release_alias_downgrades_to_unknown
    (leakLine delta : Nat) (closingBrace priorReleaseAlias : Bool) :
    loopLeakPostVerdict (leakLine + 1) (leakLine + 1 + (delta + 1))
      closingBrace priorReleaseAlias true true = .unknown := by
  have hgt : leakLine + 1 + (delta + 1) > leakLine + 1 := by omega
  simp [loopLeakPostVerdict, shouldDowngradeLoopLeak, hgt]

theorem non_loop_leak_without_prior_release_alias_stays_unsafe
    (leakLine acqLine : Nat) (hle : acqLine ≤ leakLine + 1)
    (closingBrace anyReleaseAlias hasUnknownAliasLeaf : Bool) :
    loopLeakPostVerdict (leakLine + 1) acqLine closingBrace false
      anyReleaseAlias hasUnknownAliasLeaf = .unsafe_ := by
  have hnotgt : ¬ (acqLine > leakLine + 1) := by omega
  simp [loopLeakPostVerdict, shouldDowngradeLoopLeak, hnotgt]

theorem loop_back_edge_leak_without_release_alias_stays_unsafe
    (leakLine acqLine : Nat) (closingBrace hasUnknownAliasLeaf : Bool) :
    loopLeakPostVerdict (leakLine + 1) acqLine closingBrace false
      false hasUnknownAliasLeaf = .unsafe_ := by
  simp [loopLeakPostVerdict, shouldDowngradeLoopLeak]

theorem closing_brace_loop_leak_stays_unsafe
    (acqLine : Nat) (priorReleaseAlias anyReleaseAlias hasUnknownAliasLeaf : Bool) :
    loopLeakPostVerdict 0 acqLine true priorReleaseAlias
      anyReleaseAlias hasUnknownAliasLeaf = .unsafe_ := by
  simp [loopLeakPostVerdict, shouldDowngradeLoopLeak]

end QCore.OutParamOverwriteLoopFp
