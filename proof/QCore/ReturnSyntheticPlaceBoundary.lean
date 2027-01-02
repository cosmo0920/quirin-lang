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
# Return-call synthetic place conformance boundary
(card `RETURN-CALL-SYNTHETIC-PLACE-PRESENTED`, gateway return desugaring)

Formalizes the fail-closed namespace isolation and conformance boundary for
the reserved synthetic destination place (`RETURN_RESULT_PLACE` =
`__qcore_returned_value`) used internally when desugaring `return CALL(args);`
into `RETURN_RESULT_PLACE = CALL(args); return RETURN_RESULT_PLACE;`,
corresponding to:

* `crates/qcore-c-gateway/src/legacy_return_call.rs`
  (`RETURN_RESULT_PLACE`, `place_is_unspelled`, `escapes_only_fresh_custody`)
* `crates/qcore-c-gateway/src/legacy_return_routes.rs`
  (`return_call_instruction`, `return_expression_instruction`)
* `crates/qcore-c-gateway/src/legacy_cfg_builder.rs`
  (`Statement::Return` lowering with `RETURN_RESULT_PLACE`)
* `crates/qcore-c-gateway/src/legacy_classify.rs`
  (`destination != return_call::RETURN_RESULT_PLACE` guard)

Key invariants proved:
1. **Synthetic-place collision refusal**: whenever user source spells the
   reserved synthetic place (`__qcore_returned_value`), `place_is_unspelled`
   is `false`, every return-call desugaring route declines fail-closed, and
   the verdict is never `Safe`.
2. **Uncontracted call refusal**: `return opaque_fn(p);` never flips to `Safe`
   and stays `Unknown` when no local resource leaks.
3. **Leak preservation**: `void *p = q_alloc(); return r_borrow_code(p);`
   leaks `p` in concrete execution and reports `Unsafe` (never `Safe`),
   whether or not the synthetic place is spelled in source.
4. **Reallocated result refusal**: `return q_realloc(p, n);` stays non-`Safe`,
   bridged to `QCore.ReturnCallCustody`.
5. **Positive controls**: clean `return r_borrow_code(p);` and `return q_alloc();`
   without synthetic-name collision execute cleanly (`ok`) and certify `Safe`.
6. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   the reserved synthetic place is unspelled in source AND concrete execution
   produces `ok`.
-/

namespace QCore.ReturnSyntheticPlaceBoundary

open QCore.ReturnCallCustody

/-! ## Verdict, namespace status, call contract classes, and caller state -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Whether the reserved synthetic place (`__qcore_returned_value`) appears
    anywhere in the analysed token stream (`place_is_unspelled`). -/
inductive PlaceNamespace where
  /-- `place_is_unspelled == true`: reserved name absent from source. -/
  | unspelled
  /-- `place_is_unspelled == false`: user source declares or names the
      reserved synthetic place. -/
  | spelledInSource
  deriving DecidableEq, Repr

/-- Classification of the callee in `return CALL(args);`. -/
inductive ReturnCallKind where
  /-- Callee has no declared contract (`opaque_fn`). -/
  | uncontracted
  /-- Contracted call borrowing its argument with `ResourceReturnMode::None`
      (`r_borrow_code`). -/
  | borrowNone
  /-- Contracted call producing a fresh `ResourceReturnMode::Owned` pointer
      (`q_alloc`). -/
  | ownedFresh
  /-- Contracted call returning `ResourceReturnMode::Reallocated` (`q_realloc`). -/
  | reallocated
  deriving DecidableEq, Repr

/-- Caller-side resource state at the `return CALL(args);` statement. -/
inductive CallerState where
  /-- No live caller-owned local (e.g. borrowed formal `void *p` or no args). -/
  | formalBorrowed
  /-- A caller-owned local `void *p = q_alloc();` is still live at exit. -/
  | liveLocal
  /-- A caller-owned local `void *p = q_alloc(); q_free(p);` was already freed
      and is passed to the returned call. -/
  | releasedLocal
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of desugaring and executing `return CALL(args);`. -/
inductive ConcreteOutcome where
  | ok
  | namespaceCollision
  | leak
  | useAfterRelease
  | unmodeledEscape
  | unknownEffect
  deriving DecidableEq, Repr

/-! ## Concrete semantics -/

/-- Concrete outcome of executing `return CALL(args);` under namespace status
    `ns`, callee contract `c`, and caller state `s`.

    If `ns = .spelledInSource`, writing the desugared call result into the
    reserved place would collide with a user binding (`namespaceCollision`),
    unless a live local already leaks at exit (`leak`). -/
def concreteOutcome (ns : PlaceNamespace) (c : ReturnCallKind) (s : CallerState) :
    ConcreteOutcome :=
  match ns, c, s with
  | .spelledInSource, _, .liveLocal => .leak
  | .spelledInSource, _, _ => .namespaceCollision
  | .unspelled, .uncontracted, .liveLocal => .leak
  | .unspelled, .uncontracted, _ => .unknownEffect
  | .unspelled, .reallocated, _ => .unmodeledEscape
  | .unspelled, .borrowNone, .formalBorrowed => .ok
  | .unspelled, .borrowNone, .liveLocal => .leak
  | .unspelled, .borrowNone, .releasedLocal => .useAfterRelease
  | .unspelled, .ownedFresh, .formalBorrowed => .ok
  | .unspelled, .ownedFresh, .liveLocal => .leak
  | .unspelled, .ownedFresh, .releasedLocal => .useAfterRelease

/-! ## Gateway decision model -/

/-- Whether the gateway's return-call desugaring gate (`place_is_unspelled`
    and `escapes_only_fresh_custody` in `legacy_return_routes.rs`) admits
    binding `RETURN_RESULT_PLACE = CALL(args)`. -/
def desugaringAdmitted (ns : PlaceNamespace) (c : ReturnCallKind) : Bool :=
  match ns, c with
  | .spelledInSource, _ => false
  | .unspelled, .uncontracted => false
  | .unspelled, .reallocated => false
  | .unspelled, .borrowNone => true
  | .unspelled, .ownedFresh => true

/-- Gateway verdict for `(ns, c, s)`, reflecting:
    * fail-closed refusal (`Unknown`) whenever `desugaringAdmitted = false`
      (except when a live local leaks at exit, where `report_leaks` still
      reports `Unsafe` per `Safe < Pending < Unknown < Unsafe`),
    * full CFG custody analysis when `desugaringAdmitted = true`. -/
def gatewayVerdict (ns : PlaceNamespace) (c : ReturnCallKind) (s : CallerState) :
    Verdict :=
  if !desugaringAdmitted ns c then
    match s with
    | .liveLocal => .unsafe_
    | .formalBorrowed | .releasedLocal => .unknown
  else
    match s with
    | .formalBorrowed => .safe
    | .liveLocal => .unsafe_
    | .releasedLocal => .unsafe_

/-! ## Negative fail-closed control theorems -/

/-- Whenever user source spells the reserved synthetic place
    (`__qcore_returned_value`), desugaring is declined and the verdict is
    never `Safe`. -/
theorem synthetic_place_collision_never_safe
    (c : ReturnCallKind) (s : CallerState) :
    desugaringAdmitted .spelledInSource c = false ∧
      gatewayVerdict .spelledInSource c s ≠ .safe := by
  cases c <;> cases s <;> decide

/-- A function declaring `__qcore_returned_value` and returning
    `r_borrow_code(p)` on a borrowed formal stays `Unknown` (never `Safe`). -/
theorem synthetic_place_collision_borrow_formal_is_unknown :
    concreteOutcome .spelledInSource .borrowNone .formalBorrowed = .namespaceCollision ∧
      gatewayVerdict .spelledInSource .borrowNone .formalBorrowed = .unknown ∧
      gatewayVerdict .spelledInSource .borrowNone .formalBorrowed ≠ .safe := by
  decide

/-- A function declaring `__qcore_returned_value` and returning `q_alloc()`
    stays `Unknown` (never `Safe`). -/
theorem synthetic_place_collision_owned_alloc_is_unknown :
    concreteOutcome .spelledInSource .ownedFresh .formalBorrowed = .namespaceCollision ∧
      gatewayVerdict .spelledInSource .ownedFresh .formalBorrowed = .unknown ∧
      gatewayVerdict .spelledInSource .ownedFresh .formalBorrowed ≠ .safe := by
  decide

/-- Returning an uncontracted call `return opaque_fn(p);` on a borrowed formal
    stays `Unknown`, and is never `Safe` under any namespace or caller state. -/
theorem uncontracted_return_call_stays_unknown
    (ns : PlaceNamespace) (s : CallerState) :
    gatewayVerdict ns .uncontracted .formalBorrowed = .unknown ∧
      gatewayVerdict ns .uncontracted s ≠ .safe := by
  cases ns <;> cases s <;> decide

/-- Returning a leaking call `void *p = q_alloc(); return r_borrow_code(p);`
    leaks `p` in concrete execution and reports `Unsafe` (never `Safe`),
    whether or not `__qcore_returned_value` is spelled in source. -/
theorem leaking_return_call_is_unsafe (ns : PlaceNamespace) :
    concreteOutcome ns .borrowNone .liveLocal = .leak ∧
      gatewayVerdict ns .borrowNone .liveLocal = .unsafe_ ∧
      gatewayVerdict ns .borrowNone .liveLocal ≠ .safe := by
  cases ns <;> decide

/-- Returning a `Reallocated` call `return q_realloc(p, n);` is declined by
    desugaring and never certified `Safe`. -/
theorem reallocated_return_call_never_safe
    (ns : PlaceNamespace) (s : CallerState) :
    desugaringAdmitted ns .reallocated = false ∧
      gatewayVerdict ns .reallocated s ≠ .safe := by
  cases ns <;> cases s <;> decide

/-! ## Positive control theorems -/

/-- Clean `return r_borrow_code(p);` without synthetic-name collision executes
    cleanly (`ok`) and certifies `Safe`. -/
theorem clean_borrow_return_is_safe :
    concreteOutcome .unspelled .borrowNone .formalBorrowed = .ok ∧
      gatewayVerdict .unspelled .borrowNone .formalBorrowed = .safe := by
  decide

/-- Clean `return q_alloc();` without synthetic-name collision executes
    cleanly (`ok`) and certifies `Safe`. -/
theorem clean_owned_return_is_safe :
    concreteOutcome .unspelled .ownedFresh .formalBorrowed = .ok ∧
      gatewayVerdict .unspelled .ownedFresh .formalBorrowed = .safe := by
  decide

/-! ## Master fail-closed soundness and bridge to `QCore.ReturnCallCustody` -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`
    for a desugared return call, the reserved synthetic place is unspelled in
    source AND concrete execution produces `ok`. -/
theorem soundness_fail_closed
    (ns : PlaceNamespace) (c : ReturnCallKind) (s : CallerState)
    (hsafe : gatewayVerdict ns c s = .safe) :
    ns = .unspelled ∧ concreteOutcome ns c s = .ok := by
  cases ns <;> cases c <;> cases s <;>
    simp_all [gatewayVerdict, desugaringAdmitted, concreteOutcome]

/-- Corollary: no namespace collision can ever be certified `Safe`. -/
theorem namespace_collision_is_never_safe
    (ns : PlaceNamespace) (c : ReturnCallKind) (s : CallerState)
    (hcol : concreteOutcome ns c s = .namespaceCollision) :
    gatewayVerdict ns c s ≠ .safe := by
  intro hsafe
  have ⟨_, hok⟩ := soundness_fail_closed ns c s hsafe
  rw [hcol] at hok
  cases hok

/-- Corollary: no concrete leak can ever be certified `Safe`. -/
theorem leak_is_never_safe
    (ns : PlaceNamespace) (c : ReturnCallKind) (s : CallerState)
    (hleak : concreteOutcome ns c s = .leak) :
    gatewayVerdict ns c s ≠ .safe := by
  intro hsafe
  have ⟨_, hok⟩ := soundness_fail_closed ns c s hsafe
  rw [hleak] at hok
  cases hok

/-- Corollary: no concrete use-after-release can ever be certified `Safe`. -/
theorem use_after_release_is_never_safe
    (ns : PlaceNamespace) (c : ReturnCallKind) (s : CallerState)
    (huaf : concreteOutcome ns c s = .useAfterRelease) :
    gatewayVerdict ns c s ≠ .safe := by
  intro hsafe
  have ⟨_, hok⟩ := soundness_fail_closed ns c s hsafe
  rw [huaf] at hok
  cases hok

/-- Bridge to `QCore.ReturnCallCustody`: every result mode admitted into the
    isolated synthetic place leaves every prior site untouched, so internal
    desugaring discharges no pre-existing caller obligation. -/
theorem bridge_admitted_modes_discharge_nothing_prior
    (m : ResultMode) (st : State) (s : Site)
    (hm : escapesOnlyFreshCustody m = true) (hs : s < st.nextSite) :
    (returnCall m st).custody s = st.custody s :=
  admitted_modes_discharge_nothing_prior m st s hm hs

/-- Bridge to `QCore.ReturnCallCustody`: refusing `Reallocated` is non-vacuous
    because admitting it through `RETURN_RESULT_PLACE` would discharge a live
    pre-state parameter obligation. -/
theorem bridge_reallocated_refusal_non_vacuous
    (st : State) (p : Site) (hp : p < st.nextSite)
    (hlive : st.custody p = some .live) :
    p < st.nextSite ∧ st.custody p = some .live ∧
      (returnCall (.reallocated p) st).custody p = some .escaped :=
  a_reallocated_result_would_have_discharged_its_parameter st p hp hlive

end QCore.ReturnSyntheticPlaceBoundary
