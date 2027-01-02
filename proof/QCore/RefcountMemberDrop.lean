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
import QCore.NullableReferenceDrop

/-!
# Member-held reference drop conformance boundary
(card REFCOUNT-MEMBER-REFERENCE-DROP, gateway rule 13b)

Formalizes the fail-closed conformance boundary for dropping a reference-counted
handle stored in a struct member (`ref_drop(owner->item);`) inside an owner's
destructor, corresponding to:

* `crates/qcore-c-gateway/src/reference_count.rs` (`Binding`, `DropActual`,
  `decide_drop`, `decide_drop_actual`, `decide_exit`)
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`actual_name`,
  `drop_actual`, `apply` for `ReferenceOperation::Dropped`)
* `crates/qcore-c-gateway/src/legacy_call_argument_access.rs` (W45
  `member_release` admits only `ResourceParameterMode::Released`, never
  `resource_reference_dropped`)

Key invariants proved:
1. **Member operand drop always refuses**: a struct member expression
   `owner->item` is not a plain identifier (`actual_name` returns `none`), so
   `legacy_reference_count::apply` resolves it to `DropActual.plain .other` and
   `decideDropActual` returns `.drop (.refuse .unheld)` (`reference-drop-unheld`),
   whether or not the drop is guarded by `if (owner->item)` and whether or not
   the drop contract is declared `nullable`.
2. **Macro-copied member local drop always refuses**: copying `owner->item`
   into a block-scope local (`void *tmp = owner->item; ref_drop(tmp);`) yields
   an unbound/untracked local (`DropActual.plain .unbound`), which also refuses
   with `.drop (.refuse .unheld)` regardless of null guard or nullability.
3. **Unbalanced local keep stays non-`Safe`**: `ref_keep(p)` without a matching
   `ref_drop(p)` leaves a family owing 1 reference at exit (`Outcome.leak`),
   reported `Unsafe` (never `Safe`).
4. **Positive controls**: balanced local `ref_keep(p); ref_drop(p);` and
   balanced local `void *p = ref_new(); ref_drop(p);` discharge the local
   reference family (`DropDecision.final`, exit owed = 0) and certify `Safe`.
5. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   concrete execution is balanced (neither an unverified member-held reference
   drop nor a reference leak).
-/

namespace QCore.RefcountMemberDrop

open QCore.ReferenceCount
open QCore.NullableReferenceDrop

/-! ## Verdict, drop operand classification, and scenario model -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Classification of the actual passed to `ref_drop(...)` / `ref_drop_nullable(...)`. -/
inductive DropOperand where
  /-- Plain local identifier `p` (or pointer cast `(T *)p`) with abstract binding `b`. -/
  | plainName (b : Binding)
  /-- Struct member expression `owner->item` (unguarded or inside `if (owner->item)`).
      `legacy_reference_count::actual_name` returns `none` for member expressions. -/
  | memberField (guarded : Bool)
  /-- Block-scope copy of a struct member (`void *tmp = owner->item; ref_drop(tmp);`),
      unguarded or inside `if (tmp)`. The local is not bound to a tracked family. -/
  | memberCopyLocal (guarded : Bool)
  deriving DecidableEq, Repr

/-- How `legacy_reference_count::apply` resolves a `DropOperand` into a
    `QCore.NullableReferenceDrop.DropActual`. -/
def resolveDropOperand : DropOperand → DropActual
  | .plainName b => .plain b
  | .memberField _ => .plain .other
  | .memberCopyLocal _ => .plain .unbound

/-- Conformance scenarios for `REFCOUNT-MEMBER-REFERENCE-DROP`. -/
inductive Scenario where
  /-- Destructor drops a member-held reference directly (`ref_drop(owner->item)`),
      optionally under `if (owner->item)` and with either non-nullable or nullable drop. -/
  | memberDrop (nullable : Bool) (guarded : Bool)
  /-- Destructor copies `owner->item` into a local and drops it
      (`void *tmp = owner->item; ref_drop(tmp);`), optionally under `if (tmp)`. -/
  | memberCopyDrop (nullable : Bool) (guarded : Bool)
  /-- Local `ref_keep(p)` without a matching `ref_drop(p)`. -/
  | unbalancedLocalKeep
  /-- Balanced local `ref_keep(p); ref_drop(p);` (non-nullable or nullable drop). -/
  | balancedLocalKeepDrop (nullable : Bool)
  /-- Balanced local `void *p = ref_new(); ref_drop(p);` (non-nullable or nullable drop). -/
  | balancedLocalAcquireDrop (nullable : Bool)
  deriving DecidableEq, Repr

/-- Concrete reference-accounting status of a scenario from the local function's
    perspective. -/
inductive ConcreteOutcome where
  /-- Every locally taken or acquired reference is balanced; no unverified
      member-held reference is dropped. -/
  | balanced
  /-- The function drops a member-held reference that the local route never
      took or proved owned by the destructor. -/
  | unverifiedMemberRefDrop
  /-- The function leaves a locally taken reference unbalanced (leaked). -/
  | leak
  deriving DecidableEq, Repr

/-- Concrete outcome per scenario. -/
def concreteOutcome : Scenario → ConcreteOutcome
  | .memberDrop _ _ => .unverifiedMemberRefDrop
  | .memberCopyDrop _ _ => .unverifiedMemberRefDrop
  | .unbalancedLocalKeep => .leak
  | .balancedLocalKeepDrop _ => .balanced
  | .balancedLocalAcquireDrop _ => .balanced

/-- Gateway verdict per scenario, derived directly from
    `QCore.NullableReferenceDrop.decideDropActual` and
    `QCore.ReferenceCount.run`. -/
def gatewayVerdict : Scenario → Verdict
  | .memberDrop nullable guarded =>
      match decideDropActual (resolveDropOperand (.memberField guarded)) nullable with
      | .drop (.refuse _) => .unknown
      | .drop .overDrop => .unsafe_
      | .drop .final | .drop .decrement | .noOp => .safe
  | .memberCopyDrop nullable guarded =>
      match decideDropActual (resolveDropOperand (.memberCopyLocal guarded)) nullable with
      | .drop (.refuse _) => .unknown
      | .drop .overDrop => .unsafe_
      | .drop .final | .drop .decrement | .noOp => .safe
  | .unbalancedLocalKeep =>
      match outcome (run [.keep 0]) with
      | .safe => .safe
      | .leak | .violation => .unsafe_
      | .refused => .unknown
  | .balancedLocalKeepDrop nullable =>
      match decideDropActual (resolveDropOperand (.plainName (.family (.known 1) false))) nullable,
            outcome (run [.keep 0, .drop 0]) with
      | .drop .final, .safe => .safe
      | _, .leak => .unsafe_
      | _, .violation => .unsafe_
      | _, _ => .unknown
  | .balancedLocalAcquireDrop nullable =>
      match decideDropActual (resolveDropOperand (.plainName (.family (.known 1) false))) nullable,
            outcome (run [.acquire 0, .drop 0]) with
      | .drop .final, .safe => .safe
      | _, .leak => .unsafe_
      | _, .violation => .unsafe_
      | _, _ => .unknown

/-! ## Negative fail-closed control theorems -/

/-- Dropping a struct member expression `owner->item` always resolves to
    `.drop (.refuse .unheld)` (`reference-drop-unheld`), regardless of whether
    the drop is guarded by `if (owner->item)` or declared `nullable`. -/
theorem member_field_drop_always_refused (nullable guarded : Bool) :
    decideDropActual (resolveDropOperand (.memberField guarded)) nullable =
      .drop (.refuse .unheld) := by
  cases nullable <;> cases guarded <;> rfl

/-- Dropping a block-scope local copy of a struct member (`tmp = owner->item;
    ref_drop(tmp);`) always resolves to `.drop (.refuse .unheld)`, regardless
    of whether it is null-guarded or declared `nullable`. -/
theorem member_copy_drop_always_refused (nullable guarded : Bool) :
    decideDropActual (resolveDropOperand (.memberCopyLocal guarded)) nullable =
      .drop (.refuse .unheld) := by
  cases nullable <;> cases guarded <;> rfl

/-- Dropping a member-held reference (`ref_drop(owner->item)`) inside a
    destructor always refuses (`Unknown`, never `Safe`). -/
theorem member_drop_never_safe (nullable guarded : Bool) :
    gatewayVerdict (.memberDrop nullable guarded) = .unknown ∧
      gatewayVerdict (.memberDrop nullable guarded) ≠ .safe := by
  cases nullable <;> cases guarded <;> decide

/-- Explicit specialization: dropping a member-held reference under an
    `if (owner->item)` null guard still refuses (`Unknown`, never `Safe`). -/
theorem member_drop_under_null_guard_never_safe (nullable : Bool) :
    gatewayVerdict (.memberDrop nullable true) = .unknown ∧
      gatewayVerdict (.memberDrop nullable true) ≠ .safe :=
  member_drop_never_safe nullable true

/-- Dropping a member-held reference through a macro/block-scope local copy
    always refuses (`Unknown`, never `Safe`). -/
theorem member_copy_drop_never_safe (nullable guarded : Bool) :
    gatewayVerdict (.memberCopyDrop nullable guarded) = .unknown ∧
      gatewayVerdict (.memberCopyDrop nullable guarded) ≠ .safe := by
  cases nullable <;> cases guarded <;> decide

/-- Unbalanced local `ref_keep(p)` without `ref_drop(p)` reports `Unsafe`
    (leak candidate, never `Safe`), matching `QCore.ReferenceCount.run`. -/
theorem unbalanced_local_keep_never_safe :
    outcome (run [.keep 0]) = .leak ∧
      gatewayVerdict .unbalancedLocalKeep = .unsafe_ ∧
      gatewayVerdict .unbalancedLocalKeep ≠ .safe := by
  decide

/-! ## Positive control theorems -/

/-- Balanced local `ref_keep(p); ref_drop(p);` is balanced and certifies `Safe`
    under both non-nullable and nullable drop contracts. -/
theorem balanced_local_keep_drop_is_safe (nullable : Bool) :
    outcome (run [.keep 0, .drop 0]) = .safe ∧
      concreteOutcome (.balancedLocalKeepDrop nullable) = .balanced ∧
      gatewayVerdict (.balancedLocalKeepDrop nullable) = .safe := by
  cases nullable <;> decide

/-- Balanced local `void *p = ref_new(); ref_drop(p);` is balanced and
    certifies `Safe` under both non-nullable and nullable drop contracts. -/
theorem balanced_local_acquire_drop_is_safe (nullable : Bool) :
    outcome (run [.acquire 0, .drop 0]) = .safe ∧
      concreteOutcome (.balancedLocalAcquireDrop nullable) = .balanced ∧
      gatewayVerdict (.balancedLocalAcquireDrop nullable) = .safe := by
  cases nullable <;> decide

/-! ## Master fail-closed soundness -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
    the scenario is concretely balanced (no unverified member-held reference
    drop and no reference leak). -/
theorem soundness_fail_closed (s : Scenario) (hsafe : gatewayVerdict s = .safe) :
    concreteOutcome s = .balanced := by
  cases s with
  | memberDrop nullable guarded =>
      have h := (member_drop_never_safe nullable guarded).2
      exact False.elim (h hsafe)
  | memberCopyDrop nullable guarded =>
      have h := (member_copy_drop_never_safe nullable guarded).2
      exact False.elim (h hsafe)
  | unbalancedLocalKeep =>
      have h := unbalanced_local_keep_never_safe.2.2
      exact False.elim (h hsafe)
  | balancedLocalKeepDrop _ => rfl
  | balancedLocalAcquireDrop _ => rfl

/-- Corollary: no unverified member-held reference drop is ever certified `Safe`. -/
theorem unverified_member_drop_never_safe (s : Scenario)
    (hm : concreteOutcome s = .unverifiedMemberRefDrop) :
    gatewayVerdict s ≠ .safe := by
  intro hsafe
  have hb := soundness_fail_closed s hsafe
  rw [hm] at hb
  cases hb

/-- Corollary: no reference leak is ever certified `Safe`. -/
theorem leak_never_safe (s : Scenario) (hl : concreteOutcome s = .leak) :
    gatewayVerdict s ≠ .safe := by
  intro hsafe
  have hb := soundness_fail_closed s hsafe
  rw [hl] at hb
  cases hb

end QCore.RefcountMemberDrop
