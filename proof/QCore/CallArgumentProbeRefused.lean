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
# Call-argument probe refusal boundary (card `W44-CALL-ARGUMENT-PROBE-REFUSED`)

Formalizes the fail-closed conformance boundary for
`W44-CALL-ARGUMENT-PROBE-REFUSED`: when individual call actuals are admitted
by the typed call-argument recogniser, the gateway re-classifies the whole
statement under a temporary probe (`Parser::probe_call_arguments`). If the
statement-level probe classification still refuses — because another actual or
the destination still reads memory, the destination is inexact, there are
excess actuals with no declared variadic data tail, a nested call is refused,
an owned result is discarded, an unmodeled formal expression remains, the
callee is indirect or variadic without a tail, no admitted candidate was used,
or a release/minted position check fails — the gateway MUST:

1. Keep the original lexical-gate refusal (`Unknown`, never `Safe`).
2. Restore the saved pre-probe parser state (`restore_probe_state`).

Conversely, when both actual-argument admission and statement-level probe
classification succeed (a plain contracted call with an exact destination or
an `ElementStore` wrapping a contracted call) and all transfer obligations
discharge, the statement is admitted and certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_call_argument_access.rs`
  (`Parser::probe_call_arguments`, `Parser::call_argument_access`,
  `destination_is_exact`, `minted_positions_borrowed`)
* `crates/qcore-c-gateway/src/legacy_classify.rs`
  (`classify_simple_base` excess-actual, discarded-owned-result,
  nested-call, and unmodeled-formal-expression refusals)
-/

namespace QCore.CallArgumentProbeRefused

/-! ## 1. Statement-level probe inputs, refusal reasons, and decisions -/

/-- Shape of the assignment destination named by the re-classified call,
    mirroring `destination_is_exact` in `legacy_call_argument_access.rs`. -/
inductive DestinationShape where
  /-- No destination (void call or discarded non-owned result). -/
  | none
  /-- Plain local variable or declaration with no memory access. -/
  | plainLocal
  /-- Out-slot `*name` matching the classified destination. -/
  | derefOutSlot
  /-- Canonical place (`p->f`) matching the entire left-hand side. -/
  | exactPlace
  /-- Unmodeled or misnamed memory-reading destination (e.g. `arr[i] = ...`,
      `u->out = ...`, or suffix place mismatch). -/
  | unmodeledAccess
  deriving DecidableEq, Repr

/-- Exactness predicate mirroring `destination_is_exact`. -/
def destinationIsExact : DestinationShape → Bool
  | .none => true
  | .plainLocal => true
  | .derefOutSlot => true
  | .exactPlace => true
  | .unmodeledAccess => false

/-- Reason the statement-level probe refused, keeping the original gate
    refusal fail-closed. -/
inductive ProbeRefusalReason where
  | notGateRefusal
  | containsBraces
  | readsDescriptor
  | noAdmittedCandidate
  | noCandidateUsed
  | anotherActualReadsMemory
  | destinationReadsMemory
  | inexactDestination
  | excessActualsNoTail
  | nestedCall
  | discardedOwnedResult
  | unmodeledFormalExpression
  | indirectOrVariadicCallee
  | nonCallStatement
  | elementStoreWithoutCall
  | releasePositionNotRewritable
  | mintedPositionNotBorrowed
  deriving DecidableEq, Repr

/-- Result of re-classifying the statement (`classify_simple`) with candidate
    actuals temporarily admitted in `ArgumentProbe`. -/
inductive ProbeClassification where
  /-- Re-classified to `LegacyInstruction::ContractCall`. -/
  | contractCall
      (destination : DestinationShape)
      (releasedRewritable : Bool)
      (mintedBorrowed : Bool)
  /-- Re-classified to `LegacyInstruction::ElementStore`. -/
  | elementStore
      (hasCall : Bool)
      (releasedRewritable : Bool)
      (mintedBorrowed : Bool)
  /-- Re-classification still refused at the gate or classifier. -/
  | refused (reason : ProbeRefusalReason)
  deriving DecidableEq, Repr

/-- Abstract parser probe state (e.g. site counters saved by `probe_state`
    and restored by `restore_probe_state` on refusal). -/
structure ProbeState where
  siteCounter : Nat
  deriving DecidableEq, Repr

/-- Whole-statement gate decision returned by `probe_call_arguments`. -/
inductive GateDecision where
  /-- Probe succeeded: lower to `IndirectScalarAccess` + `ArgumentReads` + call. -/
  | admittedLowered
  /-- Probe refused: keep the original lexical-gate refusal byte for byte. -/
  | keptOriginalRefusal (reason : ProbeRefusalReason)
  deriving DecidableEq, Repr

/-- Coarse analysis verdict for a statement under this boundary model. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-! ## 2. Probe admission and verdict functions -/

/-- Pure model of `Parser::probe_call_arguments`.

    Given the pre-probe guard flags, the result of re-classifying the statement
    with admitted candidate actuals, the saved pre-probe state, and the state
    after re-classification, returns the gate decision and resulting probe
    state. On any refusal, `savedState` is restored verbatim. -/
def runProbe
    (isGateRefusal : Bool)
    (hasBraces : Bool)
    (readsDescriptor : Bool)
    (hasAdmittedCandidate : Bool)
    (usedAnyCandidate : Bool)
    (reclassified : ProbeClassification)
    (savedState : ProbeState)
    (afterClassifyState : ProbeState) : GateDecision × ProbeState :=
  if !isGateRefusal then
    (.keptOriginalRefusal .notGateRefusal, savedState)
  else if hasBraces then
    (.keptOriginalRefusal .containsBraces, savedState)
  else if readsDescriptor then
    (.keptOriginalRefusal .readsDescriptor, savedState)
  else if !hasAdmittedCandidate then
    (.keptOriginalRefusal .noAdmittedCandidate, savedState)
  else if !usedAnyCandidate then
    (.keptOriginalRefusal .noCandidateUsed, savedState)
  else
    match reclassified with
    | .contractCall dest releasedRewritable mintedBorrowed =>
      if !destinationIsExact dest then
        (.keptOriginalRefusal .inexactDestination, savedState)
      else if !releasedRewritable then
        (.keptOriginalRefusal .releasePositionNotRewritable, savedState)
      else if !mintedBorrowed then
        (.keptOriginalRefusal .mintedPositionNotBorrowed, savedState)
      else
        (.admittedLowered, afterClassifyState)
    | .elementStore hasCall releasedRewritable mintedBorrowed =>
      if !hasCall then
        (.keptOriginalRefusal .elementStoreWithoutCall, savedState)
      else if !releasedRewritable then
        (.keptOriginalRefusal .releasePositionNotRewritable, savedState)
      else if !mintedBorrowed then
        (.keptOriginalRefusal .mintedPositionNotBorrowed, savedState)
      else
        (.admittedLowered, afterClassifyState)
    | .refused reason =>
      (.keptOriginalRefusal reason, savedState)

/-- Fail-closed verdict mapping for a statement decision.

    A kept refusal always yields `Verdict.unknown` (never `Verdict.safe`),
    regardless of whether per-actual obligations would otherwise discharge. -/
def statementVerdict (decision : GateDecision) (obligationsDischarged : Bool) : Verdict :=
  match decision with
  | .admittedLowered => if obligationsDischarged then .safe else .unknown
  | .keptOriginalRefusal _ => .unknown

/-! ## 3. Core fail-closed and state-restoration theorems -/

/-- Any kept refusal yields `Verdict.unknown`. -/
theorem keptRefusal_verdict_unknown
    (reason : ProbeRefusalReason) (ob : Bool) :
    statementVerdict (.keptOriginalRefusal reason) ob = .unknown := rfl

/-- Any kept refusal is never `Verdict.safe`. -/
theorem keptRefusal_never_safe
    (reason : ProbeRefusalReason) (ob : Bool) :
    statementVerdict (.keptOriginalRefusal reason) ob ≠ .safe := by
  simp [statementVerdict]

/-- Whenever `runProbe` refuses, the returned `ProbeState` equals `savedState`
    (no leaked counter mutation from the failed re-classification). -/
theorem refused_probe_restores_state
    (isGateRefusal hasBraces readsDescriptor hasAdmittedCandidate usedAnyCandidate : Bool)
    (reclassified : ProbeClassification)
    (savedState afterClassifyState : ProbeState)
    (reason : ProbeRefusalReason)
    (hRef : (runProbe isGateRefusal hasBraces readsDescriptor hasAdmittedCandidate
              usedAnyCandidate reclassified savedState afterClassifyState).1
            = .keptOriginalRefusal reason) :
    (runProbe isGateRefusal hasBraces readsDescriptor hasAdmittedCandidate
      usedAnyCandidate reclassified savedState afterClassifyState).2 = savedState := by
  unfold runProbe at hRef ⊢
  cases isGateRefusal <;> simp_all
  cases hasBraces <;> simp_all
  cases readsDescriptor <;> simp_all
  cases hasAdmittedCandidate <;> simp_all
  cases usedAnyCandidate <;> simp_all
  cases reclassified with
  | contractCall dest rel minted =>
    cases hDest : destinationIsExact dest <;> cases rel <;> cases minted <;> simp_all
  | elementStore hasCall rel minted =>
    cases hasCall <;> cases rel <;> cases minted <;> simp_all
  | refused r =>
    simp_all

/-- Even when individual actuals are admitted and used, any statement-level
    refusal keeps the original refusal, restores `savedState`, and yields
    `Verdict.unknown` (never `Verdict.safe`). -/
theorem admitted_actuals_with_refused_probe_stays_unknown
    (reason : ProbeRefusalReason)
    (savedState afterClassifyState : ProbeState)
    (ob : Bool) :
    let res := runProbe true false false true true (.refused reason) savedState afterClassifyState
    res = (.keptOriginalRefusal reason, savedState) ∧
    statementVerdict res.1 ob = .unknown ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-! ## 4. Named refusal-shape theorems (matching the card's residual classes) -/

/-- Another actual still reads unmodeled memory -> stays `Unknown`. -/
theorem another_actual_reads_memory_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .anotherActualReadsMemory) savedState afterClassifyState
    res = (.keptOriginalRefusal .anotherActualReadsMemory, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- Destination still reads unmodeled memory -> stays `Unknown`. -/
theorem destination_reads_memory_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .destinationReadsMemory) savedState afterClassifyState
    res = (.keptOriginalRefusal .destinationReadsMemory, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- A `ContractCall` whose destination is inexact (`unmodeledAccess`) is
    refused even if actuals were admitted and used. -/
theorem inexact_destination_refused
    (rel minted : Bool) (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.contractCall .unmodeledAccess rel minted) savedState afterClassifyState
    res = (.keptOriginalRefusal .inexactDestination, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, destinationIsExact, statementVerdict]

/-- Excess actuals with no declared variadic data tail -> stays `Unknown`. -/
theorem excess_actuals_no_tail_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .excessActualsNoTail) savedState afterClassifyState
    res = (.keptOriginalRefusal .excessActualsNoTail, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- A refused nested call beside an admitted actual -> stays `Unknown`. -/
theorem nested_call_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .nestedCall) savedState afterClassifyState
    res = (.keptOriginalRefusal .nestedCall, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- A discarded owned result with an admitted actual -> stays `Unknown`. -/
theorem discarded_owned_result_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .discardedOwnedResult) savedState afterClassifyState
    res = (.keptOriginalRefusal .discardedOwnedResult, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- An unmodeled formal expression beside an admitted actual -> stays `Unknown`. -/
theorem unmodeled_formal_expr_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .unmodeledFormalExpression) savedState afterClassifyState
    res = (.keptOriginalRefusal .unmodeledFormalExpression, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- An indirect or unmodeled variadic callee -> stays `Unknown`. -/
theorem indirect_or_variadic_callee_refused
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.refused .indirectOrVariadicCallee) savedState afterClassifyState
    res = (.keptOriginalRefusal .indirectOrVariadicCallee, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- If no admitted candidate was actually used by the re-classification,
    the probe refuses and restores `savedState`. -/
theorem unused_candidate_refused
    (reclassified : ProbeClassification)
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true false reclassified savedState afterClassifyState
    res = (.keptOriginalRefusal .noCandidateUsed, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- An `ElementStore` with `call = None` is refused fail-closed. -/
theorem element_store_without_call_refused
    (rel minted : Bool) (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.elementStore false rel minted) savedState afterClassifyState
    res = (.keptOriginalRefusal .elementStoreWithoutCall, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- A non-rewritable release position refuses fail-closed. -/
theorem non_rewritable_release_refused
    (dest : DestinationShape) (hDest : destinationIsExact dest = true)
    (minted : Bool) (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.contractCall dest false minted) savedState afterClassifyState
    res = (.keptOriginalRefusal .releasePositionNotRewritable, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, hDest, statementVerdict]

/-- A minted-name actual that ceased to sit at a `Borrowed` position refuses
    fail-closed (`minted_positions_borrowed`). -/
theorem non_borrowed_minted_refused
    (dest : DestinationShape) (hDest : destinationIsExact dest = true)
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false false true true
      (.contractCall dest true false) savedState afterClassifyState
    res = (.keptOriginalRefusal .mintedPositionNotBorrowed, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, hDest, statementVerdict]

/-- A statement reading a tracked descriptor is never probed. -/
theorem descriptor_read_refused
    (hasAdmitted usedAny : Bool) (reclassified : ProbeClassification)
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true false true hasAdmitted usedAny reclassified savedState afterClassifyState
    res = (.keptOriginalRefusal .readsDescriptor, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-- A statement containing braces (e.g. GNU statement expression) is never probed. -/
theorem braces_refused
    (readsDesc hasAdmitted usedAny : Bool) (reclassified : ProbeClassification)
    (savedState afterClassifyState : ProbeState) (ob : Bool) :
    let res := runProbe true true readsDesc hasAdmitted usedAny reclassified savedState afterClassifyState
    res = (.keptOriginalRefusal .containsBraces, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runProbe, statementVerdict]

/-! ## 5. Exact admission characterization and positive controls -/

/-- Exact necessary and sufficient condition for a `contractCall` probe to
    return `GateDecision.admittedLowered`. -/
theorem admitted_contract_call_iff
    (isGateRefusal hasBraces readsDescriptor hasAdmittedCandidate usedAnyCandidate : Bool)
    (dest : DestinationShape) (rel minted : Bool)
    (savedState afterClassifyState : ProbeState) :
    (runProbe isGateRefusal hasBraces readsDescriptor hasAdmittedCandidate usedAnyCandidate
      (.contractCall dest rel minted) savedState afterClassifyState).1 = .admittedLowered ↔
    isGateRefusal = true ∧
    hasBraces = false ∧
    readsDescriptor = false ∧
    hasAdmittedCandidate = true ∧
    usedAnyCandidate = true ∧
    destinationIsExact dest = true ∧
    rel = true ∧
    minted = true := by
  unfold runProbe
  cases isGateRefusal <;> cases hasBraces <;> cases readsDescriptor <;>
    cases hasAdmittedCandidate <;> cases usedAnyCandidate <;>
    cases hDest : destinationIsExact dest <;> cases rel <;> cases minted <;>
    simp [hDest]

/-- Positive control: admitted actuals in a plain contracted call statement
    (no destination or plain local destination) certify `Safe` when obligations
    discharge. -/
theorem plain_contracted_call_admitted_and_safe
    (dest : DestinationShape)
    (hDest : dest = .none ∨ dest = .plainLocal)
    (savedState afterClassifyState : ProbeState) :
    let res := runProbe true false false true true
      (.contractCall dest true true) savedState afterClassifyState
    res = (.admittedLowered, afterClassifyState) ∧
    statementVerdict res.1 true = .safe := by
  rcases hDest with rfl | rfl <;> simp [runProbe, destinationIsExact, statementVerdict]

/-- Positive control: admitted actuals in an `ElementStore` wrapping a
    contracted call certify `Safe` when obligations discharge. -/
theorem element_store_with_call_admitted_and_safe
    (savedState afterClassifyState : ProbeState) :
    let res := runProbe true false false true true
      (.elementStore true true true) savedState afterClassifyState
    res = (.admittedLowered, afterClassifyState) ∧
    statementVerdict res.1 true = .safe := by
  simp [runProbe, statementVerdict]

/-- Even when the probe admits and lowers a statement, undischarged transfer
    obligations stay fail-closed (`Verdict.unknown`, never `Verdict.safe`). -/
theorem admitted_with_undischarged_obligations_stays_unknown :
    statementVerdict .admittedLowered false = .unknown ∧
    statementVerdict .admittedLowered false ≠ .safe := by
  simp [statementVerdict]

end QCore.CallArgumentProbeRefused
