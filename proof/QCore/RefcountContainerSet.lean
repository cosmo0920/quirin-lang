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
# Container reference-set destroy conformance boundary
(card REFCOUNT-CONTAINER-REFERENCE-SET, gateway rules 13b and 13c)

Formalizes the fail-closed conformance boundary for container-destroy calls
that drop references held inside a caller's container, corresponding to:

* `crates/qcore-c-gateway/src/reference_count.rs` (`decide_keep`, `decide_drop`,
  `owed`, `decide_exit`, `ref_step`, `ref_replay`)
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`handed`, `linked`,
  `apply`, `report_exit`)

A container-destroy call that walks a caller's container and drops each
element's reference (e.g. `rd_kafka_txn_clear_partitions_flag`) is not stated
in the C04.17 / C04.13 v1 reference-count contract vocabulary. Therefore:

1. **Container push/destroy never discharges a held reference**: storing a
   `ref_new()` or `ref_keep(p)` reference into a container via an uncontracted
   or `Borrowed`-contracted `container_push(c, r)` and calling an uncontracted
   or plain (`Borrowed` / `Released`) `container_destroy(c)` without an
   explicit local `ref_drop(r)` leaves `owed = some 1` at exit and never
   certifies `Safe`.
2. **Uncontracted container calls refuse fail-closed**: when either
   `container_push` or `container_destroy` is uncontracted, the path is marked
   unmodeled (`modeled = false`), so the gateway reports `Unknown` (never
   `Safe`), even if an explicit local drop occurs elsewhere on the path.
3. **Borrowed push + plain container destroy without drop leaks**: when
   `container_push` is contracted `Borrowed` and `container_destroy` is a plain
   `Borrowed` or `Released` contract on `c` (no container reference-set drop
   clause), the path stays modeled with `owed = some 1`, so `decideExit`
   reports `Leak` (`Unsafe`, never `Safe`).
4. **Positive controls**: explicit local `ref_new(); ref_use(r); ref_drop(r);`
   and `ref_keep(p); ref_use(r); ref_drop(r);` discharge the family (`owed =
   some 0`) on a modeled path, execute cleanly (`balanced`), and certify `Safe`.
5. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   neither container call is uncontracted, an explicit local `ref_drop`
   discharged the reference, and concrete execution is `balanced`.
-/

namespace QCore.RefcountContainerSet

open QCore.ReferenceCount

/-! ## Verdict, origin, container contracts, and local drop classes -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- How the function obtained its local reference handle. -/
inductive RefOrigin where
  /-- `void *r = ref_new();` (`resource_return_owned` + `resource_return_kind(reference)`). -/
  | acquired
  /-- `void *r = ref_keep(p);` (`resource_reference_kept(p)` on an unbound formal). -/
  | kept
  deriving DecidableEq, Repr

/-- Contract classification of the `container_push(c, r)` call, if any. -/
inductive PushContract where
  /-- `container_push` has no contract: sets `state.unmodeled = true`. -/
  | uncontracted
  /-- `container_push` is contracted `resource_borrowed(c); resource_borrowed(r);`:
      borrows `r` without handing off or dropping its reference family. -/
  | borrowed
  /-- No container push is performed. -/
  | noPush
  deriving DecidableEq, Repr

/-- Contract classification of the `container_destroy(c)` call, if any.
    C04.17 has no container reference-set drop clause, so no destroy contract
    discharges a reference family held by `r`. -/
inductive DestroyContract where
  /-- `container_destroy` has no contract: sets `state.unmodeled = true`. -/
  | uncontracted
  /-- `container_destroy` is contracted `resource_borrowed(c)` (plain borrow). -/
  | plainBorrowed
  /-- `container_destroy` is contracted `resource_released(c, nullable)` (plain free). -/
  | plainReleased
  /-- No container destroy is performed. -/
  | noDestroy
  deriving DecidableEq, Repr

/-- Whether the function explicitly drops its local reference `r` via `ref_drop(r)`. -/
inductive LocalDrop where
  /-- Explicit local `ref_drop(r);` (`resource_reference_dropped(r)`). -/
  | explicitDrop
  /-- No explicit local `ref_drop(r);` (relies on container destroy or leaks). -/
  | noLocalDrop
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of the container-reference pattern. -/
inductive ConcreteOutcome where
  /-- Local reference is balanced by explicit local drop with no uncontracted call. -/
  | balanced
  /-- Container destroy (or uncontracted container call) acts outside the
      C04.17 reference-count contract vocabulary. -/
  | unmodeledContainerDrop
  /-- Reference is held to exit without a drop or container destroy. -/
  | leakedReference
  deriving DecidableEq, Repr

/-! ## Gateway decision model -/

/-- Whether all container calls on the path are contracted (`!state.unmodeled`). -/
def pathModeled (push : PushContract) (destroy : DestroyContract) : Bool :=
  match push, destroy with
  | .uncontracted, _ => false
  | _, .uncontracted => false
  | _, _ => true

/-- Reference count remaining in the family at exit, computed via
    `QCore.ReferenceCount.owed`. Neither `PushContract` nor `DestroyContract`
    marks the family handed off (`handed = false`) or decrements `held`; only
    `LocalDrop.explicitDrop` discharges the family (`decideDrop = .final`). -/
def owedAtExit (_origin : RefOrigin) (_push : PushContract) (_destroy : DestroyContract)
    (drop : LocalDrop) : Option Nat :=
  match drop with
  | .explicitDrop => owed (.known 0) false
  | .noLocalDrop => owed (.known 1) false

/-- Concrete outcome of the container-reference pattern. -/
def concreteOutcome (_origin : RefOrigin) (push : PushContract)
    (destroy : DestroyContract) (drop : LocalDrop) : ConcreteOutcome :=
  if !pathModeled push destroy then
    .unmodeledContainerDrop
  else
    match drop with
    | .explicitDrop => .balanced
    | .noLocalDrop =>
        match push, destroy with
        | .noPush, .noDestroy => .leakedReference
        | _, .noDestroy => .leakedReference
        | _, _ => .unmodeledContainerDrop

/-- Gateway verdict matching `legacy_reference_count.rs` (`apply` + `report_exit`)
    and `reference_count.rs` (`owed`, `decide_exit`):
    - An unmodeled path (`pathModeled = false`) always stays `Unknown`.
    - On a modeled path, `decideExit (owedAtExit ...)` decides `Safe` iff
      `balanced` (`owed = some 0`), `Unsafe` on `leak`, and `Unknown` on `refused`. -/
def gatewayVerdict (origin : RefOrigin) (push : PushContract)
    (destroy : DestroyContract) (drop : LocalDrop) : Verdict :=
  let modeled := pathModeled push destroy
  if !modeled then
    .unknown
  else
    match decideExit (owedAtExit origin push destroy drop) modeled with
    | .balanced => .safe
    | .leak => .unsafe_
    | .refused => .unknown

/-! ## Negative fail-closed control theorems -/

/-- Neither `container_push` nor `container_destroy` discharges a held
    reference: without an explicit local `ref_drop`, `owedAtExit` is always
    `some 1` (never `some 0`). -/
theorem container_destroy_never_discharges_owed
    (origin : RefOrigin) (push : PushContract) (destroy : DestroyContract) :
    owedAtExit origin push destroy .noLocalDrop = some 1 ∧
      owedAtExit origin push destroy .noLocalDrop ≠ some 0 := by
  simp [owedAtExit, owed]

/-- Pushing a `ref_new()` or `ref_keep(p)` handle into an uncontracted
    `container_push(c, r)` and destroying the container without an explicit
    local `ref_drop` always stays `Unknown` (never `Safe`). -/
theorem uncontracted_push_and_destroy_without_drop_is_unknown
    (origin : RefOrigin) (destroy : DestroyContract) :
    gatewayVerdict origin .uncontracted destroy .noLocalDrop = .unknown ∧
      gatewayVerdict origin .uncontracted destroy .noLocalDrop ≠ .safe := by
  cases destroy <;> simp [gatewayVerdict, pathModeled]

/-- Pushing a `ref_new()` or `ref_keep(p)` handle into a `Borrowed`-contracted
    `container_push(c, r)` and calling an uncontracted `container_destroy(c)`
    without an explicit local `ref_drop` stays `Unknown` (never `Safe`). -/
theorem borrowed_push_and_uncontracted_destroy_without_drop_is_unknown
    (origin : RefOrigin) :
    gatewayVerdict origin .borrowed .uncontracted .noLocalDrop = .unknown ∧
      gatewayVerdict origin .borrowed .uncontracted .noLocalDrop ≠ .safe := by
  simp [gatewayVerdict, pathModeled]

/-- Pushing a `ref_new()` or `ref_keep(p)` handle into a `Borrowed`-contracted
    `container_push(c, r)` and calling a plain `Borrowed` or `Released`
    `container_destroy(c)` without an explicit local `ref_drop` reports a leak
    (`Unsafe`, never `Safe`). -/
theorem borrowed_push_and_plain_destroy_without_drop_is_unsafe
    (origin : RefOrigin) :
    gatewayVerdict origin .borrowed .plainBorrowed .noLocalDrop = .unsafe_ ∧
      gatewayVerdict origin .borrowed .plainReleased .noLocalDrop = .unsafe_ ∧
      gatewayVerdict origin .borrowed .plainBorrowed .noLocalDrop ≠ .safe ∧
      gatewayVerdict origin .borrowed .plainReleased .noLocalDrop ≠ .safe := by
  simp [gatewayVerdict, pathModeled, owedAtExit, owed, decideExit]

/-- Universally: omitting explicit local `ref_drop` after any combination of
    `ref_new()` / `ref_keep(p)`, `container_push`, and `container_destroy`
    never certifies `Safe`. -/
theorem container_push_and_destroy_without_drop_never_safe
    (origin : RefOrigin) (push : PushContract) (destroy : DestroyContract) :
    gatewayVerdict origin push destroy .noLocalDrop ≠ .safe := by
  cases push <;> cases destroy <;>
    simp [gatewayVerdict, pathModeled, owedAtExit, owed, decideExit]

/-- Any uncontracted `container_push` or `container_destroy` on the path
    forces `Unknown` (never `Safe`), even if an explicit local `ref_drop` is
    present. -/
theorem uncontracted_container_call_never_safe
    (origin : RefOrigin) (push : PushContract) (destroy : DestroyContract)
    (drop : LocalDrop)
    (huncon : push = .uncontracted ∨ destroy = .uncontracted) :
    gatewayVerdict origin push destroy drop = .unknown ∧
      gatewayVerdict origin push destroy drop ≠ .safe := by
  rcases huncon with rfl | rfl
  · cases destroy <;> simp [gatewayVerdict, pathModeled]
  · cases push <;> simp [gatewayVerdict, pathModeled]

/-! ## Positive control theorems -/

/-- Positive control: explicit local `void *r = ref_new(); ref_use(r);
    ref_drop(r);` and `void *r = ref_keep(p); ref_use(r); ref_drop(r);`
    discharge the family (`owed = some 0`), execute cleanly (`balanced`), and
    certify `Safe`. -/
theorem explicit_local_drop_certifies_safe (origin : RefOrigin) :
    owedAtExit origin .noPush .noDestroy .explicitDrop = some 0 ∧
      concreteOutcome origin .noPush .noDestroy .explicitDrop = .balanced ∧
      gatewayVerdict origin .noPush .noDestroy .explicitDrop = .safe := by
  cases origin <;> decide

/-! ## Connection to `QCore.ReferenceCount` replay traces -/

/-- In the core `QCore.ReferenceCount` replay, local `acquire` / `keep`, `use`,
    and explicit `drop` certify `Safe`. -/
theorem replay_local_drop_is_safe :
    outcome (run [.acquire 0, .use 0, .drop 0]) = .safe ∧
      outcome (run [.keep 0, .use 0, .drop 0]) = .safe := by
  decide

/-- In the core `QCore.ReferenceCount` replay, an uncontracted container call
    (`.refuse`) after `acquire` / `keep` without explicit `drop` yields
    `.refused` (never `.safe`), and a `Borrowed` container push + plain destroy
    (`.use`) without explicit `drop` yields `.leak` (never `.safe`). -/
theorem replay_container_without_drop_is_not_safe :
    outcome (run [.acquire 0, .refuse]) = .refused ∧
      outcome (run [.keep 0, .refuse]) = .refused ∧
      outcome (run [.acquire 0, .use 0]) = .leak ∧
      outcome (run [.keep 0, .use 0]) = .leak ∧
      outcome (run [.acquire 0, .refuse]) ≠ .safe ∧
      outcome (run [.keep 0, .refuse]) ≠ .safe ∧
      outcome (run [.acquire 0, .use 0]) ≠ .safe ∧
      outcome (run [.keep 0, .use 0]) ≠ .safe := by
  decide

/-! ## Master fail-closed soundness -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
    neither `container_push` nor `container_destroy` is uncontracted, an
    explicit local `ref_drop` discharged the reference, and concrete execution
    is `balanced`. -/
theorem soundness_fail_closed
    (origin : RefOrigin) (push : PushContract) (destroy : DestroyContract)
    (drop : LocalDrop)
    (hsafe : gatewayVerdict origin push destroy drop = .safe) :
    push ≠ .uncontracted ∧
      destroy ≠ .uncontracted ∧
      drop = .explicitDrop ∧
      concreteOutcome origin push destroy drop = .balanced := by
  cases push <;> cases destroy <;> cases drop <;>
    simp [gatewayVerdict, pathModeled, owedAtExit, owed, decideExit, concreteOutcome] at hsafe ⊢

/-- Corollary: no unmodeled container drop can ever be certified `Safe`. -/
theorem unmodeled_container_drop_is_never_safe
    (origin : RefOrigin) (push : PushContract) (destroy : DestroyContract)
    (drop : LocalDrop)
    (hunm : concreteOutcome origin push destroy drop = .unmodeledContainerDrop) :
    gatewayVerdict origin push destroy drop ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, hbal⟩ := soundness_fail_closed origin push destroy drop hsafe
  rw [hunm] at hbal
  cases hbal

/-- Corollary: no leaked reference can ever be certified `Safe`. -/
theorem leaked_reference_is_never_safe
    (origin : RefOrigin) (push : PushContract) (destroy : DestroyContract)
    (drop : LocalDrop)
    (hleak : concreteOutcome origin push destroy drop = .leakedReference) :
    gatewayVerdict origin push destroy drop ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, hbal⟩ := soundness_fail_closed origin push destroy drop hsafe
  rw [hleak] at hbal
  cases hbal

end QCore.RefcountContainerSet
