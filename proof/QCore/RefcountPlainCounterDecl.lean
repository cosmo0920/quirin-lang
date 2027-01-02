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

import QCore.ReferenceCount

/-!
# Plain-counter vs. reference-count atomic primitive declaration boundary
(card REFCOUNT-PLAIN-COUNTER-DECLARATION, contract spec §C04.17, gateway rules 13b/13c)

Formalizes the fail-closed conformance boundary separating uncontracted atomic
counter primitives (e.g., `rd_atomic32_add`, `rd_atomic32_sub`, `rd_atomic32_set`,
which back both `rd_refcnt_t` reference counts and plain `rd_atomic32_t`
statistics counters), explicitly contracted borrowed plain-counter operations
(e.g., `rd_atomic64_add`/`_sub`/`_set`/`_get` with `resource_borrowed` and
`resource_return_none`), and reference-count keep/drop wrappers
(`resource_reference_kept` / `resource_reference_dropped`), corresponding to:

* `crates/qcore-c-gateway/src/reference_count.rs` (`RefEvent::Counter`,
  `decide_keep`, `decide_drop`, `decide_exit`, `ref_step`)
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`apply`: only
  explicit `ReferenceOperation` clauses alter reference families)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (uncontracted callees refuse
  fail-closed with `call to uncontracted function`)

Key invariants proved:
1. **Uncontracted atomic counter primitives always refuse**: calling an
   uncontracted `rd_atomic32_*`-shaped primitive (`add`, `sub`, or `set`) on
   either a plain counter or a reference-count field steps via
   `QCore.ReferenceCount.Event.counter`, sets `refused = true`, and yields
   `Unknown` (never `Safe`), even when placed beside balanced `ref_keep` /
   `ref_drop`.
2. **Plain-counter / refcount separation**: an explicitly contracted borrowed
   plain-counter operation (`resource_borrowed`, `resource_return_none`, no
   reference clause) leaves `State.families` unchanged — it can neither mint
   a reference family nor discharge a live `ref_keep` / `ref_new` obligation.
   An unbalanced keep or acquire followed by a plain-counter decrement/increment
   remains `Unsafe` (`Leak`, never `Safe`).
3. **Post-drop refusal**: invoking a borrowed plain-counter operation on a
   handle after its possibly-final `ref_drop` refuses (`Unknown`, never `Safe`).
4. **Positive controls**: explicitly contracted borrowed plain-counter
   operations certify `Safe` both standalone on a plain counter and alongside
   balanced `ref_keep`/`ref_drop` or `ref_new`/`ref_drop`.
5. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   concrete execution has no uncontracted atomic primitive, no unbalanced
   reference obligation, and no post-drop use.
-/

namespace QCore.RefcountPlainCounterDecl

open QCore.ReferenceCount

/-! ## Verdict, atomic counter operations, operand roles, and scenarios -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Atomic counter operation shape (`add`, `sub`, `set`). -/
inductive CounterOp where
  | add
  | sub
  | set
  deriving DecidableEq, Repr

/-- Whether the atomic operand backs a plain statistics counter or a
    reference count (`rd_refcnt_t`). -/
inductive OperandRole where
  | plainCounter
  | refCountField
  deriving DecidableEq, Repr

/-- Conformance scenarios for `REFCOUNT-PLAIN-COUNTER-DECLARATION`. -/
inductive Scenario where
  /-- Calling an uncontracted atomic counter primitive (`rd_atomic32_add`/`_sub`/`_set`)
      on either a plain statistics counter or a reference-count field. -/
  | uncontractedPrimitive (op : CounterOp) (role : OperandRole)
  /-- Calling an uncontracted atomic counter primitive beside balanced
      `ref_keep(p); ...; ref_drop(p);`. -/
  | uncontractedBesideBalancedRef (op : CounterOp)
  /-- Taking a reference (`ref_keep(p)`) and calling an explicitly contracted
      borrowed plain-counter operation without a matching `ref_drop(p)`. -/
  | plainCounterCannotDischargeKeep (op : CounterOp)
  /-- Acquiring a reference (`p = ref_new()`) and calling an explicitly
      contracted borrowed plain-counter operation without `ref_drop(p)`. -/
  | plainCounterCannotDischargeAcquire (op : CounterOp)
  /-- Calling an explicitly contracted borrowed plain-counter operation on an
      object after its possibly-final `ref_drop(p)`. -/
  | plainCounterAfterFinalDrop (op : CounterOp)
  /-- Calling an explicitly contracted borrowed plain-counter operation
      standalone on a plain statistics counter. -/
  | contractedPlainCounterStandalone (op : CounterOp)
  /-- Calling an explicitly contracted borrowed plain-counter operation
      alongside balanced `ref_keep(p); ...; ref_drop(p);`. -/
  | contractedPlainCounterBesideKeepDrop (op : CounterOp)
  /-- Calling an explicitly contracted borrowed plain-counter operation
      alongside balanced `p = ref_new(); ...; ref_drop(p);`. -/
  | contractedPlainCounterBesideAcquireDrop (op : CounterOp)
  deriving DecidableEq, Repr

/-- Concrete accounting status of a scenario. -/
inductive ConcreteOutcome where
  /-- Every atomic call is contracted with a plain-counter contract, every
      reference is balanced, and no handle is used after drop. -/
  | balanced
  /-- An uncontracted atomic primitive was called without a declaration
      separating plain counters from reference counts. -/
  | uncontractedAtomicPrimitive
  /-- A live reference obligation was not discharged by a reference drop. -/
  | unbalancedRefcount
  /-- A handle was accessed by a borrowed counter operation after its
      possibly-final reference drop. -/
  | useAfterFinalDrop
  deriving DecidableEq, Repr

/-- Concrete outcome per scenario. -/
def concreteOutcome : Scenario → ConcreteOutcome
  | .uncontractedPrimitive _ _ => .uncontractedAtomicPrimitive
  | .uncontractedBesideBalancedRef _ => .uncontractedAtomicPrimitive
  | .plainCounterCannotDischargeKeep _ => .unbalancedRefcount
  | .plainCounterCannotDischargeAcquire _ => .unbalancedRefcount
  | .plainCounterAfterFinalDrop _ => .useAfterFinalDrop
  | .contractedPlainCounterStandalone _ => .balanced
  | .contractedPlainCounterBesideKeepDrop _ => .balanced
  | .contractedPlainCounterBesideAcquireDrop _ => .balanced

/-- Event trace in `QCore.ReferenceCount` corresponding to each scenario.
    An uncontracted atomic primitive maps to `Event.counter 0`; an explicitly
    contracted borrowed plain-counter operation maps to `Event.use 0`
    (borrowed read/update with no reference-family mutation). -/
def scenarioTrace : Scenario → List Event
  | .uncontractedPrimitive _ _ => [.counter 0]
  | .uncontractedBesideBalancedRef _ => [.keep 0, .counter 0, .drop 0]
  | .plainCounterCannotDischargeKeep _ => [.keep 0, .use 0]
  | .plainCounterCannotDischargeAcquire _ => [.acquire 0, .use 0]
  | .plainCounterAfterFinalDrop _ => [.keep 0, .drop 0, .use 0]
  | .contractedPlainCounterStandalone _ => [.use 0]
  | .contractedPlainCounterBesideKeepDrop _ => [.keep 0, .use 0, .drop 0]
  | .contractedPlainCounterBesideAcquireDrop _ => [.acquire 0, .use 0, .drop 0]

/-- Projection from `QCore.ReferenceCount.Outcome` to three-valued `Verdict`. -/
def outcomeToVerdict : Outcome → Verdict
  | .safe => .safe
  | .refused => .unknown
  | .leak | .violation => .unsafe_

/-- Gateway verdict per scenario, derived directly from `QCore.ReferenceCount.run`. -/
def gatewayVerdict (s : Scenario) : Verdict :=
  outcomeToVerdict (outcome (run (scenarioTrace s)))

/-! ## Structural separation theorems over `QCore.ReferenceCount` -/

/-- Stepping an uncontracted atomic counter primitive always marks the path
    refused (`refused = true`). -/
theorem uncontracted_counter_sets_refused (st : State) (n : Nat) :
    (step st (.counter n)).refused = true := rfl

/-- Stepping an uncontracted atomic counter primitive never yields `Outcome.safe`. -/
theorem uncontracted_counter_never_safe (st : State) (n : Nat) :
    outcome (step st (.counter n)) ≠ .safe := by
  unfold outcome step refuse
  cases st.violation <;> simp

/-- A borrowed plain-counter operation (`Event.use`) never alters the tracked
    reference families (it neither mints nor discharges any reference). -/
theorem borrowed_counter_preserves_families (st : State) (n : Nat) :
    (step st (.use n)).families = st.families := by
  simp only [step]
  split <;> rfl

/-- A borrowed plain-counter operation (`Event.use`) never discharges an
    already-owing reference family: the resulting state is never `Outcome.safe`. -/
theorem borrowed_counter_cannot_discharge_owing (st : State) (n : Nat)
    (e : Nat × Nat × Bool) (he : e ∈ st.families)
    (howes : owed (.known e.2.1) e.2.2 ≠ some 0) :
    outcome (step st (.use n)) ≠ .safe := by
  apply a_missing_drop_is_never_safe (step st (.use n)) e
  · rw [borrowed_counter_preserves_families]
    exact he
  · exact howes

/-! ## Negative fail-closed control theorems -/

/-- An uncontracted atomic counter primitive (`rd_atomic32_add`/`_sub`/`_set`)
    always refuses (`Unknown`, never `Safe`), regardless of whether the operand
    is a plain statistics counter or a reference-count field. -/
theorem uncontracted_primitive_refused (op : CounterOp) (role : OperandRole) :
    gatewayVerdict (.uncontractedPrimitive op role) = .unknown ∧
      gatewayVerdict (.uncontractedPrimitive op role) ≠ .safe := by
  cases op <;> cases role <;> decide

/-- An uncontracted atomic counter primitive beside balanced `ref_keep`/`ref_drop`
    always refuses (`Unknown`, never `Safe` and never misreported as `Leak`). -/
theorem uncontracted_beside_balanced_ref_refused (op : CounterOp) :
    outcome (run (scenarioTrace (.uncontractedBesideBalancedRef op))) = .refused ∧
      gatewayVerdict (.uncontractedBesideBalancedRef op) = .unknown ∧
      gatewayVerdict (.uncontractedBesideBalancedRef op) ≠ .safe := by
  cases op <;> decide

/-- A contracted borrowed plain-counter operation cannot discharge a live
    `ref_keep(p)` obligation: the function reports `Leak` (`Unsafe`, never `Safe`). -/
theorem plain_counter_cannot_discharge_keep (op : CounterOp) :
    outcome (run (scenarioTrace (.plainCounterCannotDischargeKeep op))) = .leak ∧
      gatewayVerdict (.plainCounterCannotDischargeKeep op) = .unsafe_ ∧
      gatewayVerdict (.plainCounterCannotDischargeKeep op) ≠ .safe := by
  cases op <;> decide

/-- A contracted borrowed plain-counter operation cannot discharge a live
    `ref_new()` obligation: the function reports `Leak` (`Unsafe`, never `Safe`). -/
theorem plain_counter_cannot_discharge_acquire (op : CounterOp) :
    outcome (run (scenarioTrace (.plainCounterCannotDischargeAcquire op))) = .leak ∧
      gatewayVerdict (.plainCounterCannotDischargeAcquire op) = .unsafe_ ∧
      gatewayVerdict (.plainCounterCannotDischargeAcquire op) ≠ .safe := by
  cases op <;> decide

/-- Calling a contracted borrowed plain-counter operation on a handle after its
    possibly-final `ref_drop(p)` refuses (`Unknown`, never `Safe`). -/
theorem plain_counter_after_final_drop_refused (op : CounterOp) :
    outcome (run (scenarioTrace (.plainCounterAfterFinalDrop op))) = .refused ∧
      gatewayVerdict (.plainCounterAfterFinalDrop op) = .unknown ∧
      gatewayVerdict (.plainCounterAfterFinalDrop op) ≠ .safe := by
  cases op <;> decide

/-! ## Positive control theorems -/

/-- An explicitly contracted borrowed plain-counter operation standalone on a
    plain counter is balanced and certifies `Safe`. -/
theorem contracted_plain_counter_standalone_safe (op : CounterOp) :
    concreteOutcome (.contractedPlainCounterStandalone op) = .balanced ∧
      gatewayVerdict (.contractedPlainCounterStandalone op) = .safe := by
  cases op <;> decide

/-- An explicitly contracted borrowed plain-counter operation alongside balanced
    `ref_keep(p); ...; ref_drop(p);` is balanced and certifies `Safe`. -/
theorem contracted_plain_counter_beside_keep_drop_safe (op : CounterOp) :
    concreteOutcome (.contractedPlainCounterBesideKeepDrop op) = .balanced ∧
      gatewayVerdict (.contractedPlainCounterBesideKeepDrop op) = .safe := by
  cases op <;> decide

/-- An explicitly contracted borrowed plain-counter operation alongside balanced
    `p = ref_new(); ...; ref_drop(p);` is balanced and certifies `Safe`. -/
theorem contracted_plain_counter_beside_acquire_drop_safe (op : CounterOp) :
    concreteOutcome (.contractedPlainCounterBesideAcquireDrop op) = .balanced ∧
      gatewayVerdict (.contractedPlainCounterBesideAcquireDrop op) = .safe := by
  cases op <;> decide

/-! ## Master fail-closed soundness -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
    the scenario is concretely balanced (no uncontracted atomic primitive, no
    unbalanced reference count, and no post-drop handle access). -/
theorem soundness_fail_closed (s : Scenario) (hsafe : gatewayVerdict s = .safe) :
    concreteOutcome s = .balanced := by
  cases s with
  | uncontractedPrimitive op role =>
      exact False.elim ((uncontracted_primitive_refused op role).2 hsafe)
  | uncontractedBesideBalancedRef op =>
      exact False.elim ((uncontracted_beside_balanced_ref_refused op).2.2 hsafe)
  | plainCounterCannotDischargeKeep op =>
      exact False.elim ((plain_counter_cannot_discharge_keep op).2.2 hsafe)
  | plainCounterCannotDischargeAcquire op =>
      exact False.elim ((plain_counter_cannot_discharge_acquire op).2.2 hsafe)
  | plainCounterAfterFinalDrop op =>
      exact False.elim ((plain_counter_after_final_drop_refused op).2.2 hsafe)
  | contractedPlainCounterStandalone _ => rfl
  | contractedPlainCounterBesideKeepDrop _ => rfl
  | contractedPlainCounterBesideAcquireDrop _ => rfl

/-- Corollary: no scenario containing an uncontracted atomic primitive is ever
    certified `Safe`. -/
theorem uncontracted_atomic_never_safe (s : Scenario)
    (hu : concreteOutcome s = .uncontractedAtomicPrimitive) :
    gatewayVerdict s ≠ .safe := by
  intro hsafe
  have hb := soundness_fail_closed s hsafe
  rw [hu] at hb
  cases hb

/-- Corollary: no scenario with an unbalanced reference count is ever
    certified `Safe`. -/
theorem unbalanced_refcount_never_safe (s : Scenario)
    (hl : concreteOutcome s = .unbalancedRefcount) :
    gatewayVerdict s ≠ .safe := by
  intro hsafe
  have hb := soundness_fail_closed s hsafe
  rw [hl] at hb
  cases hb

/-- Corollary: no scenario accessing a handle after a possibly-final drop is
    ever certified `Safe`. -/
theorem use_after_drop_never_safe (s : Scenario)
    (hd : concreteOutcome s = .useAfterFinalDrop) :
    gatewayVerdict s ≠ .safe := by
  intro hsafe
  have hb := soundness_fail_closed s hsafe
  rw [hd] at hb
  cases hb

end QCore.RefcountPlainCounterDecl
