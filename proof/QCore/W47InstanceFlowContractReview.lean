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

import QCore.ContractDeferredReview

/-!
# Review of the four instance-flow contracts held for human review (card `W47-INSTANCE-FLOW-CONTRACT-REVIEW`)

Formalizes the fail-closed review-hold and post-review discharge boundary for
the four Fluent Bit instance-flow contracts held in
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_instance.qv`
(after `R131-INSTANCE-CONSTRUCTORS` discharged `flb_input_new` via the
`InstanceRegistry` custody trait):

1. **`flb_create`** (`() -> ptr<mut, u8>`):
   one held clause (`resource_return_owned(nullable)`,
   `acceptable-as-written-after-review`).
2. **`flb_input`** (`(ctx, input, data) -> i32`):
   two bare borrowed clauses (`ctx`, `input`) and two held clauses:
   - `data` (`must-be-rewritten-before-acceptance`: retained in `instance->data`,
     never resolvable by plain unwrapping as `resource_borrowed(data)`), and
   - return (`resource_return_none()`, `acceptable-as-written-after-review`).
3. **`flb_service_set`** (`(ctx, ...) -> i32`):
   bare `ctx` borrowed and return-none, plus one held clause
   (`resource_variadic_data_tail()`, `acceptable-as-written-after-review`).
4. **`flb_config_set_property`** (`(config, k, v) -> i32`):
   bare `k`, `v` borrowed and return-none, plus one held clause
   (`resource_borrowed(config)`, `acceptable-as-written-after-review`).

## What is proved

* **Four-value verdict lattice (`§L21.2`)**: `Safe < Pending < Unknown < Unsafe`
  with monotone join `joinStatus`; `Pending`, `Unknown`, and `Unsafe` never
  collapse to `Safe`.
* **Whole-contract withholding under `resource_review_pending` (`§C06.1`)**:
  a contract carrying any pending clause (regardless of disposition) is
  withheld in full, discharges nothing, and yields `Pending` (never `Safe`)
  even when `RunSyncFacts` discharges the accompanying `resource_loop_owner`
  obligation.
* **`rewrite_before_acceptance` non-unwrapping soundness**:
  a clause marked `mustBeRewrittenBeforeAcceptance` (such as `flb_input`'s
  `data` clause) stays held under plain unwrapping (`unwrapAsWritten`) and
  clears only under an explicit rewrite (`rewriteWithVocabulary`). Resolving
  only one of `flb_input`'s two held clauses leaves the contract withheld.
* **Joint discharge boundary**:
  once a contract's held clauses are validly resolved, `RunSyncFacts`
  discharges the loop-owner site (`SiteDecision.discharged`), and caller
  custody is clean (`AnalysisStatus.safe`), the caller certifies `Safe`.
  Conversely, absent/refused/unresolved loop-owner facts fail closed to
  `Unknown` (never `Safe`), and caller custody violations (such as leaking
  `flb_create`'s owned context or releasing retained `data` before `ctx`)
  remain `Unsafe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_review_hold.rs`
* `crates/qcore-c-gateway/src/legacy_verdict.rs`
* `crates/qcore-c-gateway/src/loop_owner_instance.rs`
* `crates/qcore-c-gateway/tests/w47_instance_flow_contract_review.rs`
-/

namespace QCore.W47InstanceFlowContractReview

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

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

theorem joinStatus_pending_never_safe (a : AnalysisStatus) :
    joinStatus a .pending ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_absorbs (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

/-! ## 2. The four held instance-flow contracts and review dispositions -/

/-- The four Fluent Bit instance-flow contracts still held for human review
    in `fluent_bit/input_instance.qv` after `R131-INSTANCE-CONSTRUCTORS`. -/
inductive InstanceFlowCallee where
  | flbCreate
  | flbInput
  | flbServiceSet
  | flbConfigSetProperty
  deriving DecidableEq, Repr

/-- Mirror of `qcore_schemas::contract::ReviewDisposition` (`§C06.1`). -/
inductive ReviewDisposition where
  | acceptableAsWrittenAfterReview
  | mustBeRewrittenBeforeAcceptance
  deriving DecidableEq, Repr

/-- Clause-level review state: either bare (no review marker) or wrapped in
    `resource_review_pending` with a `ReviewDisposition`. -/
inductive ClauseReview where
  | bare
  | pending (disposition : ReviewDisposition)
  deriving DecidableEq, Repr

/-- Action attempted during human review of one held clause. -/
inductive ReviewAction where
  /-- Leave the clause held as-is. -/
  | keepHeld
  /-- Unwrap `resource_review_pending(...)` without rewriting the clause text. -/
  | unwrapAsWritten
  /-- Rewrite the clause using an expressive vocabulary (e.g., `resource_retained_by`). -/
  | rewriteWithVocabulary
  deriving DecidableEq, Repr

/-- Whether a review action legally clears a single clause's review hold.
    A clause marked `mustBeRewrittenBeforeAcceptance` is NEVER cleared by
    `unwrapAsWritten`; only `rewriteWithVocabulary` resolves it. -/
def applyReviewAction (cr : ClauseReview) (act : ReviewAction) : ClauseReview :=
  match cr, act with
  | .bare, _ => .bare
  | .pending _, .keepHeld => cr
  | .pending .acceptableAsWrittenAfterReview, .unwrapAsWritten => .bare
  | .pending .mustBeRewrittenBeforeAcceptance, .unwrapAsWritten =>
      .pending .mustBeRewrittenBeforeAcceptance
  | .pending _, .rewriteWithVocabulary => .bare

/-- Whether a single clause is still pending human review. -/
def clauseIsPending : ClauseReview → Bool
  | .bare => false
  | .pending _ => true

/-- A contract declaration modeled as its list of clause review states. -/
structure InstanceFlowContract where
  callee : InstanceFlowCallee
  clauses : List ClauseReview
  deriving DecidableEq, Repr

/-- Whole-contract withholding (`§C06.1`): a declaration is withheld iff any
    of its clauses is still `pending`. -/
def contractWithheld (c : InstanceFlowContract) : Bool :=
  c.clauses.any clauseIsPending

/-- Number of held clauses in a contract declaration. -/
def heldClauseCount (c : InstanceFlowContract) : Nat :=
  (c.clauses.filter clauseIsPending).length

/-- Whether a contract carries at least one `mustBeRewrittenBeforeAcceptance`
    clause. -/
def hasRewriteBeforeAcceptance (c : InstanceFlowContract) : Bool :=
  c.clauses.any (fun cr => cr == .pending .mustBeRewrittenBeforeAcceptance)

/-- The four pinned initial declarations in `fluent_bit/input_instance.qv`. -/
def initialContract : InstanceFlowCallee → InstanceFlowContract
  | .flbCreate =>
      { callee := .flbCreate
        clauses := [.pending .acceptableAsWrittenAfterReview] }
  | .flbInput =>
      { callee := .flbInput
        clauses :=
          [ .bare -- ctx: resource_borrowed(ctx)
          , .bare -- input: resource_borrowed(input)
          , .pending .mustBeRewrittenBeforeAcceptance -- data: retained, not borrowed
          , .pending .acceptableAsWrittenAfterReview  -- return: P-HEAD-INSTANCE
          ] }
  | .flbServiceSet =>
      { callee := .flbServiceSet
        clauses :=
          [ .bare -- ctx: resource_borrowed(ctx)
          , .pending .acceptableAsWrittenAfterReview -- variadic tail
          , .bare -- return: resource_return_none()
          ] }
  | .flbConfigSetProperty =>
      { callee := .flbConfigSetProperty
        clauses :=
          [ .pending .acceptableAsWrittenAfterReview -- config: key-dependent effects
          , .bare -- k: resource_borrowed(k)
          , .bare -- v: resource_borrowed(v)
          , .bare -- return: resource_return_none()
          ] }

/-- All four held instance-flow contracts in `fluent_bit/input_instance.qv`. -/
def allFourInitialContracts : List InstanceFlowContract :=
  [ initialContract .flbCreate
  , initialContract .flbInput
  , initialContract .flbServiceSet
  , initialContract .flbConfigSetProperty
  ]

/-- Bridge to `QCore.ContractDeferredReview.Declaration`: each clause maps to
    a `Clause Unit` whose `deferred` bit is `clauseIsPending`. -/
def toDeferredDeclaration (c : InstanceFlowContract) :
    QCore.ContractDeferredReview.Declaration Unit where
  clauses := c.clauses.map (fun cr =>
    { discharges := fun _ => true
      accuses := fun _ => false
      deferred := clauseIsPending cr })
  contractDeferred := false

theorem toDeferredDeclaration_pending_eq (c : InstanceFlowContract) :
    (toDeferredDeclaration c).pending = contractWithheld c := by
  simp [toDeferredDeclaration, QCore.ContractDeferredReview.Declaration.pending,
    contractWithheld, List.any_map, Function.comp_def]

/-! ## 3. Loop-owner facts (`RunSyncFacts`) and combined caller verdict -/

/-- Mirror of `Option SiteDecision` for a `resource_loop_owner` operation
    paired with an instance-flow call. -/
inductive LoopOwnerFact where
  /-- Per-unit analysis with no `RunSyncFacts` installed. -/
  | absent
  /-- `RunSyncFacts` marks the `(caller, callee)` site `Discharged`. -/
  | discharged
  /-- `RunSyncFacts` marks the site `Refused` (cross-thread call). -/
  | refused
  /-- `RunSyncFacts` marks the site `Unresolved`. -/
  | unresolved
  deriving DecidableEq, Repr

/-- Verdict contributed by the `resource_loop_owner` check alone. -/
def loopOwnerStatus : LoopOwnerFact → AnalysisStatus
  | .discharged => .safe
  | .absent => .unknown
  | .refused => .unknown
  | .unresolved => .unknown

/-- Verdict contributed by calling an instance-flow contract `c`:
    * If `c` is withheld (`resource_review_pending` on any clause), the call
      site is rewritten to `qcore_review_pending__<callee>` and contributes
      `AnalysisStatus.pending` (`awaiting-human-review`).
    * Otherwise, the reviewed contract applies and contributes `custodyStatus`
      (e.g., `safe` when custody and retention obligations hold, `unsafe_` when
      the caller leaks an owned context or releases retained `data` early). -/
def instanceCallStatus (c : InstanceFlowContract) (custodyStatus : AnalysisStatus) :
    AnalysisStatus :=
  if contractWithheld c then .pending else custodyStatus

/-- Combined verdict of a caller invoking an instance-flow contract `c`
    alongside a `resource_loop_owner` operation governed by `fact`. -/
def combinedCallerStatus (c : InstanceFlowContract) (custodyStatus : AnalysisStatus)
    (fact : LoopOwnerFact) : AnalysisStatus :=
  joinStatus (instanceCallStatus c custodyStatus) (loopOwnerStatus fact)

/-! ## 4. Fail-closed review-hold and rewrite-before-acceptance theorems -/

/-- Every one of the four initial instance-flow contracts is withheld while
    its `resource_review_pending` clauses remain. -/
theorem all_four_initial_contracts_withheld (callee : InstanceFlowCallee) :
    contractWithheld (initialContract callee) = true := by
  cases callee <;> rfl

/-- The four initial contracts hold exactly 5 clauses in total
    (1 + 2 + 1 + 1 = 5), matching `W47-INSTANCE-FLOW-CONTRACT-REVIEW`. -/
theorem total_initial_held_clauses_is_five :
    (allFourInitialContracts.map heldClauseCount).foldl (· + ·) 0 = 5 := rfl

/-- Among the four remaining held contracts, `flb_input` carries the sole
    `rewrite_before_acceptance` marker (its retained `data` parameter). -/
theorem only_flb_input_requires_rewrite_before_acceptance (callee : InstanceFlowCallee) :
    hasRewriteBeforeAcceptance (initialContract callee) = (callee == .flbInput) := by
  cases callee <;> rfl

/-- Any contract with at least one pending clause is withheld and discharges
    nothing in `QCore.ContractDeferredReview`. -/
theorem withheld_contract_discharges_nothing (c : InstanceFlowContract)
    (h : contractWithheld c = true) :
    (toDeferredDeclaration c).applied = none ∧
    (toDeferredDeclaration c).discharges () = false := by
  have hp : (toDeferredDeclaration c).pending = true := by
    rw [toDeferredDeclaration_pending_eq]
    exact h
  exact ⟨by simp [QCore.ContractDeferredReview.Declaration.applied, hp],
    (QCore.ContractDeferredReview.a_pending_declaration_contributes_nothing
      (toDeferredDeclaration c) hp ()).1⟩

/-- While a contract is withheld, calling it yields `Pending` (never `Safe`),
    even when `RunSyncFacts` discharges the loop-owner obligation and caller
    custody is clean. -/
theorem withheld_contract_never_safe (c : InstanceFlowContract)
    (custodyStatus : AnalysisStatus) (fact : LoopOwnerFact)
    (h : contractWithheld c = true) :
    combinedCallerStatus c custodyStatus fact ≠ .safe := by
  simp only [combinedCallerStatus, instanceCallStatus, h, ↓reduceIte]
  rw [joinStatus_comm]
  exact joinStatus_pending_never_safe (loopOwnerStatus fact)

/-- While a contract is withheld and loop-owner facts are discharged, the
    caller's verdict is exactly `Pending` (`awaiting-human-review`). -/
theorem withheld_contract_with_discharged_loop_owner_is_pending
    (c : InstanceFlowContract) (custodyStatus : AnalysisStatus)
    (h : contractWithheld c = true) :
    combinedCallerStatus c custodyStatus .discharged = .pending := by
  simp [combinedCallerStatus, instanceCallStatus, h, loopOwnerStatus, joinStatus_safe_right]

/-- Plain unwrapping (`unwrapAsWritten`) never clears a clause marked
    `mustBeRewrittenBeforeAcceptance`. -/
theorem unwrap_never_clears_rewrite_before_acceptance :
    clauseIsPending
      (applyReviewAction (.pending .mustBeRewrittenBeforeAcceptance) .unwrapAsWritten) = true := rfl

/-- Applying `unwrapAsWritten` to every clause of `flb_input` leaves it
    withheld and non-`Safe`, because its `data` clause requires rewriting. -/
def plainUnwrapAll (c : InstanceFlowContract) : InstanceFlowContract :=
  { c with clauses := c.clauses.map (fun cr => applyReviewAction cr .unwrapAsWritten) }

theorem plain_unwrap_keeps_flb_input_withheld :
    contractWithheld (plainUnwrapAll (initialContract .flbInput)) = true := rfl

theorem plain_unwrap_flb_input_never_safe (custodyStatus : AnalysisStatus)
    (fact : LoopOwnerFact) :
    combinedCallerStatus (plainUnwrapAll (initialContract .flbInput)) custodyStatus fact ≠ .safe :=
  withheld_contract_never_safe _ custodyStatus fact plain_unwrap_keeps_flb_input_withheld

/-- Partial review of `flb_input` (rewriting `data` but keeping the return
    clause held) still withholds the whole contract. -/
def flbInputPartialReview : InstanceFlowContract :=
  { callee := .flbInput
    clauses :=
      [ .bare
      , .bare
      , applyReviewAction (.pending .mustBeRewrittenBeforeAcceptance) .rewriteWithVocabulary
      , applyReviewAction (.pending .acceptableAsWrittenAfterReview) .keepHeld
      ] }

theorem partial_review_flb_input_still_withheld :
    contractWithheld flbInputPartialReview = true := rfl

/-! ## 5. Post-review discharge and loop-owner / custody controls -/

/-- Validly reviewed contract: every held clause cleared via
    `rewriteWithVocabulary` (or `unwrapAsWritten` for plain markers). -/
def reviewedContract (callee : InstanceFlowCallee) : InstanceFlowContract :=
  let init := initialContract callee
  { init with clauses := init.clauses.map (fun cr => applyReviewAction cr .rewriteWithVocabulary) }

theorem reviewed_contract_not_withheld (callee : InstanceFlowCallee) :
    contractWithheld (reviewedContract callee) = false := by
  cases callee <;> rfl

/-- Positive control: once reviewed, with clean custody (`safe`) and
    discharged loop-owner facts (`discharged`), every one of the four
    instance-flow contracts certifies `Safe`. -/
theorem reviewed_with_discharged_loop_owner_and_clean_custody_is_safe
    (callee : InstanceFlowCallee) :
    combinedCallerStatus (reviewedContract callee) .safe .discharged = .safe := by
  cases callee <;> rfl

/-- Negative control: even after review, absent, refused, or unresolved
    loop-owner facts fail closed to `Unknown` (never `Safe`). -/
theorem reviewed_without_discharged_loop_owner_never_safe
    (callee : InstanceFlowCallee) (custodyStatus : AnalysisStatus)
    (fact : LoopOwnerFact) (h : fact ≠ .discharged) :
    combinedCallerStatus (reviewedContract callee) custodyStatus fact ≠ .safe := by
  cases fact with
  | discharged => exact absurd rfl h
  | absent =>
      simp only [combinedCallerStatus, loopOwnerStatus]
      exact joinStatus_unknown_never_safe _
  | refused =>
      simp only [combinedCallerStatus, loopOwnerStatus]
      exact joinStatus_unknown_never_safe _
  | unresolved =>
      simp only [combinedCallerStatus, loopOwnerStatus]
      exact joinStatus_unknown_never_safe _

/-- Custody control: once reviewed, a caller custody violation (`unsafe_`,
    e.g., leaking `flb_create`'s owned context or releasing `data` while
    retained by `ctx`) remains `Unsafe` regardless of loop-owner facts. -/
theorem reviewed_with_custody_violation_is_unsafe
    (callee : InstanceFlowCallee) (fact : LoopOwnerFact) :
    combinedCallerStatus (reviewedContract callee) .unsafe_ fact = .unsafe_ := by
  have h := reviewed_contract_not_withheld callee
  simp only [combinedCallerStatus, instanceCallStatus, h, Bool.false_eq_true, ↓reduceIte]
  rw [joinStatus_comm]
  exact joinStatus_unsafe_absorbs (loopOwnerStatus fact)

/-- Necessary and sufficient characterization of `Safe` certification:
    a caller certifies `Safe` iff the contract is not withheld, caller custody
    is `safe`, and loop-owner facts are `discharged`. -/
theorem combined_safe_iff (c : InstanceFlowContract)
    (custodyStatus : AnalysisStatus) (fact : LoopOwnerFact) :
    combinedCallerStatus c custodyStatus fact = .safe ↔
      contractWithheld c = false ∧ custodyStatus = .safe ∧ fact = .discharged := by
  constructor
  · intro hsafe
    by_cases hw : contractWithheld c = true
    · exact absurd hsafe (withheld_contract_never_safe c custodyStatus fact hw)
    · have hwFalse : contractWithheld c = false := by
        cases h' : contractWithheld c
        · rfl
        · exact absurd h' hw
      simp only [combinedCallerStatus, instanceCallStatus, hwFalse, Bool.false_eq_true,
        ↓reduceIte] at hsafe
      cases custodyStatus <;> cases fact <;> simp [loopOwnerStatus, joinStatus, statusRank] at hsafe
      exact ⟨hwFalse, rfl, rfl⟩
  · rintro ⟨hwFalse, rfl, rfl⟩
    simp [combinedCallerStatus, instanceCallStatus, hwFalse, loopOwnerStatus, joinStatus_safe_left]

/-! ## 6. Concrete conformance witness -/

/-- Bundled witness covering all four held instance-flow contracts
    (`flb_create`, `flb_input`, `flb_service_set`, `flb_config_set_property`)
    under held vs reviewed states and loop-owner facts. -/
theorem concrete_w47_instance_flow_contract_review_witness :
    -- All four initial contracts are withheld -> Pending even with discharged loop-owner facts.
    combinedCallerStatus (initialContract .flbCreate) .safe .discharged = .pending ∧
    combinedCallerStatus (initialContract .flbInput) .safe .discharged = .pending ∧
    combinedCallerStatus (initialContract .flbServiceSet) .safe .discharged = .pending ∧
    combinedCallerStatus (initialContract .flbConfigSetProperty) .safe .discharged = .pending ∧
    -- Plain unwrapping never clears flb_input's rewrite_before_acceptance clause.
    combinedCallerStatus (plainUnwrapAll (initialContract .flbInput)) .safe .discharged = .pending ∧
    -- Reviewed contracts with discharged loop-owner facts and clean custody certify Safe.
    combinedCallerStatus (reviewedContract .flbCreate) .safe .discharged = .safe ∧
    combinedCallerStatus (reviewedContract .flbInput) .safe .discharged = .safe ∧
    combinedCallerStatus (reviewedContract .flbServiceSet) .safe .discharged = .safe ∧
    combinedCallerStatus (reviewedContract .flbConfigSetProperty) .safe .discharged = .safe ∧
    -- Reviewed contracts without discharged loop-owner facts fail closed to Unknown.
    combinedCallerStatus (reviewedContract .flbCreate) .safe .absent = .unknown ∧
    combinedCallerStatus (reviewedContract .flbInput) .safe .refused = .unknown ∧
    combinedCallerStatus (reviewedContract .flbServiceSet) .safe .unresolved = .unknown ∧
    -- Reviewed contracts preserve custody violations as Unsafe.
    combinedCallerStatus (reviewedContract .flbCreate) .unsafe_ .discharged = .unsafe_ := by
  decide

end QCore.W47InstanceFlowContractReview
