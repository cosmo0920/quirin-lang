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
# Static table and buffer residuals (card CG15-STATIC-TABLE-RESIDUALS)

Formalizes the fail-closed soundness boundary for gateway rule 11h
(`CG15-STORAGE-DURATION-AND-VOLATILE`, implemented in
`crates/qcore-c-gateway/src/storage_duration.rs` and
`crates/qcore-c-gateway/src/legacy_storage_duration.rs`) on static-duration
tables and buffers:

* **Admitted static reads (no tracked identity, custody-neutral):**
  - reading a scalar field of a tagged `static const struct entry tbl[]` or
    `static const int lut[]` (`taggedStaticScalarTableRead`);
  - reading an element of a `static const char *names[]` string table
    (`staticConstStringArrayRead`);
  - taking the address of (or decaying) a non-volatile static object without
    any tracked store, e.g. passing `&tbl[i]` to a borrowed observer or
    returning it (`staticObjectAddress`).
* **Refused static residuals (fail-closed `unknown`, never `safe`):**
  - untagged anonymous `static const struct { ... } t[]` table residuals
    outside scalar-only admission (`untaggedAnonymousStructTable`);
  - pointer-bearing static table or buffer mutations, including storing a
    formal pointer into a static pointer buffer or stepping a static pointer
    buffer (`pointerBearingTableMutation`);
  - storing a tracked/owned allocation into a static pointer buffer such as
    `g_ptrs[0] = p` (`trackedStoreIntoStaticBuffer`);
  - reading a `volatile` static object in a branch condition whose arms differ
    in custody (`volatileStaticCustodyDecision`).
-/

namespace QCore.StaticTableResiduals

/-! ## Static table and buffer form classification -/

/-- Classification of static-duration table and buffer operations governed by
gateway rule 11h (`CG15-STATIC-TABLE-RESIDUALS`). -/
inductive StaticTableForm where
  /-- Scalar read from a tagged `static const struct entry tbl[]` or
  `static const int lut[]`. -/
  | taggedStaticScalarTableRead
  /-- Read of a `static const char *names[]` string array element. -/
  | staticConstStringArrayRead
  /-- Address of (or array decay from) a non-volatile static object with a
  pure index and no tracked store, passed to a borrowed observer or returned. -/
  | staticObjectAddress
  /-- Untagged anonymous `static const struct { ... } t[]` table residual. -/
  | untaggedAnonymousStructTable
  /-- Mutation or pointer-stepping of a pointer-bearing static table or
  buffer (e.g. storing a formal pointer into `g_buf[0]`). -/
  | pointerBearingTableMutation
  /-- Storing a tracked/owned allocation into a static pointer buffer
  (`g_ptrs[0] = p`). -/
  | trackedStoreIntoStaticBuffer
  /-- Reading a `volatile` static flag in a branch condition that decides
  resource custody. -/
  | volatileStaticCustodyDecision
  deriving DecidableEq, Repr

/-- Whether a `StaticTableForm` is admitted as custody-neutral with no
tracked identity. -/
def StaticTableForm.isAdmitted : StaticTableForm → Bool
  | .taggedStaticScalarTableRead => true
  | .staticConstStringArrayRead => true
  | .staticObjectAddress => true
  | .untaggedAnonymousStructTable => false
  | .pointerBearingTableMutation => false
  | .trackedStoreIntoStaticBuffer => false
  | .volatileStaticCustodyDecision => false

/-- The gateway's disposition for a static table/buffer operation. -/
inductive ResidualDisposition where
  /-- Admitted: carries no tracked identity and performs no custody event. -/
  | admittedNoIdentity
  /-- Refused fail-closed (`Unknown`): never `Safe`. -/
  | refusedFailClosed
  deriving DecidableEq, Repr

/-- Decision rule separating admitted static reads from refused residuals. -/
def decideResidual (form : StaticTableForm) : ResidualDisposition :=
  if form.isAdmitted then .admittedNoIdentity else .refusedFailClosed

theorem decide_admitted_iff (form : StaticTableForm) :
    decideResidual form = .admittedNoIdentity ↔ form.isAdmitted = true := by
  cases form <;> simp [decideResidual, StaticTableForm.isAdmitted]

theorem decide_refused_iff (form : StaticTableForm) :
    decideResidual form = .refusedFailClosed ↔ form.isAdmitted = false := by
  cases form <;> simp [decideResidual, StaticTableForm.isAdmitted]

theorem tagged_static_scalar_table_admitted :
    decideResidual .taggedStaticScalarTableRead = .admittedNoIdentity := rfl

theorem static_const_string_array_admitted :
    decideResidual .staticConstStringArrayRead = .admittedNoIdentity := rfl

theorem static_object_address_admitted :
    decideResidual .staticObjectAddress = .admittedNoIdentity := rfl

theorem untagged_anonymous_struct_table_refused :
    decideResidual .untaggedAnonymousStructTable = .refusedFailClosed := rfl

theorem pointer_bearing_table_mutation_refused :
    decideResidual .pointerBearingTableMutation = .refusedFailClosed := rfl

theorem tracked_store_into_static_buffer_refused :
    decideResidual .trackedStoreIntoStaticBuffer = .refusedFailClosed := rfl

theorem volatile_static_custody_decision_refused :
    decideResidual .volatileStaticCustodyDecision = .refusedFailClosed := rfl

/-! ## Frame custody transition system -/

/-- Analysis verdict for a single function. -/
inductive Verdict where
  /-- All obligations discharged with no refusal. -/
  | safe
  /-- A live tracked identity remained at exit with no refusal. -/
  | leak
  /-- Fail-closed refusal (`Unknown`): never `Safe`. -/
  | unknown
  deriving DecidableEq, Repr

/-- Abstract custody state of a function frame. -/
structure FrameState where
  live : List Nat
  refused : Bool
  deriving DecidableEq, Repr

/-- Empty initial frame state at function entry. -/
def initFrame : FrameState :=
  { live := [], refused := false }

/-- Abstract custody and static-table actions in a function body. -/
inductive Action where
  /-- Acquire a fresh tracked allocation `id`. -/
  | acquire (id : Nat)
  /-- Release tracked allocation `id` locally. -/
  | releaseLocal (id : Nat)
  /-- Perform a classified static table or buffer operation. -/
  | staticTableOp (form : StaticTableForm)
  /-- Store a tracked allocation `id` into a static pointer buffer
  (`g_ptrs[0] = p`). -/
  | storeTrackedIntoStaticBuffer (id : Nat)
  deriving DecidableEq, Repr

/-- One-step abstract transfer for `Action`. -/
def step (f : FrameState) : Action → FrameState
  | .acquire id =>
      { f with live := id :: f.live }
  | .releaseLocal id =>
      if id ∈ f.live then
        { f with live := f.live.filter (· ≠ id) }
      else
        { f with refused := true }
  | .staticTableOp form =>
      match decideResidual form with
      | .admittedNoIdentity => f
      | .refusedFailClosed => { f with refused := true }
  | .storeTrackedIntoStaticBuffer id =>
      { live := f.live.filter (· ≠ id), refused := true }

/-- Multi-step execution of a sequence of actions. -/
def run (f : FrameState) : List Action → FrameState
  | [] => f
  | a :: rest => run (step f a) rest

/-- Final verdict of a frame state. -/
def verdict (f : FrameState) : Verdict :=
  if f.refused then .unknown
  else if f.live = [] then .safe
  else .leak

/-! ## Sticky refusal and fail-closed soundness theorems -/

theorem refused_is_sticky (f : FrameState) (a : Action) (h : f.refused = true) :
    (step f a).refused = true := by
  cases a with
  | acquire => simpa [step] using h
  | releaseLocal id =>
      by_cases hm : id ∈ f.live <;> simp [step, hm, h]
  | staticTableOp form =>
      cases form <;> simp [step, decideResidual, StaticTableForm.isAdmitted, h]
  | storeTrackedIntoStaticBuffer => simp [step]

theorem run_refused_is_sticky (f : FrameState) (actions : List Action)
    (h : f.refused = true) :
    (run f actions).refused = true := by
  induction actions generalizing f with
  | nil => simpa [run] using h
  | cons a rest ih => exact ih (step f a) (refused_is_sticky f a h)

theorem admitted_static_op_preserves_frame (f : FrameState) (form : StaticTableForm)
    (h : form.isAdmitted = true) :
    step f (.staticTableOp form) = f := by
  cases form <;> simp [StaticTableForm.isAdmitted] at h ⊢
  all_goals rfl

theorem refused_static_op_sets_refused (f : FrameState) (form : StaticTableForm)
    (h : form.isAdmitted = false) :
    (step f (.staticTableOp form)).refused = true := by
  cases form <;> simp [StaticTableForm.isAdmitted] at h ⊢
  all_goals rfl

theorem refused_static_op_always_unknown (f : FrameState) (form : StaticTableForm)
    (h : form.isAdmitted = false) (rest : List Action) :
    verdict (run (step f (.staticTableOp form)) rest) = .unknown := by
  have hr := refused_static_op_sets_refused f form h
  simp [verdict, run_refused_is_sticky _ rest hr]

theorem refused_static_op_never_safe (f : FrameState) (form : StaticTableForm)
    (h : form.isAdmitted = false) (rest : List Action) :
    verdict (run (step f (.staticTableOp form)) rest) ≠ .safe := by
  rw [refused_static_op_always_unknown f form h rest]
  decide

theorem tracked_buffer_store_escapes_frame (f : FrameState) (id : Nat) :
    id ∉ (step f (.storeTrackedIntoStaticBuffer id)).live := by
  simp [step]

theorem tracked_buffer_store_refuses_not_leak (f : FrameState) (id : Nat)
    (rest : List Action) :
    verdict (run (step f (.storeTrackedIntoStaticBuffer id)) rest) = .unknown := by
  have hr : (step f (.storeTrackedIntoStaticBuffer id)).refused = true := rfl
  simp [verdict, run_refused_is_sticky _ rest hr]

theorem tracked_buffer_store_never_safe (f : FrameState) (id : Nat)
    (rest : List Action) :
    verdict (run (step f (.storeTrackedIntoStaticBuffer id)) rest) ≠ .safe := by
  rw [tracked_buffer_store_refuses_not_leak]
  decide

/-! ## Volatile static flag custody decision -/

/-- Branch verdict when a `volatile` static flag selects between two arms:
refused fail-closed whenever the arms differ in custody, preserving the
common verdict only when the arms agree. -/
def decideVolatileStaticBranch (thenArm elseArm : Verdict) : Verdict :=
  if thenArm = elseArm then thenArm else .unknown

theorem volatile_custody_decision_refuses (thenArm elseArm : Verdict)
    (h : thenArm ≠ elseArm) :
    decideVolatileStaticBranch thenArm elseArm = .unknown := by
  simp [decideVolatileStaticBranch, h]

theorem volatile_custody_decision_never_safe (thenArm elseArm : Verdict)
    (h : thenArm ≠ elseArm) :
    decideVolatileStaticBranch thenArm elseArm ≠ .safe := by
  rw [volatile_custody_decision_refuses thenArm elseArm h]
  decide

theorem volatile_neutral_branch_preserves_verdict (arm : Verdict) :
    decideVolatileStaticBranch arm arm = arm := by
  simp [decideVolatileStaticBranch]

/-! ## Positive soundness controls and leak preservation -/

theorem tagged_scalar_table_read_is_safe :
    verdict (run initFrame [.staticTableOp .taggedStaticScalarTableRead]) = .safe := by
  decide

theorem static_const_string_array_read_is_safe :
    verdict (run initFrame [.staticTableOp .staticConstStringArrayRead]) = .safe := by
  decide

theorem static_object_address_borrow_is_safe :
    verdict (run initFrame [.staticTableOp .staticObjectAddress]) = .safe := by
  decide

theorem admitted_static_read_with_local_alloc_free_is_safe (form : StaticTableForm)
    (h : form.isAdmitted = true) (id : Nat) :
    verdict (run initFrame [.acquire id, .staticTableOp form, .releaseLocal id]) = .safe := by
  cases form <;> simp [StaticTableForm.isAdmitted] at h
  all_goals simp [run, step, decideResidual, StaticTableForm.isAdmitted, initFrame, verdict]

theorem admitted_static_read_does_not_mask_local_leak (form : StaticTableForm)
    (h : form.isAdmitted = true) (id : Nat) :
    verdict (run initFrame [.acquire id, .staticTableOp form]) = .leak := by
  cases form <;> simp [StaticTableForm.isAdmitted] at h
  all_goals simp [run, step, decideResidual, StaticTableForm.isAdmitted, initFrame, verdict]

/-! ## Named residual decision table (fail-closed default) -/

/-- Named decision table mirroring the admitted/refused boundary of card
`CG15-STATIC-TABLE-RESIDUALS`. -/
def residualTable : List (String × ResidualDisposition) := [
  ("tagged static scalar table read", .admittedNoIdentity),
  ("static const string array read", .admittedNoIdentity),
  ("static object address", .admittedNoIdentity),
  ("untagged anonymous struct table", .refusedFailClosed),
  ("pointer-bearing static table mutation", .refusedFailClosed),
  ("tracked store into static buffer", .refusedFailClosed),
  ("volatile static custody decision", .refusedFailClosed)
]

theorem residual_table_names_unique : (residualTable.map (·.1)).Nodup := by
  decide

/-- Lookup by name; any unlisted residual defaults fail-closed to
`refusedFailClosed`. -/
def dispositionOf (name : String) : ResidualDisposition :=
  match residualTable.find? (·.1 == name) with
  | some (_, disp) => disp
  | none => .refusedFailClosed

theorem unlisted_residual_refused (name : String)
    (h : name ∉ residualTable.map (·.1)) :
    dispositionOf name = .refusedFailClosed := by
  unfold dispositionOf
  have hnone : residualTable.find? (·.1 == name) = none := by
    rw [List.find?_eq_none]
    intro x hx heq
    apply h
    simp only [beq_iff_eq] at heq
    exact List.mem_map.mpr ⟨x, hx, heq⟩
  rw [hnone]

end QCore.StaticTableResiduals
