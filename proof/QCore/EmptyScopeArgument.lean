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

namespace QCore.EmptyScopeArgument

/-! Lean parity model for `G1-EXCLUDED-EMPTY-SCOPE-ARGUMENT`
(`docs/REEVALUATION_SPEC.md` §6).

Mirrors `crates/qcore-verifier-host/src/no_obligations.rs`
(`check_no_obligations_argument`) and the empty-inventory gate of
`VerifierRegistry::check_evidence_v2`:
- A genuinely empty scope certifies `Safe` only when backed by a
  `coreDerived` argument bound to a complete, empty core task with matching
  identity, capability, profile, digest, and independent core re-check.
- Any `providerAsserted` argument, missing argument on an empty scope
  (VP02 containment), incomplete derivation, non-empty obligation inventory,
  tampered digest/binding, non-empty provider coverage, or failed independent
  re-check is refused fail-closed. -/

inductive ArgumentOrigin where
  | coreDerived
  | providerAsserted
  deriving DecidableEq, Repr

structure Task where
  taskDigest : Nat
  unitId : Nat
  capability : Nat
  semanticProfile : Nat
  complete : Bool
  obligations : List Nat
  inventoryDigest : Nat
  deriving DecidableEq, Repr

structure NoObligationsArgument where
  versionValid : Bool
  origin : ArgumentOrigin
  taskDigest : Nat
  unitId : Nat
  capability : Nat
  semanticProfile : Nat
  derivationComplete : Bool
  rationaleNonEmpty : Bool
  inventoryDigest : Nat
  deriving DecidableEq, Repr

inductive CheckResult where
  | certified
  | refusedQP009
  | refusedQP016
  deriving DecidableEq, Repr

/-- Mirrors `qcore_verifier_host::no_obligations::check_no_obligations_argument`. -/
def checkNoObligations
    (task : Task)
    (requestedCap : Nat)
    (arg : NoObligationsArgument)
    (checkerCap : Nat)
    (independentRecheck : Bool) : CheckResult :=
  if arg.origin ≠ .coreDerived then
    .refusedQP016
  else if !arg.versionValid || !arg.rationaleNonEmpty then
    .refusedQP009
  else if arg.taskDigest ≠ task.taskDigest ||
      arg.unitId ≠ task.unitId ||
      arg.capability ≠ requestedCap ||
      arg.capability ≠ task.capability ||
      arg.semanticProfile ≠ task.semanticProfile then
    .refusedQP009
  else if !arg.derivationComplete || !task.complete then
    .refusedQP016
  else if !task.obligations.isEmpty then
    .refusedQP009
  else if arg.inventoryDigest ≠ task.inventoryDigest then
    .refusedQP009
  else if checkerCap ≠ requestedCap then
    .refusedQP016
  else if !independentRecheck then
    .refusedQP009
  else
    .certified

/-- Mirrors the empty-inventory branch of `VerifierRegistry::check_evidence_v2`. -/
def checkEvidenceV2EmptyBranch
    (task : Task)
    (requestedCap : Nat)
    (proposalCoverageEmpty : Bool)
    (noObl : Option (NoObligationsArgument × Nat × Bool)) : CheckResult :=
  if task.obligations.isEmpty then
    match noObl with
    | none => .refusedQP016
    | some (arg, checkerCap, recheck) =>
        match checkNoObligations task requestedCap arg checkerCap recheck with
        | .certified =>
            if proposalCoverageEmpty then .certified else .refusedQP009
        | err => err
  else
    match noObl with
    | some _ => .refusedQP009
    | none => .refusedQP016

theorem certified_requires_core_derived_complete_empty_and_rechecked
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) (recheck : Bool)
    (h : checkNoObligations task requestedCap arg checkerCap recheck = .certified) :
    arg.origin = .coreDerived ∧
      arg.versionValid = true ∧
      arg.rationaleNonEmpty = true ∧
      arg.taskDigest = task.taskDigest ∧
      arg.unitId = task.unitId ∧
      arg.capability = requestedCap ∧
      arg.capability = task.capability ∧
      arg.semanticProfile = task.semanticProfile ∧
      arg.derivationComplete = true ∧
      task.complete = true ∧
      task.obligations = [] ∧
      arg.inventoryDigest = task.inventoryDigest ∧
      checkerCap = requestedCap ∧
      recheck = true := by
  unfold checkNoObligations at h
  split at h
  · cases h
  split at h
  · cases h
  split at h
  · cases h
  split at h
  · cases h
  split at h
  · cases h
  split at h
  · cases h
  split at h
  · cases h
  split at h
  · cases h
  rename_i hOrig hVerRat hBind hComp hEmpty hDig hCap hRecheck
  have hOrigEq : arg.origin = .coreDerived := by
    cases hO : arg.origin with
    | coreDerived => rfl
    | providerAsserted => exact False.elim (hOrig (by simp [hO]))
  have hVer : arg.versionValid = true := by
    cases hV : arg.versionValid <;> simp_all
  have hRat : arg.rationaleNonEmpty = true := by
    cases hR : arg.rationaleNonEmpty <;> simp_all
  have hTd : arg.taskDigest = task.taskDigest := Decidable.byContradiction fun hNe => by
    simp [hNe] at hBind
  have hUid : arg.unitId = task.unitId := Decidable.byContradiction fun hNe => by
    simp [hNe] at hBind
  have hCapReq : arg.capability = requestedCap := Decidable.byContradiction fun hNe => by
    simp [hNe] at hBind
  have hCapTask : arg.capability = task.capability := Decidable.byContradiction fun hNe => by
    simp [hNe] at hBind
  have hProf : arg.semanticProfile = task.semanticProfile := Decidable.byContradiction fun hNe => by
    simp [hNe] at hBind
  have hArgComp : arg.derivationComplete = true := by
    cases hC : arg.derivationComplete <;> simp_all
  have hTaskComp : task.complete = true := by
    cases hC : task.complete <;> simp_all
  have hOblEmpty : task.obligations = [] := by
    cases hObs : task.obligations with
    | nil => rfl
    | cons _ _ => simp [hObs] at hEmpty
  have hDigEq : arg.inventoryDigest = task.inventoryDigest := Decidable.byContradiction fun hNe =>
    hDig hNe
  have hCheckerCap : checkerCap = requestedCap := Decidable.byContradiction fun hNe =>
    hCap hNe
  have hRec : recheck = true := by
    cases hRc : recheck <;> simp_all
  exact ⟨hOrigEq, hVer, hRat, hTd, hUid, hCapReq, hCapTask, hProf,
    hArgComp, hTaskComp, hOblEmpty, hDigEq, hCheckerCap, hRec⟩

theorem provider_asserted_always_refused
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) (recheck : Bool)
    (h : arg.origin = .providerAsserted) :
    checkNoObligations task requestedCap arg checkerCap recheck = .refusedQP016 := by
  simp [checkNoObligations, h]

theorem missing_argument_on_empty_scope_refused_qp016
    (task : Task) (requestedCap : Nat) (proposalCoverageEmpty : Bool)
    (hEmpty : task.obligations = []) :
    checkEvidenceV2EmptyBranch task requestedCap proposalCoverageEmpty none = .refusedQP016 := by
  simp [checkEvidenceV2EmptyBranch, hEmpty]

theorem nonempty_obligations_refused_by_no_obligations_check
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) (recheck : Bool)
    (hNonEmpty : task.obligations ≠ []) :
    checkNoObligations task requestedCap arg checkerCap recheck ≠ .certified := by
  intro hCert
  have hProps := certified_requires_core_derived_complete_empty_and_rechecked
    task requestedCap arg checkerCap recheck hCert
  exact hNonEmpty hProps.2.2.2.2.2.2.2.2.2.2.1

theorem nonempty_obligations_with_argument_refused_qp009
    (task : Task) (requestedCap : Nat) (proposalCoverageEmpty : Bool)
    (arg : NoObligationsArgument) (checkerCap : Nat) (recheck : Bool)
    (hNonEmpty : task.obligations ≠ []) :
    checkEvidenceV2EmptyBranch task requestedCap proposalCoverageEmpty
      (some (arg, checkerCap, recheck)) = .refusedQP009 := by
  cases hObs : task.obligations with
  | nil => exact False.elim (hNonEmpty hObs)
  | cons _ _ => simp [checkEvidenceV2EmptyBranch, hObs]

theorem incomplete_derivation_refused
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) (recheck : Bool)
    (hInc : task.complete = false) :
    checkNoObligations task requestedCap arg checkerCap recheck ≠ .certified := by
  intro hCert
  have hProps := certified_requires_core_derived_complete_empty_and_rechecked
    task requestedCap arg checkerCap recheck hCert
  rw [hInc] at hProps
  cases hProps.2.2.2.2.2.2.2.2.2.1

theorem tampered_digest_refused
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) (recheck : Bool)
    (hTampered : arg.inventoryDigest ≠ task.inventoryDigest) :
    checkNoObligations task requestedCap arg checkerCap recheck ≠ .certified := by
  intro hCert
  have hProps := certified_requires_core_derived_complete_empty_and_rechecked
    task requestedCap arg checkerCap recheck hCert
  exact hTampered hProps.2.2.2.2.2.2.2.2.2.2.2.1

theorem mismatched_task_digest_refused
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) (recheck : Bool)
    (hMismatch : arg.taskDigest ≠ task.taskDigest) :
    checkNoObligations task requestedCap arg checkerCap recheck ≠ .certified := by
  intro hCert
  have hProps := certified_requires_core_derived_complete_empty_and_rechecked
    task requestedCap arg checkerCap recheck hCert
  exact hMismatch hProps.2.2.2.1

theorem failed_independent_recheck_refused
    (task : Task) (requestedCap : Nat) (arg : NoObligationsArgument)
    (checkerCap : Nat) :
    checkNoObligations task requestedCap arg checkerCap false ≠ .certified := by
  intro hCert
  have hProps := certified_requires_core_derived_complete_empty_and_rechecked
    task requestedCap arg checkerCap false hCert
  cases hProps.2.2.2.2.2.2.2.2.2.2.2.2.2

theorem nonempty_proposal_coverage_on_empty_scope_refused
    (task : Task) (requestedCap : Nat)
    (arg : NoObligationsArgument) (checkerCap : Nat) (recheck : Bool)
    (hEmpty : task.obligations = []) :
    checkEvidenceV2EmptyBranch task requestedCap false
      (some (arg, checkerCap, recheck)) ≠ .certified := by
  unfold checkEvidenceV2EmptyBranch
  simp [hEmpty]
  cases checkNoObligations task requestedCap arg checkerCap recheck <;> simp

theorem valid_core_derived_empty_scope_certifies
    (task : Task) (arg : NoObligationsArgument)
    (hOrig : arg.origin = .coreDerived)
    (hVer : arg.versionValid = true)
    (hRat : arg.rationaleNonEmpty = true)
    (hTd : arg.taskDigest = task.taskDigest)
    (hUid : arg.unitId = task.unitId)
    (hCap : arg.capability = task.capability)
    (hProf : arg.semanticProfile = task.semanticProfile)
    (hArgComp : arg.derivationComplete = true)
    (hTaskComp : task.complete = true)
    (hEmpty : task.obligations = [])
    (hDig : arg.inventoryDigest = task.inventoryDigest) :
    checkNoObligations task task.capability arg task.capability true = .certified ∧
      checkEvidenceV2EmptyBranch task task.capability true
        (some (arg, task.capability, true)) = .certified := by
  have hCheck : checkNoObligations task task.capability arg task.capability true = .certified := by
    simp [checkNoObligations, hOrig, hVer, hRat, hTd, hUid, hCap, hProf,
      hArgComp, hTaskComp, hEmpty, hDig]
  refine ⟨hCheck, ?_⟩
  simp [checkEvidenceV2EmptyBranch, hEmpty, hCheck]

end QCore.EmptyScopeArgument
