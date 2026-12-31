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
# Extern value branches (card `W48-QR-EXTERN-VALUE-BRANCHES`)

Formal model of `ExternEvent::Branch` in `crates/qcore-core/src/extern_call.rs`
for `source.extern-call.v1`: branching on a bound `bool` scalar value with
custody-join agreement across both arms and arm-scoped value bindings.

## Proved properties

1. **Branch type soundness** (`branch_requires_bool_condition`): an admitted
   branch's condition is bound in the pre-branch value environment and has type
   `ScalarTy.bool`.
2. **Fail-closed condition refusals** (`unbound_condition_refused`,
   `non_bool_condition_refused`): an unbound condition or any non-`bool` scalar
   condition is refused fail-closed.
3. **Custody join agreement** (`branch_arms_agree_on_custody`): an admitted
   branch's `then` and `else` arms both succeed and leave identical live
   custody sets, equal to the post-branch live custody set.
4. **Fail-closed custody mismatch refusal** (`custody_mismatch_refused`): if
   the `then` and `else` arms leave different live custody sets (for instance,
   one arm leaks an allocation or releases a pre-existing resource that the
   other arm keeps), the branch is refused fail-closed.
5. **No double-release / use-after-release inside an arm**
   (`release_requires_live`, `double_release_refused`, `use_requires_live`):
   releasing or using an identity not currently live on that arm is refused
   fail-closed.
6. **Arm-scope value isolation** (`arm_values_do_not_escape`): scalar values
   bound inside either arm do not appear in the post-branch value environment.
7. **Balanced branch admission** (`balanced_empty_else_admitted`,
   `balanced_release_both_arms_admitted`, `balanced_local_alloc_free_admitted`):
   custody-balanced branches over a `bool` condition are admitted with the
   expected post-branch custody set.
-/

namespace QCore.ExternValueBranches

/-- Identifier of a bound scalar value (`ValueId`). -/
abbrev ValueId := Nat

/-- Identifier of a tracked resource (`ResourceId`). -/
abbrev ResourceId := Nat

/-- Minimal scalar type classification relevant to branch conditions. -/
inductive ScalarTy where
  | bool
  | int
  | float
  deriving DecidableEq, Repr

/-- Value environment mapping bound `ValueId`s to their `ScalarTy`. -/
abbrev ValueEnv := ValueId → Option ScalarTy

/-- Live resource custody set, represented as an acquisition-ordered list
    of distinct `ResourceId`s (matching `CheckState.live` in Rust). -/
abbrev Custody := List ResourceId

/-- Operations executable inside a branch arm. -/
inductive ArmOp where
  | acquire (r : ResourceId)
  | release (r : ResourceId)
  | borrow (r : ResourceId)
  | bindValue (v : ValueId) (ty : ScalarTy)
  deriving DecidableEq, Repr

/-- Refusal reasons for branch checking (matching `ExternDiagnostic` in Rust). -/
inductive BranchRefusal where
  | conditionNotBound (v : ValueId)
  | conditionNotBool (v : ValueId) (actual : ScalarTy)
  | resourceNotLive (r : ResourceId)
  | duplicateAcquisition (r : ResourceId)
  | custodyMismatch (thenLive elseLive : Custody)
  deriving DecidableEq, Repr

/-- Outcome of checking a single arm or a branch. -/
inductive CheckResult (α : Type) where
  | ok (val : α)
  | err (reason : BranchRefusal)
  deriving DecidableEq, Repr

/-- Remove one resource identity from the live custody list. -/
def removeLive (live : Custody) (r : ResourceId) : Custody :=
  live.filter (fun x => decide (x ≠ r))

/-- Execute one arm operation against the current custody list and value env. -/
def stepArm (live : Custody) (env : ValueEnv) : ArmOp → CheckResult (Custody × ValueEnv)
  | .acquire r =>
      if r ∈ live then
        .err (.duplicateAcquisition r)
      else
        .ok (live ++ [r], env)
  | .release r =>
      if r ∈ live then
        .ok (removeLive live r, env)
      else
        .err (.resourceNotLive r)
  | .borrow r =>
      if r ∈ live then
        .ok (live, env)
      else
        .err (.resourceNotLive r)
  | .bindValue v ty =>
      .ok (live, fun id => if id = v then some ty else env id)

/-- Check a sequence of arm operations starting from `(live, env)`. -/
def checkArm : Custody → ValueEnv → List ArmOp → CheckResult (Custody × ValueEnv)
  | live, env, [] => .ok (live, env)
  | live, env, op :: rest =>
      match stepArm live env op with
      | .err e => .err e
      | .ok (live', env') => checkArm live' env' rest

/-- Check a conditional branch `if (cond) { thenOps } else { elseOps }`.
    Requires `cond` bound with type `ScalarTy.bool`, checks both arms from the
    same pre-branch `(live, env)`, requires identical ending custody lists, and
    restores the pre-branch value environment so arm-local values do not escape. -/
def checkBranch
    (live : Custody)
    (env : ValueEnv)
    (cond : ValueId)
    (thenOps elseOps : List ArmOp) : CheckResult (Custody × ValueEnv) :=
  match env cond with
  | none => .err (.conditionNotBound cond)
  | some .int => .err (.conditionNotBool cond .int)
  | some .float => .err (.conditionNotBool cond .float)
  | some .bool =>
      match checkArm live env thenOps with
      | .err e => .err e
      | .ok (thenLive, _) =>
          match checkArm live env elseOps with
          | .err e => .err e
          | .ok (elseLive, _) =>
              if thenLive = elseLive then
                .ok (thenLive, env)
              else
                .err (.custodyMismatch thenLive elseLive)

-- ============================================================================
-- 1. Branch type soundness & fail-closed condition refusals
-- ============================================================================

/-- An unbound condition is always refused fail-closed. -/
theorem unbound_condition_refused
    (live : Custody) (env : ValueEnv) (cond : ValueId)
    (thenOps elseOps : List ArmOp)
    (h : env cond = none) :
    checkBranch live env cond thenOps elseOps = .err (.conditionNotBound cond) := by
  unfold checkBranch
  rw [h]

/-- Any non-`bool` scalar condition is always refused fail-closed. -/
theorem non_bool_condition_refused
    (live : Custody) (env : ValueEnv) (cond : ValueId) (ty : ScalarTy)
    (thenOps elseOps : List ArmOp)
    (hty : env cond = some ty) (hne : ty ≠ .bool) :
    checkBranch live env cond thenOps elseOps = .err (.conditionNotBool cond ty) := by
  unfold checkBranch
  rw [hty]
  cases ty with
  | bool => exact absurd rfl hne
  | int => rfl
  | float => rfl

/-- Branch type soundness: if `checkBranch` admits a branch, its condition
    must be bound with type `ScalarTy.bool`. -/
theorem branch_requires_bool_condition
    (live postLive : Custody) (env postEnv : ValueEnv) (cond : ValueId)
    (thenOps elseOps : List ArmOp)
    (h : checkBranch live env cond thenOps elseOps = .ok (postLive, postEnv)) :
    env cond = some .bool := by
  unfold checkBranch at h
  cases hcond : env cond with
  | none =>
      rw [hcond] at h
      cases h
  | some ty =>
      rw [hcond] at h
      cases ty with
      | bool => rfl
      | int => cases h
      | float => cases h

-- ============================================================================
-- 2. Custody join agreement & fail-closed custody mismatch refusal
-- ============================================================================

/-- Custody join agreement: if `checkBranch` succeeds, both arms succeed and
    leave identical live custody sets, equal to the post-branch custody set. -/
theorem branch_arms_agree_on_custody
    (live postLive : Custody) (env postEnv : ValueEnv) (cond : ValueId)
    (thenOps elseOps : List ArmOp)
    (h : checkBranch live env cond thenOps elseOps = .ok (postLive, postEnv)) :
    ∃ thenEnv elseEnv,
      checkArm live env thenOps = .ok (postLive, thenEnv) ∧
      checkArm live env elseOps = .ok (postLive, elseEnv) := by
  unfold checkBranch at h
  cases hcond : env cond with
  | none => rw [hcond] at h; cases h
  | some ty =>
      rw [hcond] at h
      cases ty with
      | int => cases h
      | float => cases h
      | bool =>
          cases hthen : checkArm live env thenOps with
          | err e => rw [hthen] at h; cases h
          | ok p1 =>
              rcases p1 with ⟨thenLive, thenEnv⟩
              rw [hthen] at h
              cases helse : checkArm live env elseOps with
              | err e => rw [helse] at h; cases h
              | ok p2 =>
                  rcases p2 with ⟨elseLive, elseEnv⟩
                  rw [helse] at h
                  dsimp at h
                  split at h
                  · rename_i heq
                    injection h with hpair
                    injection hpair with hlive _
                    subst hlive
                    exact ⟨thenEnv, elseEnv, rfl, by rw [← heq]⟩
                  · cases h

/-- Fail-closed custody mismatch refusal: if both arms succeed with different
    ending live custody sets, `checkBranch` refuses with `custodyMismatch`. -/
theorem custody_mismatch_refused
    (live thenLive elseLive : Custody) (env thenEnv elseEnv : ValueEnv)
    (cond : ValueId) (thenOps elseOps : List ArmOp)
    (hbool : env cond = some .bool)
    (hthen : checkArm live env thenOps = .ok (thenLive, thenEnv))
    (helse : checkArm live env elseOps = .ok (elseLive, elseEnv))
    (hne : thenLive ≠ elseLive) :
    checkBranch live env cond thenOps elseOps = .err (.custodyMismatch thenLive elseLive) := by
  unfold checkBranch
  rw [hbool, hthen, helse]
  dsimp
  simp [hne]

-- ============================================================================
-- 3. Intra-arm liveness: no double-release or use-after-release
-- ============================================================================

/-- Releasing an identity not currently live is refused fail-closed. -/
theorem release_requires_live
    (live : Custody) (env : ValueEnv) (r : ResourceId)
    (hnot : r ∉ live) :
    stepArm live env (.release r) = .err (.resourceNotLive r) := by
  unfold stepArm
  simp [hnot]

/-- Borrowing an identity not currently live is refused fail-closed. -/
theorem borrow_requires_live
    (live : Custody) (env : ValueEnv) (r : ResourceId)
    (hnot : r ∉ live) :
    stepArm live env (.borrow r) = .err (.resourceNotLive r) := by
  unfold stepArm
  simp [hnot]

/-- Removing `r` from `live` ensures `r` is no longer in `removeLive live r`. -/
theorem not_mem_removeLive (live : Custody) (r : ResourceId) :
    r ∉ removeLive live r := by
  unfold removeLive
  intro hmem
  have hf := List.mem_filter.mp hmem
  have hne : r ≠ r := of_decide_eq_true hf.2
  exact hne rfl

/-- Double-releasing the same resource inside an arm is always refused. -/
theorem double_release_refused
    (live : Custody) (env : ValueEnv) (r : ResourceId) (rest : List ArmOp) :
    checkArm live env (.release r :: .release r :: rest) = .err (.resourceNotLive r) := by
  by_cases h : r ∈ live
  · simp [checkArm, stepArm, h, not_mem_removeLive]
  · simp [checkArm, stepArm, h]

-- ============================================================================
-- 4. Arm-scope value isolation
-- ============================================================================

/-- Scalar values bound inside either arm do not escape: the post-branch value
    environment is identical to the pre-branch value environment. -/
theorem arm_values_do_not_escape
    (live postLive : Custody) (env postEnv : ValueEnv) (cond : ValueId)
    (thenOps elseOps : List ArmOp)
    (h : checkBranch live env cond thenOps elseOps = .ok (postLive, postEnv)) :
    postEnv = env := by
  unfold checkBranch at h
  cases hcond : env cond with
  | none => rw [hcond] at h; cases h
  | some ty =>
      rw [hcond] at h
      cases ty with
      | int => cases h
      | float => cases h
      | bool =>
          cases hthen : checkArm live env thenOps with
          | err e => rw [hthen] at h; cases h
          | ok p1 =>
              rcases p1 with ⟨thenLive, _⟩
              rw [hthen] at h
              cases helse : checkArm live env elseOps with
              | err e => rw [helse] at h; cases h
              | ok p2 =>
                  rcases p2 with ⟨elseLive, _⟩
                  rw [helse] at h
                  dsimp at h
                  split at h
                  · injection h with hpair
                    injection hpair with _ henv
                    exact henv.symm
                  · cases h

-- ============================================================================
-- 5. Positive admission witnesses (balanced branches)
-- ============================================================================

/-- Borrowing on `then` with an empty `else` keeps the live set unchanged. -/
theorem balanced_empty_else_admitted
    (env : ValueEnv) (cond : ValueId) (r : ResourceId)
    (hbool : env cond = some .bool) :
    checkBranch [r] env cond [.borrow r] [] = .ok ([r], env) := by
  simp [checkBranch, checkArm, stepArm, hbool]

/-- Releasing a pre-existing resource on both arms discharges it cleanly. -/
theorem balanced_release_both_arms_admitted
    (env : ValueEnv) (cond : ValueId) (r : ResourceId)
    (hbool : env cond = some .bool) :
    checkBranch [r] env cond [.release r] [.release r] = .ok ([], env) := by
  simp [checkBranch, checkArm, stepArm, removeLive, hbool]

/-- Allocating and freeing an arm-local resource on each arm leaves empty
    custody on both arms and is admitted. -/
theorem balanced_local_alloc_free_admitted
    (env : ValueEnv) (cond : ValueId) (r1 r2 : ResourceId)
    (hbool : env cond = some .bool) :
    checkBranch [] env cond [.acquire r1, .release r1] [.acquire r2, .release r2] = .ok ([], env) := by
  simp [checkBranch, checkArm, stepArm, removeLive, hbool]

end QCore.ExternValueBranches
