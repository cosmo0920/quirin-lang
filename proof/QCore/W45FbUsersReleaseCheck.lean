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

import QCore.CountedUsers

/-!
# Borrowed-formal release-check refusal and literal-argument premise boundary (card `W45-FB-USERS-RELEASE-CHECK`)

Formalizes the fail-closed boundary enforced by
`crates/qcore-c-gateway/src/legacy_literal_premise.rs`,
`crates/qcore-c-gateway/src/legacy_counted_users.rs`, and
`crates/qcore-c-gateway/src/legacy_c.rs` for Fluent Bit's task-user release
check (`flb_task_users_dec` and `flb_task_users_release`):

1. **Literal-argument premise boundary (`§C04.5`).** `flb_task_users_dec` is
   declared with `requires resource_literal_argument(release_check, 0);` and
   `ensures normal resource_borrowed(task);`. Only call sites passing the
   literal `0` (`FLB_FALSE` after preprocessing) satisfy the premise and apply
   the contract; call sites passing `1` (`FLB_TRUE`) or any non-literal
   expression are rewritten to an undeclared `qcore_premise_unmet__` callee.
2. **Soundness of keeping `flb_task_users_release` and `FLB_TRUE`
   uncontracted.** Resource-contract v1 has no custody mode stating "may
   release a borrowed formal": declaring `resource_borrowed(task)` on a
   may-destroy release check would permit a caller to keep using `task` after
   potential destruction. Keeping `flb_task_users_release` undeclared and
   keeping `flb_task_users_dec(task, FLB_TRUE)` outside the literal premise
   ensures every may-destroy call fails closed to `AnalysisStatus.unknown`
   (never `.safe`) in both the resource projection and counted-user pass.
3. **Post-check counted-user refusal (`PathState::checked`).** Even when a
   counted-user release-check effect (`dropChecked` or `check`) is applied in
   the counted-user pass, any subsequent counted-user operation on the same
   formal turns its net count to `none` (`ClauseVerdict.undecided`,
   `AnalysisStatus.unknown`, never `.safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_literal_premise.rs`
  (`LiteralPremises::unmet`, `restrict_to_declared_literals`)
* `crates/qcore-c-gateway/src/legacy_counted_users.rs`
  (`PathState::apply`, `evaluate_function`, `decide`)
* `crates/qcore-c-gateway/tests/w45_fb_users_release_check.rs`
-/

namespace QCore.W45FbUsersReleaseCheck

open QCore.CountedUsers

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

/-- Projection of a counted-user `ClauseVerdict` into `AnalysisStatus`. -/
def clauseToStatus : ClauseVerdict → AnalysisStatus
  | .held => .safe
  | .undecided => .unknown
  | .refuted => .unsafe_

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe_left (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_unknown_never_safe_right (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

/-! ## 2. Literal-argument premise boundary (`§C04.5`) -/

/-- Classification of the `release_check` actual at a call site of
    `flb_task_users_dec(task, release_check)`. -/
inductive ReleaseCheckArg where
  /-- Exact or parenthesised/suffixed integer literal `0` (`FLB_FALSE`). -/
  | literalZero
  /-- Integer literal `1` (`FLB_TRUE`): runs `flb_task_users_release(task)`. -/
  | literalOne
  /-- Any other actual (variable, arithmetic expression, cast, or missing). -/
  | nonLiteral
  deriving DecidableEq, Repr

/-- Whether `arg` satisfies `requires resource_literal_argument(release_check, 0)`. -/
def satisfiesZeroPremise : ReleaseCheckArg → Bool
  | .literalZero => true
  | .literalOne => false
  | .nonLiteral => false

/-- How `restrict_to_declared_literals` + contract lookup resolves a call site. -/
inductive CallResolution where
  /-- Premise satisfied: declared contract (`resource_borrowed(task)` +
      `resource_user_dropped(task, users)`) applies. -/
  | appliedContract
  /-- Premise unmet: callee rewritten to `qcore_premise_unmet__flb_task_users_dec`. -/
  | rewrittenUnmetPremise
  /-- Callee (`flb_task_users_release`) has no declaration in the environment. -/
  | uncontractedCallee
  deriving DecidableEq, Repr

/-- Resolution of `flb_task_users_dec(task, arg)`. -/
def resolveUsersDecCall (arg : ReleaseCheckArg) : CallResolution :=
  if satisfiesZeroPremise arg then .appliedContract else .rewrittenUnmetPremise

/-- Resolution of `flb_task_users_release(task)` (deliberately undeclared). -/
def resolveUsersReleaseCall : CallResolution :=
  .uncontractedCallee

theorem usersDec_zero_satisfies_premise :
    resolveUsersDecCall .literalZero = .appliedContract :=
  rfl

theorem usersDec_one_refused_outside_premise :
    resolveUsersDecCall .literalOne = .rewrittenUnmetPremise :=
  rfl

theorem usersDec_nonliteral_refused_outside_premise :
    resolveUsersDecCall .nonLiteral = .rewrittenUnmetPremise :=
  rfl

theorem usersDec_nonZero_never_applies_contract (arg : ReleaseCheckArg)
    (h : arg ≠ .literalZero) :
    resolveUsersDecCall arg = .rewrittenUnmetPremise := by
  cases arg with
  | literalZero => exact absurd rfl h
  | literalOne => rfl
  | nonLiteral => rfl

/-! ## 3. Borrowed-formal may-destroy soundness and fail-closed refusal -/

/-- Resource-contract v1 custody modes for a pointer formal.
    Crucially, v1 has no `may_release` custody mode for a borrowed formal. -/
inductive CustodyMode where
  | borrowed
  | released
  deriving DecidableEq, Repr

/-- Runtime destruction behavior of a callee on its `task` formal. -/
inductive CalleeEffect where
  /-- Never destroys `task`; caller may safely continue using `task`. -/
  | borrowsOnly
  /-- May destroy `task` (e.g., when `task->users` reaches zero). -/
  | mayDestroy
  deriving DecidableEq, Repr

/-- Whether a v1 custody mode soundly models a callee's runtime effect on a
    borrowed formal. Neither `borrowed` (permits post-call use) nor `released`
    (claims unconditional destruction) soundly models a conditional release
    check (`mayDestroy`). -/
def custodySound : CustodyMode → CalleeEffect → Bool
  | .borrowed, .borrowsOnly => true
  | .borrowed, .mayDestroy => false
  | .released, .borrowsOnly => false
  | .released, .mayDestroy => false

/-- Runtime effect of `flb_task_users_dec(task, arg)` on `task`. -/
def usersDecEffect : ReleaseCheckArg → CalleeEffect
  | .literalZero => .borrowsOnly
  | .literalOne => .mayDestroy
  | .nonLiteral => .mayDestroy

/-- Runtime effect of `flb_task_users_release(task)` on `task`. -/
def usersReleaseEffect : CalleeEffect :=
  .mayDestroy

/-- Resource-projection status produced for a single call resolution. -/
def resourceProjectionStatus : CallResolution → AnalysisStatus
  | .appliedContract => .safe
  | .rewrittenUnmetPremise => .unknown
  | .uncontractedCallee => .unknown

/-- Counted-user operation corresponding to a resolved `flb_task_users_dec` or
    `flb_task_users_release` call site. -/
def toCountedUserOp : CallResolution → UOp
  | .appliedContract => .drop
  | .rewrittenUnmetPremise => .opaque
  | .uncontractedCallee => .opaque

/-- Combined caller status joining resource projection and counted-user clause
    verdict (`§L21.2`). -/
def callerStatus (res : CallResolution) (paths : List Path) (ret d : Int) : AnalysisStatus :=
  joinStatus (resourceProjectionStatus res) (clauseToStatus (clauseVerdict ret d paths))

/-- No v1 custody mode soundly models a `mayDestroy` release check. -/
theorem no_v1_custody_mode_sound_for_may_destroy (m : CustodyMode) :
    custodySound m .mayDestroy = false := by
  cases m <;> rfl

/-- `resource_borrowed(task)` is sound on the `release_check == 0` arm. -/
theorem borrowed_custody_sound_for_zero_arm :
    custodySound .borrowed (usersDecEffect .literalZero) = true :=
  rfl

/-- Every `flb_task_users_dec(task, arg)` call that may destroy `task` fails
    closed to `AnalysisStatus.unknown` (never `.safe`) in the resource
    projection. -/
theorem usersDec_may_destroy_fails_closed_resource (arg : ReleaseCheckArg)
    (h : usersDecEffect arg = .mayDestroy) :
    resourceProjectionStatus (resolveUsersDecCall arg) = .unknown ∧
      resourceProjectionStatus (resolveUsersDecCall arg) ≠ .safe := by
  cases arg with
  | literalZero => cases h
  | literalOne => decide
  | nonLiteral => decide

/-- `flb_task_users_release(task)` fails closed to `AnalysisStatus.unknown`
    (never `.safe`) in the resource projection. -/
theorem usersRelease_fails_closed_resource :
    resourceProjectionStatus resolveUsersReleaseCall = .unknown ∧
      resourceProjectionStatus resolveUsersReleaseCall ≠ .safe := by
  decide

/-- Every `flb_task_users_dec(task, arg)` call outside the literal `0` premise
    becomes `.opaque` in counted-users, leaving `delta = none` and preventing
    any covering clause from holding. -/
theorem usersDec_outside_premise_undecides_counted_users (arg : ReleaseCheckArg)
    (h : arg ≠ .literalZero) (pre post : List UOp) (ret d : Int) (rest : List Path) :
    let op := toCountedUserOp (resolveUsersDecCall arg)
    delta (pre ++ op :: post) = none ∧
      clauseVerdict ret d (⟨pre ++ op :: post, ret⟩ :: rest) ≠ .held := by
  have hres := usersDec_nonZero_never_applies_contract arg h
  simp only [hres, toCountedUserOp]
  exact ⟨an_opaque_call_leaves_the_count_unknown pre post,
    an_opaque_call_is_never_held ret d pre post rest⟩

/-- Calling uncontracted `flb_task_users_release(task)` becomes `.opaque` in
    counted-users, leaving `delta = none` and preventing any covering clause
    from holding. -/
theorem usersRelease_undecides_counted_users (pre post : List UOp) (ret d : Int)
    (rest : List Path) :
    let op := toCountedUserOp resolveUsersReleaseCall
    delta (pre ++ op :: post) = none ∧
      clauseVerdict ret d (⟨pre ++ op :: post, ret⟩ :: rest) ≠ .held := by
  simp only [resolveUsersReleaseCall, toCountedUserOp]
  exact ⟨an_opaque_call_leaves_the_count_unknown pre post,
    an_opaque_call_is_never_held ret d pre post rest⟩

/-- Combined caller status is never `.safe` for any `mayDestroy` call to
    `flb_task_users_dec` or `flb_task_users_release`, regardless of other paths
    or clauses. -/
theorem may_destroy_caller_never_safe (arg : ReleaseCheckArg)
    (h : usersDecEffect arg = .mayDestroy) (paths : List Path) (ret d : Int) :
    callerStatus (resolveUsersDecCall arg) paths ret d ≠ .safe ∧
      callerStatus resolveUsersReleaseCall paths ret d ≠ .safe := by
  have hdec := (usersDec_may_destroy_fails_closed_resource arg h).1
  constructor
  · simp only [callerStatus, hdec]
    exact joinStatus_unknown_never_safe_left _
  · simp only [callerStatus, resolveUsersReleaseCall, resourceProjectionStatus]
    exact joinStatus_unknown_never_safe_left _

/-! ## 4. Post-release-check use refusal in counted-users (`PathState::checked`) -/

/-- Step-by-step counted-user evaluation tracking `PathState::checked`
    (`crates/qcore-c-gateway/src/legacy_counted_users.rs`, `PathState::apply`).
    Once a release check (`dropChecked` or `check`) has run on a formal, any
    subsequent counted-user operation on that formal turns the count to `none`
    (undecided, fail-closed). -/
def deltaChecked : Bool → Int → List UOp → Option Int
  | _, acc, [] => some acc
  | checked, acc, .neutral :: ops => deltaChecked checked acc ops
  | _, _, .opaque :: _ => none
  | true, _, .add :: _ => none
  | true, _, .drop :: _ => none
  | true, _, .dropChecked :: _ => none
  | true, _, .check :: _ => none
  | false, acc, .add :: ops => deltaChecked false (acc + 1) ops
  | false, acc, .drop :: ops => deltaChecked false (acc - 1) ops
  | false, acc, .dropChecked :: ops => deltaChecked true (acc - 1) ops
  | false, acc, .check :: ops => deltaChecked true acc ops

/-- Any non-neutral counted-user operation on a formal after `checked = true`
    yields `none` (undecided). -/
theorem post_release_check_operation_is_undecided (acc : Int) (op : UOp) (rest : List UOp)
    (h : op ≠ .neutral) :
    deltaChecked true acc (op :: rest) = none := by
  cases op with
  | neutral => exact absurd rfl h
  | add => rfl
  | drop => rfl
  | dropChecked => rfl
  | check => rfl
  | «opaque» => rfl

/-- Applying `.check` followed immediately by any counted-user operation
    (`.add`, `.drop`, `.dropChecked`, `.check`) leaves `deltaChecked` undecided. -/
theorem use_after_release_check_is_undecided (acc : Int) (op : UOp) (rest : List UOp)
    (h : op ≠ .neutral) :
    deltaChecked false acc (.check :: op :: rest) = none := by
  simp only [deltaChecked]
  exact post_release_check_operation_is_undecided acc op rest h

/-- Applying `.dropChecked` followed immediately by any counted-user operation
    leaves `deltaChecked` undecided. -/
theorem use_after_drop_checked_is_undecided (acc : Int) (op : UOp) (rest : List UOp)
    (h : op ≠ .neutral) :
    deltaChecked false acc (.dropChecked :: op :: rest) = none := by
  simp only [deltaChecked]
  exact post_release_check_operation_is_undecided (acc - 1) op rest h

/-! ## 5. Concrete conformance witness -/

/-- End-to-end conformance witness for card `W45-FB-USERS-RELEASE-CHECK`:
    1. `flb_task_users_inc(task); flb_task_users_dec(task, 0);` -> Safe,
       `delta = some 0`, `pending = false`, `callerStatus = .safe`;
    2. `flb_task_users_inc(task); flb_task_users_dec(task, 1);` (`FLB_TRUE`) ->
       rewritten outside literal premise, `delta = none`, `callerStatus = .unknown`;
    3. `flb_task_users_inc(task); flb_task_users_dec(task, flag);` (non-literal) ->
       rewritten outside literal premise, `delta = none`, `callerStatus = .unknown`;
    4. `flb_task_users_inc(task); flb_task_users_release(task);` ->
       uncontracted, `delta = none`, `callerStatus = .unknown`;
    5. `flb_task_users_dec(task, 0);` without prior `inc` -> unchecked drop
       (`pending = true`, `delta = some (-1)`, refutes restored exit);
    6. hypothetical `check` followed by `add` -> `deltaChecked = none`. -/
theorem concrete_w45_fb_users_release_check_witness :
    let resZero := resolveUsersDecCall .literalZero
    let resOne := resolveUsersDecCall .literalOne
    let resVar := resolveUsersDecCall .nonLiteral
    let resRel := resolveUsersReleaseCall
    let pathZero : Path := ⟨[.add, toCountedUserOp resZero], 0⟩
    let pathOne : Path := ⟨[.add, toCountedUserOp resOne], 0⟩
    let pathVar : Path := ⟨[.add, toCountedUserOp resVar], 0⟩
    let pathRel : Path := ⟨[.add, toCountedUserOp resRel], 0⟩
    let pathUnchecked : Path := ⟨[toCountedUserOp resZero], 0⟩
    resZero = .appliedContract ∧
      delta pathZero.ops = some 0 ∧
      pending pathZero.ops = false ∧
      callerStatus resZero [pathZero] 0 0 = .safe ∧
      resOne = .rewrittenUnmetPremise ∧
      delta pathOne.ops = none ∧
      callerStatus resOne [pathOne] 0 0 = .unknown ∧
      resVar = .rewrittenUnmetPremise ∧
      delta pathVar.ops = none ∧
      callerStatus resVar [pathVar] 0 0 = .unknown ∧
      resRel = .uncontractedCallee ∧
      delta pathRel.ops = none ∧
      callerStatus resRel [pathRel] 0 0 = .unknown ∧
      pending pathUnchecked.ops = true ∧
      clauseVerdict 0 0 [pathUnchecked] = .refuted ∧
      deltaChecked false 0 [.check, .add] = none := by
  decide

end QCore.W45FbUsersReleaseCheck
