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
# Custody False-Positive Classifier & Fail-Closed Downgrade (`QCore.CustodyFpClassifier`)

Formalizes the fail-closed invariants of
`crates/qcore-c-gateway/src/custody_fp_classifier.rs`:

1. Downgrading an unvalidated `Leak` (either unmapped `line == 0` or preceded by
   an `UnknownAlias` at a release site beside an `UnknownAlias` leaf) maps
   `Unsafe -> Unknown` and **never** produces `Safe` or `Pending`.
2. Every non-`Unsafe` verdict (`Safe`, `Pending`, `Unknown`) is preserved
   unchanged.
3. True-positive leaks with a mapped nonzero exit line and no prior release-site
   `UnknownAlias` remain `Unsafe`.
-/

namespace QCore.CustodyFpClassifier

inductive FpVerdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Whether a `Leak` at `leakLine` is downgraded to `Unknown`. -/
def shouldDowngradeLeak (leakLine : Nat) (priorReleaseAlias : Bool)
    (hasUnknownAliasLeaf : Bool) : Bool :=
  (leakLine == 0) || (priorReleaseAlias && hasUnknownAliasLeaf)

/-- Verdict contribution of one `Leak` diagnostic after the FP downgrade pass. -/
def leakPostVerdict (leakLine : Nat) (priorReleaseAlias : Bool)
    (hasUnknownAliasLeaf : Bool) : FpVerdict :=
  if shouldDowngradeLeak leakLine priorReleaseAlias hasUnknownAliasLeaf then
    .unknown
  else
    .unsafe_

/-- Function-level verdict after applying the FP downgrade pass. -/
def applyDowngrade (v : FpVerdict) (allLeaksDowngraded : Bool) : FpVerdict :=
  match v with
  | .unsafe_ => if allLeaksDowngraded then .unknown else .unsafe_
  | other => other

theorem leakPostVerdict_never_safe (leakLine : Nat) (priorReleaseAlias hasUnknownAliasLeaf : Bool) :
    leakPostVerdict leakLine priorReleaseAlias hasUnknownAliasLeaf ≠ .safe := by
  unfold leakPostVerdict
  cases shouldDowngradeLeak leakLine priorReleaseAlias hasUnknownAliasLeaf <;> decide

theorem leakPostVerdict_never_pending (leakLine : Nat) (priorReleaseAlias hasUnknownAliasLeaf : Bool) :
    leakPostVerdict leakLine priorReleaseAlias hasUnknownAliasLeaf ≠ .pending := by
  unfold leakPostVerdict
  cases shouldDowngradeLeak leakLine priorReleaseAlias hasUnknownAliasLeaf <;> decide

theorem unmapped_exit_line_downgrades_to_unknown (priorReleaseAlias hasUnknownAliasLeaf : Bool) :
    leakPostVerdict 0 priorReleaseAlias hasUnknownAliasLeaf = .unknown := by
  simp [leakPostVerdict, shouldDowngradeLeak]

theorem release_alias_leak_downgrades_to_unknown (leakLine : Nat) :
    leakPostVerdict leakLine true true = .unknown := by
  simp [leakPostVerdict, shouldDowngradeLeak]

theorem true_positive_leak_stays_unsafe (n : Nat) (hasUnknownAliasLeaf : Bool) :
    leakPostVerdict (n + 1) false hasUnknownAliasLeaf = .unsafe_ := by
  simp [leakPostVerdict, shouldDowngradeLeak]

theorem release_alias_without_leaf_stays_unsafe (n : Nat) :
    leakPostVerdict (n + 1) true false = .unsafe_ := by
  simp [leakPostVerdict, shouldDowngradeLeak]

theorem applyDowngrade_never_promotes_unknown_to_safe (allDowngraded : Bool) :
    applyDowngrade .unknown allDowngraded = .unknown := rfl

theorem applyDowngrade_never_promotes_unsafe_to_safe (allDowngraded : Bool) :
    applyDowngrade .unsafe_ allDowngraded ≠ .safe := by
  unfold applyDowngrade
  cases allDowngraded <;> decide

theorem applyDowngrade_never_promotes_unsafe_to_pending (allDowngraded : Bool) :
    applyDowngrade .unsafe_ allDowngraded ≠ .pending := by
  unfold applyDowngrade
  cases allDowngraded <;> decide

theorem applyDowngrade_preserves_safe (allDowngraded : Bool) :
    applyDowngrade .safe allDowngraded = .safe := rfl

theorem applyDowngrade_preserves_pending (allDowngraded : Bool) :
    applyDowngrade .pending allDowngraded = .pending := rfl

end QCore.CustodyFpClassifier
