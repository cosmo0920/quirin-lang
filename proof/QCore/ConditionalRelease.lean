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
# Return-Correlated Conditional Destructor (Card U15, §C04.25.2)

Formalizes the return-correlated conditional destructor contract
(`resource_released_on_return(p, op, val, nullable|nonnull)` /
`ConditionalRelease`), directly unblocking destructors such as
`flb_tls_session_destroy` (`src/tls/flb_tls.c:1553-1570`, which frees `session`
iff returning `0` and skips `flb_free(session)` when returning `-1`) and similar
error-returning destructors across Fluent Bit.

Matching `crates/qcore-contract/src/conditional_release.rs` (`CmpOp`,
`Nullability`, `ReturnKnowledge`, `ParamState`, `ReleaseOutcome`,
`CallerAction`, `Verdict`, `eval_cmp`, `classify_return`, `decide_release`,
`evaluate_branch_verdict`, `evaluate_call_site`, `join_verdict`,
`join_branches`); the decision vectors Rust reads are single-sourced in
`crates/qcore-c-gateway/tests/vectors/conditional_release.vectors.json`,
generated as `QCore.Vectors.ConditionalReleaseVectors`.

## Fail-closed semantics

* **Return matches release predicate (`ReturnKnowledge.matchesRelease`, e.g., `ret == 0` for `eq 0`):**
  - `p` live owned (`ParamState.liveOwned`) → `ReleaseOutcome.released`:
    `Verdict.safe` if the caller does not free `p`, `Verdict.unsafeVerdict`
    (double-free) if the caller frees `p` again.
  - `p` null (`ParamState.nullPtr`) under `nullable` → `ReleaseOutcome.noOp`
    (`Verdict.safe`).
  - `p` null (`ParamState.nullPtr`) under `nonnull` →
    `ReleaseOutcome.unsafeViolation` (`Verdict.unsafeVerdict`).
  - `p` released (`ParamState.released`) → `ReleaseOutcome.unsafeViolation`
    (`Verdict.unsafeVerdict`, double-free).
  - `p` unknown (`ParamState.unknown`) → `ReleaseOutcome.refuseUnknown`
    (`Verdict.unknown`, fail-closed).
* **Return negates release predicate (`ReturnKnowledge.negatesRelease`, e.g., `ret != 0` / `-1` for `eq 0`):**
  - `p` live owned (`ParamState.liveOwned`) → `ReleaseOutcome.stillOwned`:
    `Verdict.safe` if the caller frees `p` (retry/fallback cleanup),
    `Verdict.unsafeVerdict` (memory leak) if the caller does not free `p`.
  - `p` null under `nullable` → `ReleaseOutcome.noOp`; under `nonnull` →
    `ReleaseOutcome.unsafeViolation`.
  - `p` released → `ReleaseOutcome.unsafeViolation` (`Verdict.unsafeVerdict`).
  - `p` unknown → `ReleaseOutcome.refuseUnknown` (`Verdict.unknown`).
* **Return untested (`ReturnKnowledge.untested`):**
  - `p` live owned → `ReleaseOutcome.refuseUnknown` (`Verdict.unknown`,
    fail-closed regardless of caller action).
  - Precondition violations (`released`, or `nullPtr` under `nonnull`) remain
    `ReleaseOutcome.unsafeViolation` (`Verdict.unsafeVerdict`); `nullPtr` under
    `nullable` remains `ReleaseOutcome.noOp`; `unknown` remains
    `ReleaseOutcome.refuseUnknown`.
-/

namespace QCore.ConditionalRelease

/-- Integer comparison operator declared by
`resource_released_on_return(p, eq|ne|ge|gt|le|lt, val, nullable|nonnull)`. -/
inductive CmpOp where
  | eq
  | ne
  | ge
  | gt
  | le
  | lt
  deriving DecidableEq, Repr

/-- Evaluate a comparison operator `actual op threshold`, matching
`conditional_release::eval_cmp`. -/
def evalCmp (op : CmpOp) (actual threshold : Int) : Bool :=
  match op with
  | .eq => actual == threshold
  | .ne => actual != threshold
  | .ge => decide (actual ≥ threshold)
  | .gt => decide (actual > threshold)
  | .le => decide (actual ≤ threshold)
  | .lt => decide (actual < threshold)

/-- Exact boolean negation of a comparison operator. -/
def negateCmp : CmpOp → CmpOp
  | .eq => .ne
  | .ne => .eq
  | .ge => .lt
  | .lt => .ge
  | .gt => .le
  | .le => .gt

/-- Nullability mode declared by `resource_released_on_return(p, op, val, nullable|nonnull)`. -/
inductive Nullability where
  | nullable
  | nonnull
  deriving DecidableEq, Repr

/-- Path-condition knowledge of the destructor's integer return value relative
to its release predicate `(op, val)` on a caller branch. -/
inductive ReturnKnowledge where
  /-- Caller branch proves the return value satisfies `op val` (destructor freed `p`). -/
  | matchesRelease
  /-- Caller branch proves the return value negates `op val` (destructor kept `p` live). -/
  | negatesRelease
  /-- Caller did not test the return value against the release predicate. -/
  | untested
  deriving DecidableEq, Repr

/-- Classify a concrete integer return value against `(op, threshold)`. -/
def classifyReturn (op : CmpOp) (threshold concreteRet : Int) : ReturnKnowledge :=
  if evalCmp op concreteRet threshold then .matchesRelease else .negatesRelease

/-- Entry custody/liveness state of parameter `p` at the destructor call site. -/
inductive ParamState where
  /-- `p` is a live caller-owned allocation. -/
  | liveOwned
  /-- `p` is provably `NULL`. -/
  | nullPtr
  /-- `p` has already been released (calling destructor again is double-free). -/
  | released
  /-- `p`'s ownership or liveness state cannot be proved (fail-closed). -/
  | unknown
  deriving DecidableEq, Repr

/-- Post-call custody disposition of parameter `p` on a branch. -/
inductive ReleaseOutcome where
  /-- Destructor released `p`; caller must not free `p` again. -/
  | released
  /-- Destructor did not release `p`; caller retains ownership and must free `p`. -/
  | stillOwned
  /-- `p` was `NULL` under `nullable`; no allocation was freed or retained. -/
  | noOp
  /-- Precondition or memory violation (double-free on `released`, or `NULL`
  passed to a `nonnull` destructor). -/
  | unsafeViolation
  /-- Fail-closed refusal because `p` is unknown or return value is untested. -/
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Post-call action taken by the caller on parameter `p` along a branch. -/
inductive CallerAction where
  /-- Caller does not free `p` on this branch. -/
  | doesNotFree
  /-- Caller frees `p` (fallback free or retry destructor) on this branch. -/
  | freesParam
  deriving DecidableEq, Repr

/-- Three-value safety verdict ordered `safe < unknown < unsafeVerdict` (§L21.2). -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Fail-closed conditional-release disposition matching
`conditional_release::decide_release`. -/
def decideRelease (nullability : Nullability) (returnKnowledge : ReturnKnowledge)
    (paramState : ParamState) : ReleaseOutcome :=
  match paramState with
  | .released => .unsafeViolation
  | .unknown => .refuseUnknown
  | .nullPtr =>
      match nullability with
      | .nullable => .noOp
      | .nonnull => .unsafeViolation
  | .liveOwned =>
      match returnKnowledge with
      | .matchesRelease => .released
      | .negatesRelease => .stillOwned
      | .untested => .refuseUnknown

/-- Evaluate the verdict of a caller branch action against a release outcome,
matching `conditional_release::evaluate_branch_verdict`. -/
def evaluateBranchVerdict (outcome : ReleaseOutcome) (action : CallerAction) : Verdict :=
  match outcome, action with
  | .released, .doesNotFree => .safe
  | .released, .freesParam => .unsafeVerdict
  | .stillOwned, .doesNotFree => .unsafeVerdict
  | .stillOwned, .freesParam => .safe
  | .noOp, _ => .safe
  | .unsafeViolation, _ => .unsafeVerdict
  | .refuseUnknown, _ => .unknown

/-- Combined call-site branch evaluation matching
`conditional_release::evaluate_call_site`. -/
def evaluateCallSite (nullability : Nullability) (returnKnowledge : ReturnKnowledge)
    (paramState : ParamState) (action : CallerAction) : Verdict :=
  evaluateBranchVerdict (decideRelease nullability returnKnowledge paramState) action

/-- Join on verdicts under `safe < unknown < unsafeVerdict` (§L21.2), matching
`conditional_release::join_verdict`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Evaluate a caller that splits on the release predicate (`matchesRelease` vs
`negatesRelease`), matching `conditional_release::join_branches`. -/
def joinBranches (releaseAction keepAction : CallerAction)
    (nullability : Nullability) (paramState : ParamState) : Verdict :=
  joinVerdict
    (evaluateCallSite nullability .matchesRelease paramState releaseAction)
    (evaluateCallSite nullability .negatesRelease paramState keepAction)

/-- Verdict severity ordering (`safe ≤ unknown ≤ unsafeVerdict`). -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .unknown => 1
  | .unsafeVerdict => 2

/-- Reflexive-transitive severity order on verdicts. -/
def verdictLe (a b : Verdict) : Prop :=
  verdictRank a ≤ verdictRank b

/-! ## Comparison operator and return-predicate theorems -/

/-- `negateCmp` is an involution on `CmpOp`. -/
theorem negate_cmp_involutive (op : CmpOp) :
    negateCmp (negateCmp op) = op := by
  cases op <;> rfl

/-- `evalCmp (negateCmp op)` is the exact boolean negation of `evalCmp op`. -/
theorem eval_cmp_negate (op : CmpOp) (actual threshold : Int) :
    evalCmp (negateCmp op) actual threshold = !evalCmp op actual threshold := by
  cases op with
  | eq => simp [negateCmp, evalCmp, bne]
  | ne => simp [negateCmp, evalCmp, bne]
  | ge =>
      by_cases h : actual ≥ threshold
      · have hnot : ¬ (actual < threshold) := by omega
        simp [negateCmp, evalCmp, h, hnot]
      · have hlt : actual < threshold := by omega
        simp [negateCmp, evalCmp, h, hlt]
  | lt =>
      by_cases h : actual < threshold
      · have hnot : ¬ (actual ≥ threshold) := by omega
        simp [negateCmp, evalCmp, h, hnot]
      · have hge : actual ≥ threshold := by omega
        simp [negateCmp, evalCmp, h, hge]
  | gt =>
      by_cases h : actual > threshold
      · have hnot : ¬ (actual ≤ threshold) := by omega
        simp [negateCmp, evalCmp, h, hnot]
      · have hle : actual ≤ threshold := by omega
        simp [negateCmp, evalCmp, h, hle]
  | le =>
      by_cases h : actual ≤ threshold
      · have hnot : ¬ (actual > threshold) := by omega
        simp [negateCmp, evalCmp, h, hnot]
      · have hgt : actual > threshold := by omega
        simp [negateCmp, evalCmp, h, hgt]

/-- Specialized `flb_tls_session_destroy` release predicate: `eq 0` holds iff
the return code is `0`. -/
theorem eval_cmp_eq_zero_iff (ret : Int) :
    evalCmp .eq ret 0 = true ↔ ret = 0 := by
  simp [evalCmp]

/-- Specialized `flb_tls_session_destroy` error return: `-1` negates `eq 0`. -/
theorem eval_cmp_eq_zero_neg_one_false :
    evalCmp .eq (-1) 0 = false ∧ classifyReturn .eq 0 (-1) = .negatesRelease := by
  decide

/-! ## Concrete semantic model and branch soundness -/

/-- Concrete runtime state of the allocation passed as `p` after the destructor call. -/
inductive ConcretePostState where
  /-- The destructor freed `p`; caller must not free `p` again. -/
  | freed
  /-- The destructor did not free `p`; caller still owns the live allocation. -/
  | callerStillOwns
  /-- No live allocation was held (`p` was `NULL` under `nullable`). -/
  | noneHeld
  deriving DecidableEq, Repr

/-- Whether a runtime boolean `predHolds` (whether `evalCmp op ret val = true`)
is consistent with the static branch knowledge `returnKnowledge`. -/
def ReturnConsistent : ReturnKnowledge → Bool → Prop
  | .matchesRelease, b => b = true
  | .negatesRelease, b => b = false
  | .untested, _ => True

/-- `classifyReturn` is always consistent with `evalCmp`. -/
theorem classify_return_consistent (op : CmpOp) (threshold ret : Int) :
    ReturnConsistent (classifyReturn op threshold ret) (evalCmp op ret threshold) := by
  unfold classifyReturn
  cases h : evalCmp op ret threshold <;> simp [ReturnConsistent]

/-- Concrete post-call state of `p` when the destructor's entry precondition holds.
Returns `none` if entry is a memory violation (`released`, or `nullPtr` under
`nonnull`) or `unknown`. -/
def concretePostState (nullability : Nullability) (paramState : ParamState)
    (predHolds : Bool) : Option ConcretePostState :=
  match paramState with
  | .liveOwned => some (if predHolds then .freed else .callerStillOwns)
  | .nullPtr =>
      match nullability with
      | .nullable => some .noneHeld
      | .nonnull => none
  | .released => none
  | .unknown => none

/-- Concrete memory-safety predicate for a post-call caller action on `p`:
- `freed`: safe iff caller does not free `p` (no double-free).
- `callerStillOwns`: safe iff caller frees `p` (no memory leak).
- `noneHeld`: always safe (no allocation to leak or double-free). -/
def ConcreteSafety (st : ConcretePostState) (action : CallerAction) : Prop :=
  match st, action with
  | .freed, .doesNotFree => True
  | .freed, .freesParam => False
  | .callerStillOwns, .freesParam => True
  | .callerStillOwns, .doesNotFree => False
  | .noneHeld, _ => True

/-- Unified branch soundness: whenever `evaluateCallSite` returns `Verdict.safe`,
every runtime `predHolds` consistent with `returnKnowledge` produces a
well-defined `ConcretePostState` for which `action` satisfies `ConcreteSafety`
(no double-free, no null-precondition violation, and no memory leak). -/
theorem branch_soundness (nullability : Nullability) (returnKnowledge : ReturnKnowledge)
    (paramState : ParamState) (action : CallerAction) (predHolds : Bool)
    (hsafe : evaluateCallSite nullability returnKnowledge paramState action = .safe)
    (hcons : ReturnConsistent returnKnowledge predHolds) :
    ∃ st, concretePostState nullability paramState predHolds = some st ∧
      ConcreteSafety st action := by
  cases paramState with
  | liveOwned =>
      cases returnKnowledge with
      | matchesRelease =>
          cases action with
          | doesNotFree =>
              cases hcons
              exact ⟨.freed, rfl, trivial⟩
          | freesParam =>
              simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hsafe
      | negatesRelease =>
          cases action with
          | doesNotFree =>
              simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hsafe
          | freesParam =>
              cases hcons
              exact ⟨.callerStillOwns, rfl, trivial⟩
      | untested =>
          simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hsafe
  | nullPtr =>
      cases nullability with
      | nullable =>
          exact ⟨.noneHeld, rfl, trivial⟩
      | nonnull =>
          simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hsafe
  | released =>
      simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hsafe
  | unknown =>
      simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hsafe

/-- Release-branch soundness specialized to `predHolds = true`. -/
theorem branch_soundness_release (nullability : Nullability) (paramState : ParamState)
    (action : CallerAction)
    (hsafe : evaluateCallSite nullability .matchesRelease paramState action = .safe) :
    ∃ st, concretePostState nullability paramState true = some st ∧
      ConcreteSafety st action :=
  branch_soundness nullability .matchesRelease paramState action true hsafe rfl

/-- Keep-branch soundness specialized to `predHolds = false`. -/
theorem branch_soundness_keep (nullability : Nullability) (paramState : ParamState)
    (action : CallerAction)
    (hsafe : evaluateCallSite nullability .negatesRelease paramState action = .safe) :
    ∃ st, concretePostState nullability paramState false = some st ∧
      ConcreteSafety st action :=
  branch_soundness nullability .negatesRelease paramState action false hsafe rfl

/-- End-to-end concrete-return branch soundness for any `(op, threshold, ret)`. -/
theorem branch_soundness_concrete_return (op : CmpOp) (threshold ret : Int)
    (nullability : Nullability) (paramState : ParamState) (action : CallerAction)
    (hsafe : evaluateCallSite nullability (classifyReturn op threshold ret) paramState action = .safe) :
    ∃ st, concretePostState nullability paramState (evalCmp op ret threshold) = some st ∧
      ConcreteSafety st action :=
  branch_soundness nullability (classifyReturn op threshold ret) paramState action
    (evalCmp op ret threshold) hsafe (classify_return_consistent op threshold ret)

/-! ## Release-branch discharge and double-free detection theorems -/

/-- When the return value matches the release predicate on a live owned `p`,
`p` is discharged (`ReleaseOutcome.released`) and leaving `p` unfreed is `Safe`. -/
theorem release_branch_discharges_live_owned (nullability : Nullability) :
    decideRelease nullability .matchesRelease .liveOwned = .released ∧
      evaluateCallSite nullability .matchesRelease .liveOwned .doesNotFree = .safe := by
  cases nullability <;> exact ⟨rfl, rfl⟩

/-- When the return value matches the release predicate on a live owned `p`,
freeing `p` again in the caller is a double-free (`Verdict.unsafeVerdict`, never `Safe`). -/
theorem release_branch_caller_free_is_double_free (nullability : Nullability) :
    evaluateCallSite nullability .matchesRelease .liveOwned .freesParam = .unsafeVerdict ∧
      evaluateCallSite nullability .matchesRelease .liveOwned .freesParam ≠ .safe := by
  cases nullability <;> exact ⟨rfl, by decide⟩

/-- For any `ReleaseOutcome.released`, `doesNotFree` is the unique safe action. -/
theorem released_outcome_safe_iff (action : CallerAction) :
    evaluateBranchVerdict .released action = .safe ↔ action = .doesNotFree := by
  cases action <;> simp [evaluateBranchVerdict]

/-! ## Keep-branch leak detection and retry-free safety theorems -/

/-- When the return value negates the release predicate on a live owned `p`,
`p` remains caller-owned (`ReleaseOutcome.stillOwned`) and freeing `p` on the
error path is `Safe`. -/
theorem keep_branch_retains_ownership_and_retry_free_safe (nullability : Nullability) :
    decideRelease nullability .negatesRelease .liveOwned = .stillOwned ∧
      evaluateCallSite nullability .negatesRelease .liveOwned .freesParam = .safe := by
  cases nullability <;> exact ⟨rfl, rfl⟩

/-- When the return value negates the release predicate on a live owned `p`,
failing to free `p` is a memory leak (`Verdict.unsafeVerdict`, never `Safe`). -/
theorem keep_branch_missing_free_is_leak (nullability : Nullability) :
    evaluateCallSite nullability .negatesRelease .liveOwned .doesNotFree = .unsafeVerdict ∧
      evaluateCallSite nullability .negatesRelease .liveOwned .doesNotFree ≠ .safe := by
  cases nullability <;> exact ⟨rfl, by decide⟩

/-- For any `ReleaseOutcome.stillOwned`, `freesParam` is the unique safe action. -/
theorem still_owned_outcome_safe_iff (action : CallerAction) :
    evaluateBranchVerdict .stillOwned action = .safe ↔ action = .freesParam := by
  cases action <;> simp [evaluateBranchVerdict]

/-- Canonical split-branch destructor pattern (e.g., `if (flb_tls_session_destroy(s) != 0) { flb_free(s); }`):
not freeing `p` on the release branch and freeing `p` on the keep branch is `Safe`
for a live owned `p`. -/
theorem split_branch_canonical_pattern_safe (nullability : Nullability) :
    joinBranches .doesNotFree .freesParam nullability .liveOwned = .safe := by
  cases nullability <;> rfl

/-- The canonical split-branch action pair `(doesNotFree, freesParam)` is the
unique safe pair for a live owned parameter `p`. -/
theorem split_branch_live_owned_safe_iff (releaseAction keepAction : CallerAction)
    (nullability : Nullability) :
    joinBranches releaseAction keepAction nullability .liveOwned = .safe ↔
      releaseAction = .doesNotFree ∧ keepAction = .freesParam := by
  cases nullability <;> cases releaseAction <;> cases keepAction <;>
    simp [joinBranches, evaluateCallSite, decideRelease, evaluateBranchVerdict, joinVerdict]

/-! ## Nullability and precondition violation theorems -/

/-- Passing `NULL` under `nullable` is a `NoOp` and `Safe` regardless of
return knowledge and caller action. -/
theorem nullable_null_param_is_noop_safe (returnKnowledge : ReturnKnowledge)
    (action : CallerAction) :
    decideRelease .nullable returnKnowledge .nullPtr = .noOp ∧
      evaluateCallSite .nullable returnKnowledge .nullPtr action = .safe := by
  cases returnKnowledge <;> cases action <;> exact ⟨rfl, rfl⟩

/-- Passing `NULL` under `nonnull` is always `UnsafeViolation` (`Unsafe`)
regardless of return knowledge and caller action. -/
theorem nonnull_null_param_is_unsafe (returnKnowledge : ReturnKnowledge)
    (action : CallerAction) :
    decideRelease .nonnull returnKnowledge .nullPtr = .unsafeViolation ∧
      evaluateCallSite .nonnull returnKnowledge .nullPtr action = .unsafeVerdict := by
  cases returnKnowledge <;> cases action <;> exact ⟨rfl, rfl⟩

/-- Passing an already-released pointer `p` is always `UnsafeViolation`
(double-free, `Unsafe`) regardless of nullability, return knowledge, and
caller action. -/
theorem released_param_always_unsafe (nullability : Nullability)
    (returnKnowledge : ReturnKnowledge) (action : CallerAction) :
    decideRelease nullability returnKnowledge .released = .unsafeViolation ∧
      evaluateCallSite nullability returnKnowledge .released action = .unsafeVerdict := by
  cases nullability <;> cases returnKnowledge <;> cases action <;> exact ⟨rfl, rfl⟩

/-! ## Fail-closed refusal theorems -/

/-- Fail-closed on untested return: when `p` is live owned and the return value
is untested, the destructor refuses (`RefuseUnknown`) and evaluates to
`Verdict.unknown` (never `Safe`), regardless of nullability or caller action. -/
theorem untested_return_live_owned_fails_closed (nullability : Nullability)
    (action : CallerAction) :
    decideRelease nullability .untested .liveOwned = .refuseUnknown ∧
      evaluateCallSite nullability .untested .liveOwned action = .unknown ∧
      evaluateCallSite nullability .untested .liveOwned action ≠ .safe := by
  cases nullability <;> cases action <;> exact ⟨rfl, rfl, by decide⟩

/-- Fail-closed on unknown parameter state: when `p` is `ParamState.unknown`,
the destructor always refuses (`RefuseUnknown`) and evaluates to
`Verdict.unknown` (never `Safe`), regardless of nullability, return knowledge,
or caller action. -/
theorem unknown_param_always_fails_closed (nullability : Nullability)
    (returnKnowledge : ReturnKnowledge) (action : CallerAction) :
    decideRelease nullability returnKnowledge .unknown = .refuseUnknown ∧
      evaluateCallSite nullability returnKnowledge .unknown action = .unknown ∧
      evaluateCallSite nullability returnKnowledge .unknown action ≠ .safe := by
  cases nullability <;> cases returnKnowledge <;> cases action <;> exact ⟨rfl, rfl, by decide⟩

/-- Any `RefuseUnknown` outcome never produces `Verdict.safe`. -/
theorem refuse_unknown_never_safe (action : CallerAction) :
    evaluateBranchVerdict .refuseUnknown action = .unknown ∧
      evaluateBranchVerdict .refuseUnknown action ≠ .safe := by
  cases action <;> exact ⟨rfl, by decide⟩

/-! ## Verdict lattice and monotonicity theorems -/

/-- `joinVerdict` is commutative. -/
theorem join_verdict_comm (a b : Verdict) :
    joinVerdict a b = joinVerdict b a := by
  cases a <;> cases b <;> rfl

/-- `joinVerdict` is associative. -/
theorem join_verdict_assoc (a b c : Verdict) :
    joinVerdict (joinVerdict a b) c = joinVerdict a (joinVerdict b c) := by
  cases a <;> cases b <;> cases c <;> rfl

/-- `joinVerdict` is idempotent. -/
theorem join_verdict_idem (a : Verdict) :
    joinVerdict a a = a := by
  cases a <;> rfl

/-- `Verdict.unsafeVerdict` is absorbing for `joinVerdict`. -/
theorem join_verdict_unsafe_absorbs (a : Verdict) :
    joinVerdict .unsafeVerdict a = .unsafeVerdict ∧ joinVerdict a .unsafeVerdict = .unsafeVerdict := by
  cases a <;> exact ⟨rfl, rfl⟩

/-- `joinVerdict` returns `safe` iff both operands are `safe`. -/
theorem join_verdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

/-- `joinVerdict` is monotone in both arguments under `verdictLe`. -/
theorem join_verdict_monotone {a₁ a₂ b₁ b₂ : Verdict}
    (ha : verdictLe a₁ a₂) (hb : verdictLe b₁ b₂) :
    verdictLe (joinVerdict a₁ b₁) (joinVerdict a₂ b₂) := by
  cases a₁ <;> cases a₂ <;> cases b₁ <;> cases b₂ <;>
    simp [verdictLe, verdictRank, joinVerdict] at ha hb ⊢

/-- Monotonicity in nullability: strengthening a contract from `nullable` to
`nonnull` never weakens a verdict (`verdictLe` is preserved). -/
theorem nullability_strengthening_monotone (returnKnowledge : ReturnKnowledge)
    (paramState : ParamState) (action : CallerAction) :
    verdictLe
      (evaluateCallSite .nullable returnKnowledge paramState action)
      (evaluateCallSite .nonnull returnKnowledge paramState action) := by
  cases returnKnowledge <;> cases paramState <;> cases action <;>
    simp [verdictLe, verdictRank, evaluateCallSite, decideRelease, evaluateBranchVerdict]

/-- Monotonicity on loss of return-value knowledge: dropping a proved release or
keep branch fact to `untested` never promotes a non-`safe` verdict to `safe`. -/
theorem forgetting_return_knowledge_never_promotes_to_safe (nullability : Nullability)
    (returnKnowledge : ReturnKnowledge) (paramState : ParamState) (action : CallerAction)
    (hnonSafe : evaluateCallSite nullability returnKnowledge paramState action ≠ .safe) :
    evaluateCallSite nullability .untested paramState action ≠ .safe := by
  cases nullability <;> cases returnKnowledge <;> cases paramState <;> cases action <;>
    simp [evaluateCallSite, decideRelease, evaluateBranchVerdict] at hnonSafe ⊢

/-- Monotonicity on loss of parameter-state knowledge: dropping a parameter's
state to `ParamState.unknown` never promotes a non-`safe` verdict to `safe`. -/
theorem forgetting_param_state_never_promotes_to_safe (nullability : Nullability)
    (returnKnowledge : ReturnKnowledge) (paramState : ParamState) (action : CallerAction)
    (hnonSafe : evaluateCallSite nullability returnKnowledge paramState action ≠ .safe) :
    evaluateCallSite nullability returnKnowledge .unknown action ≠ .safe := by
  cases nullability <;> cases returnKnowledge <;> cases action <;>
    simp [evaluateCallSite, decideRelease, evaluateBranchVerdict]

/-! ## Exhaustive domain enumerations and completeness theorems -/

/-- Complete enumeration of all 6 comparison operators. -/
def allCmpOps : List CmpOp :=
  [ .eq, .ne, .ge, .gt, .le, .lt ]

/-- Every `CmpOp` value is covered by `allCmpOps`. -/
theorem all_cmp_ops_complete (op : CmpOp) :
    op ∈ allCmpOps := by
  cases op <;> decide

/-- Complete enumeration of all 24 `(Nullability × ReturnKnowledge × ParamState)` inputs. -/
def allReleaseInputs : List (Nullability × ReturnKnowledge × ParamState) :=
  [ (.nullable, .matchesRelease, .liveOwned)
  , (.nullable, .matchesRelease, .nullPtr)
  , (.nullable, .matchesRelease, .released)
  , (.nullable, .matchesRelease, .unknown)
  , (.nullable, .negatesRelease, .liveOwned)
  , (.nullable, .negatesRelease, .nullPtr)
  , (.nullable, .negatesRelease, .released)
  , (.nullable, .negatesRelease, .unknown)
  , (.nullable, .untested, .liveOwned)
  , (.nullable, .untested, .nullPtr)
  , (.nullable, .untested, .released)
  , (.nullable, .untested, .unknown)
  , (.nonnull, .matchesRelease, .liveOwned)
  , (.nonnull, .matchesRelease, .nullPtr)
  , (.nonnull, .matchesRelease, .released)
  , (.nonnull, .matchesRelease, .unknown)
  , (.nonnull, .negatesRelease, .liveOwned)
  , (.nonnull, .negatesRelease, .nullPtr)
  , (.nonnull, .negatesRelease, .released)
  , (.nonnull, .negatesRelease, .unknown)
  , (.nonnull, .untested, .liveOwned)
  , (.nonnull, .untested, .nullPtr)
  , (.nonnull, .untested, .released)
  , (.nonnull, .untested, .unknown)
  ]

/-- Every `(Nullability × ReturnKnowledge × ParamState)` triple is covered by `allReleaseInputs`. -/
theorem all_release_inputs_complete (n : Nullability) (r : ReturnKnowledge) (p : ParamState) :
    (n, r, p) ∈ allReleaseInputs := by
  cases n <;> cases r <;> cases p <;> decide

/-- Complete enumeration of all 10 `(ReleaseOutcome × CallerAction)` inputs. -/
def allBranchInputs : List (ReleaseOutcome × CallerAction) :=
  [ (.released, .doesNotFree)
  , (.released, .freesParam)
  , (.stillOwned, .doesNotFree)
  , (.stillOwned, .freesParam)
  , (.noOp, .doesNotFree)
  , (.noOp, .freesParam)
  , (.unsafeViolation, .doesNotFree)
  , (.unsafeViolation, .freesParam)
  , (.refuseUnknown, .doesNotFree)
  , (.refuseUnknown, .freesParam)
  ]

/-- Every `(ReleaseOutcome × CallerAction)` pair is covered by `allBranchInputs`. -/
theorem all_branch_inputs_complete (o : ReleaseOutcome) (a : CallerAction) :
    (o, a) ∈ allBranchInputs := by
  cases o <;> cases a <;> decide

/-- Complete enumeration of all 9 `(Verdict × Verdict)` pairs. -/
def allVerdictPairs : List (Verdict × Verdict) :=
  [ (.safe, .safe)
  , (.safe, .unknown)
  , (.safe, .unsafeVerdict)
  , (.unknown, .safe)
  , (.unknown, .unknown)
  , (.unknown, .unsafeVerdict)
  , (.unsafeVerdict, .safe)
  , (.unsafeVerdict, .unknown)
  , (.unsafeVerdict, .unsafeVerdict)
  ]

/-- Every `(Verdict × Verdict)` pair is covered by `allVerdictPairs`. -/
theorem all_verdict_pairs_complete (a b : Verdict) :
    (a, b) ∈ allVerdictPairs := by
  cases a <;> cases b <;> decide

end QCore.ConditionalRelease
