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

import QCore.VerdictSemigroup
import QCore.PendingUntypedOutsideReasonedVerdict
import QCore.CertificateScope

/-!
# Top-level conservative-checker soundness for the unrestricted-C gateway

Card **GATEWAY-CONSERVATIVE-UNATTACHED** (Batch 89, Run 2 Cycle 20/20).

## Scope and abstract-model qualifier

This module formalizes the top-level conservative-checker soundness theorem
over the **abstract gateway model**, connecting:

1. The four-value verdict lattice `Safe < Pending < Unknown < Unsafe`
   (`QCore.VerdictSemigroup.V`, language specification §L21.2);
2. Fail-closed projection and extraction (`ProjectionOutcome`), contract
   resolution and withdrawal (`ContractResolution`, including typed
   `PendingReason` holds from `QCore.PendingUntypedOutsideReasonedVerdict`),
   custody obligation discharge and refutation (`ObligationOutcome`), and
   independent certificate scope containment (`QCore.CertificateScope`);
3. Non-promotion under conservative approximation and refusal: `Unknown` (and
   every non-`Safe` verdict) never becomes `Safe` under any conservative
   approximation, refusal injection, or unit composition.

**Premises (not proved here).** Faithful Clang preprocessing/AST extraction,
declared C ABI contract accuracy, and Rust–Lean implementation correspondence
are explicit premises of this abstract model (cf. `GATEWAY-LEAN-ABSTRACT-NOT-EXTRACTION`).
-/

namespace QCore.GatewayConservativeSoundness

open QCore.VerdictSemigroup
open QCore.PendingUntypedOutsideReasonedVerdict
open QCore.CertificateScope

/-! ## Four-value verdict lattice order (`Safe < Pending < Unknown < Unsafe`) -/

/-- The conservative order on the four-value verdict lattice:
`Safe ≤ Pending ≤ Unknown ≤ Unsafe`. -/
abbrev le (a b : V) : Prop := a.rank ≤ b.rank

theorem le_refl (a : V) : le a a := Nat.le_refl _

theorem le_trans {a b c : V} (hab : le a b) (hbc : le b c) : le a c :=
  Nat.le_trans hab hbc

theorem le_antisymm {a b : V} (hab : le a b) (hba : le b a) : a = b :=
  V.rank_injective (Nat.le_antisymm hab hba)

theorem safe_le (v : V) : le .safe v := by
  cases v <;> decide

theorem le_unsafe (v : V) : le v .provisionalUnsafe := by
  cases v <;> decide

theorem join_is_lub (a b c : V) : le a c ∧ le b c ↔ le (V.join a b) c := by
  simp only [le, join_rank]
  exact ⟨fun ⟨ha, hb⟩ => Nat.max_le.mpr ⟨ha, hb⟩,
         fun h => ⟨Nat.le_trans (Nat.le_max_left _ _) h,
                   Nat.le_trans (Nat.le_max_right _ _) h⟩⟩

theorem join_monotone {a₁ a₂ b₁ b₂ : V} (ha : le a₁ a₂) (hb : le b₁ b₂) :
    le (V.join a₁ b₁) (V.join a₂ b₂) := by
  simp only [le, join_rank] at ha hb ⊢
  exact Nat.max_le.mpr
    ⟨Nat.le_trans ha (Nat.le_max_left _ _), Nat.le_trans hb (Nat.le_max_right _ _)⟩

theorem join_eq_unsafe_left (v : V) : V.join .provisionalUnsafe v = .provisionalUnsafe := by
  cases v <;> decide

theorem join_eq_unsafe_right (v : V) : V.join v .provisionalUnsafe = .provisionalUnsafe := by
  cases v <;> decide

/-- Pointwise conservative ordering between two verdict lists. -/
inductive PointwiseLe : List V → List V → Prop where
  | nil : PointwiseLe [] []
  | cons {x y : V} {xs ys : List V} : le x y → PointwiseLe xs ys → PointwiseLe (x :: xs) (y :: ys)

theorem fold_monotone {xs ys : List V} (h : PointwiseLe xs ys) :
    le (VerdictSemigroup.fold xs) (VerdictSemigroup.fold ys) := by
  induction h with
  | nil => exact le_refl .safe
  | cons hab _ ih => exact join_monotone hab ih

theorem fold_eq_unsafe_of_mem {xs : List V} (hmem : V.provisionalUnsafe ∈ xs) :
    VerdictSemigroup.fold xs = .provisionalUnsafe := by
  have hle : le .provisionalUnsafe (VerdictSemigroup.fold xs) :=
    VerdictSemigroup.every_link_is_below_the_fold hmem
  exact (le_antisymm hle (le_unsafe _)).symm

/-! ## Non-promotion under conservative approximation and refusal -/

/-- A function `g` conservatively approximates `f` when it never lowers any
verdict toward `Safe` (`f x ≤ g x` in `Safe < Pending < Unknown < Unsafe`). -/
def ConservativeApprox {α : Type} (f g : α → V) : Prop :=
  ∀ x, le (f x) (g x)

/-- Non-promotion of `Unknown`: under any conservative approximation, an
`Unknown` input never becomes `Safe` and remains at least `Unknown`. -/
theorem conservative_approx_never_promotes_unknown {α : Type} {f g : α → V}
    (happrox : ConservativeApprox f g) {x : α} (hunk : f x = .unknown) :
    g x ≠ .safe ∧ le .unknown (g x) := by
  have hle : le .unknown (g x) := by simpa [hunk] using happrox x
  refine ⟨?_, hle⟩
  intro hsafe
  rw [hsafe] at hle
  exact absurd hle (by decide)

/-- Non-promotion of any non-`Safe` verdict (`Pending`, `Unknown`, or `Unsafe`):
no conservative approximation can promote it to `Safe`. -/
theorem conservative_approx_never_promotes_non_safe {α : Type} {f g : α → V}
    (happrox : ConservativeApprox f g) {x : α} (hns : f x ≠ .safe) :
    g x ≠ .safe := by
  intro hsafe
  have hle := happrox x
  rw [hsafe] at hle
  have heq : f x = .safe := le_antisymm hle (safe_le (f x))
  exact hns heq

/-- Joining an `Unknown` verdict with any refusal or additional obligation
verdict never promotes it to `Safe` and stays at least `Unknown`. -/
theorem join_unknown_never_promotes_to_safe (v : V) :
    V.join .unknown v ≠ .safe ∧ le .unknown (V.join .unknown v) := by
  cases v <;> decide

/-! ## Abstract gateway stages: projection, contracts, obligations, certificate -/

/-- Outcome of projecting a selected C function into the gateway IR. -/
inductive ProjectionOutcome where
  | projected
  | unreadSelectedDefinition
  | unsupportedConstruct
  | extractionFailure
  deriving DecidableEq, Repr

/-- Fail-closed projection verdict: only faithful projection yields `Safe`;
every omission, unsupported construct, or extraction failure yields `Unknown`. -/
def projectionVerdict : ProjectionOutcome → V
  | .projected => .safe
  | .unreadSelectedDefinition => .unknown
  | .unsupportedConstruct => .unknown
  | .extractionFailure => .unknown

theorem projectionVerdict_eq_safe_iff (p : ProjectionOutcome) :
    projectionVerdict p = .safe ↔ p = .projected := by
  cases p <;> decide

/-- Outcome of resolving a callee's resource contract at a call site. -/
inductive ContractResolution where
  | boundActive
  | reviewPending (reason : PendingReason)
  | missingContract
  | withdrawnAbiMismatch
  | untypedHold
  deriving DecidableEq, Repr

/-- Fail-closed contract-resolution verdict:
* `boundActive` → `Safe`;
* `reviewPending r` (typed `PendingReason`) → `Pending`;
* `missingContract`, `withdrawnAbiMismatch`, `untypedHold` → `Unknown`. -/
def contractVerdict : ContractResolution → V
  | .boundActive => .safe
  | .reviewPending _ => .pending
  | .missingContract => .unknown
  | .withdrawnAbiMismatch => .unknown
  | .untypedHold => .unknown

theorem contractVerdict_eq_safe_iff (c : ContractResolution) :
    contractVerdict c = .safe ↔ c = .boundActive := by
  cases c <;> simp [contractVerdict]

/-- Outcome of checking a custody obligation along analyzed paths. -/
inductive ObligationOutcome where
  | discharged
  | refutedLeak
  | refutedDoubleRelease
  | refutedUseAfterRelease
  | refutedOther
  | unprovenAliasOrConflict
  deriving DecidableEq, Repr

/-- Whether an obligation outcome is a validated reachable refutation. -/
def ObligationOutcome.isRefutation : ObligationOutcome → Bool
  | .refutedLeak => true
  | .refutedDoubleRelease => true
  | .refutedUseAfterRelease => true
  | .refutedOther => true
  | .discharged => false
  | .unprovenAliasOrConflict => false

/-- Fail-closed obligation verdict:
* `discharged` → `Safe`;
* any refutation → `Unsafe` (`provisionalUnsafe`);
* `unprovenAliasOrConflict` → `Unknown`. -/
def obligationVerdict : ObligationOutcome → V
  | .discharged => .safe
  | .refutedLeak => .provisionalUnsafe
  | .refutedDoubleRelease => .provisionalUnsafe
  | .refutedUseAfterRelease => .provisionalUnsafe
  | .refutedOther => .provisionalUnsafe
  | .unprovenAliasOrConflict => .unknown

theorem obligationVerdict_eq_safe_iff (o : ObligationOutcome) :
    obligationVerdict o = .safe ↔ o = .discharged := by
  cases o <;> decide

theorem obligationVerdict_refutation_is_unsafe (o : ObligationOutcome)
    (href : o.isRefutation = true) :
    obligationVerdict o = .provisionalUnsafe := by
  cases o <;> simp_all [ObligationOutcome.isRefutation, obligationVerdict]

/-- Independent certificate scope containment gate (`QCore.CertificateScope`). -/
inductive CertificateGate where
  | certified (cert : Certificate) (expected : ExpectedContext)
  | unverifiedScope
  deriving DecidableEq, Repr

/-- Certificate gate verdict: `Safe` only when `CertificateScope.acceptsFor`
accepts the certificate against the caller's expected context; otherwise
fail-closed `Unknown`. -/
def certificateVerdict : CertificateGate → V
  | .certified cert expected =>
      if CertificateScope.acceptsFor cert expected then .safe else .unknown
  | .unverifiedScope => .unknown

theorem certificateVerdict_eq_safe_iff (g : CertificateGate) :
    certificateVerdict g = .safe ↔
      ∃ cert expected, g = .certified cert expected ∧
        CertificateScope.acceptsFor cert expected = true := by
  cases g with
  | unverifiedScope =>
      simp [certificateVerdict]
  | certified cert expected =>
      cases h : CertificateScope.acceptsFor cert expected with
      | false =>
          simp [certificateVerdict, h]
      | true =>
          simp only [certificateVerdict, h, ↓reduceIte, true_iff]
          exact ⟨cert, expected, rfl, h⟩

/-! ## Function-level and unit-level gateway composition -/

/-- Evidence collected for a single analyzed C function. -/
structure FunctionEvidence where
  projection : ProjectionOutcome
  contracts : List ContractResolution
  obligations : List ObligationOutcome
  deriving DecidableEq, Repr

/-- Function-level verdict: the lattice join of projection, contract
resolutions, and custody obligations. -/
def functionVerdict (f : FunctionEvidence) : V :=
  V.join (projectionVerdict f.projection)
    (V.join (VerdictSemigroup.fold (f.contracts.map contractVerdict))
      (VerdictSemigroup.fold (f.obligations.map obligationVerdict)))

/-- Evidence collected for a C translation unit under a certificate gate. -/
structure UnitEvidence where
  functions : List FunctionEvidence
  certGate : CertificateGate
  deriving DecidableEq, Repr

/-- Unit-level verdict: the lattice join of all function verdicts and the
independent certificate containment gate. -/
def unitVerdict (u : UnitEvidence) : V :=
  V.join (VerdictSemigroup.fold (u.functions.map functionVerdict))
    (certificateVerdict u.certGate)

/-! ## Stage-level fail-closed theorems -/

private theorem join_eq_safe_iff (a b : V) :
    V.join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

theorem functionVerdict_eq_safe_iff (f : FunctionEvidence) :
    functionVerdict f = .safe ↔
      f.projection = .projected ∧
      (∀ c ∈ f.contracts, c = .boundActive) ∧
      (∀ o ∈ f.obligations, o = .discharged) := by
  simp only [functionVerdict, join_eq_safe_iff, projectionVerdict_eq_safe_iff,
    VerdictSemigroup.fold_eq_safe_iff, List.mem_map]
  constructor
  · rintro ⟨hp, hc, ho⟩
    refine ⟨hp, ?_, ?_⟩
    · intro c hmem
      exact (contractVerdict_eq_safe_iff c).mp (hc (contractVerdict c) ⟨c, hmem, rfl⟩)
    · intro o hmem
      exact (obligationVerdict_eq_safe_iff o).mp (ho (obligationVerdict o) ⟨o, hmem, rfl⟩)
  · rintro ⟨hp, hc, ho⟩
    refine ⟨hp, ?_, ?_⟩
    · rintro v ⟨c, hmem, rfl⟩
      exact (contractVerdict_eq_safe_iff c).mpr (hc c hmem)
    · rintro v ⟨o, hmem, rfl⟩
      exact (obligationVerdict_eq_safe_iff o).mpr (ho o hmem)

/-- Any projection failure keeps the function verdict non-`Safe` and at least
`Unknown`. -/
theorem projection_failure_never_safe (f : FunctionEvidence)
    (hfail : f.projection ≠ .projected) :
    functionVerdict f ≠ .safe ∧ le .unknown (functionVerdict f) := by
  have hproj : projectionVerdict f.projection = .unknown := by
    cases hp : f.projection <;> simp_all [projectionVerdict]
  have hle : le .unknown (functionVerdict f) := by
    simpa [functionVerdict, hproj, le] using
      le_join_left (projectionVerdict f.projection)
        (V.join (VerdictSemigroup.fold (f.contracts.map contractVerdict))
          (VerdictSemigroup.fold (f.obligations.map obligationVerdict)))
  refine ⟨?_, hle⟩
  intro hsafe
  rw [hsafe] at hle
  exact absurd hle (by decide)

/-- Missing contract, ABI-withdrawn contract, or untyped hold keeps the
function verdict non-`Safe` and at least `Unknown`. -/
theorem contract_withdrawal_or_missing_never_safe (f : FunctionEvidence)
    {c : ContractResolution} (hmem : c ∈ f.contracts)
    (hunk : contractVerdict c = .unknown) :
    functionVerdict f ≠ .safe ∧ le .unknown (functionVerdict f) := by
  have hmemv : V.unknown ∈ f.contracts.map contractVerdict :=
    List.mem_map.mpr ⟨c, hmem, hunk⟩
  have hfold : le .unknown (VerdictSemigroup.fold (f.contracts.map contractVerdict)) :=
    VerdictSemigroup.every_link_is_below_the_fold hmemv
  have hinner :
      le (VerdictSemigroup.fold (f.contracts.map contractVerdict))
        (V.join (VerdictSemigroup.fold (f.contracts.map contractVerdict))
          (VerdictSemigroup.fold (f.obligations.map obligationVerdict))) :=
    le_join_left _ _
  have houter :
      le (V.join (VerdictSemigroup.fold (f.contracts.map contractVerdict))
            (VerdictSemigroup.fold (f.obligations.map obligationVerdict)))
        (functionVerdict f) :=
    le_join_right _ _
  have hle : le .unknown (functionVerdict f) := le_trans (le_trans hfold hinner) houter
  refine ⟨?_, hle⟩
  intro hsafe
  rw [hsafe] at hle
  exact absurd hle (by decide)

/-- A typed `reviewPending` hold keeps the function verdict non-`Safe` and at
least `Pending`. -/
theorem review_pending_never_safe (f : FunctionEvidence) (r : PendingReason)
    (hmem : ContractResolution.reviewPending r ∈ f.contracts) :
    functionVerdict f ≠ .safe ∧ le .pending (functionVerdict f) := by
  have hmemv : V.pending ∈ f.contracts.map contractVerdict :=
    List.mem_map.mpr ⟨.reviewPending r, hmem, rfl⟩
  have hfold : le .pending (VerdictSemigroup.fold (f.contracts.map contractVerdict)) :=
    VerdictSemigroup.every_link_is_below_the_fold hmemv
  have hle : le .pending (functionVerdict f) :=
    le_trans (le_trans hfold (le_join_left _ _)) (le_join_right _ _)
  refine ⟨?_, hle⟩
  intro hsafe
  rw [hsafe] at hle
  exact absurd hle (by decide)

/-- Any validated reachable custody refutation (leak, double-release,
use-after-release, or other) forces the function verdict to `Unsafe`
(`provisionalUnsafe`), dominating `Pending` and `Unknown`. -/
theorem refuted_obligation_forces_unsafe (f : FunctionEvidence)
    {o : ObligationOutcome} (hmem : o ∈ f.obligations)
    (href : o.isRefutation = true) :
    functionVerdict f = .provisionalUnsafe := by
  have hmemv : V.provisionalUnsafe ∈ f.obligations.map obligationVerdict :=
    List.mem_map.mpr ⟨o, hmem, obligationVerdict_refutation_is_unsafe o href⟩
  have hfold : VerdictSemigroup.fold (f.obligations.map obligationVerdict) = .provisionalUnsafe :=
    fold_eq_unsafe_of_mem hmemv
  simp [functionVerdict, hfold, join_eq_unsafe_right]

/-- An unverified or rejected certificate scope gate blocks `Safe` at the unit
level and keeps the unit verdict at least `Unknown`. -/
theorem unverified_certificate_blocks_safe (u : UnitEvidence)
    (hgate : certificateVerdict u.certGate = .unknown) :
    unitVerdict u ≠ .safe ∧ le .unknown (unitVerdict u) := by
  have hle : le .unknown (unitVerdict u) := by
    simpa [unitVerdict, hgate, le] using
      le_join_right (VerdictSemigroup.fold (u.functions.map functionVerdict))
        (certificateVerdict u.certGate)
  refine ⟨?_, hle⟩
  intro hsafe
  rw [hsafe] at hle
  exact absurd hle (by decide)

/-! ## Top-level conservative-checker soundness theorem -/

/-- **Top-level conservative-checker soundness theorem** (abstract gateway
model, card `GATEWAY-CONSERVATIVE-UNATTACHED`).

A translation unit receives verdict `Safe` if and only if:
1. Every function in the unit was faithfully projected, resolved every callee
   through an active bound contract (no missing, withdrawn, review-pending, or
   untyped-hold contracts), and discharged every custody obligation (no
   refutations or unproven aliases/conflicts); AND
2. The independent certificate scope gate accepted a certificate matching the
   caller's expected context (which, by `CertificateScope`, establishes exact
   duplicate-free canonical coverage of the caller's target denominator). -/
theorem gateway_conservative_soundness (u : UnitEvidence) :
    unitVerdict u = .safe ↔
      (∀ f ∈ u.functions,
        f.projection = .projected ∧
        (∀ c ∈ f.contracts, c = .boundActive) ∧
        (∀ o ∈ f.obligations, o = .discharged)) ∧
      (∃ cert expected,
        u.certGate = .certified cert expected ∧
        CertificateScope.acceptsFor cert expected = true) := by
  simp only [unitVerdict, join_eq_safe_iff, VerdictSemigroup.fold_eq_safe_iff,
    List.mem_map, certificateVerdict_eq_safe_iff]
  constructor
  · rintro ⟨hfuncs, hcert⟩
    refine ⟨?_, hcert⟩
    intro f hmem
    exact (functionVerdict_eq_safe_iff f).mp (hfuncs (functionVerdict f) ⟨f, hmem, rfl⟩)
  · rintro ⟨hfuncs, hcert⟩
    refine ⟨?_, hcert⟩
    rintro v ⟨f, hmem, rfl⟩
    exact (functionVerdict_eq_safe_iff f).mpr (hfuncs f hmem)

/-- Adding functions to a translation unit never lowers its verdict toward
`Safe` (monotonicity of unit composition). -/
theorem unit_extension_monotone (u : UnitEvidence) (extra : List FunctionEvidence) :
    le (unitVerdict u)
      (unitVerdict { u with functions := u.functions ++ extra }) := by
  simp only [unitVerdict, List.map_append]
  exact join_monotone
    (VerdictSemigroup.adding_a_link_never_lowers
      (u.functions.map functionVerdict) (extra.map functionVerdict))
    (le_refl _)

/-- Any function with a non-`Safe` verdict keeps the enclosing unit non-`Safe`. -/
theorem non_safe_function_keeps_unit_non_safe (u : UnitEvidence)
    {f : FunctionEvidence} (hmem : f ∈ u.functions)
    (hns : functionVerdict f ≠ .safe) :
    unitVerdict u ≠ .safe := by
  intro hsafe
  have hall := (gateway_conservative_soundness u).mp hsafe
  exact hns ((functionVerdict_eq_safe_iff f).mpr (hall.1 f hmem))

/-- Any function with a validated refutation forces the enclosing unit to
`Unsafe` (`provisionalUnsafe`). -/
theorem refuted_function_forces_unit_unsafe (u : UnitEvidence)
    {f : FunctionEvidence} (hmem : f ∈ u.functions)
    {o : ObligationOutcome} (homem : o ∈ f.obligations)
    (href : o.isRefutation = true) :
    unitVerdict u = .provisionalUnsafe := by
  have hf : functionVerdict f = .provisionalUnsafe :=
    refuted_obligation_forces_unsafe f homem href
  have hmemv : V.provisionalUnsafe ∈ u.functions.map functionVerdict :=
    List.mem_map.mpr ⟨f, hmem, hf⟩
  have hfold : VerdictSemigroup.fold (u.functions.map functionVerdict) = .provisionalUnsafe :=
    fold_eq_unsafe_of_mem hmemv
  simp [unitVerdict, hfold, join_eq_unsafe_left]

/-! ## Concrete control matrix -/

private def sampleTargets : List Name := ["balanced"]

private def sampleCert : Certificate :=
  { evidenceTargets := sampleTargets
    rows := analyzedRows sampleTargets
    inventoryDigest := analyzedRows sampleTargets
    inputIdentity := "sha256:sample-input"
    compileTaskIdentity := "sha256:sample-task"
    trustContextIdentity := "sha256:sample-trust" }

private def sampleExpected : ExpectedContext :=
  { targets := sampleTargets
    inventoryDigest := analyzedRows sampleTargets
    inputIdentity := "sha256:sample-input"
    compileTaskIdentity := "sha256:sample-task"
    trustContextIdentity := "sha256:sample-trust" }

private def balancedFn : FunctionEvidence :=
  { projection := .projected
    contracts := [.boundActive, .boundActive]
    obligations := [.discharged] }

private def pendingFn : FunctionEvidence :=
  { projection := .projected
    contracts := [.boundActive, .reviewPending .awaitingHumanReview]
    obligations := [.discharged] }

private def missingContractFn : FunctionEvidence :=
  { projection := .projected
    contracts := [.boundActive, .missingContract]
    obligations := [.discharged] }

private def leakFn : FunctionEvidence :=
  { projection := .projected
    contracts := [.boundActive]
    obligations := [.refutedLeak] }

private def doubleReleaseFn : FunctionEvidence :=
  { projection := .projected
    contracts := [.boundActive, .boundActive]
    obligations := [.refutedDoubleRelease] }

private def useAfterReleaseFn : FunctionEvidence :=
  { projection := .projected
    contracts := [.boundActive, .boundActive]
    obligations := [.refutedUseAfterRelease] }

/-- Concrete control matrix exercising `Safe`, `Pending`, `Unknown`, `Unsafe`,
and unverified-certificate refusal. -/
theorem control_gateway_conservative_matrix :
    unitVerdict ⟨[balancedFn], .certified sampleCert sampleExpected⟩ = .safe ∧
    unitVerdict ⟨[balancedFn], .unverifiedScope⟩ = .unknown ∧
    unitVerdict ⟨[pendingFn], .certified sampleCert sampleExpected⟩ = .pending ∧
    unitVerdict ⟨[missingContractFn], .certified sampleCert sampleExpected⟩ = .unknown ∧
    unitVerdict ⟨[pendingFn, missingContractFn], .certified sampleCert sampleExpected⟩ = .unknown ∧
    unitVerdict ⟨[leakFn], .certified sampleCert sampleExpected⟩ = .provisionalUnsafe ∧
    unitVerdict ⟨[doubleReleaseFn], .certified sampleCert sampleExpected⟩ = .provisionalUnsafe ∧
    unitVerdict ⟨[useAfterReleaseFn], .certified sampleCert sampleExpected⟩ = .provisionalUnsafe ∧
    unitVerdict ⟨[pendingFn, missingContractFn, leakFn], .unverifiedScope⟩ = .provisionalUnsafe := by
  decide

end QCore.GatewayConservativeSoundness
