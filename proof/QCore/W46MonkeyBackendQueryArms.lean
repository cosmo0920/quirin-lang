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
# Card `W46-MONKEY-BACKEND-QUERY-ARMS`: multi-backend dispatch and static-result relation for `mk_event_backend`

Formalizes the fail-closed conformance boundary for `mk_event_backend`, which
dispatches to `_mk_event_backend` selected at compile time from five Monkey
backend implementation files:

1. `mk_event_epoll.c` (`"epoll"`)
2. `mk_event_kqueue.c` (`"kqueue"` / `"libkqueue"` under `#ifdef __LIBKQUEUE__`)
3. `mk_event_select.c` (`"select"`)
4. `mk_event_poll.c` (`"poll"`)
5. `mk_event_libevent.c` (`"libevent"`)

A pinned `resource_return_none()` declaration for `mk_event_backend` is
justified across the build matrix **only** when every one of the five backend
arms returns a static non-owned string literal (`BackendArmBody.staticStringLiteral`).
Whenever any arm instead returns a heap allocation (`heapAllocation`), delegates
to an unmodeled call (`unmodeledCall`), uses an external non-`static` `inline`
definition (`externalInline`), or leaks a resource (`leaking`), body-checked
settlement (`requires resource_body_checked;`) withdraws fail-closed, and a
heap-allocating arm is likewise withdrawn by `ModeGate` even under an unchecked
trusted declaration (`ResultCustodyContradiction`).

At caller sites, a static-result pointer store (`ctx->backend = mk_event_backend()`)
certifies `safe` only when `mk_event_backend` settles as `staticNone`, the
destination owner is untracked, no tracked old value is overwritten, and no
const-qualification is dropped. Attempting to release (`free`) the returned
static pointer never certifies `safe`, and calling `mk_event_backend()` never
masks a caller's unrelated resource leak.

Paired with:
* `crates/qcore-c-gateway/src/legacy_checked_spec.rs`
* `crates/qcore-c-gateway/src/legacy_declared_modes.rs`
* `crates/qcore-c-gateway/src/legacy_return_call.rs`
* `crates/qcore-c-gateway/src/pointer_store_static_call.rs`
* `crates/qcore-c-gateway/tests/w46_monkey_backend_query_arms.rs`
-/

namespace QCore.W46MonkeyBackendQueryArms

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

theorem joinStatus_unsafe_absorbs (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

/-! ## 2. The five Monkey backend implementation files -/

/-- The five Monkey event backend implementation files that define
    `_mk_event_backend()`. -/
inductive MonkeyBackendFile where
  | epoll
  | kqueue
  | select
  | poll
  | libevent
  deriving DecidableEq, Repr

/-- Exhaustive enumeration of all five Monkey backend implementation files. -/
def allBackendFiles : List MonkeyBackendFile :=
  [.epoll, .kqueue, .select, .poll, .libevent]

theorem allBackendFiles_complete (b : MonkeyBackendFile) : b ∈ allBackendFiles := by
  cases b <;> decide

theorem allBackendFiles_length : allBackendFiles.length = 5 := rfl

/-! ## 3. Backend arm body behavior and declaration modes -/

/-- Abstract custody behavior of a selected `_mk_event_backend()` body. -/
inductive BackendArmBody where
  /-- Returns a static string literal (`"epoll"`, `"kqueue"`, `"libkqueue"`,
      `"select"`, `"poll"`, or `"libevent"`): W4 derives `ResourceReturnMode::None`. -/
  | staticStringLiteral
  /-- Returns a fresh heap allocation: W4 derives `ResourceReturnMode::Owned`,
      contradicting `resource_return_none()`. -/
  | heapAllocation
  /-- Calls an uncontracted/unmodeled helper: W4 yields no summary (`Unknown`). -/
  | unmodeledCall
  /-- Non-`static` `inline` definition (C11 6.7.4p7): link-time external
      definition may be invoked instead. -/
  | externalInline
  /-- Acquires and leaks a resource before returning: body is `Unsafe` and
      publishes no W4 summary. -/
  | leaking
  deriving DecidableEq, Repr

/-- How `mk_event_backend` is declared in the contract environment. -/
inductive DeclarationKind where
  /-- Checked specification: `requires resource_body_checked; ensures normal resource_return_none();`. -/
  | bodyCheckedNone
  /-- Trusted assumption: `ensures normal resource_return_none();` without `resource_body_checked`. -/
  | trustedNone
  /-- No declared contract; relies solely on W4 bottom-up summary derivation. -/
  | undeclared
  deriving DecidableEq, Repr

/-- Why a `mk_event_backend` declaration is withdrawn for a selected backend arm. -/
inductive WithdrawalReason where
  | notEstablished
  | externalInline
  | resultCustodyContradiction
  deriving DecidableEq, Repr

/-- Settled standing of `mk_event_backend` for a single selected backend arm. -/
inductive ArmSettlement where
  /-- Confirmed custody-free static-result return (`ResourceReturnMode::None`). -/
  | settledStaticNone
  /-- Unchecked trusted premise (no validated W4 summary confirmed or refuted it). -/
  | uncheckedTrustedPremise
  /-- Undeclared W4-derived owned return (`ResourceReturnMode::Owned`). -/
  | derivedOwned
  /-- Declaration withdrawn fail-closed. -/
  | withdrawn (reason : WithdrawalReason)
  /-- No contract and no validated W4 summary (`Unknown`). -/
  | unmodeled
  deriving DecidableEq, Repr

/-- Evaluate `mk_event_backend` -> `_mk_event_backend` settlement for one
    selected backend arm under a given declaration kind. -/
def settleArm (decl : DeclarationKind) (body : BackendArmBody) : ArmSettlement :=
  match decl, body with
  | .bodyCheckedNone, .staticStringLiteral => .settledStaticNone
  | .bodyCheckedNone, .heapAllocation => .withdrawn .notEstablished
  | .bodyCheckedNone, .unmodeledCall => .withdrawn .notEstablished
  | .bodyCheckedNone, .externalInline => .withdrawn .externalInline
  | .bodyCheckedNone, .leaking => .withdrawn .notEstablished
  | .trustedNone, .staticStringLiteral => .settledStaticNone
  | .trustedNone, .heapAllocation => .withdrawn .resultCustodyContradiction
  | .trustedNone, .unmodeledCall => .uncheckedTrustedPremise
  | .trustedNone, .externalInline => .uncheckedTrustedPremise
  | .trustedNone, .leaking => .withdrawn .notEstablished
  | .undeclared, .staticStringLiteral => .settledStaticNone
  | .undeclared, .heapAllocation => .derivedOwned
  | .undeclared, .unmodeledCall => .unmodeled
  | .undeclared, .externalInline => .unmodeled
  | .undeclared, .leaking => .unmodeled

/-- Whether a settled arm may be used as a verified `StaticNone` callee at
    caller sites (excluding unchecked premises). -/
def isVerifiedStaticNone : ArmSettlement → Bool
  | .settledStaticNone => true
  | _ => false

/-! ## 4. Fail-closed single-arm settlement theorems -/

theorem body_checked_settles_iff_static_literal (body : BackendArmBody) :
    settleArm .bodyCheckedNone body = .settledStaticNone ↔
      body = .staticStringLiteral := by
  cases body <;> simp [settleArm]

theorem body_checked_heap_arm_withdraws :
    settleArm .bodyCheckedNone .heapAllocation = .withdrawn .notEstablished := rfl

theorem trusted_heap_arm_withdraws_mode_contradiction :
    settleArm .trustedNone .heapAllocation = .withdrawn .resultCustodyContradiction := rfl

theorem body_checked_unmodeled_arm_withdraws :
    settleArm .bodyCheckedNone .unmodeledCall = .withdrawn .notEstablished := rfl

theorem body_checked_external_inline_arm_withdraws :
    settleArm .bodyCheckedNone .externalInline = .withdrawn .externalInline := rfl

theorem body_checked_leaking_arm_withdraws :
    settleArm .bodyCheckedNone .leaking = .withdrawn .notEstablished := rfl

theorem body_checked_never_unchecked_premise (body : BackendArmBody) :
    settleArm .bodyCheckedNone body ≠ .uncheckedTrustedPremise := by
  cases body <;> decide

theorem heap_arm_never_settled_static_none (decl : DeclarationKind) :
    settleArm decl .heapAllocation ≠ .settledStaticNone := by
  cases decl <;> decide

/-! ## 5. All-five-arms build-matrix review requirement -/

/-- A build-matrix assignment maps each of the five Monkey backend files to
    its `_mk_event_backend()` body behavior. -/
abbrev BackendMatrix := MonkeyBackendFile → BackendArmBody

/-- A pinned `mk_event_backend` `resource_return_none()` declaration is
    justified across the five-backend matrix iff every backend file settles
    as `settledStaticNone` under `bodyCheckedNone`. -/
def allFiveArmsVerifiedStaticNone (m : BackendMatrix) : Bool :=
  allBackendFiles.all fun b => isVerifiedStaticNone (settleArm .bodyCheckedNone (m b))

/-- The reviewed production Monkey mapping: all five backend files return
    static string literals (`"epoll"`, `"kqueue"`/`"libkqueue"`, `"select"`,
    `"poll"`, `"libevent"`). -/
def productionMonkeyMatrix : BackendMatrix
  | .epoll => .staticStringLiteral
  | .kqueue => .staticStringLiteral
  | .select => .staticStringLiteral
  | .poll => .staticStringLiteral
  | .libevent => .staticStringLiteral

theorem production_monkey_arms_all_verified :
    allFiveArmsVerifiedStaticNone productionMonkeyMatrix = true := rfl

theorem all_five_arms_verified_iff (m : BackendMatrix) :
    allFiveArmsVerifiedStaticNone m = true ↔
      ∀ b : MonkeyBackendFile, m b = .staticStringLiteral := by
  constructor
  · intro h b
    have hmem : b ∈ allBackendFiles := allBackendFiles_complete b
    simp only [allFiveArmsVerifiedStaticNone, List.all_eq_true] at h
    have hb := h b hmem
    cases hmb : m b <;> simp [hmb, settleArm, isVerifiedStaticNone] at hb
    rfl
  · intro h
    simp only [allFiveArmsVerifiedStaticNone, List.all_eq_true]
    intro b _
    rw [h b]
    rfl

theorem any_heap_arm_blocks_pinned_declaration (m : BackendMatrix)
    (b : MonkeyBackendFile) (h : m b = .heapAllocation) :
    allFiveArmsVerifiedStaticNone m = false := by
  cases hall : allFiveArmsVerifiedStaticNone m
  · rfl
  · have hstatic := (all_five_arms_verified_iff m).mp hall b
    rw [h] at hstatic
    cases hstatic

theorem any_unmodeled_arm_blocks_pinned_declaration (m : BackendMatrix)
    (b : MonkeyBackendFile) (h : m b = .unmodeledCall) :
    allFiveArmsVerifiedStaticNone m = false := by
  cases hall : allFiveArmsVerifiedStaticNone m
  · rfl
  · have hstatic := (all_five_arms_verified_iff m).mp hall b
    rw [h] at hstatic
    cases hstatic

/-! ## 6. Caller-side static-result pointer store and custody preservation -/

/-- Destination owner class for `ctx->backend = mk_event_backend();`
    (mirrors `pointer_store::OwnerClass`). -/
inductive OwnerClass where
  | untracked
  | tracked
  | unresolved
  deriving DecidableEq, Repr

/-- Caller-side verdict for storing `ctx->backend = mk_event_backend();`
    (mirrors `pointer_store_static_call::admits_static_result_store` composed
    with arm settlement). -/
def evalStaticResultStore
    (settlement : ArmSettlement)
    (owner : OwnerClass)
    (oldValueTracked : Bool)
    (constDropped : Bool) : AnalysisStatus :=
  match settlement with
  | .settledStaticNone =>
      if owner = .untracked && !oldValueTracked && !constDropped then
        .safe
      else if oldValueTracked then
        .unsafe_
      else
        .unknown
  | .derivedOwned => .unsafe_
  | .uncheckedTrustedPremise => .unknown
  | .withdrawn _ => .unknown
  | .unmodeled => .unknown

/-- Caller-side verdict for attempting to release (`free`) the result of
    `mk_event_backend()`. Releasing a static literal is never `safe`. -/
def evalFreeBackendResult (settlement : ArmSettlement) : AnalysisStatus :=
  match settlement with
  | .derivedOwned => .safe
  | .settledStaticNone => .unknown
  | .uncheckedTrustedPremise => .unknown
  | .withdrawn _ => .unknown
  | .unmodeled => .unknown

/-- Caller-side verdict when a caller invokes `mk_event_backend()` alongside
    an unrelated caller custody verdict `callerCustody`. -/
def evalCallerWithBackendQuery
    (settlement : ArmSettlement)
    (callerCustody : AnalysisStatus) : AnalysisStatus :=
  let callStatus : AnalysisStatus :=
    match settlement with
    | .settledStaticNone => .safe
    | .derivedOwned => .unsafe_
    | .uncheckedTrustedPremise => .unknown
    | .withdrawn _ => .unknown
    | .unmodeled => .unknown
  joinStatus callStatus callerCustody

theorem static_result_store_safe_iff
    (settlement : ArmSettlement) (owner : OwnerClass)
    (oldValueTracked constDropped : Bool) :
    evalStaticResultStore settlement owner oldValueTracked constDropped = .safe ↔
      settlement = .settledStaticNone ∧
        owner = .untracked ∧
        oldValueTracked = false ∧
        constDropped = false := by
  cases settlement <;> cases owner <;> cases oldValueTracked <;> cases constDropped <;>
    simp [evalStaticResultStore]

theorem heap_arm_store_never_safe
    (decl : DeclarationKind) (owner : OwnerClass)
    (oldValueTracked constDropped : Bool) :
    evalStaticResultStore (settleArm decl .heapAllocation) owner oldValueTracked constDropped ≠
      .safe := by
  cases decl <;> cases owner <;> cases oldValueTracked <;> cases constDropped <;> decide

theorem unmodeled_arm_store_never_safe
    (decl : DeclarationKind) (owner : OwnerClass)
    (oldValueTracked constDropped : Bool) :
    evalStaticResultStore (settleArm decl .unmodeledCall) owner oldValueTracked constDropped ≠
      .safe := by
  cases decl <;> cases owner <;> cases oldValueTracked <;> cases constDropped <;> decide

theorem overwriting_tracked_dest_never_safe
    (settlement : ArmSettlement) (owner : OwnerClass) (constDropped : Bool) :
    evalStaticResultStore settlement owner true constDropped ≠ .safe := by
  cases settlement <;> cases owner <;> cases constDropped <;> simp [evalStaticResultStore]

theorem freeing_static_result_never_safe :
    evalFreeBackendResult (settleArm .bodyCheckedNone .staticStringLiteral) ≠ .safe := by
  decide

theorem static_result_call_preserves_caller_leak_detection
    (settlement : ArmSettlement) :
    evalCallerWithBackendQuery settlement .unsafe_ = .unsafe_ := by
  cases settlement <;> rfl

/-! ## 7. Concrete conformance witness -/

theorem concrete_w46_monkey_backend_query_arms_witness :
    allFiveArmsVerifiedStaticNone productionMonkeyMatrix = true ∧
    evalStaticResultStore (settleArm .bodyCheckedNone .staticStringLiteral) .untracked false false =
      .safe ∧
    settleArm .bodyCheckedNone .heapAllocation = .withdrawn .notEstablished ∧
    settleArm .trustedNone .heapAllocation = .withdrawn .resultCustodyContradiction ∧
    settleArm .bodyCheckedNone .unmodeledCall = .withdrawn .notEstablished ∧
    evalFreeBackendResult (settleArm .bodyCheckedNone .staticStringLiteral) = .unknown ∧
    evalCallerWithBackendQuery (settleArm .bodyCheckedNone .staticStringLiteral) .unsafe_ =
      .unsafe_ := by
  decide

end QCore.W46MonkeyBackendQueryArms
