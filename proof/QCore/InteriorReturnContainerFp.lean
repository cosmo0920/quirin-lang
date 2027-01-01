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
# Interior-Pointer Return & Container-Escape FP Downgrade (`QCore.InteriorReturnContainerFp`)

Formalizes the fail-closed `Unsafe -> Unknown` downgrade predicates for card
`FP-PLUG-INTERIOR-RETURN-AND-CONTAINER-ESCAPE` in
`crates/qcore-c-gateway/src/custody_fp_classifier.rs`:

1. **C-01 (`UnknownAliasAtTransfer`)**: a `ReleaseAfterEscape` at `releaseLine > 0`
   is downgraded from `Unsafe` to `Unknown` iff the function carries an
   `UnknownAlias` leaf and a transfer/escape/store site emitted `UnknownAlias`
   on an earlier line (`priorTransferAlias = true`). Plain release-site
   `UnknownAlias` does NOT trigger this rule, preserving TP D-7
   (`flb_sp_task_create`) as `Unsafe`.
2. **C-05 (`UnmodeledContainerEscape`)**: a `Leak` at `leakLine > 0` for
   `acqLine > 0` is downgraded from `Unsafe` to `Unknown` iff the function
   carries an `Unsupported` leaf, the same `acqLine` already had a sibling exit
   downgraded by `UnknownAliasAtRelease`, and a reached unmodeled indirect
   memory access occurred strictly between `acqLine` and `leakLine`.
3. **C-11 (`InteriorPointerReturn`)**: a `Leak` at `leakLine > 0` for
   `acqLine > 0` is downgraded from `Unsafe` to `Unknown` iff the function
   carries an `Unsupported` leaf and `leakLine` returns an unresolved
   non-scalar local pointer poisoned by a reached unmodeled indirect memory
   access strictly between `acqLine` and `leakLine`.
4. **Fail-closed invariant**: none of these predicates ever produces `Safe` or
   `Pending`, and every non-`Unsafe` verdict is preserved unchanged.
-/

namespace QCore.InteriorReturnContainerFp

inductive FpVerdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- C-01 predicate matching
`custody_fp_classifier::release_after_escape_downgrade_reason`. -/
def shouldDowngradeReleaseAfterEscape (releaseLine : Nat)
    (priorTransferAlias hasUnknownAliasLeaf : Bool) : Bool :=
  (releaseLine != 0) && priorTransferAlias && hasUnknownAliasLeaf

/-- Post-verdict of one `ReleaseAfterEscape` diagnostic. -/
def releaseAfterEscapePostVerdict (releaseLine : Nat)
    (priorTransferAlias hasUnknownAliasLeaf : Bool) : FpVerdict :=
  if shouldDowngradeReleaseAfterEscape releaseLine priorTransferAlias hasUnknownAliasLeaf then
    .unknown
  else
    .unsafe_

/-- C-05 predicate matching
`custody_fp_classifier::container_escape_leak_downgrade_reason`. -/
def shouldDowngradeContainerEscapeLeak (leakLine acqLine : Nat)
    (siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf : Bool) : Bool :=
  (leakLine != 0) && (acqLine != 0) && siblingReleaseAliasDowngraded &&
    priorIndirectBetween && hasUnsupportedLeaf

/-- Post-verdict of one container-escape `Leak` candidate. -/
def containerEscapeLeakPostVerdict (leakLine acqLine : Nat)
    (siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf : Bool) : FpVerdict :=
  if shouldDowngradeContainerEscapeLeak leakLine acqLine
       siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf then
    .unknown
  else
    .unsafe_

/-- C-11 predicate matching
`custody_fp_classifier::interior_pointer_return_downgrade_reason`. -/
def shouldDowngradeInteriorReturnLeak (leakLine acqLine : Nat)
    (localPtrReturnPoisoned hasUnsupportedLeaf : Bool) : Bool :=
  (leakLine != 0) && (acqLine != 0) && localPtrReturnPoisoned && hasUnsupportedLeaf

/-- Post-verdict of one interior-pointer-return `Leak` candidate. -/
def interiorReturnLeakPostVerdict (leakLine acqLine : Nat)
    (localPtrReturnPoisoned hasUnsupportedLeaf : Bool) : FpVerdict :=
  if shouldDowngradeInteriorReturnLeak leakLine acqLine
       localPtrReturnPoisoned hasUnsupportedLeaf then
    .unknown
  else
    .unsafe_

/-- Function-level verdict transition after applying the FP downgrade pass. -/
def applyDowngrade (v : FpVerdict) (allViolationsDowngraded : Bool) : FpVerdict :=
  match v with
  | .unsafe_ => if allViolationsDowngraded then .unknown else .unsafe_
  | other => other

-- Fail-closed bounds: no predicate ever produces `safe` or `pending`.

theorem releaseAfterEscapePostVerdict_never_safe (releaseLine : Nat)
    (priorTransferAlias hasUnknownAliasLeaf : Bool) :
    releaseAfterEscapePostVerdict releaseLine priorTransferAlias hasUnknownAliasLeaf ≠ .safe := by
  unfold releaseAfterEscapePostVerdict
  cases shouldDowngradeReleaseAfterEscape releaseLine priorTransferAlias hasUnknownAliasLeaf <;>
    decide

theorem releaseAfterEscapePostVerdict_never_pending (releaseLine : Nat)
    (priorTransferAlias hasUnknownAliasLeaf : Bool) :
    releaseAfterEscapePostVerdict releaseLine priorTransferAlias hasUnknownAliasLeaf ≠ .pending := by
  unfold releaseAfterEscapePostVerdict
  cases shouldDowngradeReleaseAfterEscape releaseLine priorTransferAlias hasUnknownAliasLeaf <;>
    decide

theorem containerEscapeLeakPostVerdict_never_safe (leakLine acqLine : Nat)
    (siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf : Bool) :
    containerEscapeLeakPostVerdict leakLine acqLine
      siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf ≠ .safe := by
  unfold containerEscapeLeakPostVerdict
  cases shouldDowngradeContainerEscapeLeak leakLine acqLine
    siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf <;> decide

theorem containerEscapeLeakPostVerdict_never_pending (leakLine acqLine : Nat)
    (siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf : Bool) :
    containerEscapeLeakPostVerdict leakLine acqLine
      siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf ≠ .pending := by
  unfold containerEscapeLeakPostVerdict
  cases shouldDowngradeContainerEscapeLeak leakLine acqLine
    siblingReleaseAliasDowngraded priorIndirectBetween hasUnsupportedLeaf <;> decide

theorem interiorReturnLeakPostVerdict_never_safe (leakLine acqLine : Nat)
    (localPtrReturnPoisoned hasUnsupportedLeaf : Bool) :
    interiorReturnLeakPostVerdict leakLine acqLine
      localPtrReturnPoisoned hasUnsupportedLeaf ≠ .safe := by
  unfold interiorReturnLeakPostVerdict
  cases shouldDowngradeInteriorReturnLeak leakLine acqLine
    localPtrReturnPoisoned hasUnsupportedLeaf <;> decide

theorem interiorReturnLeakPostVerdict_never_pending (leakLine acqLine : Nat)
    (localPtrReturnPoisoned hasUnsupportedLeaf : Bool) :
    interiorReturnLeakPostVerdict leakLine acqLine
      localPtrReturnPoisoned hasUnsupportedLeaf ≠ .pending := by
  unfold interiorReturnLeakPostVerdict
  cases shouldDowngradeInteriorReturnLeak leakLine acqLine
    localPtrReturnPoisoned hasUnsupportedLeaf <;> decide

-- C-01 soundness and TP D-7 preservation

theorem c01_transfer_alias_downgrades_to_unknown (n : Nat) :
    releaseAfterEscapePostVerdict (n + 1) true true = .unknown := by
  simp [releaseAfterEscapePostVerdict, shouldDowngradeReleaseAfterEscape]

theorem tp_d7_clean_transfer_stays_unsafe (releaseLine : Nat) (hasUnknownAliasLeaf : Bool) :
    releaseAfterEscapePostVerdict releaseLine false hasUnknownAliasLeaf = .unsafe_ := by
  simp [releaseAfterEscapePostVerdict, shouldDowngradeReleaseAfterEscape]

theorem c01_without_unknown_leaf_stays_unsafe (releaseLine : Nat) (priorTransferAlias : Bool) :
    releaseAfterEscapePostVerdict releaseLine priorTransferAlias false = .unsafe_ := by
  simp [releaseAfterEscapePostVerdict, shouldDowngradeReleaseAfterEscape]

-- C-05 soundness and TP D-1..D-6 preservation

theorem c05_container_escape_downgrades_to_unknown (l a : Nat) :
    containerEscapeLeakPostVerdict (l + 1) (a + 1) true true true = .unknown := by
  simp [containerEscapeLeakPostVerdict, shouldDowngradeContainerEscapeLeak]

theorem tp_without_sibling_release_alias_stays_unsafe (leakLine acqLine : Nat)
    (priorIndirectBetween hasUnsupportedLeaf : Bool) :
    containerEscapeLeakPostVerdict leakLine acqLine
      false priorIndirectBetween hasUnsupportedLeaf = .unsafe_ := by
  simp [containerEscapeLeakPostVerdict, shouldDowngradeContainerEscapeLeak]

theorem tp_without_indirect_access_stays_unsafe (leakLine acqLine : Nat)
    (siblingReleaseAliasDowngraded hasUnsupportedLeaf : Bool) :
    containerEscapeLeakPostVerdict leakLine acqLine
      siblingReleaseAliasDowngraded false hasUnsupportedLeaf = .unsafe_ := by
  simp [containerEscapeLeakPostVerdict, shouldDowngradeContainerEscapeLeak]

-- C-11 soundness and TP preservation

theorem c11_interior_return_downgrades_to_unknown (l a : Nat) :
    interiorReturnLeakPostVerdict (l + 1) (a + 1) true true = .unknown := by
  simp [interiorReturnLeakPostVerdict, shouldDowngradeInteriorReturnLeak]

theorem tp_non_interior_return_stays_unsafe (leakLine acqLine : Nat)
    (hasUnsupportedLeaf : Bool) :
    interiorReturnLeakPostVerdict leakLine acqLine false hasUnsupportedLeaf = .unsafe_ := by
  simp [interiorReturnLeakPostVerdict, shouldDowngradeInteriorReturnLeak]

theorem c11_without_unsupported_leaf_stays_unsafe (leakLine acqLine : Nat)
    (localPtrReturnPoisoned : Bool) :
    interiorReturnLeakPostVerdict leakLine acqLine localPtrReturnPoisoned false = .unsafe_ := by
  simp [interiorReturnLeakPostVerdict, shouldDowngradeInteriorReturnLeak]

-- Function-level verdict preservation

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

end QCore.InteriorReturnContainerFp
