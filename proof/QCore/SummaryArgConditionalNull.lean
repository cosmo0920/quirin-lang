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
# Argument-Conditional Nullness in Owned-Nullable Summaries
(card W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL)

Formalizes the inference and call-site application of
`ResourceFunctionContract.null_when_param_null` for same-unit inferred
`ResourceReturnMode::Owned { nullable: true }` callee summaries
(`crates/qcore-c-gateway/src/legacy_summary.rs` and
`crates/qcore-c-gateway/src/legacy_transfer.rs`).

## Soundness obligations proved

1. **Inference soundness** (`inferred_implies_nonempty`,
   `inferred_implies_every_exit_null_and_clean`): `null_when_param_null` is
   inferred for parameter `k` only when at least one exit is reachable under
   `param k == NULL` and every reachable exit returns `NULL` without acquiring
   any local resource site or leaking.
2. **Caller application for definitely-null actuals**
   (`caller_definitely_null_yields_null_zero_leaks`): when `k` is inferred and
   actual argument `k` is definitely `NULL`, the call binds the destination as
   definitely `NULL` with `0` fresh owned allocations and `0` leaked
   allocations even without a release.
3. **Preservation of leak detection for non-null / maybe-null actuals**
   (`caller_non_null_still_requires_release`,
   `caller_maybe_null_still_requires_release`): when actual argument `k` is
   non-null or unknown/may-be-null, the call creates a fresh owned nullable
   allocation that still requires release (failing to release yields `1` leak).
4. **Fail-closed non-inference** (`fail_closed_non_null_return_not_inferred`,
   `fail_closed_local_allocation_not_inferred`,
   `fail_closed_leak_not_inferred`, `fail_closed_empty_exits_not_inferred`,
   `fail_closed_uninf_always_requires_release`): if any path with
   `param k == NULL` can return non-null, acquires a local resource site, or
   leaks (or if no exit is reachable), `null_when_param_null` is not inferred,
   and every call site still requires release.
5. **No false suppression** (`soundness_no_false_suppression`): omitting the
   fresh allocation at a call site occurs only when actual `k` is definitely
   `NULL` and every `param k == NULL` exit of the callee is proved clean and
   `NULL`-returning.
-/

namespace QCore.SummaryArgConditionalNull

/-- Abstract nullness state of a caller's actual argument at parameter `k`. -/
inductive ActualState where
  | definitelyNull
  | nonNull
  | maybeNullOrUnknown
  deriving DecidableEq, Repr

/-- Abstract return value observed at a reachable exit of the callee. -/
inductive ReturnValue where
  | null
  | freshOwned
  | nonNullOther
  deriving DecidableEq, Repr

/-- Observed outcome of one reachable exit path of the callee when parameter
    `k` is seeded as definitely `NULL`. -/
structure PathOutcome where
  returned : ReturnValue
  acquiredLocalSite : Bool
  leaked : Bool
  deriving DecidableEq, Repr

/-- Effect of calling an `Owned { nullable: true }` callee at a caller site. -/
inductive CallEffect where
  | definitelyNullNoAlloc
  | freshOwnedNullable
  deriving DecidableEq, Repr

/-- A single exit path is clean and `NULL`-returning iff it returns `NULL`,
    acquires no local resource site, and leaks nothing. -/
def isCleanNullExit (o : PathOutcome) : Bool :=
  (o.returned == .null) && !o.acquiredLocalSite && !o.leaked

/-- Inference rule for `null_when_param_null` on parameter `k`:
    at least one exit is reachable under `param k == NULL`, and every reachable
    exit is clean and `NULL`-returning. -/
def inferNullWhenParamNull (exitsWhenParamNull : List PathOutcome) : Bool :=
  !exitsWhenParamNull.isEmpty && exitsWhenParamNull.all isCleanNullExit

/-- Caller transfer for an `Owned { nullable: true }` summary carrying
    `inferred = (k ∈ null_when_param_null)` and actual argument state `actual`. -/
def applyOwnedNullableCall (inferred : Bool) (actual : ActualState) : CallEffect :=
  if inferred && (actual == .definitelyNull) then
    .definitelyNullNoAlloc
  else
    .freshOwnedNullable

/-- Whether the caller owes a release for the call's return value. -/
def requiresRelease : CallEffect → Bool
  | .definitelyNullNoAlloc => false
  | .freshOwnedNullable => true

/-- Number of leaked allocations at exit given whether the caller released the
    call's return value. -/
def leakedCount (effect : CallEffect) (released : Bool) : Nat :=
  if requiresRelease effect && !released then 1 else 0

theorem inferred_implies_nonempty (exits : List PathOutcome)
    (h : inferNullWhenParamNull exits = true) :
    exits ≠ [] := by
  cases exits with
  | nil => simp [inferNullWhenParamNull] at h
  | cons _ _ => simp

theorem inferred_implies_every_exit_null_and_clean (exits : List PathOutcome)
    (h : inferNullWhenParamNull exits = true)
    (o : PathOutcome) (hmem : o ∈ exits) :
    o.returned = .null ∧ o.acquiredLocalSite = false ∧ o.leaked = false := by
  unfold inferNullWhenParamNull at h
  have hall : exits.all isCleanNullExit = true := (Bool.and_eq_true _ _).mp h |>.2
  have ho : isCleanNullExit o = true := List.all_eq_true.mp hall o hmem
  unfold isCleanNullExit at ho
  have h1 : ((o.returned == .null) && !o.acquiredLocalSite) = true :=
    (Bool.and_eq_true _ _).mp ho |>.1
  have hleaked : (!o.leaked) = true := (Bool.and_eq_true _ _).mp ho |>.2
  have hret : (o.returned == .null) = true := (Bool.and_eq_true _ _).mp h1 |>.1
  have hacq : (!o.acquiredLocalSite) = true := (Bool.and_eq_true _ _).mp h1 |>.2
  refine ⟨beq_iff_eq.mp hret, ?_, ?_⟩
  · cases h2 : o.acquiredLocalSite <;> simp [h2] at hacq ⊢
  · cases h2 : o.leaked <;> simp [h2] at hleaked ⊢

theorem caller_definitely_null_yields_null_zero_leaks :
    applyOwnedNullableCall true .definitelyNull = .definitelyNullNoAlloc ∧
    leakedCount (applyOwnedNullableCall true .definitelyNull) false = 0 := by
  constructor <;> rfl

theorem caller_non_null_still_requires_release (inferred : Bool) :
    applyOwnedNullableCall inferred .nonNull = .freshOwnedNullable ∧
    requiresRelease (applyOwnedNullableCall inferred .nonNull) = true ∧
    leakedCount (applyOwnedNullableCall inferred .nonNull) false = 1 := by
  cases inferred <;> exact ⟨rfl, rfl, rfl⟩

theorem caller_maybe_null_still_requires_release (inferred : Bool) :
    applyOwnedNullableCall inferred .maybeNullOrUnknown = .freshOwnedNullable ∧
    requiresRelease (applyOwnedNullableCall inferred .maybeNullOrUnknown) = true ∧
    leakedCount (applyOwnedNullableCall inferred .maybeNullOrUnknown) false = 1 := by
  cases inferred <;> exact ⟨rfl, rfl, rfl⟩

theorem fail_closed_non_null_return_not_inferred (exits : List PathOutcome)
    (o : PathOutcome) (hmem : o ∈ exits) (hret : o.returned ≠ .null) :
    inferNullWhenParamNull exits = false := by
  cases h : inferNullWhenParamNull exits with
  | false => rfl
  | true =>
    have hc := inferred_implies_every_exit_null_and_clean exits h o hmem
    exact absurd hc.1 hret

theorem fail_closed_local_allocation_not_inferred (exits : List PathOutcome)
    (o : PathOutcome) (hmem : o ∈ exits) (hacq : o.acquiredLocalSite = true) :
    inferNullWhenParamNull exits = false := by
  cases h : inferNullWhenParamNull exits with
  | false => rfl
  | true =>
    have hc := inferred_implies_every_exit_null_and_clean exits h o hmem
    rw [hacq] at hc
    cases hc.2.1

theorem fail_closed_leak_not_inferred (exits : List PathOutcome)
    (o : PathOutcome) (hmem : o ∈ exits) (hleak : o.leaked = true) :
    inferNullWhenParamNull exits = false := by
  cases h : inferNullWhenParamNull exits with
  | false => rfl
  | true =>
    have hc := inferred_implies_every_exit_null_and_clean exits h o hmem
    rw [hleak] at hc
    cases hc.2.2

theorem fail_closed_empty_exits_not_inferred :
    inferNullWhenParamNull [] = false := rfl

theorem fail_closed_uninf_always_requires_release (actual : ActualState) :
    applyOwnedNullableCall false actual = .freshOwnedNullable ∧
    leakedCount (applyOwnedNullableCall false actual) false = 1 := by
  cases actual <;> exact ⟨rfl, rfl⟩

theorem soundness_no_false_suppression (exits : List PathOutcome) (actual : ActualState)
    (h : applyOwnedNullableCall (inferNullWhenParamNull exits) actual = .definitelyNullNoAlloc) :
    actual = .definitelyNull ∧
    exits ≠ [] ∧
    ∀ o ∈ exits, o.returned = .null ∧ o.acquiredLocalSite = false ∧ o.leaked = false := by
  cases hinf : inferNullWhenParamNull exits with
  | false =>
    rw [hinf] at h
    have hfresh := (fail_closed_uninf_always_requires_release actual).1
    rw [hfresh] at h
    cases h
  | true =>
    cases actual with
    | definitelyNull =>
      exact ⟨rfl,
        inferred_implies_nonempty exits hinf,
        fun o hmem => inferred_implies_every_exit_null_and_clean exits hinf o hmem⟩
    | nonNull =>
      rw [hinf] at h
      have hfresh := (caller_non_null_still_requires_release true).1
      rw [hfresh] at h
      cases h
    | maybeNullOrUnknown =>
      rw [hinf] at h
      have hfresh := (caller_maybe_null_still_requires_release true).1
      rw [hfresh] at h
      cases h

end QCore.SummaryArgConditionalNull
