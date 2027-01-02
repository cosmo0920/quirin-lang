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

import QCore.ContractViewProjection

namespace QCore.ContractViewChunkCloseBackends

open QCore.ContractViewProjection

/-! Card `CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE`: per-backend coverage
soundness for `cio_chunk_close` across memory, filesystem, and unsupported
backends.

Model of the three source-checked `cio_chunk_close` backend contracts and their
relation to the resource-v1 view `chunkio/resource_open_close.qv`:

- `chunkio/memory_close.qv` (`qcore_verification::memory_close_composition`)
  discharges `cio_chunk_close` only under `nonnull_chunk_has_memory_backend`
  (pinned in `qcore_contract::contract_views::MEMORY_CLOSE_ASSUMED` with
  `PremiseClass::Coverage` and `finding: Some("CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE")`).
- `chunkio/filesystem_chunk_close.qv`
  (`qcore_verification::filesystem_chunk_close_composition`) covers the
  filesystem arm with outer chunk release and conditional nested discharge
  (`nested_discharge_permitted == (not mapping_unresolved and not descriptor_unresolved)`).
- `chunkio/unsupported_close.qv`
  (`qcore_verification::unsupported_close_composition`) symbolically covers all
  `int` backend discriminants excluding the two probed constants, establishing
  outer chunk release while unconditionally withholding backend custody
  (`backend_custody_unresolved`, `not nested_discharge_permitted`, verdict
  `Unknown`).

This module proves:
1. **Exhaustive and disjoint backend partition**: every integer backend
   discriminant maps to exactly one of `{memory, filesystem, unsupported}`
   whenever the two source-probed constants are distinct.
2. **Memory-only discharge**: `memory_close` entails both outer chunk release
   and full backend discharge on the memory backend, and is vacuous (entails
   nothing) on filesystem and unsupported backends.
3. **Filesystem conditional discharge**: `filesystem_chunk_close` entails outer
   chunk release on the filesystem backend, and entails full nested discharge
   if and only if neither mapping nor descriptor obligations remain unresolved.
4. **Unsupported fail-closed withholding**: `unsupported_chunk_close` establishes
   outer chunk release while unconditionally withholding nested backend custody
   (`Unknown` by construction).
5. **No silent coverage promotion**: discharging `resource_released(chunk,
   nonnull)` across all backends requires per-backend contracts for every arm;
   omitting any arm admits a counterexample on that arm, and any projection
   with a backend coverage gap must record a `Coverage` premise and finding or
   be refused fail-closed. -/

/-! ### 1. Exhaustive and disjoint backend partition -/

/-- The three backend classes for `cio_chunk_close`. -/
inductive ChunkBackend where
  | memory
  | filesystem
  | unsupported
  deriving DecidableEq, Repr

/-- Classify a runtime C `int` backend discriminant against the two distinct
source-probed constants `memKind` and `fsKind`. -/
def classifyBackend (memKind fsKind kind : Int) : ChunkBackend :=
  if kind == memKind then .memory
  else if kind == fsKind then .filesystem
  else .unsupported

theorem classifyBackend_memory (memKind fsKind : Int) :
    classifyBackend memKind fsKind memKind = .memory := by
  simp [classifyBackend]

theorem classifyBackend_filesystem (memKind fsKind : Int) (hne : memKind ≠ fsKind) :
    classifyBackend memKind fsKind fsKind = .filesystem := by
  have hneq : (fsKind == memKind) = false := beq_false_of_ne (Ne.symm hne)
  simp [classifyBackend, hneq]

theorem classifyBackend_unsupported (memKind fsKind kind : Int)
    (hmem : kind ≠ memKind) (hfs : kind ≠ fsKind) :
    classifyBackend memKind fsKind kind = .unsupported := by
  have h1 : (kind == memKind) = false := beq_false_of_ne hmem
  have h2 : (kind == fsKind) = false := beq_false_of_ne hfs
  simp [classifyBackend, h1, h2]

theorem backend_classification_is_exhaustive (memKind fsKind kind : Int) :
    classifyBackend memKind fsKind kind = .memory ∨
    classifyBackend memKind fsKind kind = .filesystem ∨
    classifyBackend memKind fsKind kind = .unsupported := by
  cases h : classifyBackend memKind fsKind kind
  · exact Or.inl rfl
  · exact Or.inr (Or.inl rfl)
  · exact Or.inr (Or.inr rfl)

/-! ### 2. Per-backend state and contracts -/

/-- Post-call state of `cio_chunk_close` across all three backend arms. -/
structure ChunkCloseState where
  backend : ChunkBackend
  nullableOwnedChunk : Bool
  chunkWasNonnull : Bool
  chunkReleased : Bool
  backendDischarged : Bool
  mappingUnresolved : Bool
  descriptorUnresolved : Bool
  backendCustodyUnresolved : Bool
  nestedDischargePermitted : Bool
  deriving Repr, DecidableEq

/-- View custody premise established by `chunkio/resource_open_close.qv`'s
`resource_released(chunk, nonnull)` in the mechanism vocabulary. -/
def viewCustodyPremise (s : ChunkCloseState) : Prop :=
  s.nullableOwnedChunk = true ∧ s.chunkWasNonnull = true

/-- Resource-v1 view release obligation: the outer chunk object is released. -/
def viewReleaseGoal (s : ChunkCloseState) : Prop :=
  s.chunkReleased = true

/-- Full backend discharge obligation: the outer chunk is released, the backend
is discharged, and nested discharge is permitted. -/
def fullBackendDischargeGoal (s : ChunkCloseState) : Prop :=
  s.chunkReleased = true ∧ s.backendDischarged = true ∧ s.nestedDischargePermitted = true

/-- `chunkio/memory_close.qv`: applies only when `nullable_owned_chunk` and
`nonnull_chunk_has_memory_backend` (`s.backend = .memory`) both hold. -/
def memoryCloseArmContract (s : ChunkCloseState) : Prop :=
  s.nullableOwnedChunk = true → s.backend = .memory →
    (!s.chunkWasNonnull ||
      (s.chunkReleased && s.backendDischarged && s.nestedDischargePermitted)) = true

/-- `chunkio/filesystem_chunk_close.qv`: applies on `s.backend = .filesystem`.
Releases the outer chunk and preserves unresolved OS obligations
(`mapping_unresolved`, `descriptor_unresolved`) in `nested_discharge_permitted`. -/
def filesystemCloseArmContract (s : ChunkCloseState) : Prop :=
  s.nullableOwnedChunk = true → s.backend = .filesystem →
    (!s.chunkWasNonnull || s.chunkReleased) = true ∧
    s.nestedDischargePermitted = (!s.mappingUnresolved && !s.descriptorUnresolved) ∧
    s.backendDischarged = s.nestedDischargePermitted

/-- `chunkio/unsupported_close.qv`: applies on `s.backend = .unsupported`.
Releases the outer chunk while unconditionally withholding backend custody. -/
def unsupportedCloseArmContract (s : ChunkCloseState) : Prop :=
  s.nullableOwnedChunk = true → s.backend = .unsupported →
    (!s.chunkWasNonnull || s.chunkReleased) = true ∧
    s.backendDischarged = false ∧
    s.backendCustodyUnresolved = true ∧
    s.nestedDischargePermitted = false

/-! ### 3. Per-backend soundness and counterexample theorems -/

/-- On a memory-backed chunk, `memory_close.qv` discharges both the resource-v1
view release obligation and full backend discharge. -/
theorem memory_backend_discharged_by_memory_close (s : ChunkCloseState)
    (hview : viewCustodyPremise s)
    (hmem : s.backend = .memory)
    (hcontract : memoryCloseArmContract s) :
    viewReleaseGoal s ∧ fullBackendDischargeGoal s := by
  have hpost := hcontract hview.1 hmem
  rw [hview.2] at hpost
  simp only [Bool.not_true, Bool.false_or, Bool.and_eq_true] at hpost
  obtain ⟨⟨hrel, hback⟩, hnest⟩ := hpost
  exact ⟨hrel, hrel, hback, hnest⟩

/-- Negative control: `memory_close.qv` alone does NOT imply chunk release on a
filesystem-backed chunk (its memory-backend premise is false, so the contract
holds vacuously). -/
theorem memory_close_does_not_cover_filesystem_backend :
    ∃ s : ChunkCloseState,
      s.backend = .filesystem ∧
      viewCustodyPremise s ∧
      memoryCloseArmContract s ∧
      ¬ viewReleaseGoal s := by
  refine ⟨⟨.filesystem, true, true, false, false, false, false, false, false⟩,
    rfl, ⟨rfl, rfl⟩, ?_, by simp [viewReleaseGoal]⟩
  intro _ hmem
  cases hmem

/-- Negative control: `memory_close.qv` alone does NOT imply chunk release on an
unsupported backend. -/
theorem memory_close_does_not_cover_unsupported_backend :
    ∃ s : ChunkCloseState,
      s.backend = .unsupported ∧
      viewCustodyPremise s ∧
      memoryCloseArmContract s ∧
      ¬ viewReleaseGoal s := by
  refine ⟨⟨.unsupported, true, true, false, false, false, false, true, false⟩,
    rfl, ⟨rfl, rfl⟩, ?_, by simp [viewReleaseGoal]⟩
  intro _ hmem
  cases hmem

/-- On a filesystem-backed chunk, `filesystem_chunk_close.qv` discharges outer
chunk release, and discharges full nested backend custody if and only if both
mapping and descriptor obligations are resolved. -/
theorem filesystem_backend_discharged_by_filesystem_contract (s : ChunkCloseState)
    (hview : viewCustodyPremise s)
    (hfs : s.backend = .filesystem)
    (hcontract : filesystemCloseArmContract s) :
    viewReleaseGoal s ∧
    (fullBackendDischargeGoal s ↔
      s.mappingUnresolved = false ∧ s.descriptorUnresolved = false) := by
  obtain ⟨hrel, hnest, hback⟩ := hcontract hview.1 hfs
  rw [hview.2] at hrel
  simp only [Bool.not_true, Bool.false_or] at hrel
  refine ⟨hrel, ?_⟩
  constructor
  · rintro ⟨-, -, hperm⟩
    rw [hnest] at hperm
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hperm
    exact hperm
  · rintro ⟨hmap, hdesc⟩
    refine ⟨hrel, ?_, ?_⟩
    · rw [hback, hnest, hmap, hdesc]; rfl
    · rw [hnest, hmap, hdesc]; rfl

/-- Negative control: unresolved OS obligations (`mappingUnresolved` or
`descriptorUnresolved`) on the filesystem arm block full nested discharge. -/
theorem filesystem_unresolved_os_obligations_block_full_discharge :
    (∃ s : ChunkCloseState,
      s.backend = .filesystem ∧ viewCustodyPremise s ∧
      filesystemCloseArmContract s ∧ s.mappingUnresolved = true ∧
      ¬ fullBackendDischargeGoal s) ∧
    (∃ s : ChunkCloseState,
      s.backend = .filesystem ∧ viewCustodyPremise s ∧
      filesystemCloseArmContract s ∧ s.descriptorUnresolved = true ∧
      ¬ fullBackendDischargeGoal s) := by
  constructor
  · refine ⟨⟨.filesystem, true, true, true, false, true, false, false, false⟩,
      rfl, ⟨rfl, rfl⟩, fun _ _ => ⟨rfl, rfl, rfl⟩, rfl, ?_⟩
    rintro ⟨-, -, hperm⟩
    cases hperm
  · refine ⟨⟨.filesystem, true, true, true, false, false, true, false, false⟩,
      rfl, ⟨rfl, rfl⟩, fun _ _ => ⟨rfl, rfl, rfl⟩, rfl, ?_⟩
    rintro ⟨-, -, hperm⟩
    cases hperm

/-- On an unsupported backend, `unsupported_close.qv` establishes outer chunk
release while unconditionally withholding backend custody and nested discharge. -/
theorem unsupported_backend_withholds_nested_custody (s : ChunkCloseState)
    (hview : viewCustodyPremise s)
    (hunsup : s.backend = .unsupported)
    (hcontract : unsupportedCloseArmContract s) :
    viewReleaseGoal s ∧
    s.backendCustodyUnresolved = true ∧
    s.nestedDischargePermitted = false ∧
    ¬ fullBackendDischargeGoal s := by
  obtain ⟨hrel, -, hcust, hnest⟩ := hcontract hview.1 hunsup
  rw [hview.2] at hrel
  simp only [Bool.not_true, Bool.false_or] at hrel
  refine ⟨hrel, hcust, hnest, ?_⟩
  rintro ⟨-, -, hperm⟩
  rw [hnest] at hperm
  cases hperm

/-- Across all integer backend discriminants, outer chunk release holds
universally when all three per-backend contracts hold. -/
theorem all_backends_release_chunk_when_all_three_contracts_hold
    (memKind fsKind kind : Int) (s : ChunkCloseState)
    (hclass : s.backend = classifyBackend memKind fsKind kind)
    (hview : viewCustodyPremise s)
    (hmem : memoryCloseArmContract s)
    (hfs : filesystemCloseArmContract s)
    (hunsup : unsupportedCloseArmContract s) :
    viewReleaseGoal s := by
  rcases backend_classification_is_exhaustive memKind fsKind kind with hm | hf | hu
  · rw [hm] at hclass
    exact (memory_backend_discharged_by_memory_close s hview hclass hmem).1
  · rw [hf] at hclass
    exact (filesystem_backend_discharged_by_filesystem_contract s hview hclass hfs).1
  · rw [hu] at hclass
    exact (unsupported_backend_withholds_nested_custody s hview hclass hunsup).1

/-- Dropping ANY single backend contract leaves that backend uncovered:
the other two contracts hold vacuously while `viewReleaseGoal s` fails. -/
theorem dropping_any_backend_contract_leaves_an_uncovered_arm (b : ChunkBackend) :
    ∃ s : ChunkCloseState,
      s.backend = b ∧
      viewCustodyPremise s ∧
      ¬ viewReleaseGoal s ∧
      (b ≠ .memory → memoryCloseArmContract s) ∧
      (b ≠ .filesystem → filesystemCloseArmContract s) ∧
      (b ≠ .unsupported → unsupportedCloseArmContract s) := by
  cases b
  · refine ⟨⟨.memory, true, true, false, false, false, false, false, false⟩,
      rfl, ⟨rfl, rfl⟩, by simp [viewReleaseGoal],
      fun h => absurd rfl h,
      fun _ _ hfs => (by cases hfs),
      fun _ _ hu => (by cases hu)⟩
  · refine ⟨⟨.filesystem, true, true, false, false, false, false, false, false⟩,
      rfl, ⟨rfl, rfl⟩, by simp [viewReleaseGoal],
      fun _ _ hm => (by cases hm),
      fun h => absurd rfl h,
      fun _ _ hu => (by cases hu)⟩
  · refine ⟨⟨.unsupported, true, true, false, false, false, false, true, false⟩,
      rfl, ⟨rfl, rfl⟩, by simp [viewReleaseGoal],
      fun _ _ hm => (by cases hm),
      fun _ _ hfs => (by cases hfs),
      fun h => absurd rfl h⟩

/-! ### 4. Fail-closed per-backend verdict and coverage-premise accounting -/

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive BackendVerdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Available source-checked backend contracts and OS-obligation status. -/
structure BackendCoverageInputs where
  hasMemoryContract : Bool
  hasFilesystemContract : Bool
  filesystemNestedResolved : Bool
  hasUnsupportedContract : Bool
  deriving DecidableEq, Repr

/-- Fail-closed per-backend discharge decision for `cio_chunk_close`.
- `memory` reaches `safe` only when `memory_close` is present.
- `filesystem` reaches `safe` only when `filesystem_chunk_close` is present AND
  nested OS obligations (`mapping`, `descriptor`) are resolved.
- `unsupported` is ALWAYS `unknown` by construction (`backend_custody_unresolved`). -/
def evaluateBackendCoverage (inputs : BackendCoverageInputs) (b : ChunkBackend) :
    BackendVerdict :=
  match b with
  | .memory =>
      if inputs.hasMemoryContract then .safe else .unknown
  | .filesystem =>
      if inputs.hasFilesystemContract && inputs.filesystemNestedResolved then .safe else .unknown
  | .unsupported =>
      .unknown

theorem memory_contract_alone_fails_closed_on_non_memory_backends (b : ChunkBackend)
    (hnonmem : b ≠ .memory) :
    evaluateBackendCoverage ⟨true, false, false, false⟩ b = .unknown := by
  cases b
  · exact absurd rfl hnonmem
  · rfl
  · rfl

theorem unsupported_backend_is_always_unknown (inputs : BackendCoverageInputs) :
    evaluateBackendCoverage inputs .unsupported = .unknown :=
  rfl

theorem filesystem_unresolved_is_always_unknown
    (hasMem hasFs hasUnsup : Bool) :
    evaluateBackendCoverage ⟨hasMem, hasFs, false, hasUnsup⟩ .filesystem = .unknown := by
  simp [evaluateBackendCoverage]

/-- Whether a projection covering `covered : ChunkBackend → Bool` has a
coverage gap relative to the universal resource-v1 view (all three backends). -/
def hasBackendCoverageGap (covered : ChunkBackend → Bool) : Bool :=
  !(covered .memory && covered .filesystem && covered .unsupported)

/-- Coverage policy of `memory_close.qv`: covers memory only. -/
def memoryCloseCoverage : ChunkBackend → Bool
  | .memory => true
  | .filesystem => false
  | .unsupported => false

theorem memory_close_has_backend_coverage_gap :
    hasBackendCoverageGap memoryCloseCoverage = true := by
  decide

/-- Fail-closed view registration check: a projection with a backend coverage
gap must pin a `Coverage` premise AND a registered finding. -/
def backendCoverageGuardAccepts
    (covered : ChunkBackend → Bool)
    (hasCoveragePremise : Bool)
    (finding : Option String) : Bool :=
  if hasBackendCoverageGap covered then
    hasCoveragePremise && finding.isSome
  else
    true

theorem memory_close_without_coverage_premise_is_refused (finding : Option String) :
    backendCoverageGuardAccepts memoryCloseCoverage false finding = false := by
  simp [backendCoverageGuardAccepts, memory_close_has_backend_coverage_gap]

theorem memory_close_without_finding_is_refused (hasPrem : Bool) :
    backendCoverageGuardAccepts memoryCloseCoverage hasPrem none = false := by
  simp [backendCoverageGuardAccepts, memory_close_has_backend_coverage_gap]

theorem memory_close_with_coverage_premise_and_finding_is_accepted :
    backendCoverageGuardAccepts memoryCloseCoverage true
      (some "CONTRACT-VIEW-CHUNK-CLOSE-BACKEND-COVERAGE") = true := by
  decide

end QCore.ContractViewChunkCloseBackends
