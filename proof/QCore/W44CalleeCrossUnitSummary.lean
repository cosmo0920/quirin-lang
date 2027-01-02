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

import QCore.CrossUnitSummary

/-!
# Cross-unit callee summary import requires unique verified link standing and an admissible pinned home summary (card `W44-CALLEE-CROSS-UNIT-SUMMARY`)

Formalizes the fail-closed conformance boundary for
`W44-CALLEE-CROSS-UNIT-SUMMARY`: importing a W4 custody summary across
translation units is admissible **only** when:
1. the callee has no explicit `.qv` declaration in force (declarations always
   win) and no definition in the calling unit;
2. the link-resolution standing verifies uniquely (`QCore.CrossUnitSummary.standing f = none`),
   the home definition is unique in the census, and the caller's link-premise
   digest matches the home's; and
3. the pinned home unit defines the callee with external linkage (neither
   `static` nor `inline`), its own row is `Safe` with a validated W4 summary,
   it depends on no further cross-unit imports (non-transitive), and its
   replayed source and environment digests match the pinned identities.

Whenever **any** of these requirements fails — missing home summary, non-`Safe`
or unvalidated home body, `static`/`inline` linkage, transitive import
dependency, source/environment/link-digest mismatch, ambiguous home definition,
or any unverified/refused rule-40 link standing condition — the cross-unit
import is refused, an undeclared call remains `AnalysisStatus.unknown`, and no
enclosing caller function can certify `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-audit/src/cross_unit_links.rs`
  (`LinkMap::select`, `DerivedResolution::verify`, `DerivedResolution::derive`,
   `LinkStanding::admit`, `decide`, `Facts`, `Refusal`)
* `crates/qcore-c-gateway/src/legacy_cross_unit.rs`
  (`export_homes`, `for_caller`, `for_linked_caller`, `retain_held`,
   `check_imports`, `replayed`, `linkage_sensitive_declaration`)
* `crates/qcore-c-gateway/src/legacy_summary.rs`
  (`derive_custody_summaries`, `component_lower_environment`)
* `crates/qcore-c-gateway/tests/w44_callee_cross_unit_summary.rs`
-/

namespace QCore.W44CalleeCrossUnitSummary

open QCore.CrossUnitSummary

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Pinned home summary admissibility -/

/-- Linkage classification of a candidate home definition
    (`callee_scope::has_internal_linkage` and
     `legacy_cross_unit::linkage_sensitive_declaration`). -/
inductive HomeLinkage where
  /-- Ordinary external-linkage definition eligible for cross-unit export. -/
  | external
  /-- File-scope `static` internal-linkage definition (never exported). -/
  | internalStatic
  /-- C99/C11 `inline` / `__inline` / `__inline__` definition (never exported). -/
  | externalInline
  deriving DecidableEq, Repr

/-- A pinned candidate home summary exported from another translation unit. -/
structure HomeCandidate (σ : Type) where
  home : Home σ
  linkage : HomeLinkage
  homeStatus : AnalysisStatus
  hasValidatedSummary : Bool
  dependsOnImports : Bool
  replayedSource : String
  replayedEnvironment : String
  linkResolutionDigest : String

/-- Whether a pinned home candidate satisfies every gateway export and replay
    check (`export_homes` and `check_imports` in `legacy_cross_unit.rs`). -/
def homeAdmissible {σ : Type} (c : HomeCandidate σ) : Bool :=
  decide (c.linkage = .external) &&
  decide (c.homeStatus = .safe) &&
  c.hasValidatedSummary &&
  !c.dependsOnImports &&
  decide (c.home.sourceDigest = c.replayedSource) &&
  decide (c.home.environmentDigest = c.replayedEnvironment)

theorem homeAdmissible_iff {σ : Type} (c : HomeCandidate σ) :
    homeAdmissible c = true ↔
      c.linkage = .external ∧
      c.homeStatus = .safe ∧
      c.hasValidatedSummary = true ∧
      c.dependsOnImports = false ∧
      c.home.sourceDigest = c.replayedSource ∧
      c.home.environmentDigest = c.replayedEnvironment := by
  unfold homeAdmissible
  simp only [Bool.and_eq_true, decide_eq_true_eq, Bool.not_eq_true']
  constructor
  · rintro ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩
    exact ⟨h1, h2, h3, h4, h5, h6⟩
  · rintro ⟨h1, h2, h3, h4, h5, h6⟩
    exact ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩

theorem internalStatic_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.linkage = .internalStatic) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem externalInline_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.linkage = .externalInline) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem unknown_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.homeStatus = .unknown) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem unsafe_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.homeStatus = .unsafe_) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem unvalidated_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.hasValidatedSummary = false) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem transitive_import_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.dependsOnImports = true) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem source_mismatch_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.home.sourceDigest ≠ c.replayedSource) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

theorem environment_mismatch_home_inadmissible {σ : Type} (c : HomeCandidate σ)
    (h : c.home.environmentDigest ≠ c.replayedEnvironment) : homeAdmissible c = false := by
  simp [homeAdmissible, h]

/-! ## 3. Cross-unit callee resolution and fail-closed standing gate -/

/-- Everything the caller-side cross-unit import gate checks for one callee. -/
structure CrossUnitResolution (σ : Type) where
  /-- Explicit `.qv` contract declared in force for the callee, if any. -/
  declared : Option σ
  /-- Whether the caller unit itself defines the callee (local definition
      conflicts with cross-unit import). -/
  definedInCaller : Bool
  /-- Whether the definition census establishes a unique external home. -/
  uniqueDefinition : Bool
  /-- Rule-40 derived link-standing facts for `(caller, home)`. -/
  linkFacts : DerivedFacts
  /-- Caller's expected link-resolution digest. -/
  callerLinkDigest : String
  /-- Pinned home summary candidate, if present. -/
  candidate : Option (HomeCandidate σ)

/-- Whether the cross-unit summary import is admitted for this callee.
    Requires: undeclared, not defined in caller, unique external home,
    all 15 rule-40 link-standing conditions satisfied (`standing = none`),
    present admissible pinned home, and matching link-resolution digest. -/
def importAdmitted {σ : Type} (r : CrossUnitResolution σ) : Bool :=
  match r.declared, r.candidate with
  | some _, _ => false
  | none, none => false
  | none, some c =>
    !r.definedInCaller &&
    r.uniqueDefinition &&
    decide (standing r.linkFacts = none) &&
    decide (r.callerLinkDigest = c.linkResolutionDigest) &&
    homeAdmissible c

/-- Effective contract in force for a cross-unit callee:
    explicit `.qv` declarations always take precedence over cross-unit imports;
    otherwise an admitted cross-unit summary supplies the contract;
    otherwise no contract is in force (`none`). -/
def effectiveContract {σ : Type} (r : CrossUnitResolution σ) : Option σ :=
  match r.declared with
  | some contract => some contract
  | none =>
    if importAdmitted r then
      r.candidate.map (·.home.summary)
    else
      none

/-- Verdict contribution of calling a cross-unit callee in an otherwise clean
    site: `.safe` iff an explicit `.qv` declaration or an admitted cross-unit
    summary governs the call, and `.unknown` (fail-closed) otherwise. -/
def callStatus {σ : Type} (r : CrossUnitResolution σ) : AnalysisStatus :=
  match effectiveContract r with
  | some _ => .safe
  | none => .unknown

/-- Verdict of an enclosing caller function with local body status
    `bodyStatus` calling a cross-unit callee `r`. -/
def callerVerdict {σ : Type} (bodyStatus : AnalysisStatus)
    (r : CrossUnitResolution σ) : AnalysisStatus :=
  joinStatus bodyStatus (callStatus r)

/-! ## 4. Core soundness and fail-closed theorems -/

/-- Explicit `.qv` declarations always win over cross-unit imports. -/
theorem declaration_precedence {σ : Type} (r : CrossUnitResolution σ)
    (contract : σ) (h : r.declared = some contract) :
    effectiveContract r = some contract ∧ importAdmitted r = false := by
  simp [effectiveContract, importAdmitted, h]

/-- Characterization of `importAdmitted = true`: unique verified link standing,
    undeclared, not locally defined, matching link digest, and an admissible
    pinned home summary. -/
theorem importAdmitted_iff {σ : Type} (r : CrossUnitResolution σ) :
    importAdmitted r = true ↔
      r.declared = none ∧
      r.definedInCaller = false ∧
      r.uniqueDefinition = true ∧
      standing r.linkFacts = none ∧
      ∃ c : HomeCandidate σ,
        r.candidate = some c ∧
        r.callerLinkDigest = c.linkResolutionDigest ∧
        homeAdmissible c = true := by
  cases hd : r.declared with
  | some contract =>
    simp [importAdmitted, hd]
  | none =>
    cases hc : r.candidate with
    | none =>
      simp [importAdmitted, hd, hc]
    | some c =>
      simp only [importAdmitted, hd, hc, Bool.and_eq_true, Bool.not_eq_true',
        decide_eq_true_eq, true_and, Option.some.injEq, exists_eq_left']
      constructor
      · rintro ⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩
        exact ⟨h1, h2, h3, h4, h5⟩
      · rintro ⟨h1, h2, h3, h4, h5⟩
        exact ⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩

/-- Whenever an undeclared cross-unit callee fails `importAdmitted`, it has no
    effective contract, contributes `.unknown`, and no enclosing caller can
    certify `.safe`. -/
theorem unadmitted_undeclared_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (bodyStatus : AnalysisStatus)
    (hUndecl : r.declared = none) (hRefused : importAdmitted r = false) :
    effectiveContract r = none ∧
    callStatus r = .unknown ∧
    callerVerdict bodyStatus r ≠ .safe := by
  have hEff : effectiveContract r = none := by
    simp [effectiveContract, hUndecl, hRefused]
  have hCall : callStatus r = .unknown := by
    simp [callStatus, hEff]
  refine ⟨hEff, hCall, ?_⟩
  simp only [callerVerdict, hCall]
  exact joinStatus_unknown_never_safe bodyStatus

/-- Missing home summary (`candidate = none`) fails closed to `.unknown`. -/
theorem missing_home_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (bodyStatus : AnalysisStatus)
    (hUndecl : r.declared = none) (hNone : r.candidate = none) :
    callStatus r = .unknown ∧ callerVerdict bodyStatus r ≠ .safe := by
  have hRef : importAdmitted r = false := by
    simp [importAdmitted, hUndecl, hNone]
  have ⟨_, hCall, hCaller⟩ := unadmitted_undeclared_fails_closed r bodyStatus hUndecl hRef
  exact ⟨hCall, hCaller⟩

/-- Ambiguous cross-unit home (`uniqueDefinition = false`) fails closed. -/
theorem ambiguous_home_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (bodyStatus : AnalysisStatus)
    (hUndecl : r.declared = none) (hAmb : r.uniqueDefinition = false) :
    callStatus r = .unknown ∧ callerVerdict bodyStatus r ≠ .safe := by
  have hRef : importAdmitted r = false := by
    cases hc : r.candidate <;> simp [importAdmitted, hUndecl, hc, hAmb]
  have ⟨_, hCall, hCaller⟩ := unadmitted_undeclared_fails_closed r bodyStatus hUndecl hRef
  exact ⟨hCall, hCaller⟩

/-- Any unverified or refused rule-40 link standing (`standing r.linkFacts ≠ none`)
    fails closed to `.unknown`. -/
theorem unverified_link_standing_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (bodyStatus : AnalysisStatus)
    (hUndecl : r.declared = none) (hRefusal : standing r.linkFacts ≠ none) :
    callStatus r = .unknown ∧ callerVerdict bodyStatus r ≠ .safe := by
  have hRef : importAdmitted r = false := by
    cases hc : r.candidate <;> simp [importAdmitted, hUndecl, hc, hRefusal]
  have ⟨_, hCall, hCaller⟩ := unadmitted_undeclared_fails_closed r bodyStatus hUndecl hRef
  exact ⟨hCall, hCaller⟩

/-- Any single failing rule-40 condition refuses the cross-unit import and keeps
    an undeclared caller from certifying `.safe`. -/
theorem failed_link_condition_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (bodyStatus : AnalysisStatus) (cond : Bool × Refusal)
    (hUndecl : r.declared = none)
    (hListed : cond ∈ r.linkFacts.conditions) (hFailed : cond.1 = false) :
    callStatus r = .unknown ∧ callerVerdict bodyStatus r ≠ .safe :=
  unverified_link_standing_fails_closed r bodyStatus hUndecl
    (failed_condition_refuses r.linkFacts cond hListed hFailed)

/-- Link-resolution digest mismatch between caller environment and home
    evidence fails closed. -/
theorem link_digest_mismatch_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (c : HomeCandidate σ) (bodyStatus : AnalysisStatus)
    (hUndecl : r.declared = none) (hCand : r.candidate = some c)
    (hMismatch : r.callerLinkDigest ≠ c.linkResolutionDigest) :
    callStatus r = .unknown ∧ callerVerdict bodyStatus r ≠ .safe := by
  have hRef : importAdmitted r = false := by
    simp [importAdmitted, hUndecl, hCand, hMismatch]
  have ⟨_, hCall, hCaller⟩ := unadmitted_undeclared_fails_closed r bodyStatus hUndecl hRef
  exact ⟨hCall, hCaller⟩

/-- An inadmissible home candidate (non-`Safe`, unvalidated, `static`/`inline`,
    transitive import, or source/environment digest mismatch) fails closed. -/
theorem inadmissible_home_fails_closed {σ : Type} (r : CrossUnitResolution σ)
    (c : HomeCandidate σ) (bodyStatus : AnalysisStatus)
    (hUndecl : r.declared = none) (hCand : r.candidate = some c)
    (hInadm : homeAdmissible c = false) :
    callStatus r = .unknown ∧ callerVerdict bodyStatus r ≠ .safe := by
  have hRef : importAdmitted r = false := by
    simp [importAdmitted, hUndecl, hCand, hInadm]
  have ⟨_, hCall, hCaller⟩ := unadmitted_undeclared_fails_closed r bodyStatus hUndecl hRef
  exact ⟨hCall, hCaller⟩

/-- A caller unit that already defines the callee cannot import a cross-unit
    summary for the same name. -/
theorem caller_defined_refuses_import {σ : Type} (r : CrossUnitResolution σ)
    (hDef : r.definedInCaller = true) :
    importAdmitted r = false := by
  cases hd : r.declared <;> cases hc : r.candidate <;>
    simp [importAdmitted, hd, hc, hDef]

/-! ## 5. Positive control and bridge to `QCore.CrossUnitSummary.admitted` -/

/-- Positive boundary: unique verified link standing + admissible pinned home
    summary admits the cross-unit contract and certifies `.safe` in a clean
    caller. -/
theorem admitted_cross_unit_certifies_safe {σ : Type} (r : CrossUnitResolution σ)
    (c : HomeCandidate σ)
    (hUndecl : r.declared = none)
    (hNotLocal : r.definedInCaller = false)
    (hUnique : r.uniqueDefinition = true)
    (hStanding : standing r.linkFacts = none)
    (hCand : r.candidate = some c)
    (hDigest : r.callerLinkDigest = c.linkResolutionDigest)
    (hAdm : homeAdmissible c = true) :
    importAdmitted r = true ∧
    effectiveContract r = some c.home.summary ∧
    callStatus r = .safe ∧
    callerVerdict .safe r = .safe := by
  have hImp : importAdmitted r = true :=
    (importAdmitted_iff r).2 ⟨hUndecl, hNotLocal, hUnique, hStanding, c, hCand, hDigest, hAdm⟩
  have hEff : effectiveContract r = some c.home.summary := by
    simp [effectiveContract, hUndecl, hImp, hCand]
  have hCall : callStatus r = .safe := by
    simp [callStatus, hEff]
  exact ⟨hImp, hEff, hCall, by simp [callerVerdict, hCall, joinStatus_safe_left]⟩

/-- Bridge to `QCore.CrossUnitSummary.admitted`: an admitted cross-unit
    resolution discharges the propositional admission obligation of
    `QCore.CrossUnitSummary.derivedPremise`. -/
theorem importAdmitted_discharges_cross_unit_admitted {σ : Type}
    (r : CrossUnitResolution σ) (c : HomeCandidate σ)
    (definitions : List (CrossUnitSummary.Unit × Name))
    (declared : Name → Option σ)
    (facts : Name → CrossUnitSummary.Unit → DerivedFacts)
    (valid : Home σ → Prop)
    (hImp : importAdmitted r = true)
    (hCand : r.candidate = some c)
    (hUnique : uniqueHome definitions c.home)
    (hUndecl : declared c.home.function = none)
    (hFactsAt : facts c.home.function c.home.unit = r.linkFacts)
    (hValid : valid c.home) :
    admitted definitions (derivedPremise r.callerLinkDigest facts) declared
      c.home c.replayedSource c.replayedEnvironment valid := by
  have h := (importAdmitted_iff r).1 hImp
  obtain ⟨_, _, _, hStanding, c', hCand', _, hAdm⟩ := h
  rw [hCand] at hCand'
  cases hCand'
  have ⟨_, _, _, _, hSrc, hEnv⟩ := (homeAdmissible_iff c).1 hAdm
  refine derived_resolution_discharges definitions r.callerLinkDigest facts declared
    c.home c.replayedSource c.replayedEnvironment valid ?_ hUnique hUndecl hSrc hEnv hValid
  rw [hFactsAt]
  exact hStanding

/-! ## 6. Concrete conformance witness -/

/-- All 15 rule-40 conditions satisfied. -/
def allLinkFactsHold : DerivedFacts :=
  { databaseMatches := true
    digestsVerify := true
    callerLinked := true
    executable := true
    inExecutable := true
    strongGlobal := true
    defaultVisibility := true
    onlyDefinition := true
    noDynamicRelocation := true
    factsAgree := true
    homeLinked := true
    routeUnit := true
    uniqueKey := true
    typeAvailable := true
    typeEqual := true }

/-- Sample admissible pinned home candidate. -/
def sampleAdmissibleHome : HomeCandidate String :=
  { home :=
      { function := "cross_helper"
        unit := "lib/helper.c"
        sourceDigest := "src_sha256"
        environmentDigest := "env_sha256"
        summary := "borrowed_none" }
    linkage := .external
    homeStatus := .safe
    hasValidatedSummary := true
    dependsOnImports := false
    replayedSource := "src_sha256"
    replayedEnvironment := "env_sha256"
    linkResolutionDigest := "link_sha256" }

/-- Concrete conformance witness checking positive (admitted) and negative
    (missing home, ambiguous home, unverified link standing, non-`Safe` home,
    external-`inline` home, source digest mismatch) controls. -/
theorem concrete_w44_callee_cross_unit_summary_witness :
    let admittedRes : CrossUnitResolution String :=
      { declared := none
        definedInCaller := false
        uniqueDefinition := true
        linkFacts := allLinkFactsHold
        callerLinkDigest := "link_sha256"
        candidate := some sampleAdmissibleHome }
    let missingHomeRes : CrossUnitResolution String :=
      { admittedRes with candidate := none }
    let ambiguousRes : CrossUnitResolution String :=
      { admittedRes with uniqueDefinition := false }
    let unlinkedCallerRes : CrossUnitResolution String :=
      { admittedRes with linkFacts := { allLinkFactsHold with callerLinked := false } }
    let typeDiffersRes : CrossUnitResolution String :=
      { admittedRes with linkFacts := { allLinkFactsHold with typeEqual := false } }
    let unknownHomeRes : CrossUnitResolution String :=
      { admittedRes with candidate := some { sampleAdmissibleHome with homeStatus := .unknown } }
    let inlineHomeRes : CrossUnitResolution String :=
      { admittedRes with candidate := some { sampleAdmissibleHome with linkage := .externalInline } }
    let tamperedSourceRes : CrossUnitResolution String :=
      { admittedRes with
          candidate := some { sampleAdmissibleHome with replayedSource := "other_src_sha256" } }
    callerVerdict .safe admittedRes = .safe ∧
    callerVerdict .safe missingHomeRes = .unknown ∧
    callerVerdict .safe ambiguousRes = .unknown ∧
    callerVerdict .safe unlinkedCallerRes = .unknown ∧
    callerVerdict .safe typeDiffersRes = .unknown ∧
    callerVerdict .safe unknownHomeRes = .unknown ∧
    callerVerdict .safe inlineHomeRes = .unknown ∧
    callerVerdict .safe tamperedSourceRes = .unknown := by
  decide

end QCore.W44CalleeCrossUnitSummary
