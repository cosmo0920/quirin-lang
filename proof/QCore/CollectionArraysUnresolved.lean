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
# Collection array element resolution boundary (card `W44-COLLECTION-ARRAYS-STILL-UNRESOLVED`)

Formalizes the fail-closed conformance boundary for
`W44-COLLECTION-ARRAYS-STILL-UNRESOLVED`: card `W44-COLLECTION-ALLOCATION`
admitted unevaluated `sizeof(*items)` operands so `T **` array allocations
bind their destination, while element operations over `T **` arrays remain
strictly fail-closed whenever the array owner or element index does not
resolve:

1. **Owner resolution gate (`resolved_aggregate_owner`):**
   * An element operation on an allocated `T **` array resolves a collection
     owner only when the array pointer denotes a single known, **non-null**,
     live heap identity acquired by the current body.
   * When `items = q_calloc(n, sizeof(*items))` is nullable and never
     null-checked (the `rd_kafka_ListGroups_resp_cb` shape recorded by
     `W44-COLLECTION-ARRAYS-STILL-UNRESOLVED`), `resolved_aggregate_owner`
     returns `none`, so `ElementStore` and `ElementRelease` execute their
     `LegacyInstruction::Unknown` fallback refusal and stay `Unknown`
     (never `Safe`).
2. **Unmodeled element reads, writes, and releases:**
   * Unmodeled dynamic index expressions (`items[idx + 1] = q_alloc(8)`,
     `q_free(items[idx + 1])`) and uncounted dynamic indices
     (`items[idx] = q_alloc(8)`, `q_free(items[idx])`) either stay
     `LegacyInstruction::Unknown` or fail `Ranges::store` / `Ranges::release`
     and trigger `refuse_element`, staying `Unknown` (never `Safe`), whether
     the outer array is freed or returned.
3. **Leaks and cross-boundary filled-collection returns:**
   * Storing owned allocations into `items[0]` / `items[i]` of a resolved
     `void **` array and freeing only `items` (without discharging elements)
     is caught by `report_collection_exit` as a `Leak` (`Unsafe`, never
     `Safe`).
   * Returning a filled `void **` array from a helper degrades the return
     observation via `carries_collection` to `ReturnedValue::Ambiguous`,
     publishing no summary so callers stay `Unknown` (never `Safe`).
4. **Positive controls (empty `T **` lifecycle):**
   * Allocating an empty `void **` array via `q_calloc(n, sizeof(*items))`
     (nullable with null check or nonnull) and directly freeing it on all
     paths without unmodeled element operations discharges all obligations
     and certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`resolved_aggregate_owner`,
  `CollectionOwners::owner`, `ElementStore` / `ElementRelease` fallback and
  `refuse_element`, `report_collection_exit`, `carries_collection`)
* `crates/qcore-c-gateway/src/indexed_collection.rs` (`Ranges::store`,
  `Ranges::release`, `Ranges::live_sites`)
* `crates/qcore-c-gateway/src/sizeof_operand.rs` (`OperandTypes`)
* `crates/qcore-c-gateway/tests/collection_arrays_unresolved.rs`
-/

namespace QCore.CollectionArraysUnresolved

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

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. `T **` array owner resolution and element operation classification -/

/-- Result of `resolved_aggregate_owner` / `CollectionOwners::owner` on a
    `T **` array destination allocated via `q_calloc(n, sizeof(*items))`. -/
inductive ArrayOwnerState where
  /-- Single known, non-null, live heap identity acquired by this body
      (e.g., nullable `q_calloc` after `if (!items) return;`, or nonnull
      `q_calloc_nonnull`). -/
  | resolvedHeapOwned
  /-- Nullable heap identity that was never null-checked
      (`rd_kafka_ListGroups_resp_cb` shape). `resolved_aggregate_owner`
      returns `none`. -/
  | unguardedNullable
  /-- Caller-owned formal `void **items` parameter. -/
  | callerOwnedFormal
  /-- Ambiguous, derived, or otherwise unmodeled array base. -/
  | unmodeledBase
  deriving DecidableEq, Repr

/-- Whether `resolved_aggregate_owner` admits `owner` as a collection owner. -/
def ownerResolves : ArrayOwnerState → Bool
  | .resolvedHeapOwned => true
  | .unguardedNullable => false
  | .callerOwnedFormal => false
  | .unmodeledBase => false

theorem unguardedNullable_does_not_resolve :
    ownerResolves .unguardedNullable = false := rfl

theorem callerOwnedFormal_does_not_resolve :
    ownerResolves .callerOwnedFormal = false := rfl

theorem unmodeledBase_does_not_resolve :
    ownerResolves .unmodeledBase = false := rfl

theorem resolvedHeapOwned_resolves :
    ownerResolves .resolvedHeapOwned = true := rfl

/-- Element operation shape applied to a `T **` array. -/
inductive ElementOpShape where
  /-- No element reads, writes, or releases occur on the array. -/
  | noElementOps
  /-- Unmodeled dynamic element store (e.g., `items[idx + 1] = q_alloc(8)` or
      `items[idx] = q_alloc(8)` with uncounted `idx`). -/
  | unmodeledDynamicStore
  /-- Unmodeled dynamic element read (e.g., reading `items[idx]`). -/
  | unmodeledDynamicRead
  /-- Unmodeled dynamic element release (e.g., `q_free(items[idx])` or
      `q_free(items[idx + 1])`). -/
  | unmodeledDynamicRelease
  /-- Modeled element store (`items[0] = q_alloc(8)` or counted loop
      `items[i] = q_alloc(8)`) whose stored element is never released. -/
  | liveElementNotDischarged
  /-- Calling a helper that returns a filled `T **` array (`carries_collection`
      withholds any plain v1 summary). -/
  | helperReturnedFilledCollection
  deriving DecidableEq, Repr

/-- Whether an `ElementOpShape` is an unmodeled / unresolved element
    operation that must always fail closed to `Unknown`. -/
def isUnmodeledElementOp : ElementOpShape → Bool
  | .noElementOps => false
  | .unmodeledDynamicStore => true
  | .unmodeledDynamicRead => true
  | .unmodeledDynamicRelease => true
  | .liveElementNotDischarged => false
  | .helperReturnedFilledCollection => true

/-- Exit disposition of the outer `T **` array itself. -/
inductive OuterArrayExit where
  /-- Outer `void **` array is directly freed via `q_free(items)` on all paths. -/
  | freedOnAllPaths
  /-- Outer `void **` array is returned to the caller. -/
  | returnedToCaller
  /-- Outer `void **` array is neither freed nor returned (leaked). -/
  | leakedOuter
  deriving DecidableEq, Repr

/-! ## 3. Abstract verdict semantics for `T **` collection arrays -/

/-- Verdict for a `T **` array lifecycle under the gateway transfer rules:
    * Unmodeled element ops always fail closed to `.unknown` (regardless of
      whether the outer array is freed, returned, or leaked).
    * Any element op on an unresolved owner (`ownerResolves owner = false`,
      including `unguardedNullable`) executes its `Unknown` fallback refusal
      and stays `.unknown`.
    * Storing live elements into a resolved heap `T **` array without
      discharging them and freeing or leaking the outer array is caught by
      `report_collection_exit` as `.unsafe_` (`Leak`).
    * An empty `T **` array (`noElementOps`) freed on all paths certifies
      `.safe`; leaking it is `.unsafe_`. -/
def evaluateArrayLifecycle
    (owner : ArrayOwnerState)
    (op : ElementOpShape)
    (exit : OuterArrayExit) : AnalysisStatus :=
  match op with
  | .noElementOps =>
      match exit with
      | .freedOnAllPaths => .safe
      | .leakedOuter => .unsafe_
      | .returnedToCaller =>
          if ownerResolves owner then .safe else .unknown
  | .unmodeledDynamicStore
  | .unmodeledDynamicRead
  | .unmodeledDynamicRelease
  | .helperReturnedFilledCollection => .unknown
  | .liveElementNotDischarged =>
      if ownerResolves owner then
        match exit with
        | .freedOnAllPaths => .unsafe_
        | .leakedOuter => .unsafe_
        | .returnedToCaller => .unknown
      else
        .unknown

/-- Enclosing function verdict when composing a prefix verdict with an array
    lifecycle verdict via the four-valued lattice join (`§L21.2`). -/
def composedVerdict
    (prefixStatus : AnalysisStatus)
    (owner : ArrayOwnerState)
    (op : ElementOpShape)
    (exit : OuterArrayExit) : AnalysisStatus :=
  joinStatus prefixStatus (evaluateArrayLifecycle owner op exit)

/-! ## 4. Fail-closed negative control theorems -/

theorem unmodeled_element_op_is_unknown
    (owner : ArrayOwnerState) (op : ElementOpShape) (exit : OuterArrayExit)
    (hu : isUnmodeledElementOp op = true) :
    evaluateArrayLifecycle owner op exit = .unknown := by
  cases op <;> simp [isUnmodeledElementOp, evaluateArrayLifecycle] at hu ⊢

theorem unmodeled_element_op_never_safe
    (prefixStatus : AnalysisStatus)
    (owner : ArrayOwnerState) (op : ElementOpShape) (exit : OuterArrayExit)
    (hu : isUnmodeledElementOp op = true) :
    composedVerdict prefixStatus owner op exit ≠ .safe := by
  simp only [composedVerdict, unmodeled_element_op_is_unknown owner op exit hu]
  exact joinStatus_unknown_never_safe prefixStatus

theorem unresolved_owner_element_op_is_unknown
    (owner : ArrayOwnerState) (op : ElementOpShape) (exit : OuterArrayExit)
    (hUnres : ownerResolves owner = false)
    (hHasOp : op ≠ .noElementOps) :
    evaluateArrayLifecycle owner op exit = .unknown := by
  cases op with
  | noElementOps => exact absurd rfl hHasOp
  | unmodeledDynamicStore => rfl
  | unmodeledDynamicRead => rfl
  | unmodeledDynamicRelease => rfl
  | helperReturnedFilledCollection => rfl
  | liveElementNotDischarged =>
      simp [evaluateArrayLifecycle, hUnres]

theorem unguarded_nullable_element_op_never_safe
    (prefixStatus : AnalysisStatus)
    (op : ElementOpShape) (exit : OuterArrayExit)
    (hHasOp : op ≠ .noElementOps) :
    composedVerdict prefixStatus .unguardedNullable op exit ≠ .safe := by
  simp only [composedVerdict,
    unresolved_owner_element_op_is_unknown .unguardedNullable op exit rfl hHasOp]
  exact joinStatus_unknown_never_safe prefixStatus

theorem live_element_outer_only_free_is_unsafe :
    evaluateArrayLifecycle .resolvedHeapOwned .liveElementNotDischarged .freedOnAllPaths = .unsafe_ :=
  rfl

theorem live_element_outer_only_free_never_safe (prefixStatus : AnalysisStatus) :
    composedVerdict prefixStatus .resolvedHeapOwned .liveElementNotDischarged .freedOnAllPaths ≠ .safe :=
  joinStatus_unsafe_never_safe prefixStatus

theorem live_element_outer_leaked_is_unsafe :
    evaluateArrayLifecycle .resolvedHeapOwned .liveElementNotDischarged .leakedOuter = .unsafe_ :=
  rfl

theorem empty_array_leaked_is_unsafe (owner : ArrayOwnerState) :
    evaluateArrayLifecycle owner .noElementOps .leakedOuter = .unsafe_ :=
  rfl

theorem empty_array_leaked_never_safe
    (prefixStatus : AnalysisStatus) (owner : ArrayOwnerState) :
    composedVerdict prefixStatus owner .noElementOps .leakedOuter ≠ .safe :=
  joinStatus_unsafe_never_safe prefixStatus

theorem live_element_returned_without_discharge_never_safe
    (prefixStatus : AnalysisStatus) (owner : ArrayOwnerState) :
    composedVerdict prefixStatus owner .liveElementNotDischarged .returnedToCaller ≠ .safe := by
  cases owner <;> simp [composedVerdict, evaluateArrayLifecycle, ownerResolves]
  all_goals exact joinStatus_unknown_never_safe prefixStatus

/-! ## 5. Positive control theorems -/

theorem empty_resolved_array_freed_certifies_safe :
    evaluateArrayLifecycle .resolvedHeapOwned .noElementOps .freedOnAllPaths = .safe :=
  rfl

theorem empty_nullable_array_freed_certifies_safe :
    evaluateArrayLifecycle .unguardedNullable .noElementOps .freedOnAllPaths = .safe :=
  rfl

theorem clean_prefix_empty_array_freed_certifies_safe (owner : ArrayOwnerState) :
    composedVerdict .safe owner .noElementOps .freedOnAllPaths = .safe := by
  cases owner <;> rfl

/-! ## 6. Concrete conformance witness -/

/-- End-to-end witness matching
    `crates/qcore-c-gateway/tests/collection_arrays_unresolved.rs`:
    1. Unguarded nullable `void **` with `items[i++] = q_alloc(8)` then
       `q_free(items)` -> `Unknown`.
    2. Unguarded nullable `void **` with `items[i++] = q_alloc(8)` then
       `return items` -> `Unknown`.
    3. Unmodeled dynamic index `items[idx + 1] = q_alloc(8)` then
       `q_free(items)` or `return items` -> `Unknown`.
    4. Dynamic index release `q_free(items[idx])` / `q_free(items[idx + 1])`
       -> `Unknown`.
    5. Stored owned element(s) with outer-only `q_free(items)` -> `Unsafe`
       (leak caught).
    6. Caller receiving filled `void **` from helper and freeing only outer
       array -> `Unknown`.
    7. Empty `void **` allocated via `q_calloc(n, sizeof(*items))` and
       directly freed on all paths -> `Safe`. -/
theorem concrete_collection_arrays_unresolved_witness :
    evaluateArrayLifecycle .unguardedNullable .liveElementNotDischarged .freedOnAllPaths = .unknown ∧
    evaluateArrayLifecycle .unguardedNullable .liveElementNotDischarged .returnedToCaller = .unknown ∧
    evaluateArrayLifecycle .resolvedHeapOwned .unmodeledDynamicStore .freedOnAllPaths = .unknown ∧
    evaluateArrayLifecycle .resolvedHeapOwned .unmodeledDynamicStore .returnedToCaller = .unknown ∧
    evaluateArrayLifecycle .resolvedHeapOwned .unmodeledDynamicRelease .freedOnAllPaths = .unknown ∧
    evaluateArrayLifecycle .resolvedHeapOwned .liveElementNotDischarged .freedOnAllPaths = .unsafe_ ∧
    evaluateArrayLifecycle .resolvedHeapOwned .helperReturnedFilledCollection .freedOnAllPaths = .unknown ∧
    evaluateArrayLifecycle .resolvedHeapOwned .noElementOps .freedOnAllPaths = .safe := by
  exact ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.CollectionArraysUnresolved
