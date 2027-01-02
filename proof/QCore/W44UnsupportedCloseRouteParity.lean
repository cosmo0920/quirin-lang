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

import QCore.SymbolicClassAdmission

/-!
# Route-parity equivalence for unsupported-close composition (card `W44-TEST-CRITICAL-PATH-ROUTE-PARITY`)

Formalizes route-parity soundness between:
1. the **legacy (retained in-process)** unsupported-close evaluator
   (`quirin_source_analysis::chunkio::unsupported_close::check_unsupported_close_source`
    -> `qcore_verification::unsupported_close_composition::check_unsupported_close_source`), and
2. the **compositional (moved process-transported)** unsupported-close evaluator
   (`qcore_verification::composition_source::UnsupportedCloseCompositionSourceTask::evaluate`
    -> `qcore_verification::unsupported_close_composition::check_unsupported_close_bodies`).

Both evaluators re-establish the prerequisite `FilesystemChunkCloseEvidence` and
dispatch to the single relocated decision procedure `check` in
`crates/qcore-verification/src/unsupported_close_composition.rs`. Consequently:
* Under aligned prerequisite re-establishment and core inputs, both routes
  produce **identical** certificates or **identical** refusals (`route_parity_equivalence`).
* Every admitted certificate on either route fails closed to `Verdict.unknown`
  with `backendCustodyUnresolved = true` and `nestedDischargePermitted = false`;
  neither route can ever certify `Verdict.safe` or discharge nested backend
  custody.
* Every refusal condition — memory recheck failure, probe revision/function
  mismatch, overlapping discriminants, symbolic path refusal, delete-argument
  dependence, or falsified contract facts — refuses both routes identically.
* Caching an immutable default backend fixture (`cached_default_backend()` in
  `compiler/tests/unsupported_close_route_parity.rs`) is observationally
  equivalent to rebuilding that immutable backend per row.

Corresponds to:
* `crates/qcore-verification/src/unsupported_close_composition.rs`
* `crates/qcore-verification/src/composition_source.rs` (`UnsupportedCloseCompositionSourceTask`)
* `compiler/tests/unsupported_close_route_parity.rs`
* `crates/qcore-verification/tests/w44_unsupported_close_route_parity.rs`
-/

namespace QCore.W44UnsupportedCloseRouteParity

open QCore.SymbolicClassAdmission

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Four-value verdict lattice `Safe < Pending < Unknown < Unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_unknown_never_safe (a : Verdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinVerdict_safe_unknown :
    joinVerdict .safe .unknown = .unknown := rfl

/-! ## 2. Contract facts and published certificate model -/

/-- Key contract-observation facts checked by `check_contract_facts` in
    `unsupported_close_composition.rs`. -/
structure UnsupportedCloseFacts where
  contractValid : Bool
  backendCalls : Nat
  callCount : Nat
  backendCustodyUnresolved : Bool
  nestedDischargePermitted : Bool
  deletionEstablished : Bool
  constructorReachabilityEstablished : Bool
  deriving DecidableEq, Repr

/-- Whether the pinned `unsupported_chunk_close` contract facts all hold. -/
def factsSatisfied (f : UnsupportedCloseFacts) : Bool :=
  f.contractValid &&
  decide (f.backendCalls = 0) &&
  decide (f.callCount = 6) &&
  f.backendCustodyUnresolved &&
  !f.nestedDischargePermitted &&
  !f.deletionEstablished &&
  !f.constructorReachabilityEstablished

/-- Wire-visible certificate published by `UnsupportedCloseEvidence`. -/
structure UnsupportedCloseCertificate where
  excluded : Excluded
  sourcePath : Nat
  status : Verdict
  backendCustodyUnresolved : Bool
  nestedDischargePermitted : Bool
  deriving DecidableEq, Repr

/-- Model of `UnsupportedCloseEvidence::require_nested_discharge`: always
    refuses with `false` (an `Unknown:` refusal in Rust), regardless of input. -/
def requireNestedDischarge (_cert : UnsupportedCloseCertificate) : Bool := false

theorem requireNestedDischarge_always_false (cert : UnsupportedCloseCertificate) :
    requireNestedDischarge cert = false := rfl

/-! ## 3. Shared relocated core evaluator and both route entry points -/

/-- Inputs to the relocated decision procedure `check` in
    `unsupported_close_composition.rs`. -/
structure CoreInput where
  memoryRecheckOk : Bool
  probeRevision : String
  probeFunction : String
  contracts : Contracts
  excluded : Excluded
  pathDeleteFalse : Option Nat
  pathDeleteTrue : Option Nat
  facts : UnsupportedCloseFacts
  deriving DecidableEq, Repr

/-- Shared relocated decision procedure (`unsupported_close_composition::check`). -/
def checkUnsupportedCloseCore (inp : CoreInput) : Option UnsupportedCloseCertificate :=
  if !inp.memoryRecheckOk then
    none
  else if inp.probeRevision ≠ inp.contracts.revision ∨
          inp.probeFunction ≠ inp.contracts.probeFunction then
    none
  else if inp.excluded.memory = inp.excluded.filesystem then
    none
  else
    match inp.pathDeleteFalse, inp.pathDeleteTrue with
    | some pFalse, some pTrue =>
      if pFalse ≠ pTrue then
        none
      else if !factsSatisfied inp.facts then
        none
      else
        some {
          excluded := inp.excluded
          sourcePath := pFalse
          status := .unknown
          backendCustodyUnresolved := true
          nestedDischargePermitted := false
        }
    | _, _ => none

/-- Inputs to the legacy (retained in-process) evaluator:
    `filesystem.recheck()?` followed by `checkUnsupportedCloseCore`. -/
structure LegacyRouteInput where
  filesystemRecheckOk : Bool
  core : CoreInput
  deriving DecidableEq, Repr

/-- Legacy (retained in-process) evaluator (`check_unsupported_close_source`). -/
def evalLegacyRoute (inp : LegacyRouteInput) : Option UnsupportedCloseCertificate :=
  if inp.filesystemRecheckOk then
    checkUnsupportedCloseCore inp.core
  else
    none

/-- Inputs to the compositional (moved process-transported) evaluator:
    `revalidate_prerequisites()?` followed by `checkUnsupportedCloseCore`. -/
structure CompositionalRouteInput where
  prerequisiteRevalidated : Bool
  core : CoreInput
  deriving DecidableEq, Repr

/-- Compositional (moved process-transported) evaluator
    (`UnsupportedCloseCompositionSourceTask::evaluate`). -/
def evalCompositionalRoute (inp : CompositionalRouteInput) : Option UnsupportedCloseCertificate :=
  if inp.prerequisiteRevalidated then
    checkUnsupportedCloseCore inp.core
  else
    none

/-! ## 4. Route-parity equivalence theorems -/

/-- **Core route-parity equivalence**: whenever both routes agree on
    prerequisite re-establishment and evaluate the same core inputs, the legacy
    and compositional evaluators return identical outcomes (`some cert` or
    `none`). -/
theorem route_parity_equivalence (leg : LegacyRouteInput) (comp : CompositionalRouteInput)
    (hPrereq : leg.filesystemRecheckOk = comp.prerequisiteRevalidated)
    (hCore : leg.core = comp.core) :
    evalLegacyRoute leg = evalCompositionalRoute comp := by
  unfold evalLegacyRoute evalCompositionalRoute
  rw [hPrereq, hCore]

/-- Refusal parity: under aligned prerequisites and core inputs, one route
    refuses if and only if the other refuses. -/
theorem route_parity_refusal_agreement (leg : LegacyRouteInput) (comp : CompositionalRouteInput)
    (hPrereq : leg.filesystemRecheckOk = comp.prerequisiteRevalidated)
    (hCore : leg.core = comp.core) :
    evalLegacyRoute leg = none ↔ evalCompositionalRoute comp = none := by
  rw [route_parity_equivalence leg comp hPrereq hCore]

/-- Admission parity: under aligned prerequisites and core inputs, one route
    publishes `cert` if and only if the other publishes the exact same `cert`. -/
theorem route_parity_admission_agreement (leg : LegacyRouteInput) (comp : CompositionalRouteInput)
    (cert : UnsupportedCloseCertificate)
    (hPrereq : leg.filesystemRecheckOk = comp.prerequisiteRevalidated)
    (hCore : leg.core = comp.core) :
    evalLegacyRoute leg = some cert ↔ evalCompositionalRoute comp = some cert := by
  rw [route_parity_equivalence leg comp hPrereq hCore]

/-! ## 5. Fail-closed `Unknown` and non-discharge invariants -/

/-- Every certificate emitted by `checkUnsupportedCloseCore` carries
    `Verdict.unknown`, `backendCustodyUnresolved = true`,
    `nestedDischargePermitted = false`, distinct excluded constants, and
    delete-independent path selection. -/
theorem core_admitted_fails_closed_unknown (inp : CoreInput)
    (cert : UnsupportedCloseCertificate)
    (h : checkUnsupportedCloseCore inp = some cert) :
    cert.status = .unknown ∧
    cert.backendCustodyUnresolved = true ∧
    cert.nestedDischargePermitted = false ∧
    cert.excluded.memory ≠ cert.excluded.filesystem ∧
    inp.pathDeleteFalse = some cert.sourcePath ∧
    inp.pathDeleteTrue = some cert.sourcePath := by
  unfold checkUnsupportedCloseCore at h
  by_cases hMem : inp.memoryRecheckOk = false
  · simp [hMem] at h
  · have hMemT : inp.memoryRecheckOk = true := by
      cases hm : inp.memoryRecheckOk <;> simp_all
    simp only [hMemT, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at h
    by_cases hProbe : inp.probeRevision ≠ inp.contracts.revision ∨
                      inp.probeFunction ≠ inp.contracts.probeFunction
    · simp [hProbe] at h
    · simp only [hProbe, ↓reduceIte] at h
      by_cases hOverlap : inp.excluded.memory = inp.excluded.filesystem
      · simp [hOverlap] at h
      · simp only [hOverlap, ↓reduceIte] at h
        cases hF : inp.pathDeleteFalse with
        | none => simp [hF] at h
        | some pF =>
          cases hT : inp.pathDeleteTrue with
          | none => simp [hF, hT] at h
          | some pT =>
            simp only [hF, hT] at h
            by_cases hDep : pF ≠ pT
            · simp [hDep] at h
            · have hEq : pF = pT := Classical.not_not.mp hDep
              simp only [hDep, ↓reduceIte] at h
              by_cases hFacts : factsSatisfied inp.facts = false
              · simp [hFacts] at h
              · have hFactsT : factsSatisfied inp.facts = true := by
                  cases hf : factsSatisfied inp.facts <;> simp_all
                simp only [hFactsT, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
                  Option.some.injEq] at h
                subst h
                exact ⟨rfl, rfl, rfl, hOverlap, rfl, congrArg some hEq.symm⟩

/-- Legacy route fail-closed invariant: every admitted certificate publishes
    `Verdict.unknown` with `backendCustodyUnresolved = true` and
    `nestedDischargePermitted = false`. -/
theorem legacy_route_fails_closed_unknown (leg : LegacyRouteInput)
    (cert : UnsupportedCloseCertificate)
    (h : evalLegacyRoute leg = some cert) :
    cert.status = .unknown ∧
    cert.backendCustodyUnresolved = true ∧
    cert.nestedDischargePermitted = false ∧
    cert.excluded.memory ≠ cert.excluded.filesystem := by
  unfold evalLegacyRoute at h
  cases hp : leg.filesystemRecheckOk with
  | false => simp [hp] at h
  | true =>
    simp [hp] at h
    have ⟨hS, hU, hN, hD, _, _⟩ := core_admitted_fails_closed_unknown leg.core cert h
    exact ⟨hS, hU, hN, hD⟩

/-- Compositional route fail-closed invariant: every admitted certificate
    publishes `Verdict.unknown` with `backendCustodyUnresolved = true` and
    `nestedDischargePermitted = false`. -/
theorem compositional_route_fails_closed_unknown (comp : CompositionalRouteInput)
    (cert : UnsupportedCloseCertificate)
    (h : evalCompositionalRoute comp = some cert) :
    cert.status = .unknown ∧
    cert.backendCustodyUnresolved = true ∧
    cert.nestedDischargePermitted = false ∧
    cert.excluded.memory ≠ cert.excluded.filesystem := by
  unfold evalCompositionalRoute at h
  cases hp : comp.prerequisiteRevalidated with
  | false => simp [hp] at h
  | true =>
    simp [hp] at h
    have ⟨hS, hU, hN, hD, _, _⟩ := core_admitted_fails_closed_unknown comp.core cert h
    exact ⟨hS, hU, hN, hD⟩

/-- Neither route can ever certify `Verdict.safe`, nor can composing its verdict
    with any enclosing status via `joinVerdict` yield `Verdict.safe`. -/
theorem neither_route_certifies_safe (leg : LegacyRouteInput) (comp : CompositionalRouteInput)
    (localStatus : Verdict) :
    (∀ cert, evalLegacyRoute leg = some cert →
      cert.status ≠ .safe ∧ joinVerdict localStatus cert.status ≠ .safe) ∧
    (∀ cert, evalCompositionalRoute comp = some cert →
      cert.status ≠ .safe ∧ joinVerdict localStatus cert.status ≠ .safe) := by
  constructor
  · intro cert h
    have hU := (legacy_route_fails_closed_unknown leg cert h).1
    rw [hU]
    exact ⟨by decide, joinVerdict_unknown_never_safe localStatus⟩
  · intro cert h
    have hU := (compositional_route_fails_closed_unknown comp cert h).1
    rw [hU]
    exact ⟨by decide, joinVerdict_unknown_never_safe localStatus⟩

/-- Neither route ever discharges nested backend custody. -/
theorem neither_route_discharges_nested_custody (leg : LegacyRouteInput)
    (comp : CompositionalRouteInput) :
    (∀ cert, evalLegacyRoute leg = some cert →
      cert.nestedDischargePermitted = false ∧
      cert.backendCustodyUnresolved = true ∧
      requireNestedDischarge cert = false) ∧
    (∀ cert, evalCompositionalRoute comp = some cert →
      cert.nestedDischargePermitted = false ∧
      cert.backendCustodyUnresolved = true ∧
      requireNestedDischarge cert = false) := by
  constructor
  · intro cert h
    have ⟨_, hU, hN, _⟩ := legacy_route_fails_closed_unknown leg cert h
    exact ⟨hN, hU, rfl⟩
  · intro cert h
    have ⟨_, hU, hN, _⟩ := compositional_route_fails_closed_unknown comp cert h
    exact ⟨hN, hU, rfl⟩

/-! ## 6. Negative-control refusal parity theorems -/

theorem prerequisite_failure_refuses_both_routes (leg : LegacyRouteInput)
    (comp : CompositionalRouteInput)
    (hLeg : leg.filesystemRecheckOk = false)
    (hComp : comp.prerequisiteRevalidated = false) :
    evalLegacyRoute leg = none ∧ evalCompositionalRoute comp = none := by
  simp [evalLegacyRoute, evalCompositionalRoute, hLeg, hComp]

theorem memory_recheck_failure_refuses_core (inp : CoreInput)
    (h : inp.memoryRecheckOk = false) :
    checkUnsupportedCloseCore inp = none := by
  simp [checkUnsupportedCloseCore, h]

theorem probe_identity_mismatch_refuses_core (inp : CoreInput)
    (h : inp.probeRevision ≠ inp.contracts.revision ∨
         inp.probeFunction ≠ inp.contracts.probeFunction) :
    checkUnsupportedCloseCore inp = none := by
  unfold checkUnsupportedCloseCore
  cases hm : inp.memoryRecheckOk with
  | false => simp
  | true => simp [h]

theorem overlapping_discriminants_refuse_core (inp : CoreInput)
    (h : inp.excluded.memory = inp.excluded.filesystem) :
    checkUnsupportedCloseCore inp = none := by
  unfold checkUnsupportedCloseCore
  cases hm : inp.memoryRecheckOk with
  | false => simp
  | true =>
    by_cases hp : inp.probeRevision ≠ inp.contracts.revision ∨
                  inp.probeFunction ≠ inp.contracts.probeFunction
    · simp [hp]
    · simp [hp, h]

theorem delete_argument_dependence_refuses_core (inp : CoreInput) (pF pT : Nat)
    (hF : inp.pathDeleteFalse = some pF) (hT : inp.pathDeleteTrue = some pT)
    (hNe : pF ≠ pT) :
    checkUnsupportedCloseCore inp = none := by
  unfold checkUnsupportedCloseCore
  cases hm : inp.memoryRecheckOk with
  | false => simp
  | true =>
    by_cases hp : inp.probeRevision ≠ inp.contracts.revision ∨
                  inp.probeFunction ≠ inp.contracts.probeFunction
    · simp [hp]
    · by_cases ho : inp.excluded.memory = inp.excluded.filesystem
      · simp [hp, ho]
      · simp [hp, ho, hF, hT, hNe]

theorem symbolic_path_refusal_refuses_core (inp : CoreInput)
    (h : inp.pathDeleteFalse = none ∨ inp.pathDeleteTrue = none) :
    checkUnsupportedCloseCore inp = none := by
  unfold checkUnsupportedCloseCore
  cases hm : inp.memoryRecheckOk with
  | false => simp
  | true =>
    by_cases hp : inp.probeRevision ≠ inp.contracts.revision ∨
                  inp.probeFunction ≠ inp.contracts.probeFunction
    · simp [hp]
    · by_cases ho : inp.excluded.memory = inp.excluded.filesystem
      · simp [hp, ho]
      · rcases h with hF | hT
        · simp [hp, ho, hF]
        · cases inp.pathDeleteFalse <;> simp [hp, ho, hT]

theorem falsified_custody_facts_refuse_core (inp : CoreInput)
    (h : factsSatisfied inp.facts = false) :
    checkUnsupportedCloseCore inp = none := by
  unfold checkUnsupportedCloseCore
  cases hm : inp.memoryRecheckOk with
  | false => simp
  | true =>
    by_cases hp : inp.probeRevision ≠ inp.contracts.revision ∨
                  inp.probeFunction ≠ inp.contracts.probeFunction
    · simp [hp]
    · by_cases ho : inp.excluded.memory = inp.excluded.filesystem
      · simp [hp, ho]
      · cases inp.pathDeleteFalse with
        | none => simp [hp, ho]
        | some pF =>
          cases inp.pathDeleteTrue with
          | none => simp [hp, ho]
          | some pT =>
            by_cases hd : pF ≠ pT
            · simp [hp, ho, hd]
            · simp [hp, ho, hd, h]

theorem permitted_nested_discharge_fact_fails_facts (f : UnsupportedCloseFacts)
    (h : f.nestedDischargePermitted = true) :
    factsSatisfied f = false := by
  simp [factsSatisfied, h]

theorem resolved_custody_fact_fails_facts (f : UnsupportedCloseFacts)
    (h : f.backendCustodyUnresolved = false) :
    factsSatisfied f = false := by
  simp [factsSatisfied, h]

/-! ## 7. Cached immutable backend fixture equivalence -/

/-- Pure cached lookup over an immutable default backend source (models
    `cached_default_backend()` in `compiler/tests/unsupported_close_route_parity.rs`). -/
def cachedBackend {β : Type} (build : String → β) (defaultSource : String)
    (fileSource : String) : β :=
  if fileSource = defaultSource then
    build defaultSource
  else
    build fileSource

/-- Caching the build of an immutable backend source returns the exact same
    backend evidence as rebuilding it directly for every `fileSource`. -/
theorem cachedBackend_eq_build {β : Type} (build : String → β) (defaultSource fileSource : String) :
    cachedBackend build defaultSource fileSource = build fileSource := by
  unfold cachedBackend
  split
  · next h => rw [h]
  · rfl

/-- Therefore, any legacy or compositional evaluation parameterized by backend
    evidence produces the exact same certificate under the cached immutable
    backend fixture as under a per-row rebuild. -/
theorem cached_immutable_backend_preserves_route_parity {β : Type}
    (build : String → β)
    (toLegacy : β → LegacyRouteInput)
    (toComp : β → CompositionalRouteInput)
    (defaultSource fileSource : String)
    (hPrereq : (toLegacy (build fileSource)).filesystemRecheckOk =
               (toComp (build fileSource)).prerequisiteRevalidated)
    (hCore : (toLegacy (build fileSource)).core = (toComp (build fileSource)).core) :
    evalLegacyRoute (toLegacy (cachedBackend build defaultSource fileSource)) =
    evalCompositionalRoute (toComp (build fileSource)) := by
  rw [cachedBackend_eq_build]
  exact route_parity_equivalence _ _ hPrereq hCore

/-! ## 8. Bridge to `QCore.SymbolicClassAdmission` and concrete witness -/

/-- Bridge to `QCore.SymbolicClassAdmission`: an admitted wire proposal over a
    compositional evaluation matches the route's `Unknown` conclusion and
    never permits nested discharge. -/
theorem admitted_proposal_bridges_to_route_parity
    (c : Context) (p : Proposal)
    (leg : LegacyRouteInput) (comp : CompositionalRouteInput)
    (cert : UnsupportedCloseCertificate)
    (hAdmit : admits c p = true)
    (hPrereq : leg.filesystemRecheckOk = comp.prerequisiteRevalidated)
    (hCore : leg.core = comp.core)
    (hEval : evalCompositionalRoute comp = some cert) :
    evalLegacyRoute leg = some cert ∧
    cert.status = .unknown ∧
    conclusionOf p.reading = Conclusion.unknown ∧
    SymbolicClassAdmission.nestedDischargePermitted p.reading = false ∧
    cert.nestedDischargePermitted = false := by
  have hLeg : evalLegacyRoute leg = some cert := by
    rw [route_parity_equivalence leg comp hPrereq hCore]
    exact hEval
  have ⟨hS, _, hN, _⟩ := compositional_route_fails_closed_unknown comp cert hEval
  exact ⟨hLeg, hS, an_admission_publishes_unknown c p hAdmit,
    an_admission_never_permits_the_nested_discharge c p hAdmit, hN⟩

/-- Concrete non-vacuity conformance witness: both routes admit the honest
    `(1, 0)` reading with identical `Unknown` certificates and refuse
    overlapping `(1, 1)`, delete-dependent, and forged-custody mutations. -/
theorem concrete_w44_unsupported_close_route_parity_witness :
    let honestFacts : UnsupportedCloseFacts :=
      { contractValid := true,
        backendCalls := 0,
        callCount := 6,
        backendCustodyUnresolved := true,
        nestedDischargePermitted := false,
        deletionEstablished := false,
        constructorReachabilityEstablished := false }
    let pinned : Contracts :=
      { composition := "unsupported_chunk_close",
        probeFunction := "qcore_cio_filesystem_store_value",
        revision := "046accf6" }
    let honestCore : CoreInput :=
      { memoryRecheckOk := true,
        probeRevision := "046accf6",
        probeFunction := "qcore_cio_filesystem_store_value",
        contracts := pinned,
        excluded := { memory := 1, filesystem := 0 },
        pathDeleteFalse := some 3,
        pathDeleteTrue := some 3,
        facts := honestFacts }
    let expectedCert : UnsupportedCloseCertificate :=
      { excluded := { memory := 1, filesystem := 0 },
        sourcePath := 3,
        status := .unknown,
        backendCustodyUnresolved := true,
        nestedDischargePermitted := false }
    evalLegacyRoute { filesystemRecheckOk := true, core := honestCore } = some expectedCert ∧
    evalCompositionalRoute { prerequisiteRevalidated := true, core := honestCore } = some expectedCert ∧
    evalLegacyRoute
      { filesystemRecheckOk := true,
        core := { honestCore with excluded := { memory := 1, filesystem := 1 } } } = none ∧
    evalCompositionalRoute
      { prerequisiteRevalidated := true,
        core := { honestCore with pathDeleteTrue := some 4 } } = none ∧
    evalCompositionalRoute
      { prerequisiteRevalidated := true,
        core := { honestCore with facts := { honestFacts with nestedDischargePermitted := true } } } = none := by
  decide

end QCore.W44UnsupportedCloseRouteParity
