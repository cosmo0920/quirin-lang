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

/-!
# Atomic-publication shape boundary (card CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD)

Formalizes the exact fail-closed shape boundary enforced by
`crates/qcore-c-gateway/src/atomic_publication_source.rs` and composed with
`QCore.AtomicPublication`:

* Exactly one `static` atomic `int` flag (`_Atomic int`, or `int` accessed
  exclusively by GNU `__atomic_*` builtins) initialized with an `int` literal.
* Exactly one `static`, uninitialized `int` payload (refusing `struct`
  payloads, pointer payloads, non-`static` payloads, and pre-initialized
  payloads).
* One publisher body of exactly 2 statements (literal payload write followed by
  atomic flag store) and one consumer body of exactly 3 statements (atomic flag
  load, ready-value branch guard, payload read on the observing branch).
* Closed-world access inventory (exactly 2 flag references, 2 payload
  references, 0 internal entry calls, no hidden assembly/alias accesses) and
  bounded one-shot execution premises (`publisherInvocations = 1`,
  `successfulConsumers = 1`).
* Release/seq_cst store order and acquire/seq_cst load order with distinct
  initial and published values (`initial ≠ published`, `observed = published`),
  discharging `QCore.AtomicPublication.HappensBefore .payloadWrite .payloadRead`.

Every out-of-shape candidate refuses fail-closed (`Except.error`).
Faithful Clang extraction and Lean-to-Rust correspondence remain stated review
premises (trust boundary 28).
-/

namespace QCore.AtomicPublicationShapeBoundary

open QCore.AtomicPublication

inductive FlagStorage where
  | static_
  | nonStatic
deriving DecidableEq, Repr

inductive FlagType where
  | atomicInt
  | gnuAtomicInt
  | plainInt
  | volatileInt
  | other
deriving DecidableEq, Repr

inductive PayloadStorage where
  | static_
  | nonStatic
deriving DecidableEq, Repr

inductive PayloadType where
  | plainInt
  | structType
  | pointerType
  | other
deriving DecidableEq, Repr

inductive PayloadInit where
  | uninitialized
  | initialized
deriving DecidableEq, Repr

structure PublicationCandidate where
  flagCount : Nat
  flagStorage : FlagStorage
  flagType : FlagType
  flagHasLiteralInit : Bool
  payloadCount : Nat
  payloadStorage : PayloadStorage
  payloadType : PayloadType
  payloadInit : PayloadInit
  publisherStmtCount : Nat
  consumerStmtCount : Nat
  flagRefCount : Nat
  payloadRefCount : Nat
  entryCallCount : Nat
  hasHiddenAccess : Bool
  initialValue : Int
  publishedValue : Int
  observedValue : Int
  storeOrder : StoreOrder
  loadOrder : LoadOrder
  bounds : Bounds
deriving DecidableEq, Repr

inductive ShapeRefusal where
  | unsupportedExecutionBounds
  | unsupportedHiddenAccess
  | flagCountMismatch
  | flagMustBeStatic
  | nonAtomicFlag
  | unsupportedInitializer
  | payloadMustBeStaticUninitializedInt
  | unsupportedPublisher
  | unsupportedConsumer
  | extraAccessOrCall
  | nonSynchronizingOrder
  | ambiguousReleaseValue
deriving DecidableEq, Repr

def isAtomicFlagType : FlagType → Bool
  | .atomicInt | .gnuAtomicInt => true
  | .plainInt | .volatileInt | .other => false

def storeReleasesBool : StoreOrder → Bool
  | .release | .seqCst => true
  | .relaxed => false

def loadAcquiresBool : LoadOrder → Bool
  | .acquire | .seqCst => true
  | .relaxed => false

/-- Fail-closed decision procedure for the one-flag / one-payload atomic
publication shape boundary. -/
def decidePublicationShape (c : PublicationCandidate) :
    Except ShapeRefusal QCore.AtomicPublication.Program :=
  if c.bounds.publisherInvocations != 1 || c.bounds.successfulConsumers != 1 then
    .error .unsupportedExecutionBounds
  else if c.hasHiddenAccess then
    .error .unsupportedHiddenAccess
  else if c.flagCount != 1 then
    .error .flagCountMismatch
  else if c.flagStorage != .static_ then
    .error .flagMustBeStatic
  else if !isAtomicFlagType c.flagType then
    .error .nonAtomicFlag
  else if !c.flagHasLiteralInit then
    .error .unsupportedInitializer
  else if c.payloadCount != 1 || c.payloadStorage != .static_ ||
      c.payloadType != .plainInt || c.payloadInit != .uninitialized then
    .error .payloadMustBeStaticUninitializedInt
  else if c.publisherStmtCount != 2 then
    .error .unsupportedPublisher
  else if c.consumerStmtCount != 3 then
    .error .unsupportedConsumer
  else if c.flagRefCount != 2 || c.payloadRefCount != 2 || c.entryCallCount != 0 then
    .error .extraAccessOrCall
  else if !storeReleasesBool c.storeOrder || !loadAcquiresBool c.loadOrder then
    .error .nonSynchronizingOrder
  else if c.initialValue == c.publishedValue || c.observedValue != c.publishedValue then
    .error .ambiguousReleaseValue
  else
    .ok {
      flagKind := .atomic
      initial := c.initialValue
      published := c.publishedValue
      observed := c.observedValue
      storeOrder := c.storeOrder
      loadOrder := c.loadOrder
      bounds := c.bounds
    }

/-- Canonical 1-static-`_Atomic int`-flag / 1-static-uninitialized-`int`-payload
release-acquire publication candidate. -/
def canonicalCandidate : PublicationCandidate where
  flagCount := 1
  flagStorage := .static_
  flagType := .atomicInt
  flagHasLiteralInit := true
  payloadCount := 1
  payloadStorage := .static_
  payloadType := .plainInt
  payloadInit := .uninitialized
  publisherStmtCount := 2
  consumerStmtCount := 3
  flagRefCount := 2
  payloadRefCount := 2
  entryCallCount := 0
  hasHiddenAccess := false
  initialValue := 0
  publishedValue := 1
  observedValue := 1
  storeOrder := .release
  loadOrder := .acquire
  bounds := ⟨1, 1⟩

private theorem storeReleasesBool_implies_releases (s : StoreOrder)
    (h : storeReleasesBool s = true) : releases s := by
  cases s <;> simp_all [storeReleasesBool, releases]

private theorem loadAcquiresBool_implies_acquires (l : LoadOrder)
    (h : loadAcquiresBool l = true) : acquires l := by
  cases l <;> simp_all [loadAcquiresBool, acquires]

private theorem if_err_eq_ok {b : Bool} {e : ShapeRefusal}
    {k : Except ShapeRefusal Program} {v : Program}
    (h : (if b = true then Except.error e else k) = Except.ok v) :
    b = false ∧ k = Except.ok v := by
  cases b with
  | true => cases h
  | false => exact ⟨rfl, h⟩

/-- Helper: every admitted candidate satisfies all shape invariants and produces
the expected `Program`. -/
private theorem admitted_shape_invariants (c : PublicationCandidate) (prog : Program)
    (h : decidePublicationShape c = .ok prog) :
    c.bounds.publisherInvocations = 1 ∧
      c.bounds.successfulConsumers = 1 ∧
      c.hasHiddenAccess = false ∧
      c.flagCount = 1 ∧
      c.flagStorage = .static_ ∧
      isAtomicFlagType c.flagType = true ∧
      c.flagHasLiteralInit = true ∧
      c.payloadCount = 1 ∧
      c.payloadStorage = .static_ ∧
      c.payloadType = .plainInt ∧
      c.payloadInit = .uninitialized ∧
      c.publisherStmtCount = 2 ∧
      c.consumerStmtCount = 3 ∧
      c.flagRefCount = 2 ∧
      c.payloadRefCount = 2 ∧
      c.entryCallCount = 0 ∧
      storeReleasesBool c.storeOrder = true ∧
      loadAcquiresBool c.loadOrder = true ∧
      c.initialValue ≠ c.publishedValue ∧
      c.observedValue = c.publishedValue ∧
      prog = {
        flagKind := .atomic
        initial := c.initialValue
        published := c.publishedValue
        observed := c.observedValue
        storeOrder := c.storeOrder
        loadOrder := c.loadOrder
        bounds := c.bounds
      } := by
  unfold decidePublicationShape at h
  obtain ⟨hBounds, h⟩ := if_err_eq_ok h
  obtain ⟨hHidden, h⟩ := if_err_eq_ok h
  obtain ⟨hFlagCnt, h⟩ := if_err_eq_ok h
  obtain ⟨hFlagStor, h⟩ := if_err_eq_ok h
  obtain ⟨hFlagTy, h⟩ := if_err_eq_ok h
  obtain ⟨hFlagInit, h⟩ := if_err_eq_ok h
  obtain ⟨hPay, h⟩ := if_err_eq_ok h
  obtain ⟨hPub, h⟩ := if_err_eq_ok h
  obtain ⟨hCons, h⟩ := if_err_eq_ok h
  obtain ⟨hRefs, h⟩ := if_err_eq_ok h
  obtain ⟨hOrd, h⟩ := if_err_eq_ok h
  obtain ⟨hVals, h⟩ := if_err_eq_ok h
  cases h
  simp only [Bool.or_eq_false_iff, bne_eq_false_iff_eq, Bool.not_eq_false',
    beq_eq_false_iff_ne] at hBounds hFlagCnt hFlagStor hFlagTy hFlagInit hPay hPub hCons hRefs hOrd hVals
  exact ⟨hBounds.1, hBounds.2, hHidden, hFlagCnt, hFlagStor, hFlagTy, hFlagInit,
    hPay.1.1.1, hPay.1.1.2, hPay.1.2, hPay.2, hPub, hCons, hRefs.1.1, hRefs.1.2, hRefs.2,
    hOrd.1, hOrd.2, hVals.1, hVals.2, rfl⟩

/-- Soundness: every admitted candidate satisfies `synchronizesWith` and
establishes `HappensBefore .payloadWrite .payloadRead`. -/
theorem admitted_yields_happens_before (c : PublicationCandidate) (prog : Program)
    (h : decidePublicationShape c = .ok prog) :
    synchronizesWith prog ∧ HappensBefore prog .payloadWrite .payloadRead := by
  obtain ⟨hPubInv, hConsInv, _, _, _, _, _, _, _, _, _, _, _, _, _, _,
    hStore, hLoad, hInitNe, hObsEq, rfl⟩ := admitted_shape_invariants c prog h
  have hSync : synchronizesWith {
      flagKind := .atomic
      initial := c.initialValue
      published := c.publishedValue
      observed := c.observedValue
      storeOrder := c.storeOrder
      loadOrder := c.loadOrder
      bounds := c.bounds
    } := by
    refine ⟨rfl, ⟨hInitNe, hObsEq⟩, storeReleasesBool_implies_releases _ hStore,
      loadAcquiresBool_implies_acquires _ hLoad, ⟨hPubInv, hConsInv⟩⟩
  exact ⟨hSync, synchronized_observation_orders_payload _ hSync⟩

/-- Positive control: the canonical 1-static-int-flag / 1-static-int-payload
release-acquire protocol is admitted as `releaseAcquireFixture` and establishes
`HappensBefore .payloadWrite .payloadRead`. -/
theorem canonical_protocol_admitted :
    decidePublicationShape canonicalCandidate = .ok releaseAcquireFixture ∧
      HappensBefore releaseAcquireFixture .payloadWrite .payloadRead := by
  have hDec : decidePublicationShape canonicalCandidate = .ok releaseAcquireFixture := rfl
  exact ⟨hDec, (admitted_yields_happens_before canonicalCandidate releaseAcquireFixture hDec).2⟩

/-- Fail-closed: any candidate with other than 1 flag (including two flags) is
refused. -/
theorem flag_count_ne_one_refused (c : PublicationCandidate) (h : c.flagCount ≠ 1)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  exact h (admitted_shape_invariants c prog hOk).2.2.2.1

theorem two_flags_refused (c : PublicationCandidate) (h : c.flagCount = 2)
    (prog : Program) : decidePublicationShape c ≠ .ok prog :=
  flag_count_ne_one_refused c (by omega) prog

/-- Fail-closed: a non-static flag is refused. -/
theorem non_static_flag_refused (c : PublicationCandidate) (h : c.flagStorage = .nonStatic)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have hs := (admitted_shape_invariants c prog hOk).2.2.2.2.1
  rw [h] at hs
  cases hs

/-- Fail-closed: a plain, volatile, or other non-atomic flag is refused. -/
theorem non_atomic_flag_refused (c : PublicationCandidate)
    (h : c.flagType = .plainInt ∨ c.flagType = .volatileInt ∨ c.flagType = .other)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have ht := (admitted_shape_invariants c prog hOk).2.2.2.2.2.1
  rcases h with h | h | h <;> simp [h, isAtomicFlagType] at ht

/-- Fail-closed: a struct payload is refused. -/
theorem struct_payload_refused (c : PublicationCandidate) (h : c.payloadType = .structType)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have hp := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.1
  rw [h] at hp
  cases hp

/-- Fail-closed: a pointer payload is refused. -/
theorem pointer_payload_refused (c : PublicationCandidate) (h : c.payloadType = .pointerType)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have hp := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.1
  rw [h] at hp
  cases hp

/-- Fail-closed: a pre-initialized payload is refused. -/
theorem preinitialized_payload_refused (c : PublicationCandidate)
    (h : c.payloadInit = .initialized) (prog : Program) :
    decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have hp := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.2.1
  rw [h] at hp
  cases hp

/-- Fail-closed: a non-static payload is refused. -/
theorem non_static_payload_refused (c : PublicationCandidate)
    (h : c.payloadStorage = .nonStatic) (prog : Program) :
    decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have hp := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.1
  rw [h] at hp
  cases hp

/-- Fail-closed: a publisher body with other than 2 statements (including extra
publisher statements) is refused. -/
theorem extra_publisher_statement_refused (c : PublicationCandidate)
    (h : c.publisherStmtCount ≠ 2) (prog : Program) :
    decidePublicationShape c ≠ .ok prog := by
  intro hOk
  exact h (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.2.2.1

/-- Fail-closed: a consumer body with other than 3 statements (including extra
consumer statements) is refused. -/
theorem extra_consumer_statement_refused (c : PublicationCandidate)
    (h : c.consumerStmtCount ≠ 3) (prog : Program) :
    decidePublicationShape c ≠ .ok prog := by
  intro hOk
  exact h (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.2.2.2.1

/-- Fail-closed: relaxed store order is refused. -/
theorem relaxed_store_refused (c : PublicationCandidate) (h : c.storeOrder = .relaxed)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have ho := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1
  simp [h, storeReleasesBool] at ho

/-- Fail-closed: relaxed load order is refused. -/
theorem relaxed_load_refused (c : PublicationCandidate) (h : c.loadOrder = .relaxed)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have ho := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1
  simp [h, loadAcquiresBool] at ho

/-- Fail-closed: hidden access (inline assembly / alias) is refused. -/
theorem hidden_access_refused (c : PublicationCandidate) (h : c.hasHiddenAccess = true)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have hh := (admitted_shape_invariants c prog hOk).2.2.1
  rw [h] at hh
  cases hh

/-- Fail-closed: extra flag/payload references or internal entry calls are
refused. -/
theorem extra_access_or_call_refused (c : PublicationCandidate)
    (h : c.flagRefCount ≠ 2 ∨ c.payloadRefCount ≠ 2 ∨ c.entryCallCount ≠ 0)
    (prog : Program) : decidePublicationShape c ≠ .ok prog := by
  intro hOk
  have inv := (admitted_shape_invariants c prog hOk).2.2.2.2.2.2.2.2.2.2.2.2.2
  rcases h with h | h | h
  · exact h inv.1
  · exact h inv.2.1
  · exact h inv.2.2.1

/-- Concrete fixture checks: every single-axis out-of-shape mutation of
`canonicalCandidate` refuses with the exact expected `ShapeRefusal`. -/
theorem concrete_out_of_shape_fixtures_refused :
    decidePublicationShape { canonicalCandidate with flagCount := 2 } =
        .error .flagCountMismatch ∧
      decidePublicationShape { canonicalCandidate with payloadType := .structType } =
        .error .payloadMustBeStaticUninitializedInt ∧
      decidePublicationShape { canonicalCandidate with payloadType := .pointerType } =
        .error .payloadMustBeStaticUninitializedInt ∧
      decidePublicationShape { canonicalCandidate with payloadInit := .initialized } =
        .error .payloadMustBeStaticUninitializedInt ∧
      decidePublicationShape { canonicalCandidate with flagStorage := .nonStatic } =
        .error .flagMustBeStatic ∧
      decidePublicationShape { canonicalCandidate with publisherStmtCount := 3 } =
        .error .unsupportedPublisher ∧
      decidePublicationShape { canonicalCandidate with consumerStmtCount := 4 } =
        .error .unsupportedConsumer ∧
      decidePublicationShape { canonicalCandidate with storeOrder := .relaxed } =
        .error .nonSynchronizingOrder ∧
      decidePublicationShape { canonicalCandidate with loadOrder := .relaxed } =
        .error .nonSynchronizingOrder :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.AtomicPublicationShapeBoundary
