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
# Member-slot out-parameters (`MEMBER-EFFECT-STORES`, Card U5)

Formalizes storing a callee's `resource_out` allocation into a struct member
slot `&obj->field` (as in `cmt_mpack_consume_string_tag(..., &opts->description)`
and `rd_kafka_gzip_compress(..., &ciov->iov_base)`).

## What is proved

1. **Decision gate** (`ObjState`, `FieldSlotState`, `MemberOutOutcome`, `evaluate`):
   - Writing an owned out-parameter into `&obj->field` is `Safe` (transfers
     ownership to `obj`, no orphan local leak) **iff** `obj` is live and `field`
     is `uninit` or `null` prior to the call (`safe_iff_live_and_empty`,
     `transfer_iff_live_and_empty`).
   - Writing into `field == owned` is refused as `overwriteLeak` (`Unsafe`,
     `owned_slot_refused_as_overwrite_leak`).
   - Writing into `field == unknown` is refused fail-closed as
     `fieldStateUnknown` (`Unknown`, never assumes `NULL`,
     `unknown_slot_refused_fail_closed`).
   - Writing through a dead/released `obj` is refused as `useAfterRelease`
     (`Unsafe`, `released_obj_refused_as_use_after_release`).
   - Writing through an `obj` with unknown liveness is refused fail-closed as
     `objLivenessUnknown` (`Unknown`, `unknown_obj_refused_fail_closed`).
2. **Ownership and leak preservation** (`SlotEnv`, `WellFormed`, `applyOutStore`,
   `destroyObj`):
   - Every admitted call preserves `WellFormed`, leaves zero leaks and zero
     orphan local obligations, and transfers custody of a fresh allocation to
     `obj` (`admitted_store_preserves_well_formed`,
     `admitted_fresh_transfers_to_obj`).
   - Destroying `obj` discharges the transferred slot with zero leaks and
     refuses any subsequent write as `useAfterRelease`
     (`container_destructor_discharges_slot`,
     `write_after_destroy_refused`).
   - Overwriting an already-`owned` slot leaks one allocation
     (`owned_overwrite_causes_leak`), explaining why `.owned` is `Unsafe` and
     why `.unknown` must fail closed (`unknown_may_hide_owned_leak`).
3. **Exhaustive decision vectors** (`decisionVectors`, `decision_vectors_hold`):
   all 12 `(ObjState × FieldSlotState)` pairs checked by `decide` and mirrored
   in `crates/qcore-c-gateway/src/member_slot_out.rs`.

## What this is not

A proof about Clang AST extraction or alias analysis for `&obj->field`: that
the receiver `obj` and member `field` are accurately identified from C source
and that no unmodeled alias mutates `obj->field` remain explicit trust-boundary
premises.
-/

namespace QCore.MemberSlotOutParam

/-! ## 1. Decision gate -/

/-- Liveness state of the owning struct object `obj` at the call site. -/
inductive ObjState where
  | live
  | released
  | unknown
  deriving DecidableEq, Repr

/-- Custody state of the member slot `obj->field` immediately before the call. -/
inductive FieldSlotState where
  | uninit
  | null
  | owned
  | unknown
  deriving DecidableEq, Repr

/-- Verdict class associated with a member-slot out-parameter decision. -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Decision of the `MEMBER-EFFECT-STORES` gate for `&obj->field`. -/
inductive MemberOutOutcome where
  /-- Ownership transfers cleanly to `obj`; no orphan local obligation. -/
  | transferToObj
  /-- Refused (`Unsafe`): `obj->field` already holds an owned allocation. -/
  | overwriteLeak
  /-- Refused (`Unsafe`): `obj` has already been released/destroyed. -/
  | useAfterRelease
  /-- Refused fail-closed (`Unknown`): `obj->field` prior state is unknown. -/
  | fieldStateUnknown
  /-- Refused fail-closed (`Unknown`): `obj` liveness is unknown. -/
  | objLivenessUnknown
  deriving DecidableEq, Repr

/-- Verdict assigned to each gate outcome. -/
def verdictOf : MemberOutOutcome → Verdict
  | .transferToObj => .safe
  | .overwriteLeak => .unsafeVerdict
  | .useAfterRelease => .unsafeVerdict
  | .fieldStateUnknown => .unknown
  | .objLivenessUnknown => .unknown

/-- Evaluate a `resource_out` write into struct member slot `&obj->field`. -/
def evaluate (obj : ObjState) (field : FieldSlotState) : MemberOutOutcome :=
  match obj with
  | .released => .useAfterRelease
  | .unknown => .objLivenessUnknown
  | .live =>
    match field with
    | .uninit => .transferToObj
    | .null => .transferToObj
    | .owned => .overwriteLeak
    | .unknown => .fieldStateUnknown

theorem transfer_iff_live_and_empty (obj : ObjState) (field : FieldSlotState) :
    evaluate obj field = .transferToObj ↔
      obj = .live ∧ (field = .uninit ∨ field = .null) := by
  cases obj <;> cases field <;> simp [evaluate]

theorem safe_iff_live_and_empty (obj : ObjState) (field : FieldSlotState) :
    verdictOf (evaluate obj field) = .safe ↔
      obj = .live ∧ (field = .uninit ∨ field = .null) := by
  cases obj <;> cases field <;> simp [evaluate, verdictOf]

theorem owned_slot_refused_as_overwrite_leak :
    evaluate .live .owned = .overwriteLeak ∧
      verdictOf (evaluate .live .owned) = .unsafeVerdict := by
  decide

theorem unknown_slot_refused_fail_closed :
    evaluate .live .unknown = .fieldStateUnknown ∧
      verdictOf (evaluate .live .unknown) = .unknown := by
  decide

theorem released_obj_refused_as_use_after_release (field : FieldSlotState) :
    evaluate .released field = .useAfterRelease ∧
      verdictOf (evaluate .released field) = .unsafeVerdict := by
  cases field <;> simp [evaluate, verdictOf]

theorem unknown_obj_refused_fail_closed (field : FieldSlotState) :
    evaluate .unknown field = .objLivenessUnknown ∧
      verdictOf (evaluate .unknown field) = .unknown := by
  cases field <;> simp [evaluate, verdictOf]

theorem unknown_never_safe (obj : ObjState) (field : FieldSlotState)
    (h : obj = .unknown ∨ field = .unknown) :
    verdictOf (evaluate obj field) ≠ .safe := by
  cases obj <;> cases field <;> simp_all [evaluate, verdictOf]

theorem unsafe_iff_overwrite_or_use_after_release (obj : ObjState) (field : FieldSlotState) :
    verdictOf (evaluate obj field) = .unsafeVerdict ↔
      obj = .released ∨ (obj = .live ∧ field = .owned) := by
  cases obj <;> cases field <;> simp [evaluate, verdictOf]

/-! ## 2. Ownership and leak-freedom transition model -/

/-- Abstract heap/custody state of one `(obj, field)` pair. -/
structure SlotEnv where
  obj : ObjState
  field : FieldSlotState
  /-- Heap allocations currently owned by `obj` through `field` (0 or 1). -/
  fieldOwnedCount : Nat
  /-- Heap allocations leaked by overwriting an owned slot without release. -/
  leakedCount : Nat
  /-- Orphan local obligations left in the caller frame. -/
  orphanLocalCount : Nat
  deriving DecidableEq, Repr

/-- Container ownership invariant for `SlotEnv`. -/
structure WellFormed (env : SlotEnv) : Prop where
  uninitZero : env.field = .uninit → env.fieldOwnedCount = 0
  nullZero : env.field = .null → env.fieldOwnedCount = 0
  ownedOne : env.field = .owned → env.fieldOwnedCount = 1
  noLeaks : env.leakedCount = 0
  noOrphans : env.orphanLocalCount = 0

/-- What the callee writes through the `resource_out` parameter. -/
inductive CalleeWrite where
  /-- Callee allocates a fresh owned resource and stores it into `*out`. -/
  | freshOwned
  /-- Callee stores `NULL` (e.g. nullable out-param on error/empty). -/
  | wroteNull
  deriving DecidableEq, Repr

/-- Runtime effect of storing a callee's `resource_out` value into `&obj->field`. -/
def applyOutStore (env : SlotEnv) (w : CalleeWrite) : SlotEnv :=
  match w with
  | .freshOwned =>
    { obj := env.obj
      field := .owned
      fieldOwnedCount := 1
      leakedCount := env.leakedCount + env.fieldOwnedCount
      orphanLocalCount := env.orphanLocalCount }
  | .wroteNull =>
    { obj := env.obj
      field := .null
      fieldOwnedCount := 0
      leakedCount := env.leakedCount + env.fieldOwnedCount
      orphanLocalCount := env.orphanLocalCount }

/-- Running `obj`'s destructor releases `obj->field` and marks `obj` released. -/
def destroyObj (env : SlotEnv) : SlotEnv :=
  { env with
    obj := .released
    field := .uninit
    fieldOwnedCount := 0 }

theorem admitted_store_preserves_well_formed (env : SlotEnv) (w : CalleeWrite)
    (hwf : WellFormed env) (hadmit : evaluate env.obj env.field = .transferToObj) :
    WellFormed (applyOutStore env w) := by
  have hle := (transfer_iff_live_and_empty env.obj env.field).mp hadmit
  have hzero : env.fieldOwnedCount = 0 := by
    cases hle.2 with
    | inl hu => exact hwf.uninitZero hu
    | inr hn => exact hwf.nullZero hn
  cases w with
  | freshOwned =>
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · intro h; cases h
    · intro h; cases h
    · intro _; rfl
    · simp [applyOutStore, hwf.noLeaks, hzero]
    · simp [applyOutStore, hwf.noOrphans]
  | wroteNull =>
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · intro h; cases h
    · intro _; rfl
    · intro h; cases h
    · simp [applyOutStore, hwf.noLeaks, hzero]
    · simp [applyOutStore, hwf.noOrphans]

theorem admitted_fresh_transfers_to_obj (env : SlotEnv)
    (hwf : WellFormed env) (hadmit : evaluate env.obj env.field = .transferToObj) :
    (applyOutStore env .freshOwned).field = .owned ∧
      (applyOutStore env .freshOwned).fieldOwnedCount = 1 ∧
      (applyOutStore env .freshOwned).leakedCount = 0 ∧
      (applyOutStore env .freshOwned).orphanLocalCount = 0 := by
  have hwf' := admitted_store_preserves_well_formed env .freshOwned hwf hadmit
  exact ⟨rfl, rfl, hwf'.noLeaks, hwf'.noOrphans⟩

theorem owned_overwrite_causes_leak (env : SlotEnv) (w : CalleeWrite)
    (hwf : WellFormed env) (howned : env.field = .owned) :
    (applyOutStore env w).leakedCount = 1 := by
  have hone : env.fieldOwnedCount = 1 := hwf.ownedOne howned
  cases w <;> simp [applyOutStore, hwf.noLeaks, hone]

theorem container_destructor_discharges_slot (env : SlotEnv)
    (hwf : WellFormed env) (hadmit : evaluate env.obj env.field = .transferToObj) :
    let after := destroyObj (applyOutStore env .freshOwned)
    after.obj = .released ∧
      after.fieldOwnedCount = 0 ∧
      after.leakedCount = 0 ∧
      after.orphanLocalCount = 0 := by
  have hwf' := admitted_store_preserves_well_formed env .freshOwned hwf hadmit
  exact ⟨rfl, rfl, hwf'.noLeaks, hwf'.noOrphans⟩

theorem write_after_destroy_refused (env : SlotEnv) :
    let after := destroyObj (applyOutStore env .freshOwned)
    evaluate after.obj after.field = .useAfterRelease ∧
      verdictOf (evaluate after.obj after.field) = .unsafeVerdict := by
  simp [destroyObj, applyOutStore, evaluate, verdictOf]

/-- Concrete witness that treating `FieldSlotState.unknown` optimistically as
    `null` would miss a real overwrite leak when the concrete slot is `owned`. -/
theorem unknown_may_hide_owned_leak :
    ∃ env : SlotEnv,
      WellFormed env ∧
      env.obj = .live ∧
      env.field = .owned ∧
      (applyOutStore env .freshOwned).leakedCount = 1 ∧
      verdictOf (evaluate .live .unknown) = .unknown := by
  refine ⟨⟨.live, .owned, 1, 0, 0⟩, ?_, rfl, rfl, rfl, rfl⟩
  exact ⟨(fun h => by cases h), (fun h => by cases h), (fun _ => rfl), rfl, rfl⟩

/-! ## 3. Exhaustive decision vectors -/

/-- One row of the shared Rust/Lean decision table. -/
structure DecisionVector where
  obj : ObjState
  field : FieldSlotState
  expected : MemberOutOutcome
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Exhaustive 12-entry decision table mirrored in
    `crates/qcore-c-gateway/src/member_slot_out.rs`. -/
def decisionVectors : List DecisionVector :=
  [ ⟨.live,     .uninit,  .transferToObj,      .safe⟩
  , ⟨.live,     .null,    .transferToObj,      .safe⟩
  , ⟨.live,     .owned,   .overwriteLeak,      .unsafeVerdict⟩
  , ⟨.live,     .unknown, .fieldStateUnknown,  .unknown⟩
  , ⟨.released, .uninit,  .useAfterRelease,    .unsafeVerdict⟩
  , ⟨.released, .null,    .useAfterRelease,    .unsafeVerdict⟩
  , ⟨.released, .owned,   .useAfterRelease,    .unsafeVerdict⟩
  , ⟨.released, .unknown, .useAfterRelease,    .unsafeVerdict⟩
  , ⟨.unknown,  .uninit,  .objLivenessUnknown, .unknown⟩
  , ⟨.unknown,  .null,    .objLivenessUnknown, .unknown⟩
  , ⟨.unknown,  .owned,   .objLivenessUnknown, .unknown⟩
  , ⟨.unknown,  .unknown, .objLivenessUnknown, .unknown⟩
  ]

theorem decision_vectors_hold :
    decisionVectors.all
      (fun v => evaluate v.obj v.field == v.expected && verdictOf v.expected == v.verdict) = true := by
  decide

end QCore.MemberSlotOutParam
