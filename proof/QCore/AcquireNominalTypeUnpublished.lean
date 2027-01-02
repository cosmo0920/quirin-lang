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

import QCore.SourceAnnotation

/-!
# Unpublished nominal type for legacy acquisitions (card `ACQUIRE-NOMINAL-TYPE-UNPUBLISHED`)

Formalizes the fail-closed nominal-payload boundary for legacy
`qcore_acquire(ID, succeeds, ERROR)` bindings:

1. **Unpublished nominal payload (`qcore_acquire`)**:
   - Legacy `qcore_acquire` establishes custody over a numeric `ResourceId`
     across all three sequential lowering contexts (`topLevel`, `errorRegion`,
     and `summarizedLoop`), but publishes no nominal type (`Actual.owned none`).
   - Any explicit `own<T>` annotation on `qcore_acquire` refuses fail-closed at
     `OrdinaryTypes` (`Q020`); the annotation itself cannot supply its own
     nominal evidence.
   - Any other explicit ordinary annotation (`i32`, `unit`, unsupported syntax)
     likewise refuses at `OrdinaryTypes` (`Q020`), while an omitted annotation
     remains admitted.
2. **Discharge condition (checked nominal operation or callee declaration)**:
   - An explicit `own<T>` annotation is admitted if and only if the binding's
     origin is a checked operation or callee declaration that independently
     publishes the exact nominal type `T` (`Actual.owned (some T)`), with no
     local `use` annotation present.
   - A checked nominal origin still refuses any mismatched `own<U>` (`U ≠ T`)
     fail-closed at `OrdinaryTypes` (`Q020`).
3. **Diagnostic pass separation**:
   - Local `use` annotations remain refused at `Usage` (`Q100`) and are never
     silently absorbed by ordinary annotation checking.

Corresponds to:
* `crates/qcore-frontend/src/source_annotation.rs` (`LocalTypeAnnotation`,
  `ExecutableLocalType`, `local_binding_head`, `check_local_annotation`)
* `crates/qcore-verification/src/driver.rs` (top-level sequential `qcore_acquire`
  and `source.region.v1` `qcore_acquire` lowering)
* `crates/qcore-verification/src/driver/loop_summary.rs` (`source.loop-summary.v1`
  summarized loop `qcore_acquire` lowering)
* `crates/qcore-verification/tests/acquire_nominal_type_unpublished.rs`
-/

namespace QCore.AcquireNominalTypeUnpublished

open QCore.SourceAnnotation (Annotation Actual Compatible check)

/-! ## 1. Acquisition contexts, binding origins, and published type -/

/-- Every sequential lowering context that admits legacy `qcore_acquire`. -/
inductive AcquisitionContext where
  | topLevel
  | errorRegion
  | summarizedLoop
  deriving DecidableEq, Repr

/-- Provenance of a local `let` binding's value. The origin is determined
    strictly by the initializer operation or callee declaration, never by any
    type annotation written on the local binding head. -/
inductive BindingOrigin where
  | legacyAcquire (ctx : AcquisitionContext) (resourceId : Nat)
  | checkedNominalOp (nominal : String)
  | scalarConstant
  | unitOp
  deriving DecidableEq, Repr

/-- The runtime/static type independently published by a binding origin. -/
def publishedType : BindingOrigin → Actual
  | .legacyAcquire _ _ => .owned none
  | .checkedNominalOp nominal => .owned (some nominal)
  | .scalarConstant => .i32
  | .unitOp => .unit

/-- Nominal owned payload published by a binding origin, if any. -/
def publishedNominal : BindingOrigin → Option String
  | .legacyAcquire _ _ => none
  | .checkedNominalOp nominal => some nominal
  | .scalarConstant => none
  | .unitOp => none

theorem legacy_acquire_publishes_opaque_owned (ctx : AcquisitionContext) (id : Nat) :
    publishedType (.legacyAcquire ctx id) = .owned none := rfl

theorem legacy_acquire_publishes_no_nominal (ctx : AcquisitionContext) (id : Nat) :
    publishedNominal (.legacyAcquire ctx id) = none := rfl

theorem checked_nominal_op_publishes_nominal (nominal : String) :
    publishedType (.checkedNominalOp nominal) = .owned (some nominal) := rfl

/-! ## 2. Fail-closed binding check and diagnostic pass attribution -/

/-- Diagnostic pass owning a local binding refusal. -/
inductive DiagnosticPass where
  | ordinaryTypes  -- Q020
  | usage          -- Q100
  deriving DecidableEq, Repr

/-- Decision of checking a local binding head against its origin's published type. -/
inductive BindingCheckOutcome where
  | admitted
  | refused (pass : DiagnosticPass)
  deriving DecidableEq, Repr

/-- Check a local binding head `(hasUsage, annotation)` against `origin`.
    Local `use` annotations refuse at `Usage` (`Q100`); otherwise ordinary
    annotation compatibility is decided solely against `publishedType origin`,
    refusing at `OrdinaryTypes` (`Q020`) on any mismatch or unpublished nominal. -/
def checkBinding (hasUsage : Bool) (ann : Annotation) (origin : BindingOrigin) :
    BindingCheckOutcome :=
  if hasUsage then
    .refused .usage
  else if check ann (publishedType origin) then
    .admitted
  else
    .refused .ordinaryTypes

/-! ## 3. Legacy `qcore_acquire` fail-closed guarantees -/

/-- Legacy `qcore_acquire` refuses every explicit `own<T>` annotation at
    `OrdinaryTypes` (`Q020`), across all lowering contexts and resource IDs. -/
theorem legacy_acquire_refuses_explicit_owned
    (ctx : AcquisitionContext) (id : Nat) (nominal : String) :
    checkBinding false (.owned nominal) (.legacyAcquire ctx id) = .refused .ordinaryTypes := rfl

/-- Legacy `qcore_acquire` refuses every explicit (non-omitted) ordinary
    annotation at `OrdinaryTypes` (`Q020`). -/
theorem legacy_acquire_refuses_any_explicit_annotation
    (ctx : AcquisitionContext) (id : Nat) {ann : Annotation} (h : ann ≠ .omitted) :
    checkBinding false ann (.legacyAcquire ctx id) = .refused .ordinaryTypes := by
  cases ann with
  | omitted => exact absurd rfl h
  | i32 => rfl
  | unit => rfl
  | owned _ => rfl
  | unsupported => rfl

/-- Legacy `qcore_acquire` continues to admit an omitted local annotation. -/
theorem legacy_acquire_admits_omitted (ctx : AcquisitionContext) (id : Nat) :
    checkBinding false .omitted (.legacyAcquire ctx id) = .admitted := rfl

/-- An explicit `own<T>` annotation cannot supply its own nominal evidence for
    legacy `qcore_acquire`: no `Compatible` derivation exists. -/
theorem legacy_acquire_annotation_cannot_supply_own_evidence
    (ctx : AcquisitionContext) (id : Nat) (nominal : String) :
    ¬ Compatible (.owned nominal) (publishedType (.legacyAcquire ctx id)) := by
  intro h
  cases h

/-- Neither `source.region.v1` nor `source.loop-summary.v1` can bypass the
    unpublished-nominal refusal on `qcore_acquire`. -/
theorem region_and_loop_cannot_bypass_nominal_gate (id : Nat) (nominal : String) :
    checkBinding false (.owned nominal) (.legacyAcquire .errorRegion id) =
        .refused .ordinaryTypes ∧
      checkBinding false (.owned nominal) (.legacyAcquire .summarizedLoop id) =
        .refused .ordinaryTypes :=
  ⟨rfl, rfl⟩

/-! ## 4. Discharge characterization: checked nominal operation/callee -/

/-- Exact discharge theorem: an explicit `own<T>` annotation is admitted only
    when no local `use` annotation is present AND the origin is a checked
    operation or callee declaration that independently publishes `T`. -/
theorem admitted_owned_requires_checked_nominal_origin
    {hasUsage : Bool} {nominal : String} {origin : BindingOrigin}
    (h : checkBinding hasUsage (.owned nominal) origin = .admitted) :
    hasUsage = false ∧ origin = .checkedNominalOp nominal := by
  cases hasUsage with
  | true => simp [checkBinding] at h
  | false =>
      cases origin with
      | legacyAcquire ctx id =>
          simp [checkBinding, publishedType, check] at h
      | scalarConstant =>
          simp [checkBinding, publishedType, check] at h
      | unitOp =>
          simp [checkBinding, publishedType, check] at h
      | checkedNominalOp actual =>
          simp [checkBinding, publishedType, check] at h
          exact ⟨rfl, congrArg BindingOrigin.checkedNominalOp h.symm⟩

/-- Positive control: a checked operation or callee declaration publishing `T`
    admits an explicit `own<T>` annotation. -/
theorem checked_nominal_op_admits_matching_owned (nominal : String) :
    checkBinding false (.owned nominal) (.checkedNominalOp nominal) = .admitted := by
  simp [checkBinding, publishedType, check]

/-- Negative control: a checked operation publishing `actual` refuses a
    mismatched `own<ann>` annotation (`ann ≠ actual`) at `OrdinaryTypes`. -/
theorem checked_nominal_op_refuses_mismatched_owned
    {ann actual : String} (hne : ann ≠ actual) :
    checkBinding false (.owned ann) (.checkedNominalOp actual) = .refused .ordinaryTypes := by
  simp [checkBinding, publishedType, check, hne]

/-! ## 5. Usage-pass separation (`Q100`) -/

/-- Local `use` annotations always refuse at `Usage` (`Q100`), never silently
    admitting and never collapsing into `OrdinaryTypes` (`Q020`). -/
theorem usage_annotation_refuses_at_usage_pass
    (ann : Annotation) (origin : BindingOrigin) :
    checkBinding true ann origin = .refused .usage := rfl

/-! ## 6. Concrete control matrix -/

/-- Concrete decidable control matrix covering all three `qcore_acquire`
    contexts, explicit vs omitted annotations, checked nominal positive and
    mismatched controls, and `Q100` usage separation. -/
theorem control_acquire_nominal_type_matrix :
    checkBinding false (.owned "File") (.legacyAcquire .topLevel 1) = .refused .ordinaryTypes ∧
    checkBinding false (.owned "File") (.legacyAcquire .errorRegion 1) = .refused .ordinaryTypes ∧
    checkBinding false (.owned "File") (.legacyAcquire .summarizedLoop 1) = .refused .ordinaryTypes ∧
    checkBinding false .i32 (.legacyAcquire .topLevel 1) = .refused .ordinaryTypes ∧
    checkBinding false .unsupported (.legacyAcquire .topLevel 1) = .refused .ordinaryTypes ∧
    checkBinding false .omitted (.legacyAcquire .topLevel 1) = .admitted ∧
    checkBinding false (.owned "Buffer") (.checkedNominalOp "Buffer") = .admitted ∧
    checkBinding false (.owned "bytes") (.checkedNominalOp "bytes") = .admitted ∧
    checkBinding false (.owned "File") (.checkedNominalOp "Buffer") = .refused .ordinaryTypes ∧
    checkBinding true (.owned "File") (.legacyAcquire .topLevel 1) = .refused .usage := by
  decide

end QCore.AcquireNominalTypeUnpublished
