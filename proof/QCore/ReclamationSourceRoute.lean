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

import QCore.AtomicPublication
import QCore.Reclamation

/-!
# Reclamation source-route conformance boundary (card CG29-RECLAMATION-SOURCE-ROUTE)

Formalizes the fail-closed conformance boundary between:

1. **C source extraction and Route G** (`crates/qcore-c-gateway/src/atomic_publication_source.rs`,
   `extract_atomic_publication_source`, and `legacy_c::analyze_unrestricted_c11`):
   * `extract_atomic_publication_source` admits only the closed one-shot
     release/acquire publication shape and never derives a reclamation stage
     (`reclaim: "not derived: reclamation is outside this route (CG29)"`).
   * Any C source containing hazard-pointer (`hp_protect`, `hp_validate`,
     `hp_clear`, `hp_retire`, `hp_reclaim`) or epoch-based (`ebr_enter`,
     `ebr_exit`, `ebr_advance`, `ebr_retire`, `ebr_reclaim`) reclamation calls
     in the publisher or consumer body is refused fail-closed (`Except.error`).
   * In Route G, any translation unit calling an uncontracted reclamation helper
     is refused fail-closed (never `Safe`).
2. **Core trace checkers** (`crates/qcore-core/src/reclamation.rs`,
   `QCore.Reclamation`):
   * Hazard-pointer and epoch-based reclamation protocols are checked over
     caller-supplied traces only (never derived from C source).
   * Accepted traces never access a reclaimed object (`hp_trace_safe`,
     `ebr_trace_safe`).
   * Premature reclamation — reclaiming a node protected by a hazard pointer,
     reclaiming before two grace-period epochs elapse, or advancing past a
     stalled active epoch thread — is rejected fail-closed.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain stated
review premises (trust boundary 28).
-/

namespace QCore.ReclamationSourceRoute

open QCore.AtomicPublication (Bounds StoreOrder LoadOrder)
open QCore.Reclamation (
  Ev Violation HpConfig HpState EbrConfig EbrState
  hpRun ebrRun HpSafe EbrSafe hpTwo ebrTwo
  hpProtectedRead hpReclaimWhileHazard
  ebrGracePeriod ebrEarlyReclaim ebrStalledAdvance
)

/-- Abstracted statement shapes in a C source publisher or consumer body,
explicitly distinguishing canonical one-shot publication statements from
hazard-pointer and epoch-based reclamation helper calls. -/
inductive ReclamationStmt where
  | payloadWrite
  | atomicFlagStore (order : StoreOrder)
  | atomicFlagLoadDecl (order : LoadOrder)
  | readyGuardIf
  | returnPayload
  | returnConst
  | hpProtectCall
  | hpValidateCall
  | hpClearCall
  | hpRetireCall
  | hpReclaimCall
  | ebrEnterCall
  | ebrExitCall
  | ebrAdvanceCall
  | ebrRetireCall
  | ebrReclaimCall
  | otherStmt
deriving DecidableEq, Repr

/-- Whether a statement is a hazard-pointer reclamation call. -/
def ReclamationStmt.isHazardPointerCall : ReclamationStmt → Bool
  | .hpProtectCall | .hpValidateCall | .hpClearCall | .hpRetireCall | .hpReclaimCall => true
  | _ => false

/-- Whether a statement is an epoch-based reclamation call. -/
def ReclamationStmt.isEpochCall : ReclamationStmt → Bool
  | .ebrEnterCall | .ebrExitCall | .ebrAdvanceCall | .ebrRetireCall | .ebrReclaimCall => true
  | _ => false

/-- Whether a statement is any reclamation helper call (hazard-pointer or epoch). -/
def ReclamationStmt.isReclamationCall (s : ReclamationStmt) : Bool :=
  s.isHazardPointerCall || s.isEpochCall

/-- Abstracted translation-unit summary inspected by
`extract_atomic_publication_source`. -/
structure SourceUnit where
  flagIsStaticAtomic : Bool
  payloadIsStaticInt : Bool
  hasHiddenAccess : Bool
  hasRedeclaration : Bool
  publisherBody : List ReclamationStmt
  consumerBody : List ReclamationStmt
  flagReferences : Nat
  payloadReferences : Nat
  publisherReferences : Nat
  consumerReferences : Nat
  bounds : Bounds
  initialValue : Nat
  publishedValue : Nat
deriving DecidableEq, Repr

/-- Refusal reasons matching `AtomicPublicationSourceRefusal`. -/
inductive ExtractionRefusal where
  | unsupportedExecutionBounds
  | unsupportedHiddenAccess
  | unsupportedAtomicFlag
  | payloadMustBeStaticInt
  | unsupportedPublisher
  | unsupportedConsumer
  | redeclaredProfileEntity
  | extraFlagAccess
  | extraPayloadAccess
  | extraEntryCall
deriving DecidableEq, Repr

/-- Witness returned when `extract_atomic_publication_source` admits a closed
one-shot atomic publication candidate. `reclaimStageDerived` is always `false`,
matching `stages.reclaim = "not derived: reclamation is outside this route (CG29)"`. -/
structure ExtractedPublication where
  initialValue : Nat
  publishedValue : Nat
  storeOrder : StoreOrder
  loadOrder : LoadOrder
  reclaimStageDerived : Bool
deriving DecidableEq, Repr

/-- Closed publisher shape: exactly `[payload = K; atomic_store(&flag, V, ord);]`. -/
def matchPublisher : List ReclamationStmt → Option StoreOrder
  | [.payloadWrite, .atomicFlagStore o] => some o
  | _ => none

/-- Closed consumer shape: exactly
`[int seen = atomic_load(&flag, ord); if (seen != V) return K; return payload;]`
or `[int seen = atomic_load(&flag, ord); if (seen == V) return payload; return K;]`. -/
def matchConsumer : List ReclamationStmt → Option LoadOrder
  | [.atomicFlagLoadDecl o, .readyGuardIf, .returnPayload] => some o
  | [.atomicFlagLoadDecl o, .readyGuardIf, .returnConst] => some o
  | _ => none

/-- Fail-closed C source extractor mirroring `extract_atomic_publication_source`. -/
def extractAtomicPublicationSource (u : SourceUnit) :
    Except ExtractionRefusal ExtractedPublication :=
  if u.bounds.publisherInvocations ≠ 1 ∨ u.bounds.successfulConsumers ≠ 1 then
    .error .unsupportedExecutionBounds
  else if u.hasHiddenAccess then
    .error .unsupportedHiddenAccess
  else if !u.flagIsStaticAtomic then
    .error .unsupportedAtomicFlag
  else if !u.payloadIsStaticInt then
    .error .payloadMustBeStaticInt
  else
    match matchPublisher u.publisherBody with
    | none => .error .unsupportedPublisher
    | some storeOrd =>
      match matchConsumer u.consumerBody with
      | none => .error .unsupportedConsumer
      | some loadOrd =>
        if u.hasRedeclaration then
          .error .redeclaredProfileEntity
        else if u.flagReferences ≠ 2 then
          .error .extraFlagAccess
        else if u.payloadReferences ≠ 2 then
          .error .extraPayloadAccess
        else if u.publisherReferences ≠ 0 ∨ u.consumerReferences ≠ 0 then
          .error .extraEntryCall
        else
          .ok {
            initialValue := u.initialValue
            publishedValue := u.publishedValue
            storeOrder := storeOrd
            loadOrder := loadOrd
            reclaimStageDerived := false
          }

/-- Four-value verdict for Route G (`UnrestrictedLegacyResult::verdict`). -/
inductive RouteGVerdict where
  | safe
  | pending
  | unknown
  | unsafe_
deriving DecidableEq, Repr

/-- Route G fail-closed call-contract gate: any function calling an uncontracted
callee (such as `hp_protect`, `hp_retire`, `hp_reclaim`, `ebr_enter`, `ebr_exit`,
`ebr_reclaim` with no matching resource contract) stays `Unknown` (never `Safe`). -/
def routeGCheckCalls (contracted : List String) (called : List String) : RouteGVerdict :=
  if called.all (fun name => contracted.contains name) then .safe else .unknown

/-! ## Source-route fail-closed theorems -/

theorem matchPublisher_some_iff (body : List ReclamationStmt) (o : StoreOrder) :
    matchPublisher body = some o ↔ body = [.payloadWrite, .atomicFlagStore o] := by
  constructor
  · intro h
    unfold matchPublisher at h
    split at h
    · cases h; rfl
    · cases h
  · rintro rfl; rfl

theorem matchConsumer_some_iff (body : List ReclamationStmt) (o : LoadOrder) :
    matchConsumer body = some o ↔
      body = [.atomicFlagLoadDecl o, .readyGuardIf, .returnPayload] ∨
        body = [.atomicFlagLoadDecl o, .readyGuardIf, .returnConst] := by
  constructor
  · intro h
    unfold matchConsumer at h
    split at h
    · cases h; exact .inl rfl
    · cases h; exact .inr rfl
    · cases h
  · rintro (rfl | rfl) <;> rfl

/-- Every admitted source candidate has canonical publisher and consumer bodies
and explicitly records `reclaimStageDerived = false`. -/
theorem extract_ok_implies_closed_without_reclamation (u : SourceUnit) (c : ExtractedPublication)
    (h : extractAtomicPublicationSource u = .ok c) :
    u.publisherBody = [.payloadWrite, .atomicFlagStore c.storeOrder] ∧
      (u.consumerBody = [.atomicFlagLoadDecl c.loadOrder, .readyGuardIf, .returnPayload] ∨
        u.consumerBody = [.atomicFlagLoadDecl c.loadOrder, .readyGuardIf, .returnConst]) ∧
      c.reclaimStageDerived = false := by
  unfold extractAtomicPublicationSource at h
  by_cases hBounds : u.bounds.publisherInvocations ≠ 1 ∨ u.bounds.successfulConsumers ≠ 1
  · simp [hBounds] at h
  · simp only [hBounds, ↓reduceIte] at h
    cases hHid : u.hasHiddenAccess <;> simp [hHid] at h
    cases hFlag : u.flagIsStaticAtomic <;> simp [hFlag] at h
    cases hPay : u.payloadIsStaticInt <;> simp [hPay] at h
    cases hPub : matchPublisher u.publisherBody with
    | none => simp [hPub] at h
    | some so =>
      simp [hPub] at h
      cases hCons : matchConsumer u.consumerBody with
      | none => simp [hCons] at h
      | some lo =>
        simp [hCons] at h
        cases hRed : u.hasRedeclaration <;> simp [hRed] at h
        by_cases hFR : u.flagReferences = 2
        · simp [hFR] at h
          by_cases hPR : u.payloadReferences = 2
          · simp [hPR] at h
            by_cases hER : u.publisherReferences ≠ 0 ∨ u.consumerReferences ≠ 0
            · simp [hER] at h
            · simp only [hER, ↓reduceIte] at h
              cases h
              exact ⟨(matchPublisher_some_iff _ _).mp hPub,
                (matchConsumer_some_iff _ _).mp hCons, rfl⟩
          · simp [hPR] at h
        · simp [hFR] at h

/-- Fail-closed: any publisher or consumer body containing a hazard-pointer
reclamation call is refused by `extractAtomicPublicationSource`. -/
theorem hp_call_in_source_refused (u : SourceUnit) (s : ReclamationStmt)
    (hs : s ∈ u.publisherBody ∨ s ∈ u.consumerBody)
    (hhp : s.isHazardPointerCall = true) (c : ExtractedPublication) :
    extractAtomicPublicationSource u ≠ .ok c := by
  intro hOk
  have hShape := extract_ok_implies_closed_without_reclamation u c hOk
  rcases hs with hp | hc
  · rw [hShape.1] at hp
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
    rcases hp with rfl | rfl <;> cases hhp
  · rcases hShape.2.1 with hCons | hCons <;>
      (rw [hCons] at hc; simp only [List.mem_cons, List.not_mem_nil, or_false] at hc;
        rcases hc with rfl | rfl | rfl <;> cases hhp)

/-- Fail-closed: any publisher or consumer body containing an epoch-based
reclamation call is refused by `extractAtomicPublicationSource`. -/
theorem ebr_call_in_source_refused (u : SourceUnit) (s : ReclamationStmt)
    (hs : s ∈ u.publisherBody ∨ s ∈ u.consumerBody)
    (hebr : s.isEpochCall = true) (c : ExtractedPublication) :
    extractAtomicPublicationSource u ≠ .ok c := by
  intro hOk
  have hShape := extract_ok_implies_closed_without_reclamation u c hOk
  rcases hs with hp | hc
  · rw [hShape.1] at hp
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
    rcases hp with rfl | rfl <;> cases hebr
  · rcases hShape.2.1 with hCons | hCons <;>
      (rw [hCons] at hc; simp only [List.mem_cons, List.not_mem_nil, or_false] at hc;
        rcases hc with rfl | rfl | rfl <;> cases hebr)

/-- Fail-closed: any reclamation helper call (hazard-pointer or epoch) in
publisher or consumer is refused by `extractAtomicPublicationSource`. -/
theorem reclamation_call_in_source_refused (u : SourceUnit) (s : ReclamationStmt)
    (hs : s ∈ u.publisherBody ∨ s ∈ u.consumerBody)
    (hrec : s.isReclamationCall = true) (c : ExtractedPublication) :
    extractAtomicPublicationSource u ≠ .ok c := by
  unfold ReclamationStmt.isReclamationCall at hrec
  cases hhp : s.isHazardPointerCall
  · simp [hhp] at hrec
    exact ebr_call_in_source_refused u s hs hrec c
  · exact hp_call_in_source_refused u s hs hhp c

/-- Fail-closed Route G boundary: any function calling an uncontracted
reclamation helper stays non-`Safe` (`RouteGVerdict.unknown`). -/
theorem route_g_uncontracted_reclamation_never_safe
    (contracted called : List String) (fn : String)
    (hmem : fn ∈ called) (hmissing : contracted.contains fn = false) :
    routeGCheckCalls contracted called ≠ .safe := by
  unfold routeGCheckCalls
  have hnot : (called.all fun name => contracted.contains name) = false := by
    rw [List.all_eq_false]
    exact ⟨fn, hmem, by rw [hmissing]; decide⟩
  rw [hnot]
  decide

/-! ## Core trace-checker soundness and separation controls -/

/-- Every hazard-pointer trace accepted by `QCore.Reclamation.hpRun` never
accesses a reclaimed object. -/
theorem hp_accepted_trace_never_accesses_reclaimed (c : HpConfig) (es : List Ev)
    (h : ∃ s', hpRun c HpState.init es = .ok s') :
    HpSafe c HpState.init es :=
  QCore.Reclamation.hp_trace_safe c es h

/-- Every epoch-based trace accepted by `QCore.Reclamation.ebrRun` never
accesses a reclaimed object. -/
theorem ebr_accepted_trace_never_accesses_reclaimed (c : EbrConfig) (es : List Ev)
    (h : ∃ s', ebrRun c EbrState.init es = .ok s') :
    EbrSafe c EbrState.init es :=
  QCore.Reclamation.ebr_trace_safe c es h

/-- Negative control: reclaiming a node while a thread holds a validated hazard
pointer is rejected with `.hazardHeld`. -/
theorem hp_reclaim_while_protected_refused :
    hpRun hpTwo HpState.init hpReclaimWhileHazard = .error .hazardHeld :=
  rfl

/-- Negative control: reclaiming an epoch-retired node before two epochs
elapse is rejected with `.gracePeriod`. -/
theorem ebr_premature_reclaim_refused :
    ebrRun ebrTwo EbrState.init ebrEarlyReclaim = .error .gracePeriod :=
  rfl

/-- Negative control: advancing the global epoch while an active thread lags in
an older epoch is rejected with `.epochNotQuiescent`. -/
theorem ebr_stalled_epoch_advance_refused :
    ebrRun ebrTwo EbrState.init ebrStalledAdvance = .error .epochNotQuiescent :=
  rfl

/-- Positive control: a properly synchronized hazard-pointer trace is accepted
by `hpRun` and therefore safe by `hp_trace_safe`. -/
theorem hp_synchronized_trace_accepted :
    ∃ s', hpRun hpTwo HpState.init hpProtectedRead = .ok s' :=
  ⟨_, rfl⟩

/-- Positive control: a properly synchronized epoch-based reclamation trace is
accepted by `ebrRun` and therefore safe by `ebr_trace_safe`. -/
theorem ebr_synchronized_trace_accepted :
    ∃ s', ebrRun ebrTwo EbrState.init ebrGracePeriod = .ok s' :=
  ⟨_, rfl⟩

/-! ## Concrete source-route positive and negative controls -/

/-- Canonical one-shot release-store / acquire-load source unit with no
reclamation calls. -/
def canonicalUnit : SourceUnit where
  flagIsStaticAtomic := true
  payloadIsStaticInt := true
  hasHiddenAccess := false
  hasRedeclaration := false
  publisherBody := [.payloadWrite, .atomicFlagStore .release]
  consumerBody := [.atomicFlagLoadDecl .acquire, .readyGuardIf, .returnPayload]
  flagReferences := 2
  payloadReferences := 2
  publisherReferences := 0
  consumerReferences := 0
  bounds := ⟨1, 1⟩
  initialValue := 0
  publishedValue := 1

/-- Concrete negative controls: C source with hazard-pointer protect/retire/reclaim
or epoch enter/exit/reclaim calls is refused by `extractAtomicPublicationSource`
and stays non-`Safe` in Route G when reclamation helpers are uncontracted. -/
theorem concrete_source_negative_controls_refused :
    extractAtomicPublicationSource
        { canonicalUnit with
          publisherBody := [.payloadWrite, .atomicFlagStore .release, .hpRetireCall, .hpReclaimCall] } =
        .error .unsupportedPublisher ∧
      extractAtomicPublicationSource
        { canonicalUnit with
          consumerBody := [.hpProtectCall, .atomicFlagLoadDecl .acquire, .readyGuardIf, .returnPayload] } =
        .error .unsupportedConsumer ∧
      extractAtomicPublicationSource
        { canonicalUnit with
          publisherBody := [.ebrEnterCall, .payloadWrite, .atomicFlagStore .release, .ebrExitCall, .ebrReclaimCall] } =
        .error .unsupportedPublisher ∧
      extractAtomicPublicationSource
        { canonicalUnit with
          consumerBody := [.ebrEnterCall, .atomicFlagLoadDecl .acquire, .readyGuardIf, .ebrExitCall, .returnPayload] } =
        .error .unsupportedConsumer ∧
      routeGCheckCalls [] ["hp_protect", "hp_retire", "hp_reclaim"] = .unknown ∧
      routeGCheckCalls [] ["ebr_enter", "ebr_exit", "ebr_reclaim"] = .unknown :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- Concrete positive control: canonical release-acquire publication source
succeeds and explicitly records `reclaimStageDerived = false`. -/
theorem canonical_publication_source_admitted :
    extractAtomicPublicationSource canonicalUnit =
      .ok ⟨0, 1, .release, .acquire, false⟩ :=
  rfl

end QCore.ReclamationSourceRoute
