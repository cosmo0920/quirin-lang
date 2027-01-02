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
# By-value aggregate ABI conformance boundary for reference-counted structs
(card REFCOUNT-BY-VALUE-AGGREGATE-ABI, gateway rules 12u, 13b, 13c)

Formalizes the fail-closed conformance boundary for C callees that take or
return a `struct` by value (such as `struct ReplyQ { void *q; int version; }`,
modeling `rd_kafka_replyq_t`), corresponding to:

* `crates/qcore-contract/src/contract_loader.rs` (`RECORD_ABI_TYPE`,
  `result_abi_types`, custody parameter gate, `resource_return_none()` gate)
* `crates/qcore-contract/src/contract_reference_count.rs` (`DEPTH_ONE` gate on
  `resource_reference_kept` / `resource_reference_dropped`)
* `crates/qcore-c-gateway/src/legacy_declared_abi.rs` (`project_scalar` for
  `TypedefTarget::Aggregate { stars: 0 }` and `struct`/`union` tags: by-value
  record results require `is_custody_free_record`, while pointer-bearing
  records refuse and withdraw)
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` and `reference_count.rs`

The conformance boundary establishes:

1. **Contract loader refuses custody/refcount on `record`**: no contract may
   attach `resource_released`, `resource_reference_kept`,
   `resource_reference_dropped`, or `resource_return_owned` to a `record` ABI
   position.
2. **By-value return of a pointer-bearing struct stays undeclarable (`Unknown`)**:
   returning `struct ReplyQ` by value (`make_by_val()`) fails the
   `is_custody_free_record` check, so ABI agreement refuses/withdraws any
   declaration and the gateway reports `Unknown` (never `Safe`).
3. **Uncontracted by-value parameter stays `Unknown`**: calling an uncontracted
   `consume_by_val(rq)` leaves the path unmodeled and reports `Unknown` (never
   `Safe`).
4. **Carried refcounted/owned handle in a by-value struct never certifies `Safe`**:
   storing a `ref_new()` or `q_alloc()` pointer into `struct ReplyQ` and
   passing it by value never discharges `owed` (`owed = some 1`), so neither
   an uncontracted callee nor a `Borrowed`-only `record` callee can certify
   `Safe`.
5. **Positive control**: passing a pointer `struct ReplyQ *q` to a contracted
   `Borrowed` callee (`use_by_ptr(q)`) agrees with `ptr<mut, u8>` and
   certifies `Safe`.
6. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   the contract is loader-admitted and ABI-agreed, no undischarged handle is
   carried in the aggregate, a by-value return can only be `scalarOnly`, and
   concrete execution is `safeBorrow`.
-/

namespace QCore.RefcountByValueAggregateAbi

open QCore.ReferenceCount

/-! ## Core types -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Whether the C `struct` carries any pointer field (directly or transitively). -/
inductive RecordClass where
  /-- Contains a pointer field, e.g. `struct ReplyQ { void *q; int version; }`. -/
  | pointerBearing
  /-- Transitively scalar-only (`TypeClass::CustodyFree`). -/
  | scalarOnly
  deriving DecidableEq, Repr

/-- C ABI position of the `struct ReplyQ` at the callee boundary. -/
inductive AbiPosition where
  /-- `void consume_by_val(struct ReplyQ q);` -/
  | byValueParam
  /-- `struct ReplyQ make_by_val(void);` -/
  | byValueReturn
  /-- `void use_by_ptr(struct ReplyQ *q);` -/
  | byPointerParam
  deriving DecidableEq, Repr

/-- Contract form attempted for the callee. -/
inductive ContractForm where
  /-- No contract declared for the callee. -/
  | uncontracted
  /-- `extern fn use_by_ptr(q: ptr<mut, u8>) -> unit` with `resource_borrowed(q)`. -/
  | borrowedPointer
  /-- `extern fn consume_by_val(q: record) -> unit` with `resource_borrowed(q)`. -/
  | borrowedRecord
  /-- `extern fn make_by_val() -> record` with `resource_return_none()`. -/
  | recordReturnNone
  /-- Attempted custody/refcount clause (`resource_released`, `resource_reference_kept`,
      `resource_reference_dropped`, or `resource_return_owned`) on `record`. -/
  | recordCustodyOrRef
  deriving DecidableEq, Repr

/-- Whether the caller holds an undischarged refcounted or owned pointer packed
    into the `struct ReplyQ` value. -/
inductive HeldHandle where
  /-- No undischarged local handle is carried into the call. -/
  | none
  /-- A `ref_new()` reference handle is stored in `rq.q` without a local `ref_drop`. -/
  | refNew
  /-- A `q_alloc()` owned pointer is stored in `rq.q` without a local `q_free`. -/
  | ownedAlloc
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of the call pattern. -/
inductive ConcreteOutcome where
  /-- Contracted borrowed call with no undischarged carried handle. -/
  | safeBorrow
  /-- Call crosses a by-value aggregate ABI boundary that is uncontracted or
      undeclarable (withdrawn). -/
  | undeclarableByValueAbi
  /-- Caller packs a refcounted or owned handle into a by-value aggregate
      whose transfer is unmodeled in C04.17. -/
  | unmodeledAggregateRefTransfer
  deriving DecidableEq, Repr

/-! ## Loader, ABI agreement, and gateway decision model -/

/-- Whether `contract_loader` admits the contract form. Mirrors:
    - `contract_loader.rs`: `record` admits only `resource_borrowed` at
      parameter position and `resource_return_none()` at result position;
    - `contract_reference_count.rs`: `resource_reference_kept` /
      `resource_reference_dropped` require a `DEPTH_ONE` pointer parameter. -/
def loaderAdmitsContract : ContractForm → Bool
  | .uncontracted => false
  | .borrowedPointer => true
  | .borrowedRecord => true
  | .recordReturnNone => true
  | .recordCustodyOrRef => false

/-- Whether `legacy_declared_abi.rs` accepts the C declaration against the
    loaded contract without withdrawing it.
    - Pointer parameter (`struct ReplyQ *`) agrees with `borrowedPointer`.
    - By-value parameter (`struct ReplyQ`) agrees with `borrowedRecord`
      (borrowed-only, transfers no custody).
    - By-value return (`struct ReplyQ`) agrees with `recordReturnNone` ONLY
      when `is_custody_free_record` holds (`RecordClass.scalarOnly`). -/
def abiAgrees (pos : AbiPosition) (cls : RecordClass) (form : ContractForm) : Bool :=
  match pos, form with
  | .byPointerParam, .borrowedPointer => true
  | .byValueParam, .borrowedRecord => true
  | .byValueReturn, .recordReturnNone =>
      match cls with
      | .scalarOnly => true
      | .pointerBearing => false
  | _, _ => false

/-- Undischarged handle count remaining at exit, via `QCore.ReferenceCount.owed`.
    Passing a struct by value never marks a carried handle handed off
    (`handed = false`) or decrements its count. -/
def owedAtExit : HeldHandle → Option Nat
  | .none => owed (.known 0) false
  | .refNew => owed (.known 1) false
  | .ownedAlloc => owed (.known 1) false

/-- Concrete outcome of the call pattern. -/
def concreteOutcome (pos : AbiPosition) (cls : RecordClass)
    (form : ContractForm) (held : HeldHandle) : ConcreteOutcome :=
  if !loaderAdmitsContract form || !abiAgrees pos cls form then
    .undeclarableByValueAbi
  else
    match held with
    | .none => .safeBorrow
    | .refNew => .unmodeledAggregateRefTransfer
    | .ownedAlloc => .unmodeledAggregateRefTransfer

/-- Gateway verdict combining loader admission, declared-ABI agreement, and
    `QCore.ReferenceCount.decideExit`.
    - Uncontracted, loader-rejected, or ABI-withdrawn calls stay `Unknown`.
    - Otherwise `decideExit (owedAtExit held) true` certifies `Safe` iff
      `owed = some 0` (no undischarged carried handle), and `Unsafe` (`Leak`)
      when a carried handle remains owed. -/
def gatewayVerdict (pos : AbiPosition) (cls : RecordClass)
    (form : ContractForm) (held : HeldHandle) : Verdict :=
  let modeled := loaderAdmitsContract form && abiAgrees pos cls form
  if !modeled then
    .unknown
  else
    match decideExit (owedAtExit held) modeled with
    | .balanced => .safe
    | .leak => .unsafe_
    | .refused => .unknown

/-! ## Negative fail-closed control theorems -/

/-- The contract loader rejects any custody or reference-count clause on a
    `record` ABI position. -/
theorem loader_rejects_custody_or_ref_on_record :
    loaderAdmitsContract .recordCustodyOrRef = false := rfl

/-- Returning a pointer-bearing `struct` by value (`struct ReplyQ make_by_val()`)
    never passes declared-ABI agreement under any contract form. -/
theorem by_value_return_pointer_bearing_never_agrees (form : ContractForm) :
    abiAgrees .byValueReturn .pointerBearing form = false := by
  cases form <;> rfl

/-- Calling a function returning a pointer-bearing `struct` by value always
    stays `Unknown` (never `Safe`), regardless of contract form or carried
    handle. -/
theorem by_value_return_pointer_bearing_is_unknown
    (form : ContractForm) (held : HeldHandle) :
    gatewayVerdict .byValueReturn .pointerBearing form held = .unknown ∧
      gatewayVerdict .byValueReturn .pointerBearing form held ≠ .safe := by
  cases form <;> cases held <;> simp [gatewayVerdict, loaderAdmitsContract, abiAgrees]

/-- Calling an uncontracted function taking a `struct` by value
    (`consume_by_val(rq)`) always stays `Unknown` (never `Safe`). -/
theorem uncontracted_by_value_param_is_unknown
    (cls : RecordClass) (held : HeldHandle) :
    gatewayVerdict .byValueParam cls .uncontracted held = .unknown ∧
      gatewayVerdict .byValueParam cls .uncontracted held ≠ .safe := by
  cases cls <;> cases held <;> simp [gatewayVerdict, loaderAdmitsContract, abiAgrees]

/-- A `ref_new()` or `q_alloc()` handle packed into a by-value struct is never
    discharged (`owedAtExit = some 1 ≠ some 0`). -/
theorem carried_handle_never_discharged_by_aggregate_pass :
    owedAtExit .refNew = some 1 ∧
      owedAtExit .refNew ≠ some 0 ∧
      owedAtExit .ownedAlloc = some 1 ∧
      owedAtExit .ownedAlloc ≠ some 0 := by
  simp [owedAtExit, owed]

/-- Passing a `struct` carrying a `ref_new()` or `q_alloc()` handle by value
    never certifies `Safe`, under any contract form (uncontracted,
    `Borrowed`-only `record`, or rejected custody/refcount form). -/
theorem carried_handle_by_value_param_never_safe
    (cls : RecordClass) (form : ContractForm) (held : HeldHandle)
    (hheld : held ≠ .none) :
    gatewayVerdict .byValueParam cls form held ≠ .safe := by
  cases cls <;> cases form <;> cases held <;>
    simp_all [gatewayVerdict, loaderAdmitsContract, abiAgrees, owedAtExit, owed, decideExit]

/-! ## Positive control theorems -/

/-- Positive control: passing a pointer `struct ReplyQ *q` to a contracted
    `Borrowed` callee (`use_by_ptr(q)`) passes loader and ABI agreement,
    executes as `safeBorrow`, and certifies `Safe`. -/
theorem by_pointer_borrowed_certifies_safe (cls : RecordClass) :
    loaderAdmitsContract .borrowedPointer = true ∧
      abiAgrees .byPointerParam cls .borrowedPointer = true ∧
      concreteOutcome .byPointerParam cls .borrowedPointer .none = .safeBorrow ∧
      gatewayVerdict .byPointerParam cls .borrowedPointer .none = .safe := by
  cases cls <;> decide

/-! ## Connection to `QCore.ReferenceCount` replay traces -/

/-- In the core `QCore.ReferenceCount` replay:
    - an uncontracted / ABI-withdrawn by-value aggregate call (`.refuse`)
      after `acquire` stays `.refused` (never `.safe`);
    - a `Borrowed`-only by-value aggregate call (`.use`) without a local
      `drop` stays `.leak` (never `.safe`);
    - explicit `acquire`, `use` (e.g. `use_by_ptr`), and `drop` certifies
      `.safe`. -/
theorem replay_by_value_boundary_matches_reference_count :
    outcome (run [.acquire 0, .refuse]) = .refused ∧
      outcome (run [.acquire 0, .refuse]) ≠ .safe ∧
      outcome (run [.acquire 0, .use 0]) = .leak ∧
      outcome (run [.acquire 0, .use 0]) ≠ .safe ∧
      outcome (run [.acquire 0, .use 0, .drop 0]) = .safe := by
  decide

/-! ## Master fail-closed soundness -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
    the contract is loader-admitted and ABI-agreed, no undischarged handle is
    carried into the aggregate, any by-value return is transitively
    `scalarOnly` (never `pointerBearing`), and concrete execution is
    `safeBorrow`. -/
theorem soundness_fail_closed
    (pos : AbiPosition) (cls : RecordClass) (form : ContractForm)
    (held : HeldHandle)
    (hsafe : gatewayVerdict pos cls form held = .safe) :
    loaderAdmitsContract form = true ∧
      abiAgrees pos cls form = true ∧
      held = .none ∧
      (pos ≠ .byValueReturn ∨ cls = .scalarOnly) ∧
      concreteOutcome pos cls form held = .safeBorrow := by
  cases pos <;> cases cls <;> cases form <;> cases held <;>
    simp [gatewayVerdict, loaderAdmitsContract, abiAgrees, owedAtExit, owed,
      decideExit, concreteOutcome] at hsafe ⊢

/-- Corollary: no undeclarable by-value aggregate ABI call can ever be
    certified `Safe`. -/
theorem undeclarable_by_value_abi_never_safe
    (pos : AbiPosition) (cls : RecordClass) (form : ContractForm)
    (held : HeldHandle)
    (hund : concreteOutcome pos cls form held = .undeclarableByValueAbi) :
    gatewayVerdict pos cls form held ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, _, hok⟩ := soundness_fail_closed pos cls form held hsafe
  rw [hund] at hok
  cases hok

/-- Corollary: no unmodeled aggregate reference/ownership transfer can ever be
    certified `Safe`. -/
theorem unmodeled_aggregate_ref_transfer_never_safe
    (pos : AbiPosition) (cls : RecordClass) (form : ContractForm)
    (held : HeldHandle)
    (hunm : concreteOutcome pos cls form held = .unmodeledAggregateRefTransfer) :
    gatewayVerdict pos cls form held ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, _, hok⟩ := soundness_fail_closed pos cls form held hsafe
  rw [hunm] at hok
  cases hok

end QCore.RefcountByValueAggregateAbi
