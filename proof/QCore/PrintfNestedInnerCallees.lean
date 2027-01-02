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
# Printf-family variadic nested inner-callee boundary (card `W44-PRINTF-NESTED-INNER-CALLEES`)

Formalizes the fail-closed conformance boundary for
`W44-PRINTF-NESTED-INNER-CALLEES`: when a variadic printf-family call
(carrying `resource_variadic_data_tail()`) receives a nested inner call in a
variadic data argument — either as the whole variadic argument
(`fprintf(fp, "%s", inner(x))`) or inside a larger scalar expression
(`fprintf(fp, "%d", !(inner(x) == 0))`, `snprintf(buf, n, "%d", inner(x) + 1)`) —
the gateway MUST:

1. Refuse fail-closed (`Unknown`, never `Safe`) and restore saved pre-probe
   state whenever the inner callee has no contract in force (premise N3 /
   `Refusal::Uncontracted`), is indirect, carries a container effect, returns a
   non-`None` custody result (premise N6), takes a non-`Borrowed` parameter
   (premise N7), fails arity or inner-actual checks (premise N9), sits inside
   an unmodeled wrapper expression, or fails CG05 footprint commutativity.
2. Admit the call and certify `Safe` (when transfer obligations discharge) when
   the outer printf-like callee declares `resource_variadic_data_tail()` and
   the inner callee is contracted with `resource_return_none()`, all
   `Borrowed` parameters, no container effect, valid inner actuals, and
   commuting footprints (via O04-TRACE for whole-argument calls, or via
   CG05-NESTED-CALL-EFFECTS for scalar expression-wrapped calls).

Corresponds to:
* `crates/qcore-c-gateway/src/variadic_nested.rs` (`admitted_nested_calls`)
* `crates/qcore-c-gateway/src/nested_call_effects.rs` (`read`, `Reader::call`, `Reader::data`)
* `crates/qcore-c-gateway/src/legacy_nested_call.rs` (`Parser::nested_call_statement`)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (nested-call and variadic-tail gates)
-/

namespace QCore.PrintfNestedInnerCallees

/-! ## 1. Contract vocabulary and call-site shapes -/

/-- Parameter custody mode for an inner callee. -/
inductive ParamMode where
  | borrowed
  | custody
  deriving DecidableEq, Repr

/-- Return custody mode for an inner callee. -/
inductive ResultMode where
  | none
  | owned
  | reallocated
  | removed
  deriving DecidableEq, Repr

/-- Contract summary of an inner callee. -/
structure InnerContract where
  result : ResultMode
  params : List ParamMode
  hasContainerEffect : Bool
  deriving DecidableEq, Repr

/-- A parameter list is all-borrowed when every parameter has mode `borrowed`. -/
def allBorrowed (params : List ParamMode) : Bool :=
  params.all (fun m => decide (m = .borrowed))

/-- Premises N6 & N7 plus container-effect exclusion: the inner callee's
    declared custody effect is the identity on the abstract state. -/
def InnerContract.isNeutral (c : InnerContract) : Bool :=
  decide (c.result = .none) && allBorrowed c.params && !c.hasContainerEffect

/-- Outer printf-family call metadata. -/
structure OuterPrintfCall where
  hasContract : Bool
  hasVariadicDataTail : Bool
  arityValid : Bool
  deriving DecidableEq, Repr

/-- Syntactic position of the nested inner call inside the variadic data argument. -/
inductive VariadicArgShape where
  /-- Whole variadic data argument: `printf("%s", inner(x))`. -/
  | wholeCall
  /-- Inner call embedded inside a larger scalar expression (cast, arithmetic,
      comparison, logical negation): `printf("%d", !(inner(x) == 0))`.
      `dataWrapperValid` records whether CG03's data reading accepts the
      surrounding expression with the inner call replaced by a scalar literal. -/
  | exprWrappedCall (dataWrapperValid : Bool)
  deriving DecidableEq, Repr

/-- Complete description of a nested inner call in a variadic printf-family argument. -/
structure InnerCallSite where
  argShape : VariadicArgShape
  isDirectCallee : Bool
  contract : Option InnerContract
  innerArityMatches : Bool
  innerActualsValid : Bool
  footprintsCommute : Bool
  deriving DecidableEq, Repr

/-- Parser probe state (counters / bindings) saved before attempting CG05 fallback. -/
structure ProbeState where
  loweringCounter : Nat
  deriving DecidableEq, Repr

/-! ## 2. Refusal reasons, route outcomes, and verdicts -/

/-- Named fail-closed refusal reasons across O04-TRACE and CG05. -/
inductive RefusalReason where
  | outerUncontracted
  | outerMissingVariadicTail
  | outerArityMismatch
  | indirectInnerCallee
  | uncontractedInnerCallee
  | innerContainerEffect
  | innerNonNoneResult
  | innerNonBorrowedParam
  | innerArityMismatch
  | innerActualInvalid
  | wrapperExprInvalid
  | footprintsConflict
  deriving DecidableEq, Repr

/-- Outcome of the composed printf nested-call gate. -/
inductive RouteOutcome where
  | refused (reason : RefusalReason)
  | admittedDirect
  | admittedNestedEffects
  deriving DecidableEq, Repr

/-- Statement-level verdict. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Map a route outcome and transfer-obligation discharge flag to a verdict.
    Any refusal stays fail-closed `Verdict.unknown`. -/
def statementVerdict (outcome : RouteOutcome) (obligationsDischarged : Bool) : Verdict :=
  match outcome with
  | .refused _ => .unknown
  | .admittedDirect => if obligationsDischarged then .safe else .unknown
  | .admittedNestedEffects => if obligationsDischarged then .safe else .unknown

/-! ## 3. Shared inner-callee check and two-stage route decision -/

/-- Validate the outer printf-family call and inner callee contract premises.
    Returns `none` when all contract/arity/actual premises pass, or `some r`
    with the first named refusal reason. -/
def checkInnerPremises (outer : OuterPrintfCall) (site : InnerCallSite) : Option RefusalReason :=
  if !outer.hasContract then
    some .outerUncontracted
  else if !outer.hasVariadicDataTail then
    some .outerMissingVariadicTail
  else if !outer.arityValid then
    some .outerArityMismatch
  else if !site.isDirectCallee then
    some .indirectInnerCallee
  else
    match site.contract with
    | none => some .uncontractedInnerCallee
    | some c =>
        if c.hasContainerEffect then
          some .innerContainerEffect
        else if c.result ≠ .none then
          some .innerNonNoneResult
        else if !allBorrowed c.params then
          some .innerNonBorrowedParam
        else if !site.innerArityMatches then
          some .innerArityMismatch
        else if !site.innerActualsValid then
          some .innerActualInvalid
        else
          none

/-- Stage 1: O04-TRACE direct classifier (`variadic_nested::admitted_nested_calls`).
    Admits only whole-argument neutral inner calls (premise N4). -/
def decideO04Trace (outer : OuterPrintfCall) (site : InnerCallSite) : Option RouteOutcome :=
  match site.argShape with
  | .wholeCall =>
      match checkInnerPremises outer site with
      | none => some .admittedDirect
      | some _ => none
  | .exprWrappedCall _ => none

/-- Stage 2: CG05-NESTED-CALL-EFFECTS fallback (`nested_call_effects::read` +
    `Parser::nested_call_statement`). Handles scalar expression-wrapped inner
    calls (taking the N4 decision) while still enforcing contract presence,
    neutrality, valid wrapper expression, and commuting footprints. -/
def decideCG05 (outer : OuterPrintfCall) (site : InnerCallSite) : RouteOutcome :=
  match checkInnerPremises outer site with
  | some reason => .refused reason
  | none =>
      match site.argShape with
      | .wholeCall =>
          if site.footprintsCommute then .admittedNestedEffects
          else .refused .footprintsConflict
      | .exprWrappedCall dataWrapperValid =>
          if !dataWrapperValid then
            .refused .wrapperExprInvalid
          else if !site.footprintsCommute then
            .refused .footprintsConflict
          else
            .admittedNestedEffects

/-- Composed printf nested-call pipeline with probe-state restoration on refusal. -/
def runPrintfNestedGate
    (outer : OuterPrintfCall) (site : InnerCallSite)
    (savedState afterState : ProbeState) : RouteOutcome × ProbeState :=
  match decideO04Trace outer site with
  | some outcome => (outcome, afterState)
  | none =>
      match decideCG05 outer site with
      | .refused reason => (.refused reason, savedState)
      | admitted => (admitted, afterState)

/-! ## 4. Fail-closed refusal theorems -/

/-- Any refused outcome produces `Verdict.unknown`. -/
theorem refused_verdict_unknown (r : RefusalReason) (ob : Bool) :
    statementVerdict (.refused r) ob = .unknown := rfl

/-- Any refused outcome can never certify `Verdict.safe`. -/
theorem refused_never_safe (r : RefusalReason) (ob : Bool) :
    statementVerdict (.refused r) ob ≠ .safe := by
  simp [statementVerdict]

/-- Whenever the composed gate refuses, the pre-probe parser state is restored. -/
theorem refused_restores_state
    (outer : OuterPrintfCall) (site : InnerCallSite)
    (savedState afterState : ProbeState) (r : RefusalReason)
    (h : (runPrintfNestedGate outer site savedState afterState).1 = .refused r) :
    (runPrintfNestedGate outer site savedState afterState).2 = savedState := by
  unfold runPrintfNestedGate at h ⊢
  cases h1 : decideO04Trace outer site with
  | some o =>
      rw [h1] at h
      unfold decideO04Trace at h1
      cases hShape : site.argShape with
      | wholeCall =>
          rw [hShape] at h1
          cases hCheck : checkInnerPremises outer site with
          | none =>
              rw [hCheck] at h1
              cases h1
              cases h
          | some _ =>
              rw [hCheck] at h1
              cases h1
      | exprWrappedCall _ =>
          rw [hShape] at h1
          cases h1
  | none =>
      rw [h1] at h
      cases h2 : decideCG05 outer site with
      | refused _ =>
          rfl
      | admittedDirect =>
          rw [h2] at h
          cases h
      | admittedNestedEffects =>
          rw [h2] at h
          cases h

/-- Negative control 1: an uncontracted inner callee passed as a whole variadic
    data argument (`fprintf(fp, "%s", uncontracted(x))`) refuses fail-closed
    with `uncontractedInnerCallee`, restores state, and never certifies `Safe`. -/
theorem uncontracted_whole_arg_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (arityOk actualsOk commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := .wholeCall
      isDirectCallee := true
      contract := none
      innerArityMatches := arityOk
      innerActualsValid := actualsOk
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .uncontractedInnerCallee, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
        hOuterC, hOuterT, hOuterA, statementVerdict]

/-- Negative control 2: an uncontracted inner callee inside a larger scalar
    expression (`fprintf(fp, "%d", !(uncontracted(x) == 0))` or
    `snprintf(buf, n, "%d", uncontracted(x) + 1)`) refuses fail-closed with
    `uncontractedInnerCallee`, restores state, and never certifies `Safe`. -/
theorem uncontracted_expr_wrapped_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (wrapperValid arityOk actualsOk commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := .exprWrappedCall wrapperValid
      isDirectCallee := true
      contract := none
      innerArityMatches := arityOk
      innerActualsValid := actualsOk
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .uncontractedInnerCallee, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
        hOuterC, hOuterT, hOuterA, statementVerdict]

/-- An indirect inner callee inside a variadic argument refuses fail-closed. -/
theorem indirect_inner_callee_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (argShape : VariadicArgShape) (c : Option InnerContract)
    (arityOk actualsOk commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := argShape
      isDirectCallee := false
      contract := c
      innerArityMatches := arityOk
      innerActualsValid := actualsOk
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .indirectInnerCallee, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  cases argShape <;>
    simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
          hOuterC, hOuterT, hOuterA, statementVerdict]

/-- An outer variadic call lacking `resource_variadic_data_tail()` refuses fail-closed. -/
theorem outer_without_variadic_tail_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = false)
    (site : InnerCallSite)
    (savedState afterState : ProbeState) (ob : Bool) :
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .outerMissingVariadicTail, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  cases hShape : site.argShape <;>
    simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
          hOuterC, hOuterT, hShape, statementVerdict]

/-- A contracted inner callee returning an owned resource (violating N6) refuses fail-closed. -/
theorem inner_owned_result_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (argShape : VariadicArgShape) (params : List ParamMode)
    (arityOk actualsOk commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := argShape
      isDirectCallee := true
      contract := some { result := .owned, params := params, hasContainerEffect := false }
      innerArityMatches := arityOk
      innerActualsValid := actualsOk
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .innerNonNoneResult, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  cases argShape <;>
    simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
          hOuterC, hOuterT, hOuterA, statementVerdict]

/-- A contracted inner callee with a non-borrowed custody parameter (violating N7)
    refuses fail-closed. -/
theorem inner_non_borrowed_param_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (argShape : VariadicArgShape) (params : List ParamMode)
    (hNotBorrowed : allBorrowed params = false)
    (arityOk actualsOk commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := argShape
      isDirectCallee := true
      contract := some { result := .none, params := params, hasContainerEffect := false }
      innerArityMatches := arityOk
      innerActualsValid := actualsOk
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .innerNonBorrowedParam, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  cases argShape <;>
    simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
          hOuterC, hOuterT, hOuterA, hNotBorrowed, statementVerdict]

/-- A contracted inner callee with a container effect refuses fail-closed. -/
theorem inner_container_effect_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (argShape : VariadicArgShape) (resMode : ResultMode) (params : List ParamMode)
    (arityOk actualsOk commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := argShape
      isDirectCallee := true
      contract := some { result := resMode, params := params, hasContainerEffect := true }
      innerArityMatches := arityOk
      innerActualsValid := actualsOk
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .innerContainerEffect, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  cases argShape <;>
    simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
          hOuterC, hOuterT, hOuterA, statementVerdict]

/-- An expression-wrapped inner call whose surrounding expression CG03 refuses
    (`dataWrapperValid = false`) refuses fail-closed. -/
theorem invalid_wrapper_expr_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (c : InnerContract) (hNeutral : c.isNeutral = true)
    (commute : Bool)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := .exprWrappedCall false
      isDirectCallee := true
      contract := some c
      innerArityMatches := true
      innerActualsValid := true
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .wrapperExprInvalid, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  have hRes : c.result = .none := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.1
  have hBor : allBorrowed c.params = true := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.2
  have hCont : c.hasContainerEffect = false := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hNeutral
    exact hNeutral.2
  simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
        hOuterC, hOuterT, hOuterA, hRes, hBor, hCont, statementVerdict]

/-- An expression-wrapped inner call whose unordered footprints conflict
    refuses fail-closed. -/
theorem non_commuting_footprints_refused
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (c : InnerContract) (hNeutral : c.isNeutral = true)
    (savedState afterState : ProbeState) (ob : Bool) :
    let site : InnerCallSite := {
      argShape := .exprWrappedCall true
      isDirectCallee := true
      contract := some c
      innerArityMatches := true
      innerActualsValid := true
      footprintsCommute := false
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.refused .footprintsConflict, savedState) ∧
    statementVerdict res.1 ob ≠ .safe := by
  have hRes : c.result = .none := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.1
  have hBor : allBorrowed c.params = true := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.2
  have hCont : c.hasContainerEffect = false := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hNeutral
    exact hNeutral.2
  simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
        hOuterC, hOuterT, hOuterA, hRes, hBor, hCont, statementVerdict]

/-! ## 5. Admission soundness and positive controls -/

/-- Positive control 1: a whole-argument contracted inner callee with
    `resource_return_none()` and all `Borrowed` parameters inside a
    printf-like call with `resource_variadic_data_tail()` is admitted directly
    and certifies `Safe` when transfer obligations discharge. -/
theorem whole_arg_neutral_contracted_admitted_and_safe
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (c : InnerContract) (hNeutral : c.isNeutral = true)
    (commute : Bool)
    (savedState afterState : ProbeState) :
    let site : InnerCallSite := {
      argShape := .wholeCall
      isDirectCallee := true
      contract := some c
      innerArityMatches := true
      innerActualsValid := true
      footprintsCommute := commute
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.admittedDirect, afterState) ∧
    statementVerdict res.1 true = .safe := by
  have hRes : c.result = .none := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.1
  have hBor : allBorrowed c.params = true := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.2
  have hCont : c.hasContainerEffect = false := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hNeutral
    exact hNeutral.2
  simp [runPrintfNestedGate, decideO04Trace, checkInnerPremises,
        hOuterC, hOuterT, hOuterA, hRes, hBor, hCont, statementVerdict]

/-- Positive control 2: an expression-wrapped contracted inner callee with
    `resource_return_none()` and all `Borrowed` parameters inside a valid
    scalar expression with commuting footprints is admitted via CG05 and
    certifies `Safe` when transfer obligations discharge. -/
theorem expr_wrapped_neutral_contracted_admitted_and_safe
    (outer : OuterPrintfCall)
    (hOuterC : outer.hasContract = true)
    (hOuterT : outer.hasVariadicDataTail = true)
    (hOuterA : outer.arityValid = true)
    (c : InnerContract) (hNeutral : c.isNeutral = true)
    (savedState afterState : ProbeState) :
    let site : InnerCallSite := {
      argShape := .exprWrappedCall true
      isDirectCallee := true
      contract := some c
      innerArityMatches := true
      innerActualsValid := true
      footprintsCommute := true
    }
    let res := runPrintfNestedGate outer site savedState afterState
    res = (.admittedNestedEffects, afterState) ∧
    statementVerdict res.1 true = .safe := by
  have hRes : c.result = .none := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.1
  have hBor : allBorrowed c.params = true := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hNeutral
    exact hNeutral.1.2
  have hCont : c.hasContainerEffect = false := by
    unfold InnerContract.isNeutral at hNeutral
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hNeutral
    exact hNeutral.2
  simp [runPrintfNestedGate, decideO04Trace, decideCG05, checkInnerPremises,
        hOuterC, hOuterT, hOuterA, hRes, hBor, hCont, statementVerdict]

/-- Even when admitted by either route, undischarged transfer obligations keep
    the verdict fail-closed (`Verdict.unknown`, never `Verdict.safe`). -/
theorem admitted_with_undischarged_obligations_stays_unknown
    (outcome : RouteOutcome) :
    statementVerdict outcome false = .unknown ∧
    statementVerdict outcome false ≠ .safe := by
  cases outcome <;> simp [statementVerdict]

/-- Necessary soundness invariant: if the composed gate returns any non-refused
    outcome, then the outer call declares `resource_variadic_data_tail()` and
    the inner callee has a neutral (`resource_return_none()`, all-`Borrowed`,
    no container effect) contract in force. -/
theorem admitted_requires_contracted_neutral_inner
    (outer : OuterPrintfCall) (site : InnerCallSite)
    (savedState afterState : ProbeState)
    (hAdmitted : ∀ r, (runPrintfNestedGate outer site savedState afterState).1 ≠ .refused r) :
    outer.hasVariadicDataTail = true ∧
    ∃ c, site.contract = some c ∧ c.isNeutral = true := by
  have hCheck : checkInnerPremises outer site = none := by
    cases hC : checkInnerPremises outer site with
    | none => rfl
    | some r =>
        exfalso
        apply hAdmitted r
        cases hShape : site.argShape <;>
          simp [runPrintfNestedGate, decideO04Trace, decideCG05, hShape, hC]
  unfold checkInnerPremises at hCheck
  split at hCheck
  · cases hCheck
  · split at hCheck
    · cases hCheck
    · rename_i hNotTail
      have hTail : outer.hasVariadicDataTail = true := by
        cases h : outer.hasVariadicDataTail <;> simp_all
      split at hCheck
      · cases hCheck
      · split at hCheck
        · cases hCheck
        · cases hSC : site.contract with
          | none =>
              rw [hSC] at hCheck
              cases hCheck
          | some c =>
              rw [hSC] at hCheck
              split at hCheck
              · cases hCheck
              · rename_i hNoCont
                split at hCheck
                · cases hCheck
                · rename_i hResNone
                  split at hCheck
                  · cases hCheck
                  · rename_i hAllBor
                    have hResEq : c.result = .none := by
                      cases h : c.result <;> simp_all
                    have hBorEq : allBorrowed c.params = true := by
                      cases h : allBorrowed c.params <;> simp_all
                    have hContEq : c.hasContainerEffect = false := by
                      cases h : c.hasContainerEffect <;> simp_all
                    refine ⟨hTail, c, rfl, ?_⟩
                    simp [InnerContract.isNeutral, hResEq, hBorEq, hContEq]

end QCore.PrintfNestedInnerCallees
