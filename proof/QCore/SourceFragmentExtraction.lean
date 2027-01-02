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
import QCore.ExecutionCoverage

/-!
# Source-fragment extraction fail-closed boundary (card CG29-SOURCE-FRAGMENT-EXTRACTION)

Formalizes the fail-closed conformance boundary of C source-fragment extraction
for execution coverage (`crates/qcore-c-gateway/src/atomic_publication_source.rs`,
`extract_atomic_publication_source`, and its fragment projection
`crates/qcore-verification/src/atomic_publication_source.rs`,
`publication_fragment`):

* Only the closed one-shot atomic-publication shape (one static `_Atomic int`
  flag and one static uninitialized `int` payload, a two-statement publisher
  writing the payload then release/seq_cst/relaxed-storing the flag, a
  three-statement consumer loading the flag then guarding the payload return on
  the observed ready value, zero extra references to flag/payload/entries, no
  hidden asm/alias accesses, and unit execution bounds) is admitted.
* Loops (`while`, `for`, `do`), mutex lock/unlock calls (`pthread_mutex_lock`,
  `pthread_mutex_unlock`), thread create/join calls (`pthread_create`,
  `pthread_join`), and multi-thread / extra-entry patterns are all refused
  fail-closed (`Except.error`).
* Every admitted candidate projects to a loop-free, well-formed two-thread
  `QCore.ExecutionCoverage.Frag` of static event bound 7, matching
  `PUBLICATION_COVERAGE_BOUNDS`.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain stated
review premises (trust boundary 28).
-/

namespace QCore.SourceFragmentExtraction

open QCore.AtomicPublication (Bounds StoreOrder LoadOrder)
open QCore.ExecutionCoverage (Frag GInstr Instr g)

/-- Abstracted statement shapes in a publisher or consumer body, matching the
AST statement checks in `atomic_publication_source.rs` (`match_publisher` and
`match_consumer`). -/
inductive StmtShape where
  | payloadWrite
  | atomicFlagStore (order : StoreOrder)
  | atomicFlagLoadDecl (order : LoadOrder)
  | readyGuardIf
  | returnPayload
  | returnConst
  | whileLoop
  | forLoop
  | doLoop
  | mutexLockCall
  | mutexUnlockCall
  | threadCreateCall
  | threadJoinCall
  | otherStmt
deriving DecidableEq, Repr

/-- Abstracted translation-unit summary inspected by
`extract_atomic_publication_source`. -/
structure SourceUnit where
  flagIsStaticAtomic : Bool
  payloadIsStaticInt : Bool
  hasHiddenAccess : Bool
  hasRedeclaration : Bool
  publisherBody : List StmtShape
  consumerBody : List StmtShape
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

/-- Witness returned when source-fragment extraction admits a one-shot
atomic-publication candidate. -/
structure ExtractedCandidate where
  initialValue : Nat
  publishedValue : Nat
  storeOrder : StoreOrder
  loadOrder : LoadOrder
deriving DecidableEq, Repr

/-- Closed publisher shape: exactly `[payload = K; atomic_store(&flag, V, ord);]`. -/
def matchPublisher : List StmtShape → Option StoreOrder
  | [.payloadWrite, .atomicFlagStore o] => some o
  | _ => none

/-- Closed consumer shape: exactly
`[int seen = atomic_load(&flag, ord); if (seen != V) return K; return payload;]`
or `[int seen = atomic_load(&flag, ord); if (seen == V) return payload; return K;]`. -/
def matchConsumer : List StmtShape → Option LoadOrder
  | [.atomicFlagLoadDecl o, .readyGuardIf, .returnPayload] => some o
  | [.atomicFlagLoadDecl o, .readyGuardIf, .returnConst] => some o
  | _ => none

/-- Fail-closed source-fragment extraction model mirroring
`extract_atomic_publication_source`. -/
def extractSourceFragment (u : SourceUnit) :
    Except ExtractionRefusal ExtractedCandidate :=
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
          }

def toWeakStoreOrder : StoreOrder → QCore.WeakMemory.Order
  | .relaxed => .relaxed
  | .release => .release
  | .seqCst => .seqCst

def toWeakLoadOrder : LoadOrder → QCore.WeakMemory.Order
  | .relaxed => .relaxed
  | .acquire => .acquire
  | .seqCst => .seqCst

/-- Projection from an extracted candidate to the execution-coverage fragment,
matching `qcore_verification::atomic_publication_source::publication_fragment`. -/
def toExecutionFragment (c : ExtractedCandidate) : Frag where
  init := [(0, c.initialValue)]
  threads := [
    [g [] (.naWrite 1), g [] (.store 0 c.publishedValue (toWeakStoreOrder c.storeOrder))],
    [g [] (.load 0 (toWeakLoadOrder c.loadOrder) 0), g [(0, c.publishedValue)] (.naRead 1)]
  ]

/-- A `StmtShape` is a loop statement (`while`, `for`, or `do`). -/
def StmtShape.isLoop : StmtShape → Bool
  | .whileLoop | .forLoop | .doLoop => true
  | _ => false

/-- A `StmtShape` is a mutex lock/unlock call. -/
def StmtShape.isMutexCall : StmtShape → Bool
  | .mutexLockCall | .mutexUnlockCall => true
  | _ => false

/-- A `StmtShape` is a thread create/join call. -/
def StmtShape.isThreadLifecycleCall : StmtShape → Bool
  | .threadCreateCall | .threadJoinCall => true
  | _ => false

/-- Helper: every admitted publisher body consists exclusively of
`payloadWrite` followed by `atomicFlagStore`. -/
theorem matchPublisher_some_iff (body : List StmtShape) (o : StoreOrder) :
    matchPublisher body = some o ↔ body = [.payloadWrite, .atomicFlagStore o] := by
  constructor
  · intro h
    unfold matchPublisher at h
    split at h
    · cases h; rfl
    · cases h
  · rintro rfl; rfl

/-- Helper: every admitted consumer body has length 3 with `atomicFlagLoadDecl`,
`readyGuardIf`, and `returnPayload` or `returnConst`. -/
theorem matchConsumer_some_iff (body : List StmtShape) (o : LoadOrder) :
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

/-- Soundness of extraction: every admitted candidate comes from a unit with
unit bounds, closed static atomic flag and static int payload, canonical
publisher and consumer shapes, no hidden accesses or redeclarations, and exact
closed-world reference counts. -/
theorem extract_ok_implies_closed_shape (u : SourceUnit) (c : ExtractedCandidate)
    (h : extractSourceFragment u = .ok c) :
    u.bounds = ⟨1, 1⟩ ∧
      u.hasHiddenAccess = false ∧
      u.flagIsStaticAtomic = true ∧
      u.payloadIsStaticInt = true ∧
      u.publisherBody = [.payloadWrite, .atomicFlagStore c.storeOrder] ∧
      (u.consumerBody = [.atomicFlagLoadDecl c.loadOrder, .readyGuardIf, .returnPayload] ∨
        u.consumerBody = [.atomicFlagLoadDecl c.loadOrder, .readyGuardIf, .returnConst]) ∧
      u.hasRedeclaration = false ∧
      u.flagReferences = 2 ∧
      u.payloadReferences = 2 ∧
      u.publisherReferences = 0 ∧
      u.consumerReferences = 0 := by
  unfold extractSourceFragment at h
  by_cases hBounds : u.bounds.publisherInvocations ≠ 1 ∨ u.bounds.successfulConsumers ≠ 1
  · simp [hBounds] at h
  · simp only [hBounds, ↓reduceIte] at h
    have hB1 : u.bounds.publisherInvocations = 1 := by omega
    have hB2 : u.bounds.successfulConsumers = 1 := by omega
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
              have hPubRef : u.publisherReferences = 0 := by omega
              have hConsRef : u.consumerReferences = 0 := by omega
              have hBoundsEq : u.bounds = ⟨1, 1⟩ := by
                cases hb' : u.bounds
                simp only [hb'] at hB1 hB2
                simp [hB1, hB2]
              exact ⟨hBoundsEq, rfl, rfl, rfl,
                (matchPublisher_some_iff _ _).mp hPub,
                (matchConsumer_some_iff _ _).mp hCons,
                rfl, hFR, hPR, hPubRef, hConsRef⟩
          · simp [hPR] at h
        · simp [hFR] at h

/-- Fail-closed: any publisher body containing a `while`, `for`, or `do` loop
is refused. -/
theorem publisher_with_loop_refused (u : SourceUnit) (s : StmtShape)
    (hs : s ∈ u.publisherBody) (hloop : s.isLoop = true) (c : ExtractedCandidate) :
    extractSourceFragment u ≠ .ok c := by
  intro hOk
  have hPub := (extract_ok_implies_closed_shape u c hOk).2.2.2.2.1
  rw [hPub] at hs
  simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
  rcases hs with rfl | rfl <;> cases hloop

/-- Fail-closed: any consumer body containing a `while`, `for`, or `do` loop
(such as a spin-wait loop) is refused. -/
theorem consumer_with_loop_refused (u : SourceUnit) (s : StmtShape)
    (hs : s ∈ u.consumerBody) (hloop : s.isLoop = true) (c : ExtractedCandidate) :
    extractSourceFragment u ≠ .ok c := by
  intro hOk
  have hCons := (extract_ok_implies_closed_shape u c hOk).2.2.2.2.2.1
  rcases hCons with hCons | hCons <;>
    (rw [hCons] at hs; simp only [List.mem_cons, List.not_mem_nil, or_false] at hs;
      rcases hs with rfl | rfl | rfl <;> cases hloop)

/-- Fail-closed: any publisher or consumer body containing a mutex lock or
unlock call is refused. -/
theorem mutex_call_in_body_refused (u : SourceUnit) (s : StmtShape)
    (hs : s ∈ u.publisherBody ∨ s ∈ u.consumerBody) (hmut : s.isMutexCall = true)
    (c : ExtractedCandidate) :
    extractSourceFragment u ≠ .ok c := by
  intro hOk
  have hShape := extract_ok_implies_closed_shape u c hOk
  rcases hs with hp | hc
  · rw [hShape.2.2.2.2.1] at hp
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
    rcases hp with rfl | rfl <;> cases hmut
  · rcases hShape.2.2.2.2.2.1 with hCons | hCons <;>
      (rw [hCons] at hc; simp only [List.mem_cons, List.not_mem_nil, or_false] at hc;
        rcases hc with rfl | rfl | rfl <;> cases hmut)

/-- Fail-closed: any publisher or consumer body containing a `pthread_create`
or `pthread_join` call is refused. -/
theorem thread_lifecycle_call_in_body_refused (u : SourceUnit) (s : StmtShape)
    (hs : s ∈ u.publisherBody ∨ s ∈ u.consumerBody) (hth : s.isThreadLifecycleCall = true)
    (c : ExtractedCandidate) :
    extractSourceFragment u ≠ .ok c := by
  intro hOk
  have hShape := extract_ok_implies_closed_shape u c hOk
  rcases hs with hp | hc
  · rw [hShape.2.2.2.2.1] at hp
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
    rcases hp with rfl | rfl <;> cases hth
  · rcases hShape.2.2.2.2.2.1 with hCons | hCons <;>
      (rw [hCons] at hc; simp only [List.mem_cons, List.not_mem_nil, or_false] at hc;
        rcases hc with rfl | rfl | rfl <;> cases hth)

/-- Fail-closed: any extra call or reference to the publisher or consumer
(such as a `pthread_create` runner referencing `publish` or `consume`) is
refused. -/
theorem extra_entry_call_refused (u : SourceUnit)
    (h : u.publisherReferences ≠ 0 ∨ u.consumerReferences ≠ 0) (c : ExtractedCandidate) :
    extractSourceFragment u ≠ .ok c := by
  intro hOk
  have hShape := extract_ok_implies_closed_shape u c hOk
  rcases h with hp | hc
  · exact hp hShape.2.2.2.2.2.2.2.2.2.1
  · exact hc hShape.2.2.2.2.2.2.2.2.2.2

/-- Fail-closed: any extra access to the flag or payload (such as a third
thread touching either static object) is refused. -/
theorem extra_flag_or_payload_access_refused (u : SourceUnit)
    (h : u.flagReferences ≠ 2 ∨ u.payloadReferences ≠ 2) (c : ExtractedCandidate) :
    extractSourceFragment u ≠ .ok c := by
  intro hOk
  have hShape := extract_ok_implies_closed_shape u c hOk
  rcases h with hf | hp
  · exact hf hShape.2.2.2.2.2.2.2.1
  · exact hp hShape.2.2.2.2.2.2.2.2.1

/-- Fail-closed: non-unit execution bounds (e.g., multi-invocation publisher or
multi-consumer execution) are refused immediately. -/
theorem non_unit_bounds_refused (u : SourceUnit)
    (h : u.bounds.publisherInvocations ≠ 1 ∨ u.bounds.successfulConsumers ≠ 1) :
    extractSourceFragment u = .error .unsupportedExecutionBounds := by
  simp [extractSourceFragment, h]

/-- Every admitted candidate projects to a loop-free, well-formed two-thread
`QCore.ExecutionCoverage.Frag` with static event bound 7 (matching
`PUBLICATION_COVERAGE_BOUNDS`). -/
theorem admitted_fragment_is_loop_free_and_bounded (c : ExtractedCandidate) :
    (toExecutionFragment c).hasLoop = false ∧
      (toExecutionFragment c).wellFormed = true ∧
      (toExecutionFragment c).threads.length = 2 ∧
      (toExecutionFragment c).eventBound = 7 := by
  cases c with
  | mk initV pubV so lo =>
    cases so <;> cases lo <;> exact ⟨rfl, rfl, rfl, rfl⟩

/-- Connection to `QCore.ExecutionCoverage`: any fragment containing a loop
instruction is refused as `.unknown .loop` regardless of bounds. -/
theorem execution_coverage_refuses_loop_fragment (F : Frag)
    (b : QCore.ExecutionCoverage.Bounds) (h : F.hasLoop = true) :
    QCore.ExecutionCoverage.verdict F b = .unknown .loop :=
  QCore.ExecutionCoverage.loop_is_unknown b h

/-- Canonical one-shot release-store / acquire-load source unit. -/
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

/-- Concrete negative controls: spin-wait `while` consumer, `for`-loop
publisher, `pthread_mutex_lock`/`pthread_mutex_unlock` publisher, and
`pthread_create`/`pthread_join` runner TU are all refused fail-closed. -/
theorem concrete_negative_controls_refused :
    extractSourceFragment { canonicalUnit with consumerBody := [.whileLoop, .returnPayload] } =
        .error .unsupportedConsumer ∧
      extractSourceFragment { canonicalUnit with publisherBody := [.forLoop, .payloadWrite, .atomicFlagStore .release] } =
        .error .unsupportedPublisher ∧
      extractSourceFragment { canonicalUnit with publisherBody := [.mutexLockCall, .payloadWrite, .atomicFlagStore .release, .mutexUnlockCall] } =
        .error .unsupportedPublisher ∧
      extractSourceFragment { canonicalUnit with publisherBody := [.threadCreateCall, .threadJoinCall] } =
        .error .unsupportedPublisher ∧
      extractSourceFragment { canonicalUnit with publisherReferences := 1, consumerReferences := 1 } =
        .error .extraEntryCall :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-- Concrete positive control: the canonical one-shot release-store /
acquire-load source unit is admitted. -/
theorem canonical_release_acquire_admitted :
    extractSourceFragment canonicalUnit =
      .ok ⟨0, 1, .release, .acquire⟩ :=
  rfl

end QCore.SourceFragmentExtraction
