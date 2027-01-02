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
# Static registry boundary (card CG15-STATIC-REGISTRY-CONTRACT)

Formalizes the fail-closed soundness boundary for gateway rule 11h
(`CG15-STORAGE-DURATION-AND-VOLATILE`) and rule 10 (`CTWIN-PUBLISH`):
no contract vocabulary states a static registry with a release protocol, so
storing a tracked/owned allocation into static storage — whether an `extern`
global (`void *g_pub`), a file-scope `static` (`static void *g_slot`), a
function-local `static` (`static void *cached`), or a struct member of a
file-scope static (`g_reg.slot`) — is **refused fail-closed** (`unknown`),
never `safe`, never a false per-call `leak`, and never discharged to the
caller.

By contrast, storing a custody-neutral value (`NULL`, a non-descriptor scalar,
or a static literal / static address) into static storage, reading a static
table, or acquiring and freeing an allocation locally without publishing it
into static storage remains sound (`safe`).
-/

namespace QCore.StaticRegistryBoundary

/-! ## Static storage destinations -/

/-- The static-storage destination shapes refused when receiving a tracked
identity (`CG15-STATIC-REGISTRY-CONTRACT`). -/
inductive StaticSlotKind where
  /-- An `extern` or tentative file-scope global (`void *g_pub`). -/
  | externGlobal
  /-- A file-scope `static` object (`static void *g_slot`). -/
  | fileScopeStatic
  /-- A function-local `static` object (`static void *cached`). -/
  | functionLocalStatic
  /-- A struct member of a file-scope static aggregate (`g_reg.slot`). -/
  | staticStructMember
  deriving DecidableEq, Repr

/-- Every static-storage slot kind outlives the call frame that stores into
it (C11 6.2.4). -/
def StaticSlotKind.outlivesFrame : StaticSlotKind → Bool
  | .externGlobal => true
  | .fileScopeStatic => true
  | .functionLocalStatic => true
  | .staticStructMember => true

theorem all_static_slots_outlive_frame (slot : StaticSlotKind) :
    slot.outlivesFrame = true := by
  cases slot <;> rfl

/-! ## Stored values and decision boundary -/

/-- Classification of a value stored into a static-storage slot. -/
inductive StoredValue where
  /-- A tracked/owned allocation identity held by the frame. -/
  | trackedOwned (id : Nat)
  /-- A null pointer constant (`NULL` / `0`). -/
  | nullConst
  /-- A non-descriptor scalar value. -/
  | scalar
  /-- A static literal or static-object address carrying no identity. -/
  | staticLiteral
  deriving DecidableEq, Repr

/-- Whether a stored value carries no tracked resource custody. -/
def StoredValue.isNeutral : StoredValue → Bool
  | .trackedOwned _ => false
  | .nullConst => true
  | .scalar => true
  | .staticLiteral => true

/-- The gateway's disposition for a store into static storage when no static
registry contract vocabulary exists. -/
inductive StoreDisposition where
  /-- Admitted: no tracked custody moves into static storage. -/
  | admittedNeutral
  /-- Refused fail-closed: no static-registry contract states a release
  protocol (`CG15-STATIC-REGISTRY-CONTRACT`). -/
  | refusedNoRegistryContract
  deriving DecidableEq, Repr

/-- Decision rule for storing `val` into static slot `slot`. -/
def decideStaticStore (_slot : StaticSlotKind) (val : StoredValue) : StoreDisposition :=
  match val with
  | .trackedOwned _ => .refusedNoRegistryContract
  | .nullConst => .admittedNeutral
  | .scalar => .admittedNeutral
  | .staticLiteral => .admittedNeutral

theorem decide_admitted_iff_neutral (slot : StaticSlotKind) (val : StoredValue) :
    decideStaticStore slot val = .admittedNeutral ↔ val.isNeutral = true := by
  cases val <;> simp [decideStaticStore, StoredValue.isNeutral]

theorem decide_tracked_always_refuses (slot : StaticSlotKind) (id : Nat) :
    decideStaticStore slot (.trackedOwned id) = .refusedNoRegistryContract := rfl

/-! ## Frame custody transition system -/

/-- Verdict of a single function analysis. -/
inductive Verdict where
  /-- All obligations discharged with no refusal. -/
  | safe
  /-- Live tracked identity remained at exit with no refusal. -/
  | leak
  /-- Fail-closed refusal (`Unknown`): never `Safe` and never a false leak. -/
  | unknown
  deriving DecidableEq, Repr

/-- Abstract custody state of a function frame.
`live` lists the frame's currently owed allocation identities;
`refused` records whether a fail-closed refusal was reached;
`discharged` lists identities discharged to the caller (never populated by a
static-storage store because no registry contract exists). -/
structure FrameState where
  live : List Nat
  refused : Bool
  discharged : List Nat
  deriving DecidableEq, Repr

/-- Initial empty frame state at function entry. -/
def initFrame : FrameState :=
  { live := [], refused := false, discharged := [] }

/-- Abstract actions in a function body. -/
inductive Action where
  /-- Acquire a fresh tracked/owned allocation `id`. -/
  | acquire (id : Nat)
  /-- Release allocation `id` locally inside the frame. -/
  | releaseLocal (id : Nat)
  /-- Store `val` into a static-storage slot `slot`. -/
  | storeStatic (slot : StaticSlotKind) (val : StoredValue)
  /-- Read a static scalar or string table (no custody event). -/
  | readStaticTable
  deriving DecidableEq, Repr

/-- One-step abstract transfer for `Action`.
Storing a tracked/owned identity into any static-storage slot withdraws its
per-call leak residual (removing `id` from `live`), sets `refused := true`,
and never adds `id` to `discharged`. Neutral stores (`NULL`, scalar, static
literal) and static table reads leave custody unchanged. -/
def step (f : FrameState) : Action → FrameState
  | .acquire id =>
      { f with live := id :: f.live }
  | .releaseLocal id =>
      if id ∈ f.live then
        { f with live := f.live.filter (· ≠ id) }
      else
        { f with refused := true }
  | .storeStatic slot val =>
      match decideStaticStore slot val with
      | .admittedNeutral => f
      | .refusedNoRegistryContract =>
          match val with
          | .trackedOwned id =>
              { live := f.live.filter (· ≠ id),
                refused := true,
                discharged := f.discharged }
          | _ => { f with refused := true }
  | .readStaticTable => f

/-- Multi-step execution of a sequence of actions. -/
def run (f : FrameState) : List Action → FrameState
  | [] => f
  | a :: rest => run (step f a) rest

/-- Final verdict of a frame state. -/
def verdict (f : FrameState) : Verdict :=
  if f.refused then .unknown
  else if f.live = [] then .safe
  else .leak

/-! ## Fail-closed refusal theorems -/

theorem refused_is_sticky (f : FrameState) (a : Action) (h : f.refused = true) :
    (step f a).refused = true := by
  cases a with
  | acquire => simpa [step] using h
  | releaseLocal id =>
      by_cases hm : id ∈ f.live <;> simp [step, hm, h]
  | storeStatic slot val =>
      cases val <;> simp [step, decideStaticStore, h]
  | readStaticTable => simpa [step] using h

theorem run_refused_is_sticky (f : FrameState) (actions : List Action)
    (h : f.refused = true) :
    (run f actions).refused = true := by
  induction actions generalizing f with
  | nil => simpa [run] using h
  | cons a rest ih => exact ih (step f a) (refused_is_sticky f a h)

theorem discharged_never_grows (f : FrameState) (a : Action) :
    (step f a).discharged = f.discharged := by
  cases a with
  | acquire => rfl
  | releaseLocal id =>
      by_cases hm : id ∈ f.live <;> simp [step, hm]
  | storeStatic slot val =>
      cases val <;> simp [step, decideStaticStore]
  | readStaticTable => rfl

theorem run_discharged_unchanged (f : FrameState) (actions : List Action) :
    (run f actions).discharged = f.discharged := by
  induction actions generalizing f with
  | nil => rfl
  | cons a rest ih =>
      simp only [run]
      rw [ih (step f a), discharged_never_grows]

/-- Storing a tracked/owned allocation into any static-storage slot always
refuses fail-closed (`unknown`), regardless of any subsequent actions
(including a later local free). -/
theorem tracked_store_refuses_fail_closed (f : FrameState) (slot : StaticSlotKind)
    (id : Nat) (rest : List Action) :
    verdict (run (step f (.storeStatic slot (.trackedOwned id))) rest) = .unknown := by
  have hr : (step f (.storeStatic slot (.trackedOwned id))).refused = true := by
    simp [step, decideStaticStore]
  simp [verdict, run_refused_is_sticky _ rest hr]

/-- Storing a tracked/owned allocation into static storage never certifies
`safe`. -/
theorem tracked_store_never_safe (f : FrameState) (slot : StaticSlotKind)
    (id : Nat) (rest : List Action) :
    verdict (run (step f (.storeStatic slot (.trackedOwned id))) rest) ≠ .safe := by
  rw [tracked_store_refuses_fail_closed]
  decide

/-- Storing a tracked/owned allocation into static storage is never reported as
a false per-call `leak`. -/
theorem tracked_store_never_false_leak (f : FrameState) (slot : StaticSlotKind)
    (id : Nat) (rest : List Action) :
    verdict (run (step f (.storeStatic slot (.trackedOwned id))) rest) ≠ .leak := by
  rw [tracked_store_refuses_fail_closed]
  decide

/-- Storing a tracked/owned allocation into static storage never discharges it
to the caller: starting from `initFrame`, `discharged` remains empty. -/
theorem tracked_store_never_discharged_to_caller (slot : StaticSlotKind)
    (id : Nat) (rest : List Action) :
    id ∉ (run initFrame (.acquire id :: .storeStatic slot (.trackedOwned id) :: rest)).discharged := by
  rw [run_discharged_unchanged]
  simp [initFrame]

/-! ## Per-storage-kind refusal corollaries -/

theorem extern_global_store_refuses (id : Nat) (rest : List Action) :
    verdict (run initFrame (.acquire id :: .storeStatic .externGlobal (.trackedOwned id) :: rest)) =
      .unknown := by
  simpa [run] using
    tracked_store_refuses_fail_closed (step initFrame (.acquire id)) .externGlobal id rest

theorem file_scope_static_store_refuses (id : Nat) (rest : List Action) :
    verdict (run initFrame (.acquire id :: .storeStatic .fileScopeStatic (.trackedOwned id) :: rest)) =
      .unknown := by
  simpa [run] using
    tracked_store_refuses_fail_closed (step initFrame (.acquire id)) .fileScopeStatic id rest

theorem function_local_static_store_refuses (id : Nat) (rest : List Action) :
    verdict (run initFrame (.acquire id :: .storeStatic .functionLocalStatic (.trackedOwned id) :: rest)) =
      .unknown := by
  simpa [run] using
    tracked_store_refuses_fail_closed (step initFrame (.acquire id)) .functionLocalStatic id rest

theorem static_struct_member_store_refuses (id : Nat) (rest : List Action) :
    verdict (run initFrame (.acquire id :: .storeStatic .staticStructMember (.trackedOwned id) :: rest)) =
      .unknown := by
  simpa [run] using
    tracked_store_refuses_fail_closed (step initFrame (.acquire id)) .staticStructMember id rest

/-! ## Positive soundness controls -/

theorem null_store_into_static_preserves_frame (f : FrameState) (slot : StaticSlotKind) :
    step f (.storeStatic slot .nullConst) = f := rfl

theorem scalar_store_into_static_preserves_frame (f : FrameState) (slot : StaticSlotKind) :
    step f (.storeStatic slot .scalar) = f := rfl

theorem static_literal_store_into_static_preserves_frame (f : FrameState) (slot : StaticSlotKind) :
    step f (.storeStatic slot .staticLiteral) = f := rfl

/-- Acquiring an allocation and freeing it locally without storing it into
static storage is `safe`. -/
theorem local_alloc_and_free_is_safe (id : Nat) :
    verdict (run initFrame [.acquire id, .releaseLocal id]) = .safe := by
  simp [run, step, initFrame, verdict]

/-- Storing a custody-neutral value (`NULL`, scalar, or static literal) into
any static-storage slot while acquiring and freeing `id` locally remains
`safe`. -/
theorem neutral_static_store_with_local_free_is_safe (slot : StaticSlotKind)
    (val : StoredValue) (hn : val.isNeutral = true) (id : Nat) :
    verdict (run initFrame [.acquire id, .storeStatic slot val, .releaseLocal id]) = .safe := by
  cases val with
  | trackedOwned _ => simp [StoredValue.isNeutral] at hn
  | nullConst => simp [run, step, decideStaticStore, initFrame, verdict]
  | scalar => simp [run, step, decideStaticStore, initFrame, verdict]
  | staticLiteral => simp [run, step, decideStaticStore, initFrame, verdict]

/-- Reading a static scalar or string table without allocating custody is
`safe`. -/
theorem read_static_table_is_safe :
    verdict (run initFrame [.readStaticTable]) = .safe := by
  simp [run, step, initFrame, verdict]

end QCore.StaticRegistryBoundary
