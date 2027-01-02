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

import QCore.CallInstantiation

/-!
# Scalar return-operand residuals (card CG03-RETURN-OPERAND-RESIDUALS)

Formalizes the fail-closed conformance boundary for scalar `return` operands
consulted by the single call-instantiation point across:
- `crates/qcore-c-gateway/src/call_instantiation.rs` (`accept`, `substitute`,
  `custody_taking`);
- `crates/qcore-c-gateway/src/legacy_return_routes.rs`
  (`return_call_instruction`, `return_expression_instruction`);
- `crates/qcore-c-gateway/src/legacy_call_instantiation.rs`
  (`instantiate_call`, `instantiated_return`, `residual_takes_an_address`); and
- `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`
  (`single_leaf_plan`, `leaf_plan`).

Gateway rule 10u (`CG03-CALL-SUMMARY-INSTANTIATION`) aligns scalar `return`
operands with condition leaves through `call_instantiation::accept` at
`Use.tested`. A scalar return operand is admitted only when:

1. the enclosing function declares a scalar result, the reserved synthetic
   return place is unspelled, there is no opaque callee, and the residual
   outside call actuals takes no address;
2. the expression is a single condition leaf (no short-circuiting connective
   `&&`/`||`/`?:`, no braces, type operator, or increment);
3. every call in the leaf has a contract in force (`Standing.declared` or
   `Standing.validated`, never uncontracted or `Standing.recursive`), a
   resource-free result (`ResultClass.none` or `ResultClass.derived`), and
   total typed formal substitution (no place or non-`Out` address at a
   custody-taking formal); and
4. when a single leaf contains two calls, both calls are the identity on the
   abstract state (rule 5h's unsequenced-effects premise).

Every residual outside these premises stays refused fail-closed (`≠ .safe`):
- uncontracted callee in a return operand;
- custody-returning callee (`owned`, `reallocated`, `removed`) tested or cast
  to a scalar in a return (`return (int)(__SIZE_TYPE__)q_alloc();`);
- callee with a custody-taking place or address actual
  (`return r_release_code(s->p) > 0;`);
- two calls in one return where at least one is not the identity
  (`return r_release_code(p) + r_release_code(q);`);
- call inside a short-circuiting connective (`return cond && r_release_code(p);`,
  refused by CG03's `single_leaf_plan`, and if lowered by CG06 on a locally
  allocated pointer, `unsafe_` for the skipped-edge leak);
- recursive-component callee, non-scalar function result, reserved-place
  collision, opaque callee, or residual address-taking;
- flow violation on an admitted call (e.g. releasing an already-freed pointer
  in a return operand -> `unsafe_`).

Every theorem is audited in `proof/AuditReturnOperandResiduals.lean` with
`#print axioms` (zero `sorry`, zero project axioms).
-/

namespace QCore.ReturnOperandResiduals

open QCore.CallInstantiation (Standing ResultClass Use Decision accept)

/-! ## Verdict model -/

/-- Gateway verdict for a scalar return-operand conformance obligation. -/
inductive ReturnVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Sticky fail-closed verdict join (`safe < unknown < unsafe_`). -/
def joinVerdict : ReturnVerdict → ReturnVerdict → ReturnVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Function-level verdict over a list of return-operand outcomes. -/
def functionVerdict (outcomes : List ReturnVerdict) : ReturnVerdict :=
  outcomes.foldl joinVerdict .safe

/-! ## Call and return-operand model -/

/-- Contract standing of a callee consulted in a scalar return operand. -/
inductive ContractStanding where
  /-- No contract in force in the caller's unit. -/
  | uncontracted
  /-- A contract in force with standing, result class, and identity flag. -/
  | contracted (standing : Standing) (result : ResultClass) (identity : Bool)
  deriving DecidableEq, Repr

/-- Typed formal substitution status for a call's actuals (`call_instantiation::substitute`). -/
inductive ActualCheck where
  /-- Every formal substituted within the admitted boundary. -/
  | allSubstituted
  /-- A place actual (`s->p`, `s->slots[i]`) at a custody-taking formal. -/
  | custodyPlaceActual
  /-- An address actual (`&x`) at a non-`Out` custody-taking formal. -/
  | custodyAddressActual
  /-- Any other unmodeled actual (pointer arithmetic, effectful, conditional, etc.). -/
  | unmodeledActual
  deriving DecidableEq, Repr

/-- One call site inside a scalar return operand. -/
structure CallSite where
  contract : ContractStanding
  actuals : ActualCheck
  /-- Whether applying the admitted call triggers a custody flow violation
  (e.g. releasing an already-freed pointer or leaking a held local). -/
  flowViolation : Bool
  deriving DecidableEq, Repr

/-- Whether a call site is accepted by `call_instantiation::accept` at `Use.tested`
with total formal substitution. -/
def callAccepted (c : CallSite) : Bool :=
  match c.contract, c.actuals with
  | .contracted standing result identity, .allSubstituted =>
      decide (accept standing result identity .tested = .accept)
  | _, _ => false

/-- Whether a call site is the identity on the abstract state (rule 5h premise
for two calls in one leaf). -/
def isIdentityCall (c : CallSite) : Bool :=
  match c.contract with
  | .contracted _ _ identity => identity
  | .uncontracted => false

/-- Syntactic shape of the scalar return operand consulted by CG03. -/
inductive ReturnShape where
  /-- Single condition leaf with one call (`return r_borrow_code(p) != 0;`). -/
  | singleLeafOneCall (call : CallSite)
  /-- Single condition leaf with two calls (`return f(p) + g(q);`). -/
  | singleLeafTwoCalls (first second : CallSite)
  /-- Acquiring or pointer-returning call cast to a scalar in a return
  (`return (int)(__SIZE_TYPE__)q_alloc();`). -/
  | castAcquiringCall (call : CallSite)
  /-- Short-circuiting connective (`return cond && r_release_code(p);`),
  refused by `single_leaf_plan` as `a connective (CG06)`. -/
  | shortCircuitConnective (call : CallSite) (skippedEdgeLeaks : Bool)
  /-- Residual refused before call instantiation (braces, type operator,
  increment, elvis, or non-scalar residual). -/
  | nonScalarResidual
  deriving DecidableEq, Repr

/-- Complete abstract description of a scalar return operand consulted at
`instantiated_return` / `return_expression_instruction`. -/
structure ReturnOperandSite where
  scalarResult : Bool
  reservedPlaceUnspelled : Bool
  noOpaqueCallee : Bool
  noResidualAddress : Bool
  shape : ReturnShape
  deriving DecidableEq, Repr

/-- Whether the entry guards of `instantiated_return` hold. -/
def entryGuardsOk (site : ReturnOperandSite) : Bool :=
  site.scalarResult && site.reservedPlaceUnspelled &&
    site.noOpaqueCallee && site.noResidualAddress

/-- Decision of CG03's scalar return-operand route (`instantiated_return` +
`call_instantiation::accept` at `Use.tested`). -/
def decideReturnOperand (site : ReturnOperandSite) : ReturnVerdict :=
  if !entryGuardsOk site then
    .unknown
  else
    match site.shape with
    | .singleLeafOneCall c =>
        if callAccepted c then
          if c.flowViolation then .unsafe_ else .safe
        else
          .unknown
    | .singleLeafTwoCalls c1 c2 =>
        if callAccepted c1 && callAccepted c2 && isIdentityCall c1 && isIdentityCall c2 then
          if c1.flowViolation || c2.flowViolation then .unsafe_ else .safe
        else
          .unknown
    | .castAcquiringCall c =>
        if callAccepted c then
          if c.flowViolation then .unsafe_ else .safe
        else
          .unknown
    | .shortCircuitConnective _ _ =>
        .unknown
    | .nonScalarResidual =>
        .unknown

/-- Combined verdict when a short-circuiting connective return refused by CG03
falls through to CG06 (`connective_return`): if the skipped edge leaks a locally
allocated pointer, the flow reports `unsafe_`; if the call itself is not
accepted, it stays `unknown`. -/
def decideConnectiveFallback (call : CallSite) (skippedEdgeLeaks : Bool) : ReturnVerdict :=
  if !callAccepted call then
    .unknown
  else if call.flowViolation || skippedEdgeLeaks then
    .unsafe_
  else
    .safe

/-! ## Bridge to `QCore.CallInstantiation.accept` -/

theorem callAccepted_implies_accept_tested (c : CallSite) (h : callAccepted c = true) :
    ∃ s r i,
      c.contract = .contracted s r i ∧
      accept s r i .tested = .accept ∧
      c.actuals = .allSubstituted := by
  cases hc : c.contract with
  | uncontracted =>
      simp [callAccepted, hc] at h
  | contracted s r i =>
      cases ha : c.actuals with
      | allSubstituted =>
          simp [callAccepted, hc, ha] at h
          exact ⟨s, r, i, rfl, h, rfl⟩
      | custodyPlaceActual | custodyAddressActual | unmodeledActual =>
          simp [callAccepted, hc, ha] at h

theorem callAccepted_implies_resource_free_and_non_recursive (c : CallSite)
    (h : callAccepted c = true) :
    ∃ s r i,
      c.contract = .contracted s r i ∧
      s ≠ .recursive ∧
      r.resourceFree = true := by
  obtain ⟨s, r, i, hc, hacc, _⟩ := callAccepted_implies_accept_tested c h
  refine ⟨s, r, i, hc, ?_, ?_⟩
  · intro hs
    subst hs
    simp [accept] at hacc
  · cases s <;> cases r <;> simp_all [accept, ResultClass.resourceFree]

/-! ## Residual Class 1: Uncontracted callee -/

theorem uncontracted_callee_not_accepted (a : ActualCheck) (fv : Bool) :
    callAccepted ⟨.uncontracted, a, fv⟩ = false := by
  rfl

theorem uncontracted_callee_refused (sr rp oc ra : Bool) (a : ActualCheck) (fv : Bool) :
    decideReturnOperand ⟨sr, rp, oc, ra, .singleLeafOneCall ⟨.uncontracted, a, fv⟩⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> cases ra <;>
    simp [decideReturnOperand, entryGuardsOk, callAccepted]

/-! ## Residual Class 2: Custody-returning callee in arithmetic / cast to scalar -/

theorem owned_result_not_accepted (s : Standing) (i : Bool) (a : ActualCheck) (fv : Bool) :
    callAccepted ⟨.contracted s .owned i, a, fv⟩ = false := by
  cases s <;> cases a <;> simp [callAccepted, accept, ResultClass.resourceFree]

theorem reallocated_result_not_accepted (s : Standing) (i : Bool) (a : ActualCheck) (fv : Bool) :
    callAccepted ⟨.contracted s .reallocated i, a, fv⟩ = false := by
  cases s <;> cases a <;> simp [callAccepted, accept, ResultClass.resourceFree]

theorem removed_result_not_accepted (s : Standing) (i : Bool) (a : ActualCheck) (fv : Bool) :
    callAccepted ⟨.contracted s .removed i, a, fv⟩ = false := by
  cases s <;> cases a <;> simp [callAccepted, accept, ResultClass.resourceFree]

theorem cast_acquiring_call_refused (sr rp oc ra : Bool) (s : Standing) (i : Bool)
    (a : ActualCheck) (fv : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra, .castAcquiringCall ⟨.contracted s .owned i, a, fv⟩⟩ = .unknown := by
  have h := owned_result_not_accepted s i a fv
  cases sr <;> cases rp <;> cases oc <;> cases ra <;>
    simp [decideReturnOperand, entryGuardsOk, h]

theorem owned_result_in_single_leaf_refused (sr rp oc ra : Bool) (s : Standing) (i : Bool)
    (a : ActualCheck) (fv : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra, .singleLeafOneCall ⟨.contracted s .owned i, a, fv⟩⟩ = .unknown := by
  have h := owned_result_not_accepted s i a fv
  cases sr <;> cases rp <;> cases oc <;> cases ra <;>
    simp [decideReturnOperand, entryGuardsOk, h]

/-! ## Residual Class 3: Custody-taking place or address actual -/

theorem custody_place_actual_refused (sr rp oc ra : Bool) (cs : ContractStanding) (fv : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra, .singleLeafOneCall ⟨cs, .custodyPlaceActual, fv⟩⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> cases ra <;> cases cs <;>
    simp [decideReturnOperand, entryGuardsOk, callAccepted]

theorem custody_address_actual_refused (sr rp oc ra : Bool) (cs : ContractStanding) (fv : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra, .singleLeafOneCall ⟨cs, .custodyAddressActual, fv⟩⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> cases ra <;> cases cs <;>
    simp [decideReturnOperand, entryGuardsOk, callAccepted]

theorem unmodeled_actual_refused (sr rp oc ra : Bool) (cs : ContractStanding) (fv : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra, .singleLeafOneCall ⟨cs, .unmodeledActual, fv⟩⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> cases ra <;> cases cs <;>
    simp [decideReturnOperand, entryGuardsOk, callAccepted]

/-! ## Residual Class 4: Two non-identity calls in one return -/

theorem two_non_identity_calls_refused (sr rp oc ra : Bool) (c1 c2 : CallSite)
    (h : isIdentityCall c1 = false ∨ isIdentityCall c2 = false) :
    decideReturnOperand ⟨sr, rp, oc, ra, .singleLeafTwoCalls c1 c2⟩ = .unknown := by
  rcases h with h1 | h2
  · cases sr <;> cases rp <;> cases oc <;> cases ra <;>
      simp [decideReturnOperand, entryGuardsOk, h1]
  · cases sr <;> cases rp <;> cases oc <;> cases ra <;>
      simp [decideReturnOperand, entryGuardsOk, h2]

theorem two_releasing_calls_refused (sr rp oc ra : Bool) (s1 s2 : Standing)
    (a1 a2 : ActualCheck) (fv1 fv2 : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra,
        .singleLeafTwoCalls
          ⟨.contracted s1 .none false, a1, fv1⟩
          ⟨.contracted s2 .none false, a2, fv2⟩⟩ = .unknown := by
  apply two_non_identity_calls_refused
  left
  rfl

theorem two_identity_borrowed_calls_admitted :
    decideReturnOperand
      ⟨true, true, true, true,
        .singleLeafTwoCalls
          ⟨.contracted .declared .none true, .allSubstituted, false⟩
          ⟨.contracted .declared .none true, .allSubstituted, false⟩⟩ = .safe := by
  decide

/-! ## Residual Class 5: Short-circuiting connective in return -/

theorem short_circuit_connective_refused_by_cg03 (sr rp oc ra : Bool) (c : CallSite)
    (leaks : Bool) :
    decideReturnOperand ⟨sr, rp, oc, ra, .shortCircuitConnective c leaks⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> cases ra <;>
    simp [decideReturnOperand, entryGuardsOk]

theorem short_circuit_conditional_release_never_safe (c : CallSite) :
    decideConnectiveFallback c true ≠ .safe := by
  cases h : callAccepted c <;> simp [decideConnectiveFallback, h]

theorem short_circuit_local_release_is_unsafe :
    decideConnectiveFallback
      ⟨.contracted .declared .none false, .allSubstituted, false⟩ true = .unsafe_ := by
  decide

/-! ## Residual Class 6: Recursive callee and entry guards -/

theorem recursive_callee_refused (sr rp oc ra : Bool) (r : ResultClass) (i : Bool)
    (a : ActualCheck) (fv : Bool) :
    decideReturnOperand
      ⟨sr, rp, oc, ra, .singleLeafOneCall ⟨.contracted .recursive r i, a, fv⟩⟩ = .unknown := by
  have h : callAccepted ⟨.contracted .recursive r i, a, fv⟩ = false := by
    cases r <;> cases a <;> simp [callAccepted, accept]
  cases sr <;> cases rp <;> cases oc <;> cases ra <;>
    simp [decideReturnOperand, entryGuardsOk, h]

theorem non_scalar_result_refused (rp oc ra : Bool) (shape : ReturnShape) :
    decideReturnOperand ⟨false, rp, oc, ra, shape⟩ = .unknown := by
  simp [decideReturnOperand, entryGuardsOk]

theorem reserved_place_spelled_refused (sr oc ra : Bool) (shape : ReturnShape) :
    decideReturnOperand ⟨sr, false, oc, ra, shape⟩ = .unknown := by
  cases sr <;> simp [decideReturnOperand, entryGuardsOk]

theorem opaque_callee_refused (sr rp ra : Bool) (shape : ReturnShape) :
    decideReturnOperand ⟨sr, rp, false, ra, shape⟩ = .unknown := by
  cases sr <;> cases rp <;> simp [decideReturnOperand, entryGuardsOk]

theorem residual_address_refused (sr rp oc : Bool) (shape : ReturnShape) :
    decideReturnOperand ⟨sr, rp, oc, false, shape⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> simp [decideReturnOperand, entryGuardsOk]

theorem non_scalar_residual_refused (sr rp oc ra : Bool) :
    decideReturnOperand ⟨sr, rp, oc, ra, .nonScalarResidual⟩ = .unknown := by
  cases sr <;> cases rp <;> cases oc <;> cases ra <;>
    simp [decideReturnOperand, entryGuardsOk]

/-! ## Flow violation on an admitted call (must be `unsafe_`) -/

theorem releasing_freed_pointer_is_unsafe :
    decideReturnOperand
      ⟨true, true, true, true,
        .singleLeafOneCall ⟨.contracted .declared .none false, .allSubstituted, true⟩⟩ =
      .unsafe_ := by
  decide

/-! ## Positive controls -/

theorem borrowed_declared_call_admitted :
    decideReturnOperand
      ⟨true, true, true, true,
        .singleLeafOneCall ⟨.contracted .declared .none true, .allSubstituted, false⟩⟩ = .safe := by
  decide

theorem borrowed_validated_local_call_admitted :
    decideReturnOperand
      ⟨true, true, true, true,
        .singleLeafOneCall ⟨.contracted .validated .none true, .allSubstituted, false⟩⟩ =
      .safe := by
  decide

theorem released_formal_call_admitted :
    decideReturnOperand
      ⟨true, true, true, true,
        .singleLeafOneCall ⟨.contracted .declared .none false, .allSubstituted, false⟩⟩ =
      .safe := by
  decide

/-! ## Sticky fail-closed function-level composition -/

theorem joinVerdict_non_safe_left (a b : ReturnVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : ReturnVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : ReturnVerdict) (xs : List ReturnVerdict)
    (h : acc ≠ .safe) : xs.foldl joinVerdict acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
      exact ih (joinVerdict acc x) (joinVerdict_non_safe_left acc x h)

theorem functionVerdict_refuses_on_any_refusal (xs : List ReturnVerdict) (v : ReturnVerdict)
    (hmem : v ∈ xs) (hv : v ≠ .safe) : functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
      simp only [List.foldl_cons]
      cases hmem with
      | head =>
          exact foldl_joinVerdict_non_safe (joinVerdict .safe v) rest
            (joinVerdict_non_safe_right .safe v hv)
      | tail _ hrest =>
          cases hx : joinVerdict .safe x with
          | safe => exact ih hrest
          | unknown =>
              exact foldl_joinVerdict_non_safe .unknown rest (by decide)
          | unsafe_ =>
              exact foldl_joinVerdict_non_safe .unsafe_ rest (by decide)

end QCore.ReturnOperandResiduals
