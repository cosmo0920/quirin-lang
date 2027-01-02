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

import QCore.ReturnCallCustody

/-!
# Return-position effectful call conformance boundary
(card `RETURN-POSITION-SUBSHAPE-B`, gateway return routes)

Formalizes the fail-closed conformance boundary for `return CALL(args);`
(and scalar/cast-wrapped return-position calls) with a non-neutral contract
or summary, corresponding to:

* `crates/qcore-c-gateway/src/legacy_return_routes.rs`
  (`return_call_instruction`, `return_expression_instruction`)
* `crates/qcore-c-gateway/src/legacy_return_call.rs`
  (`escapes_only_fresh_custody`, `lowers_refused_whole_call`)
* `crates/qcore-c-gateway/src/legacy_return_call_access.rs`
  (`return_call_argument_access`, rule 12i)
* `crates/qcore-c-gateway/src/legacy_cfg_builder.rs`
  (`Statement::Return` lowering with `returned_evaluation` /
  `returned_evaluation_escapes`)

Key invariants proved:
1. **Uncontracted call refusal**: `return uncontracted_fn(p);` always stays
   `Unknown` (never `Safe`) regardless of actual argument or return context.
2. **Custody-bearing call in scalar context**: returning a fresh owned
   pointer through a scalar-wrapped or integer-cast context (e.g.,
   `return q_alloc() != 0;` or `return (__SIZE_TYPE__)q_alloc();`) leaks the
   fresh resource in concrete execution and stays `Unknown` (never `Safe`).
3. **Custody-taking place actual refusal**: `return r_release_code(s->p);`
   passes a field/member place at a custody-taking parameter position and
   stays `Unknown` (never `Safe`).
4. **Double-release detection**: `void *p = q_alloc(); q_free(p); return r_release_code(p);`
   faults with a double release in concrete execution and reports `Unsafe`
   (never `Safe`).
5. **Leak detection**: `void *p = q_alloc(); return r_borrow_code(p);` leaks
   `p` in concrete execution (since a `None`-result call escapes nothing) and
   reports `Unsafe` (never `Safe`).
6. **Reallocated result refusal**: `return q_realloc(p, n);` stays `Unknown`
   (never `Safe`), bridged to `QCore.ReturnCallCustody`.
7. **Positive controls**: `return r_borrow_code(p);` on a formal `void *p`
   and `return q_alloc();` execute cleanly (`ok`) and certify `Safe`.
8. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   concrete execution produces `ok` (neither leak, nor double release, nor
   use-after-release, nor unmodeled escape, nor unknown effect).
-/

namespace QCore.ReturnPositionSubshapeB

open QCore.ReturnCallCustody

/-! ## Verdict, call contract classes, actuals, and return context -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Classification of the callee in `return CALL(args);`. -/
inductive CallContractKind where
  /-- Callee has no declared contract or a withheld summary (`uncontracted_fn`). -/
  | uncontracted
  /-- Contracted call borrowing its argument with `ResourceReturnMode::None`
      (`r_borrow_code`). -/
  | borrowNone
  /-- Contracted call releasing its argument with `ResourceReturnMode::None`
      (`r_release_code`). -/
  | releaseNone
  /-- Contracted call producing a fresh `ResourceReturnMode::Owned` pointer
      (`q_alloc`, `r_wrap`). -/
  | ownedFresh
  /-- Contracted call returning `ResourceReturnMode::Reallocated` (`q_realloc`). -/
  | reallocated
  deriving DecidableEq, Repr

/-- Classification of the actual argument passed at the return-position call. -/
inductive ActualArgKind where
  /-- No pointer actual (e.g. `q_alloc()`). -/
  | none
  /-- Formal parameter `void *p` (borrowed/unowned by caller). -/
  | formalBorrowed
  /-- Caller-owned local `void *p = q_alloc();` still live at the return. -/
  | liveLocal
  /-- Caller-owned local `void *p = q_alloc(); q_free(p);` already released. -/
  | releasedLocal
  /-- Member/field place actual `s->p` (unmodeled for custody-taking positions). -/
  | placeMember
  deriving DecidableEq, Repr

/-- Syntactic context of the call inside `return ...;`. -/
inductive ReturnContext where
  /-- Whole-expression call `return CALL(args);`. -/
  | wholeCall
  /-- Call wrapped in a scalar expression or non-pointer cast
      (e.g. `return CALL(args) != 0;`, `return (__SIZE_TYPE__)CALL(args);`). -/
  | scalarWrapped
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of executing the return statement and exiting
    the function body. -/
inductive ConcreteOutcome where
  | ok
  | leak
  | doubleRelease
  | useAfterRelease
  | unmodeledEscape
  | unknownEffect
  deriving DecidableEq, Repr

/-! ## Concrete semantics of return-position calls -/

/-- Concrete runtime effect of evaluating `CALL(arg)` in `ctx` and returning. -/
def concreteOutcome (c : CallContractKind) (a : ActualArgKind) (ctx : ReturnContext) :
    ConcreteOutcome :=
  match c, a, ctx with
  | .uncontracted, _, _ => .unknownEffect
  | .reallocated, _, _ => .unmodeledEscape
  | .ownedFresh, _, .scalarWrapped => .leak
  | .ownedFresh, .none, .wholeCall => .ok
  | .ownedFresh, .formalBorrowed, .wholeCall => .ok
  | .ownedFresh, .liveLocal, .wholeCall => .leak
  | .ownedFresh, .releasedLocal, .wholeCall => .useAfterRelease
  | .ownedFresh, .placeMember, .wholeCall => .unknownEffect
  | .borrowNone, .none, _ => .ok
  | .borrowNone, .formalBorrowed, _ => .ok
  | .borrowNone, .liveLocal, _ => .leak
  | .borrowNone, .releasedLocal, _ => .useAfterRelease
  | .borrowNone, .placeMember, _ => .unknownEffect
  | .releaseNone, .none, _ => .unknownEffect
  | .releaseNone, .formalBorrowed, _ => .unknownEffect
  | .releaseNone, .liveLocal, _ => .ok
  | .releaseNone, .releasedLocal, _ => .doubleRelease
  | .releaseNone, .placeMember, _ => .unknownEffect

/-! ## Gateway decision model -/

/-- Whether the gateway's return-position routes (`return_call_instruction` and
    B01 in `legacy_return_routes.rs`) admit the `(c, ctx)` shape at all. -/
def returnRouteAdmitsShape (c : CallContractKind) (ctx : ReturnContext) : Bool :=
  match c, ctx with
  | .uncontracted, _ => false
  | .reallocated, _ => false
  | .ownedFresh, .wholeCall => true
  | .ownedFresh, .scalarWrapped => false
  | .borrowNone, _ => true
  | .releaseNone, _ => true

/-- Gateway verdict for a return-position call `(c, a, ctx)`, matching
    `legacy_return_routes.rs`, `legacy_return_call.rs`, and `legacy_cfg_builder.rs`. -/
def gatewayVerdict (c : CallContractKind) (a : ActualArgKind) (ctx : ReturnContext) :
    Verdict :=
  if !returnRouteAdmitsShape c ctx then
    .unknown
  else
    match c, a with
    | .ownedFresh, .none => .safe
    | .ownedFresh, .formalBorrowed => .safe
    | .ownedFresh, .liveLocal => .unsafe_
    | .ownedFresh, .releasedLocal => .unsafe_
    | .ownedFresh, .placeMember => .unknown
    | .borrowNone, .none => .safe
    | .borrowNone, .formalBorrowed => .safe
    | .borrowNone, .liveLocal => .unsafe_
    | .borrowNone, .releasedLocal => .unsafe_
    | .borrowNone, .placeMember => .unknown
    | .releaseNone, .liveLocal => .safe
    | .releaseNone, .releasedLocal => .unsafe_
    | .releaseNone, .placeMember => .unknown
    | .releaseNone, .none => .unknown
    | .releaseNone, .formalBorrowed => .unknown
    | .uncontracted, _ => .unknown
    | .reallocated, _ => .unknown

/-! ## Negative fail-closed control theorems -/

/-- `return uncontracted_fn(p);` always stays `Unknown` (never `Safe`),
    for every actual argument and return context. -/
theorem uncontracted_return_call_always_unknown
    (a : ActualArgKind) (ctx : ReturnContext) :
    gatewayVerdict .uncontracted a ctx = .unknown ∧
      gatewayVerdict .uncontracted a ctx ≠ .safe := by
  cases a <;> cases ctx <;> decide

/-- Returning a custody-bearing `Owned` pointer inside a scalar-wrapped or
    integer-cast return context (`return q_alloc() != 0;`,
    `return (__SIZE_TYPE__)q_alloc();`) leaks in concrete execution and stays
    `Unknown` (never `Safe`). -/
theorem custody_bearing_return_in_scalar_context_is_not_safe
    (a : ActualArgKind) :
    concreteOutcome .ownedFresh a .scalarWrapped = .leak ∧
      gatewayVerdict .ownedFresh a .scalarWrapped = .unknown ∧
      gatewayVerdict .ownedFresh a .scalarWrapped ≠ .safe := by
  cases a <;> decide

/-- `return r_release_code(s->p);` (a custody-taking place actual in return
    position) stays `Unknown` (never `Safe`) in both whole-call and
    scalar-wrapped contexts. -/
theorem release_place_actual_in_return_is_not_safe (ctx : ReturnContext) :
    gatewayVerdict .releaseNone .placeMember ctx = .unknown ∧
      gatewayVerdict .releaseNone .placeMember ctx ≠ .safe := by
  cases ctx <;> decide

/-- `void *p = q_alloc(); q_free(p); return r_release_code(p);` faults with
    a double release in concrete execution and reports `Unsafe` (never `Safe`). -/
theorem release_already_freed_in_return_is_unsafe (ctx : ReturnContext) :
    concreteOutcome .releaseNone .releasedLocal ctx = .doubleRelease ∧
      gatewayVerdict .releaseNone .releasedLocal ctx = .unsafe_ ∧
      gatewayVerdict .releaseNone .releasedLocal ctx ≠ .safe := by
  cases ctx <;> decide

/-- `void *p = q_alloc(); return r_borrow_code(p);` leaks `p` in concrete
    execution (a `None`-result call escapes nothing) and reports `Unsafe`
    (never `Safe`). -/
theorem borrow_live_local_in_return_is_unsafe (ctx : ReturnContext) :
    concreteOutcome .borrowNone .liveLocal ctx = .leak ∧
      gatewayVerdict .borrowNone .liveLocal ctx = .unsafe_ ∧
      gatewayVerdict .borrowNone .liveLocal ctx ≠ .safe := by
  cases ctx <;> decide

/-- `return q_realloc(p, n);` (a `Reallocated` result) always stays `Unknown`
    (never `Safe`). -/
theorem reallocated_return_call_always_unknown
    (a : ActualArgKind) (ctx : ReturnContext) :
    gatewayVerdict .reallocated a ctx = .unknown ∧
      gatewayVerdict .reallocated a ctx ≠ .safe := by
  cases a <;> cases ctx <;> decide

/-! ## Positive control theorems -/

/-- `return r_borrow_code(p);` on a formal `void *p` executes cleanly (`ok`)
    and certifies `Safe`. -/
theorem borrow_formal_in_return_is_safe :
    concreteOutcome .borrowNone .formalBorrowed .wholeCall = .ok ∧
      gatewayVerdict .borrowNone .formalBorrowed .wholeCall = .safe := by
  decide

/-- `return q_alloc();` returning fresh owned custody in whole-call position
    executes cleanly (`ok`) and certifies `Safe`. -/
theorem owned_alloc_in_return_is_safe :
    concreteOutcome .ownedFresh .none .wholeCall = .ok ∧
      gatewayVerdict .ownedFresh .none .wholeCall = .safe := by
  decide

/-! ## Master fail-closed soundness and bridge to `QCore.ReturnCallCustody` -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`
    for a return-position call, concrete execution produces `ok`. -/
theorem soundness_fail_closed
    (c : CallContractKind) (a : ActualArgKind) (ctx : ReturnContext)
    (hsafe : gatewayVerdict c a ctx = .safe) :
    concreteOutcome c a ctx = .ok := by
  cases c <;> cases a <;> cases ctx <;>
    simp_all [gatewayVerdict, returnRouteAdmitsShape, concreteOutcome]

/-- Corollary: no concrete leak can ever be certified `Safe`. -/
theorem leak_is_never_safe
    (c : CallContractKind) (a : ActualArgKind) (ctx : ReturnContext)
    (hleak : concreteOutcome c a ctx = .leak) :
    gatewayVerdict c a ctx ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed c a ctx hsafe
  rw [hleak] at hok
  cases hok

/-- Corollary: no concrete double release can ever be certified `Safe`. -/
theorem double_release_is_never_safe
    (c : CallContractKind) (a : ActualArgKind) (ctx : ReturnContext)
    (hdbl : concreteOutcome c a ctx = .doubleRelease) :
    gatewayVerdict c a ctx ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed c a ctx hsafe
  rw [hdbl] at hok
  cases hok

/-- Corollary: no concrete use-after-release can ever be certified `Safe`. -/
theorem use_after_release_is_never_safe
    (c : CallContractKind) (a : ActualArgKind) (ctx : ReturnContext)
    (huaf : concreteOutcome c a ctx = .useAfterRelease) :
    gatewayVerdict c a ctx ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed c a ctx hsafe
  rw [huaf] at hok
  cases hok

/-- Bridge to `QCore.ReturnCallCustody`: every result mode admitted by
    `escapes_only_fresh_custody` leaves every prior site untouched, so the
    return position discharges no pre-existing caller obligation. -/
theorem bridge_admitted_modes_discharge_nothing_prior
    (m : ResultMode) (st : State) (s : Site)
    (hm : escapesOnlyFreshCustody m = true) (hs : s < st.nextSite) :
    (returnCall m st).custody s = st.custody s :=
  admitted_modes_discharge_nothing_prior m st s hm hs

/-- Bridge to `QCore.ReturnCallCustody`: refusing `Reallocated` is non-vacuous
    because admitting it would discharge a live pre-state parameter obligation. -/
theorem bridge_reallocated_refusal_non_vacuous
    (st : State) (p : Site) (hp : p < st.nextSite)
    (hlive : st.custody p = some .live) :
    p < st.nextSite ∧ st.custody p = some .live ∧
      (returnCall (.reallocated p) st).custody p = some .escaped :=
  a_reallocated_result_would_have_discharged_its_parameter st p hp hlive

end QCore.ReturnPositionSubshapeB
