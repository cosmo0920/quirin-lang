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
# Origin-Dispatched Destructor (Card U2, §C04.25)

Formal model of `ensures normal resource_released_if_heap(p, nullable|nonnull);`:

* **Loader admission (`admitsClause`):**
  - Admitted iff the parameter is heap-kinded (`ResourceKind.heap`), pointer-typed
    (`ParamType.pointer`), and has no duplicate/conflicting parameter mode.
  - Non-heap resource kinds, non-pointer parameters, and duplicate modes are
    rejected fail-closed.
* **Gateway call-transfer semantics (`applyReleaseIfHeap`):**
  - **Heap-origin handle (`Origin.heap s`):** discharges a live heap site `s`
    to `SiteStatus.released` (preserving every other site `k ≠ s`), detects
    double-destroy on an already-released site as `StepResult.unsafeDoubleFree s`,
    and refuses an untracked site fail-closed.
  - **Null pointer (`Origin.nullPtr`):** no-op when `nullable = true`, refused
    fail-closed when `nullable = false`.
  - **Structural non-heap address (`Origin.stackLocal`, `Origin.embeddedMember`):**
    treated as in-place teardown (`Borrowed`) without forging or consuming any
    heap custody; an embedded member of a non-live owner refuses fail-closed.
  - **Unknown or merged origin (`Origin.unknown`, `Origin.merged`):** always
    refuses fail-closed (`StepResult.refusedUnknown`).
-/

namespace QCore.OriginDispatchedRelease

/-- Resource kind at a parameter position. -/
inductive ResourceKind where
  | heap
  | nonHeap
  deriving DecidableEq, Repr

/-- Parameter type class checked by the contract loader. -/
inductive ParamType where
  | pointer
  | nonPointer
  deriving DecidableEq, Repr

/-- Loader admission rule (§C04.25): `resource_released_if_heap` requires a
heap-kinded, pointer-typed parameter with no duplicate mode. -/
def admitsClause (kind : ResourceKind) (ty : ParamType) (duplicate : Bool) : Bool :=
  (kind == .heap) && (ty == .pointer) && !duplicate

/-- Lifecycle status of a tracked heap allocation site. -/
inductive SiteStatus where
  | live
  | released
  deriving DecidableEq, Repr

/-- Heap custody ledger mapping tracked site IDs to their lifecycle status. -/
abbrev Ledger := Nat → Option SiteStatus

/-- Update one site in a heap custody ledger. -/
def setSite (ledger : Ledger) (s : Nat) (st : SiteStatus) : Ledger :=
  fun k => if k = s then some st else ledger k

/-- Allocation origin of an actual argument at a `resource_released_if_heap`
parameter position. -/
inductive Origin where
  | heap (site : Nat)
  | nullPtr
  | stackLocal
  | embeddedMember (ownerLive : Bool)
  | unknown
  | merged
  deriving DecidableEq, Repr

/-- Result of transferring one `resource_released_if_heap` call site. -/
inductive StepResult where
  | ok (ledger : Ledger)
  | unsafeDoubleFree (site : Nat)
  | refusedUnknown

/-- Call-transfer rule for `resource_released_if_heap(p, nullable)`. -/
def applyReleaseIfHeap (nullable : Bool) (origin : Origin) (ledger : Ledger) : StepResult :=
  match origin with
  | .heap s =>
    match ledger s with
    | some .live => .ok (setSite ledger s .released)
    | some .released => .unsafeDoubleFree s
    | none => .refusedUnknown
  | .nullPtr =>
    if nullable then .ok ledger else .refusedUnknown
  | .stackLocal => .ok ledger
  | .embeddedMember ownerLive =>
    if ownerLive then .ok ledger else .refusedUnknown
  | .unknown => .refusedUnknown
  | .merged => .refusedUnknown

/-- Loader admission holds iff the parameter is heap-kinded, pointer-typed,
and has no duplicate mode. -/
theorem loader_admits_only_unique_heap_pointer
    (kind : ResourceKind) (ty : ParamType) (dup : Bool) :
    admitsClause kind ty dup = true ↔
      kind = .heap ∧ ty = .pointer ∧ dup = false := by
  cases kind <;> cases ty <;> cases dup <;> simp [admitsClause]

/-- A live heap-origin handle is discharged to `released`, leaving every other
tracked site untouched. -/
theorem heap_live_discharged_without_leak
    (nullable : Bool) (s : Nat) (ledger : Ledger) (hlive : ledger s = some .live) :
    ∃ ledger',
      applyReleaseIfHeap nullable (.heap s) ledger = .ok ledger' ∧
      ledger' s = some .released ∧
      ∀ k, k ≠ s → ledger' k = ledger k := by
  refine ⟨setSite ledger s .released, ?_, ?_, ?_⟩
  · simp [applyReleaseIfHeap, hlive]
  · simp [setSite]
  · intro k hne
    simp [setSite, hne]

/-- Calling `resource_released_if_heap` twice on the same heap-origin handle
detects a double-free (`unsafeDoubleFree s`). -/
theorem heap_double_destroy_is_unsafe
    (nullable : Bool) (s : Nat) (ledger : Ledger) (hlive : ledger s = some .live) :
    match applyReleaseIfHeap nullable (.heap s) ledger with
    | .ok ledger' => applyReleaseIfHeap nullable (.heap s) ledger' = .unsafeDoubleFree s
    | _ => False := by
  simp [applyReleaseIfHeap, hlive, setSite]

/-- An untracked heap site refuses fail-closed rather than silently succeeding. -/
theorem heap_untracked_refuses_fail_closed
    (nullable : Bool) (s : Nat) (ledger : Ledger) (hnone : ledger s = none) :
    applyReleaseIfHeap nullable (.heap s) ledger = .refusedUnknown := by
  simp [applyReleaseIfHeap, hnone]

/-- A structural stack-local address (`&local`) is accepted as in-place teardown
without forging or consuming any heap custody. -/
theorem stack_local_is_borrow_only (nullable : Bool) (ledger : Ledger) :
    applyReleaseIfHeap nullable .stackLocal ledger = .ok ledger := by
  rfl

/-- An embedded member address (`&parent->field`) with a live owner is accepted
as in-place teardown without forging or consuming any heap custody. -/
theorem embedded_member_live_owner_is_borrow_only (nullable : Bool) (ledger : Ledger) :
    applyReleaseIfHeap nullable (.embeddedMember true) ledger = .ok ledger := by
  rfl

/-- An embedded member address whose owner is not live refuses fail-closed. -/
theorem embedded_member_dead_owner_refuses (nullable : Bool) (ledger : Ledger) :
    applyReleaseIfHeap nullable (.embeddedMember false) ledger = .refusedUnknown := by
  rfl

/-- An unknown-origin pointer (e.g., an unannotated formal parameter) always
refuses fail-closed regardless of `nullable`. -/
theorem unknown_origin_refuses_fail_closed (nullable : Bool) (ledger : Ledger) :
    applyReleaseIfHeap nullable .unknown ledger = .refusedUnknown := by
  rfl

/-- A merged heap/stack origin always refuses fail-closed regardless of `nullable`. -/
theorem merged_origin_refuses_fail_closed (nullable : Bool) (ledger : Ledger) :
    applyReleaseIfHeap nullable .merged ledger = .refusedUnknown := by
  rfl

/-- A known-null argument is accepted iff the contract declares `nullable`. -/
theorem null_ptr_respects_nullability (ledger : Ledger) :
    applyReleaseIfHeap true .nullPtr ledger = .ok ledger ∧
    applyReleaseIfHeap false .nullPtr ledger = .refusedUnknown := by
  simp [applyReleaseIfHeap]

/-- No non-heap origin ever forges a new heap site or drops an existing heap
obligation: whenever `applyReleaseIfHeap` succeeds on a non-heap origin, the
heap ledger is identically preserved. -/
theorem non_heap_origin_preserves_ledger
    (nullable : Bool) (origin : Origin) (ledger ledger' : Ledger)
    (hnonheap : ∀ s, origin ≠ .heap s)
    (hok : applyReleaseIfHeap nullable origin ledger = .ok ledger') :
    ledger' = ledger := by
  cases origin with
  | heap s => exact absurd rfl (hnonheap s)
  | nullPtr =>
    cases nullable <;> simp [applyReleaseIfHeap] at hok
    exact hok.symm
  | stackLocal =>
    simp [applyReleaseIfHeap] at hok
    exact hok.symm
  | embeddedMember live =>
    cases live <;> simp [applyReleaseIfHeap] at hok
    exact hok.symm
  | unknown => simp [applyReleaseIfHeap] at hok
  | merged => simp [applyReleaseIfHeap] at hok

end QCore.OriginDispatchedRelease
