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

import QCore.MemberRelease

/-!
# Widened rule 5k member-release premises (card W45-MEMBER-RELEASE-PREMISES)

Formal model of the two fail-closed premise widenings in
`crates/qcore-c-gateway/src/legacy_member_release.rs`:

1. **Member-clear without base release** (`free(b->f); b->f = NULL;` and
   `if (b->f) { free(b->f); b->f = NULL; }`):
   When a member release is immediately and unconditionally followed by
   nullification (`b->f = NULL`) in the same block with no intervening call or
   use, the member transitions `Live/Null -> Null` (never `Dangling`), so
   keeping the base `b` alive never exposes a dangling member.
2. **Idempotent NULL-guarded clear in a loop**
   (`for (...) { if (b->f) { free(b->f); b->f = NULL; } }`):
   When a release inside a loop is guarded by an in-loop `if (b->f)` check and
   immediately followed on the same path by `b->f = NULL;` inside the loop,
   one iteration transitions any non-dangling state (`Live` or `Null`) to
   `Null` with at most one release, and every subsequent iteration sees `Null`
   and performs zero releases (idempotent, never double-freeing).
3. **Fail-closed refusals**:
   - Omitting `b->f = NULL` without releasing `b` leaves `b->f` `Dangling` and
     is refused.
   - Omitting `b->f = NULL` inside a loop (or omitting the in-loop `if (b->f)`
     guard) is refused.
   - Any use after release before `b->f = NULL`, or multiple releases, or
     intervening calls/control flow between release and `b->f = NULL`, is
     refused.
-/

namespace QCore.MemberReleasePremises

open QCore.MemberRelease (Mode)

/-- Abstract ownership state of a pointer member `b->f`. -/
inductive MemberState where
  | live
  | null
  | dangling
  deriving DecidableEq, Repr

/-- Execution outcome of a single member-clear step or loop iteration:
`(nextState, doubleFreeOccurred, releaseCount)`. -/
structure StepOutcome where
  state : MemberState
  doubleFree : Bool
  releases : Nat
  deriving DecidableEq, Repr

/-- Execute `free(b->f)` followed by `b->f = NULL` (if `nullify = true`) on
a member state `s`. Releasing a `dangling` pointer is a double-free. -/
def stepRelease (s : MemberState) (nullify : Bool) : StepOutcome :=
  match s with
  | .live =>
      { state := if nullify then .null else .dangling
        doubleFree := false
        releases := 1 }
  | .null =>
      { state := .null
        doubleFree := false
        releases := 0 }
  | .dangling =>
      { state := if nullify then .null else .dangling
        doubleFree := true
        releases := 1 }

/-- Execute `if (b->f) { free(b->f); [b->f = NULL;] }` on state `s`.
When `s = .null`, the guard is false and the body does not execute. -/
def stepGuardedClear (s : MemberState) (nullify : Bool) : StepOutcome :=
  match s with
  | .null => { state := .null, doubleFree := false, releases := 0 }
  | .live => stepRelease .live nullify
  | .dangling => stepRelease .dangling nullify

/-- Execute `n` iterations of `if (b->f) { free(b->f); [b->f = NULL;] }`
starting from state `s`, accumulating whether any double-free occurred and
total releases executed. -/
def runLoop (n : Nat) (s : MemberState) (nullify : Bool) : StepOutcome :=
  match n with
  | 0 => { state := s, doubleFree := false, releases := 0 }
  | k + 1 =>
      let first := stepGuardedClear s nullify
      let rest := runLoop k first.state nullify
      { state := rest.state
        doubleFree := first.doubleFree || rest.doubleFree
        releases := first.releases + rest.releases }

/-- Rule 5k premises for a single-hop member release `B->F`, widened by card
W45-MEMBER-RELEASE-PREMISES. -/
structure MemberReleaseSite where
  mode : Option Mode
  guardedNonNull : Bool
  noNonLocalJump : Bool
  baseNotCopied : Bool
  releaseCount : Nat
  useAfterReleaseBeforeNullify : Bool
  nonNullTestAfterNullify : Bool
  descendantUseAfterRelease : Bool
  inLoop : Bool
  guardedNonNullInLoop : Bool
  immediateNullify : Bool
  nullifyInsideLoop : Bool
  baseReleasedAfter : Bool
  calleeTouchesField : Bool
  deriving DecidableEq, Repr

/-- Whether the widened P1–P4 premises admit the member release. -/
def admitsPremises (site : MemberReleaseSite) : Bool :=
  let modeOk :=
    site.mode == some .releasedNullable ||
      (site.guardedNonNull && site.mode == some .releasedNonnull)
  let p1 := site.baseNotCopied
  let p2 :=
    (site.releaseCount == 1) &&
      !site.useAfterReleaseBeforeNullify &&
      !site.nonNullTestAfterNullify &&
      !site.descendantUseAfterRelease
  let p3 :=
    site.noNonLocalJump &&
      (!site.inLoop ||
        (site.immediateNullify && site.nullifyInsideLoop && site.guardedNonNullInLoop))
  let p4 := site.baseReleasedAfter || site.immediateNullify
  modeOk && p1 && p2 && p3 && p4 && !site.calleeTouchesField

/-! ## Operational soundness theorems -/

/-- Immediate unconditional nullification after release leaves any non-dangling
member in the `Null` state (never `Dangling`) with no double-free. -/
theorem immediate_nullify_leaves_null (s : MemberState) (hSafe : s ≠ .dangling) :
    (stepRelease s true).state = .null ∧ (stepRelease s true).doubleFree = false := by
  cases s with
  | live => simp [stepRelease]
  | null => simp [stepRelease]
  | dangling => exact absurd rfl hSafe

/-- Guarded clear with immediate nullification leaves any non-dangling member
in the `Null` state (never `Dangling`) with no double-free. -/
theorem guarded_clear_leaves_null (s : MemberState) (hSafe : s ≠ .dangling) :
    (stepGuardedClear s true).state = .null ∧ (stepGuardedClear s true).doubleFree = false := by
  cases s with
  | live => simp [stepGuardedClear, stepRelease]
  | null => simp [stepGuardedClear]
  | dangling => exact absurd rfl hSafe

/-- Guarded clear with immediate nullification is idempotent: once `b->f` is
`Null`, any number of further loop iterations perform 0 releases, stay `Null`,
and never double-free. -/
theorem loop_from_null_is_noop (n : Nat) :
    runLoop n .null true = { state := .null, doubleFree := false, releases := 0 } := by
  induction n with
  | zero => rfl
  | succ k ih =>
      simp [runLoop, stepGuardedClear, ih]

/-- For any iteration count `n` and any non-dangling initial state `s`,
repeated NULL-guarded clear with immediate nullification never double-frees,
never leaves `b->f` dangling, and executes at most 1 release total. -/
theorem loop_guarded_clear_sound (n : Nat) (s : MemberState) (hSafe : s ≠ .dangling) :
    (runLoop n s true).doubleFree = false ∧
      (runLoop n s true).state ≠ .dangling ∧
      (runLoop n s true).releases ≤ 1 := by
  cases n with
  | zero =>
      simp [runLoop, hSafe]
  | succ k =>
      cases s with
      | live =>
          simp [runLoop, stepGuardedClear, stepRelease, loop_from_null_is_noop]
      | null =>
          simp [runLoop, stepGuardedClear, loop_from_null_is_noop]
      | dangling =>
          exact absurd rfl hSafe

/-- Counterexample theorem: omitting `b->f = NULL` leaves a `Live` member
`Dangling` after one release. -/
theorem omitting_nullify_leaves_dangling :
    (stepRelease .live false).state = .dangling := by
  rfl

/-- Counterexample theorem: omitting `b->f = NULL` in a 2-iteration loop
triggers a double-free on the second iteration. -/
theorem loop_without_nullify_double_frees :
    (runLoop 2 .live false).doubleFree = true := by
  rfl

/-! ## Fail-closed refusal theorems for `admitsPremises` -/

/-- Dangling member refusal: releasing `b->f` without `b->f = NULL` and without
releasing `b` is refused. -/
theorem dangling_without_nullify_or_base_release_refused (site : MemberReleaseSite)
    (hNoBase : site.baseReleasedAfter = false)
    (hNoNull : site.immediateNullify = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hNoBase, hNoNull]

/-- Loop release without immediate `b->f = NULL` is refused. -/
theorem loop_without_nullify_refused (site : MemberReleaseSite)
    (hLoop : site.inLoop = true)
    (hNoNull : site.immediateNullify = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hLoop, hNoNull]

/-- Loop release with `b->f = NULL` outside the loop is refused. -/
theorem loop_nullify_outside_loop_refused (site : MemberReleaseSite)
    (hLoop : site.inLoop = true)
    (hOutside : site.nullifyInsideLoop = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hLoop, hOutside]

/-- Loop release without an in-loop `if (b->f)` guard is refused. -/
theorem loop_unguarded_refused (site : MemberReleaseSite)
    (hLoop : site.inLoop = true)
    (hNoGuard : site.guardedNonNullInLoop = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hLoop, hNoGuard]

/-- Use after release before `b->f = NULL` is refused. -/
theorem use_after_release_before_nullify_refused (site : MemberReleaseSite)
    (hUaf : site.useAfterReleaseBeforeNullify = true) :
    admitsPremises site = false := by
  simp [admitsPremises, hUaf]

/-- Non-null-test use after `b->f = NULL` is refused. -/
theorem non_null_test_after_nullify_refused (site : MemberReleaseSite)
    (hUse : site.nonNullTestAfterNullify = true) :
    admitsPremises site = false := by
  simp [admitsPremises, hUse]

/-- Multiple releases of `b->f` are refused. -/
theorem double_release_refused (site : MemberReleaseSite)
    (hCount : site.releaseCount ≠ 1) :
    admitsPremises site = false := by
  have hEq : (site.releaseCount == 1) = false := by simp [hCount]
  simp [admitsPremises, hEq]

/-- Unguarded non-null release contract is refused. -/
theorem unguarded_nonnull_refused (site : MemberReleaseSite)
    (hMode : site.mode = some .releasedNonnull)
    (hUnguarded : site.guardedNonNull = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hMode, hUnguarded]

/-- Copied base is refused (P1). -/
theorem copied_base_refused (site : MemberReleaseSite)
    (hCopied : site.baseNotCopied = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hCopied]

/-- Non-local jump is refused (P3). -/
theorem non_local_jump_refused (site : MemberReleaseSite)
    (hJump : site.noNonLocalJump = false) :
    admitsPremises site = false := by
  simp [admitsPremises, hJump]

/-- Callee touching the field is refused (W45-SR5-SOUNDNESS). -/
theorem callee_touch_refused (site : MemberReleaseSite)
    (hTouch : site.calleeTouchesField = true) :
    admitsPremises site = false := by
  simp [admitsPremises, hTouch]

/-! ## Concrete witnesses -/

def witnessMemberClearWithoutBaseRelease : MemberReleaseSite :=
  { mode := some .releasedNullable
    guardedNonNull := false
    noNonLocalJump := true
    baseNotCopied := true
    releaseCount := 1
    useAfterReleaseBeforeNullify := false
    nonNullTestAfterNullify := false
    descendantUseAfterRelease := false
    inLoop := false
    guardedNonNullInLoop := false
    immediateNullify := true
    nullifyInsideLoop := false
    baseReleasedAfter := false
    calleeTouchesField := false }

def witnessLoopGuardedClear : MemberReleaseSite :=
  { mode := some .releasedNonnull
    guardedNonNull := true
    noNonLocalJump := true
    baseNotCopied := true
    releaseCount := 1
    useAfterReleaseBeforeNullify := false
    nonNullTestAfterNullify := false
    descendantUseAfterRelease := false
    inLoop := true
    guardedNonNullInLoop := true
    immediateNullify := true
    nullifyInsideLoop := true
    baseReleasedAfter := false
    calleeTouchesField := false }

theorem witness_member_clear_admitted :
    admitsPremises witnessMemberClearWithoutBaseRelease = true := by
  decide

theorem witness_loop_guarded_clear_admitted :
    admitsPremises witnessLoopGuardedClear = true := by
  decide

end QCore.MemberReleasePremises
