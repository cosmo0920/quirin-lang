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
# Pointer-Nullness Conditional Ownership Transfer (Card U12, §C04.14.3)

Formalizes the pointer-nullness conditional ownership handoff contract
(`resource_consumed_on_nonnull_result(p, nullable|nonnull)` /
`PtrNullnessHandoff`), unblocking constructors such as
`cfl_variant_create_from_array_in` (`lib/cfl/src/cfl_variant.c:573-592`),
`cfl_variant_create_from_kvlist_in` (`lib/cfl/src/cfl_variant.c:594-613`), and
sibling constructors that consume parameter `p` iff the pointer return value
`result != NULL`, and leave `p` caller-owned when `result == NULL`.

Matching `crates/qcore-contract/src/ptr_nullness_handoff.rs` (`Nullability`,
`ResultNullness`, `ParamState`, `HandoffOutcome`, `CallerAction`, `Verdict`,
`decide_handoff`, `evaluate_branch_verdict`, `evaluate_call_site`,
`join_verdict`, `join_branches`); the decision vectors Rust reads are
single-sourced in
`crates/qcore-c-gateway/tests/vectors/ptr_nullness_handoff.vectors.json`,
generated as `QCore.Vectors.PtrNullnessHandoffVectors`.

## Fail-closed semantics

* **`result` proved non-null (`ResultNullness.provedNonNull`):**
  - `p` live owned (`ParamState.liveOwned`) → `HandoffOutcome.consumedByResult`:
    `Verdict.safe` if the caller does not free `p`, `Verdict.unsafe`
    (double-free) if the caller frees `p`.
  - `p` null (`ParamState.nullPtr`) under `nullable` → `HandoffOutcome.noOp`
    (`Verdict.safe`).
  - `p` null (`ParamState.nullPtr`) under `nonnull` →
    `HandoffOutcome.unsafePrecondition` (`Verdict.unsafe`).
  - `p` released (`ParamState.released`) → `HandoffOutcome.unsafePrecondition`
    (`Verdict.unsafe`, use-after-free).
  - `p` unknown (`ParamState.unknown`) → `HandoffOutcome.refuseUnknown`
    (`Verdict.unknown`, fail-closed).
* **`result` proved null (`ResultNullness.provedNull`):**
  - `p` live owned (`ParamState.liveOwned`) → `HandoffOutcome.stillCallerOwned`:
    `Verdict.safe` if the caller frees `p`, `Verdict.unsafe` (memory leak) if
    the caller does not free `p`.
  - `p` null under `nullable` → `HandoffOutcome.noOp`; under `nonnull` →
    `HandoffOutcome.unsafePrecondition`.
  - `p` released → `HandoffOutcome.unsafePrecondition` (`Verdict.unsafe`, UAF).
  - `p` unknown → `HandoffOutcome.refuseUnknown` (`Verdict.unknown`).
* **`result` nullness untested (`ResultNullness.untested`):**
  - `p` live owned → `HandoffOutcome.refuseUnknown` (`Verdict.unknown`,
    fail-closed regardless of caller action).
  - Precondition violations (`released`, or `nullPtr` under `nonnull`) remain
    `HandoffOutcome.unsafePrecondition` (`Verdict.unsafe`); `nullPtr` under
    `nullable` remains `HandoffOutcome.noOp`; `unknown` remains
    `HandoffOutcome.refuseUnknown`.
-/

namespace QCore.PtrNullnessHandoff

/-- Nullability mode declared by `resource_consumed_on_nonnull_result(p, nullable|nonnull)`. -/
inductive Nullability where
  | nullable
  | nonnull
  deriving DecidableEq, Repr

/-- Path-condition knowledge of the pointer return value `result` on a caller branch. -/
inductive ResultNullness where
  /-- Caller branch proves `result != NULL`. -/
  | provedNonNull
  /-- Caller branch proves `result == NULL`. -/
  | provedNull
  /-- Caller did not test `result` against `NULL` (or nullness is unknown). -/
  | untested
  deriving DecidableEq, Repr

/-- Entry custody/liveness state of parameter `p` at the call site. -/
inductive ParamState where
  /-- `p` is a live caller-owned allocation. -/
  | liveOwned
  /-- `p` is provably `NULL`. -/
  | nullPtr
  /-- `p` has already been released (passing it is a use-after-free). -/
  | released
  /-- `p`'s ownership or liveness state cannot be proved (fail-closed). -/
  | unknown
  deriving DecidableEq, Repr

/-- Post-call custody disposition of parameter `p` on a branch. -/
inductive HandoffOutcome where
  /-- Ownership of `p` transferred to the non-null `result`; caller must not free `p`. -/
  | consumedByResult
  /-- Call failed (`result == NULL`); `p` remains caller-owned and must be freed. -/
  | stillCallerOwned
  /-- `p` was `NULL` under `nullable`; no allocation was transferred or retained. -/
  | noOp
  /-- Precondition or memory violation at the call site (UAF on `released`, or
  `NULL` passed to a `nonnull` parameter). -/
  | unsafePrecondition
  /-- Fail-closed refusal because `p` or `result` nullness is unknown. -/
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Post-call action taken by the caller on parameter `p` along a branch. -/
inductive CallerAction where
  /-- Caller does not free `p` on this branch. -/
  | doesNotFree
  /-- Caller frees `p` on this branch. -/
  | freesParam
  deriving DecidableEq, Repr

/-- Three-value safety verdict ordered `safe < unknown < unsafeVerdict` (§L21.2). -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Fail-closed handoff disposition matching `ptr_nullness_handoff::decide_handoff`. -/
def decideHandoff (nullability : Nullability) (resultNullness : ResultNullness)
    (paramState : ParamState) : HandoffOutcome :=
  match paramState with
  | .released => .unsafePrecondition
  | .unknown => .refuseUnknown
  | .nullPtr =>
      match nullability with
      | .nullable => .noOp
      | .nonnull => .unsafePrecondition
  | .liveOwned =>
      match resultNullness with
      | .provedNonNull => .consumedByResult
      | .provedNull => .stillCallerOwned
      | .untested => .refuseUnknown

/-- Evaluate the verdict of a caller branch action against a handoff outcome,
matching `ptr_nullness_handoff::evaluate_branch_verdict`. -/
def evaluateBranchVerdict (outcome : HandoffOutcome) (action : CallerAction) : Verdict :=
  match outcome, action with
  | .consumedByResult, .doesNotFree => .safe
  | .consumedByResult, .freesParam => .unsafeVerdict
  | .stillCallerOwned, .doesNotFree => .unsafeVerdict
  | .stillCallerOwned, .freesParam => .safe
  | .noOp, _ => .safe
  | .unsafePrecondition, _ => .unsafeVerdict
  | .refuseUnknown, _ => .unknown

/-- Combined call-site branch evaluation matching `ptr_nullness_handoff::evaluate_call_site`. -/
def evaluateCallSite (nullability : Nullability) (resultNullness : ResultNullness)
    (paramState : ParamState) (action : CallerAction) : Verdict :=
  evaluateBranchVerdict (decideHandoff nullability resultNullness paramState) action

/-- Join on verdicts under `safe < unknown < unsafe` (§L21.2), matching
`ptr_nullness_handoff::join_verdict`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Evaluate a caller that splits on `result != NULL` vs `result == NULL`,
matching `ptr_nullness_handoff::join_branches`. -/
def joinBranches (nonNullAction nullAction : CallerAction)
    (nullability : Nullability) (paramState : ParamState) : Verdict :=
  joinVerdict
    (evaluateCallSite nullability .provedNonNull paramState nonNullAction)
    (evaluateCallSite nullability .provedNull paramState nullAction)

/-- Verdict severity ordering (`safe ≤ unknown ≤ unsafe`). -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .unknown => 1
  | .unsafeVerdict => 2

/-- Reflexive-transitive severity order on verdicts. -/
def verdictLe (a b : Verdict) : Prop :=
  verdictRank a ≤ verdictRank b

/-! ## Concrete semantic model and branch soundness -/

/-- Concrete runtime ownership of the allocation passed as `p` after the call. -/
inductive ConcreteOwner where
  /-- Caller still owns the live allocation and must free it. -/
  | caller
  /-- Non-null `result` now owns the live allocation; caller must not free it. -/
  | calleeResult
  /-- No live allocation is held (`p` was `NULL` under `nullable`). -/
  | noneHeld
  deriving DecidableEq, Repr

/-- Whether a runtime `resultIsNonNull` boolean is consistent with the static
branch condition `resultNullness`. -/
def ResultConsistent : ResultNullness → Bool → Prop
  | .provedNonNull, b => b = true
  | .provedNull, b => b = false
  | .untested, _ => True

/-- Concrete post-call owner of `p` when the call's entry precondition holds.
Returns `none` if entry is a memory violation (`released`, or `nullPtr` under
`nonnull`) or `unknown`. -/
def concretePostOwner (nullability : Nullability) (paramState : ParamState)
    (resultIsNonNull : Bool) : Option ConcreteOwner :=
  match paramState with
  | .liveOwned => some (if resultIsNonNull then .calleeResult else .caller)
  | .nullPtr =>
      match nullability with
      | .nullable => some .noneHeld
      | .nonnull => none
  | .released => none
  | .unknown => none

/-- Concrete memory-safety predicate for a post-call caller action on `p`:
- `calleeResult`: safe iff caller does not free `p` (no double-free).
- `caller`: safe iff caller frees `p` (no leak).
- `noneHeld`: always safe (no allocation to leak or double-free). -/
def ConcreteSafety (owner : ConcreteOwner) (action : CallerAction) : Prop :=
  match owner, action with
  | .calleeResult, .doesNotFree => True
  | .calleeResult, .freesParam => False
  | .caller, .freesParam => True
  | .caller, .doesNotFree => False
  | .noneHeld, _ => True

/-- Unified branch soundness: whenever `evaluateCallSite` returns `Verdict.safe`,
every runtime `resultIsNonNull` consistent with the branch condition produces a
well-defined `ConcreteOwner` for which `action` satisfies `ConcreteSafety` (no
UAF, no null-precondition violation, no double-free, and no leak). -/
theorem branch_soundness (nullability : Nullability) (resultNullness : ResultNullness)
    (paramState : ParamState) (action : CallerAction) (resultIsNonNull : Bool)
    (hsafe : evaluateCallSite nullability resultNullness paramState action = .safe)
    (hcons : ResultConsistent resultNullness resultIsNonNull) :
    ∃ owner, concretePostOwner nullability paramState resultIsNonNull = some owner ∧
      ConcreteSafety owner action := by
  cases paramState with
  | liveOwned =>
      cases resultNullness with
      | provedNonNull =>
          cases action with
          | doesNotFree =>
              cases hcons
              exact ⟨.calleeResult, rfl, trivial⟩
          | freesParam =>
              simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hsafe
      | provedNull =>
          cases action with
          | doesNotFree =>
              simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hsafe
          | freesParam =>
              cases hcons
              exact ⟨.caller, rfl, trivial⟩
      | untested =>
          simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hsafe
  | nullPtr =>
      cases nullability with
      | nullable =>
          exact ⟨.noneHeld, rfl, trivial⟩
      | nonnull =>
          simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hsafe
  | released =>
      simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hsafe
  | unknown =>
      simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hsafe

/-- Non-null branch soundness specialized to `resultIsNonNull = true`. -/
theorem branch_soundness_nonnull (nullability : Nullability) (paramState : ParamState)
    (action : CallerAction)
    (hsafe : evaluateCallSite nullability .provedNonNull paramState action = .safe) :
    ∃ owner, concretePostOwner nullability paramState true = some owner ∧
      ConcreteSafety owner action :=
  branch_soundness nullability .provedNonNull paramState action true hsafe rfl

/-- Null branch soundness specialized to `resultIsNonNull = false`. -/
theorem branch_soundness_null (nullability : Nullability) (paramState : ParamState)
    (action : CallerAction)
    (hsafe : evaluateCallSite nullability .provedNull paramState action = .safe) :
    ∃ owner, concretePostOwner nullability paramState false = some owner ∧
      ConcreteSafety owner action :=
  branch_soundness nullability .provedNull paramState action false hsafe rfl

/-! ## Non-null consumption and double-free refusal theorems -/

/-- On a proved non-null result with a live owned `p`, `p` is consumed by the
result and leaving `p` unfreed is `Safe`. -/
theorem nonnull_result_consumes_live_owned (nullability : Nullability) :
    decideHandoff nullability .provedNonNull .liveOwned = .consumedByResult ∧
      evaluateCallSite nullability .provedNonNull .liveOwned .doesNotFree = .safe := by
  cases nullability <;> exact ⟨rfl, rfl⟩

/-- On a proved non-null result with a live owned `p`, freeing `p` in the caller
is a double-free (`Verdict.unsafe`, never `Safe`). -/
theorem nonnull_result_caller_free_is_double_free (nullability : Nullability) :
    evaluateCallSite nullability .provedNonNull .liveOwned .freesParam = .unsafeVerdict ∧
      evaluateCallSite nullability .provedNonNull .liveOwned .freesParam ≠ .safe := by
  cases nullability <;> exact ⟨rfl, by decide⟩

/-- For any `ConsumedByResult` outcome, `doesNotFree` is the unique safe action. -/
theorem consumed_by_result_safe_iff (action : CallerAction) :
    evaluateBranchVerdict .consumedByResult action = .safe ↔ action = .doesNotFree := by
  cases action <;> simp [evaluateBranchVerdict]

/-! ## Null-branch leak detection and cleanup safety theorems -/

/-- On a proved null result with a live owned `p`, `p` remains caller-owned and
freeing `p` on the error path is `Safe`. -/
theorem null_result_keeps_caller_owned_and_cleanup_safe (nullability : Nullability) :
    decideHandoff nullability .provedNull .liveOwned = .stillCallerOwned ∧
      evaluateCallSite nullability .provedNull .liveOwned .freesParam = .safe := by
  cases nullability <;> exact ⟨rfl, rfl⟩

/-- On a proved null result with a live owned `p`, failing to free `p` is a
memory leak (`Verdict.unsafe`, never `Safe`). -/
theorem null_result_missing_free_is_leak (nullability : Nullability) :
    evaluateCallSite nullability .provedNull .liveOwned .doesNotFree = .unsafeVerdict ∧
      evaluateCallSite nullability .provedNull .liveOwned .doesNotFree ≠ .safe := by
  cases nullability <;> exact ⟨rfl, by decide⟩

/-- For any `StillCallerOwned` outcome, `freesParam` is the unique safe action. -/
theorem still_caller_owned_safe_iff (action : CallerAction) :
    evaluateBranchVerdict .stillCallerOwned action = .safe ↔ action = .freesParam := by
  cases action <;> simp [evaluateBranchVerdict]

/-- Split-branch constructor pattern (e.g., `cfl_variant_create_from_array_in`
and `cfl_variant_create_from_kvlist_in`): branching on `result != NULL`,
keeping `p` unfreed on non-null and freeing `p` on null, is `Safe` for a live
owned `p`. -/
theorem split_branch_canonical_pattern_safe (nullability : Nullability) :
    joinBranches .doesNotFree .freesParam nullability .liveOwned = .safe := by
  cases nullability <;> rfl

/-- Split-branch canonical pattern is the unique safe pair of actions for a live
owned parameter `p`. -/
theorem split_branch_live_owned_safe_iff (nonNullAction nullAction : CallerAction)
    (nullability : Nullability) :
    joinBranches nonNullAction nullAction nullability .liveOwned = .safe ↔
      nonNullAction = .doesNotFree ∧ nullAction = .freesParam := by
  cases nullability <;> cases nonNullAction <;> cases nullAction <;>
    simp [joinBranches, evaluateCallSite, decideHandoff, evaluateBranchVerdict, joinVerdict]

/-! ## Nullability and precondition violation theorems -/

/-- Passing `NULL` under `nullable` is a `NoOp` and `Safe` regardless of
`result` nullness and caller action. -/
theorem nullable_null_param_is_noop_safe (resultNullness : ResultNullness)
    (action : CallerAction) :
    decideHandoff .nullable resultNullness .nullPtr = .noOp ∧
      evaluateCallSite .nullable resultNullness .nullPtr action = .safe := by
  cases resultNullness <;> cases action <;> exact ⟨rfl, rfl⟩

/-- Passing `NULL` under `nonnull` is always `UnsafePrecondition` (`Unsafe`)
regardless of `result` nullness and caller action. -/
theorem nonnull_null_param_is_unsafe (resultNullness : ResultNullness)
    (action : CallerAction) :
    decideHandoff .nonnull resultNullness .nullPtr = .unsafePrecondition ∧
      evaluateCallSite .nonnull resultNullness .nullPtr action = .unsafeVerdict := by
  cases resultNullness <;> cases action <;> exact ⟨rfl, rfl⟩

/-- Passing an already-released pointer `p` is always `UnsafePrecondition`
(use-after-free, `Unsafe`) regardless of nullability, `result` nullness, and
caller action. -/
theorem released_param_always_unsafe (nullability : Nullability)
    (resultNullness : ResultNullness) (action : CallerAction) :
    decideHandoff nullability resultNullness .released = .unsafePrecondition ∧
      evaluateCallSite nullability resultNullness .released action = .unsafeVerdict := by
  cases nullability <;> cases resultNullness <;> cases action <;> exact ⟨rfl, rfl⟩

/-! ## Fail-closed refusal theorems -/

/-- Fail-closed on untested `result`: when `p` is live owned and `result`
nullness is untested, the handoff refuses (`RefuseUnknown`) and evaluates to
`Verdict.unknown` (never `Safe`), regardless of nullability or caller action. -/
theorem untested_result_live_owned_fails_closed (nullability : Nullability)
    (action : CallerAction) :
    decideHandoff nullability .untested .liveOwned = .refuseUnknown ∧
      evaluateCallSite nullability .untested .liveOwned action = .unknown ∧
      evaluateCallSite nullability .untested .liveOwned action ≠ .safe := by
  cases nullability <;> cases action <;> exact ⟨rfl, rfl, by decide⟩

/-- Fail-closed on unknown parameter state: when `p` is `ParamState.unknown`,
the handoff always refuses (`RefuseUnknown`) and evaluates to `Verdict.unknown`
(never `Safe`), regardless of nullability, `result` nullness, or caller action. -/
theorem unknown_param_always_fails_closed (nullability : Nullability)
    (resultNullness : ResultNullness) (action : CallerAction) :
    decideHandoff nullability resultNullness .unknown = .refuseUnknown ∧
      evaluateCallSite nullability resultNullness .unknown action = .unknown ∧
      evaluateCallSite nullability resultNullness .unknown action ≠ .safe := by
  cases nullability <;> cases resultNullness <;> cases action <;> exact ⟨rfl, rfl, by decide⟩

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
theorem nullability_strengthening_monotone (resultNullness : ResultNullness)
    (paramState : ParamState) (action : CallerAction) :
    verdictLe
      (evaluateCallSite .nullable resultNullness paramState action)
      (evaluateCallSite .nonnull resultNullness paramState action) := by
  cases resultNullness <;> cases paramState <;> cases action <;>
    simp [verdictLe, verdictRank, evaluateCallSite, decideHandoff, evaluateBranchVerdict]

/-- Monotonicity on loss of result-nullness knowledge: dropping a proved
non-null or null branch fact to `untested` never promotes a non-`safe` verdict
to `safe`. -/
theorem forgetting_result_nullness_never_promotes_to_safe (nullability : Nullability)
    (resultNullness : ResultNullness) (paramState : ParamState) (action : CallerAction)
    (hnonSafe : evaluateCallSite nullability resultNullness paramState action ≠ .safe) :
    evaluateCallSite nullability .untested paramState action ≠ .safe := by
  cases nullability <;> cases resultNullness <;> cases paramState <;> cases action <;>
    simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict] at hnonSafe ⊢

/-- Monotonicity on loss of parameter-state knowledge: dropping a parameter's
state to `ParamState.unknown` never promotes a non-`safe` verdict to `safe`. -/
theorem forgetting_param_state_never_promotes_to_safe (nullability : Nullability)
    (resultNullness : ResultNullness) (paramState : ParamState) (action : CallerAction)
    (hnonSafe : evaluateCallSite nullability resultNullness paramState action ≠ .safe) :
    evaluateCallSite nullability resultNullness .unknown action ≠ .safe := by
  cases nullability <;> cases resultNullness <;> cases action <;>
    simp [evaluateCallSite, decideHandoff, evaluateBranchVerdict]

/-! ## Exhaustive domain enumerations and completeness theorems -/

/-- Complete enumeration of all 24 `(Nullability × ResultNullness × ParamState)` inputs. -/
def allHandoffInputs : List (Nullability × ResultNullness × ParamState) :=
  [ (.nullable, .provedNonNull, .liveOwned)
  , (.nullable, .provedNonNull, .nullPtr)
  , (.nullable, .provedNonNull, .released)
  , (.nullable, .provedNonNull, .unknown)
  , (.nullable, .provedNull, .liveOwned)
  , (.nullable, .provedNull, .nullPtr)
  , (.nullable, .provedNull, .released)
  , (.nullable, .provedNull, .unknown)
  , (.nullable, .untested, .liveOwned)
  , (.nullable, .untested, .nullPtr)
  , (.nullable, .untested, .released)
  , (.nullable, .untested, .unknown)
  , (.nonnull, .provedNonNull, .liveOwned)
  , (.nonnull, .provedNonNull, .nullPtr)
  , (.nonnull, .provedNonNull, .released)
  , (.nonnull, .provedNonNull, .unknown)
  , (.nonnull, .provedNull, .liveOwned)
  , (.nonnull, .provedNull, .nullPtr)
  , (.nonnull, .provedNull, .released)
  , (.nonnull, .provedNull, .unknown)
  , (.nonnull, .untested, .liveOwned)
  , (.nonnull, .untested, .nullPtr)
  , (.nonnull, .untested, .released)
  , (.nonnull, .untested, .unknown)
  ]

/-- Every `(Nullability × ResultNullness × ParamState)` triple is covered by `allHandoffInputs`. -/
theorem all_handoff_inputs_complete (n : Nullability) (r : ResultNullness) (p : ParamState) :
    (n, r, p) ∈ allHandoffInputs := by
  cases n <;> cases r <;> cases p <;> decide

/-- Complete enumeration of all 10 `(HandoffOutcome × CallerAction)` inputs. -/
def allBranchInputs : List (HandoffOutcome × CallerAction) :=
  [ (.consumedByResult, .doesNotFree)
  , (.consumedByResult, .freesParam)
  , (.stillCallerOwned, .doesNotFree)
  , (.stillCallerOwned, .freesParam)
  , (.noOp, .doesNotFree)
  , (.noOp, .freesParam)
  , (.unsafePrecondition, .doesNotFree)
  , (.unsafePrecondition, .freesParam)
  , (.refuseUnknown, .doesNotFree)
  , (.refuseUnknown, .freesParam)
  ]

/-- Every `(HandoffOutcome × CallerAction)` pair is covered by `allBranchInputs`. -/
theorem all_branch_inputs_complete (o : HandoffOutcome) (a : CallerAction) :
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

end QCore.PtrNullnessHandoff
