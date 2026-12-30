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

import QCore.MutexInvariant

/-! # Card `MUTEX-TRYLOCK-OUTCOME-BRANCH` (Row R03): two-outcome branching
discipline for conditional mutex acquisition (`TryLock` and `TimedLock`)

Unbranched `TryLock` and `TimedLock` remain refused at `Q622`
(`QCore.MutexSyncKinds.Ground.outcomeBranch`), because a single linear trace
leaves the untaken runtime outcome unchecked.

This module adds the two-outcome branching discipline over
`QCore.Concurrency.MutexInvariant` without modifying its existing `Event`
inductive or any existing theorem:

* **Acquired outcome** (`.acquired`): `step s (.lock task mutex guard)`.
* **Busy outcome** (`.busy`): `stepTryLockBusy s task mutex`, which checks
  that `task` is active, `mutex` is live (not destroyed and present in
  `s.mutexes`), and `task` does not already hold `mutex` (re-entrant deadlock
  refusal). When admitted, it leaves the state identically unchanged: no guard
  is minted, no exclusive access is granted, parked authority is unchanged, and
  no happens-before edge is created.

## Proved properties

1. **Invariant & non-effect preservation**: the busy outcome is a state
   identity, preserves `authorityTotal`, mints no guard, alters no mutex
   record, and creates no derivable happens-before edge.
2. **Fail-closed refusal on the busy branch**: attempting an unguarded read or
   write of a protected footprint, or a guarded read/write or unlock/errorExit
   with the unminted guard, is refused (`= none`).
3. **Re-entrant deadlock refusal**: attempting a try/timed lock while `task`
   already holds `mutex` is refused on **both** outcomes (`.acquired` and
   `.busy`).
4. **Two-outcome branching composition**: `runTryLockBranch` succeeds if and
   only if both the acquired trace and the busy trace succeed; failure on
   either branch refuses the whole program.
5. **Decision-vector binding**: `trylockOutcomeAdmitted` is bound to
   `qcore_core::mutex_trylock_branch::trylock_outcome_admitted` by
   `crates/qcore-core/tests/vectors/mutex_trylock_branch.vectors.json`.
-/

namespace QCore.MutexTryLockBranch

open QCore.Concurrency.MutexInvariant

/-! ## 1. Outcomes and precondition decision table -/

inductive TryLockKind where
  | tryLock
  | timedLock
  deriving DecidableEq, Repr

inductive TryLockOutcome where
  | acquired
  | busy
  deriving DecidableEq, Repr

/-- Pure precondition table bound to Rust via decision vectors. -/
def trylockOutcomeAdmitted (outcome : TryLockOutcome)
    (taskLive mutexLive mutexDestroyed heldBySelf heldByOther guardFresh : Bool) : Bool :=
  match outcome with
  | .acquired =>
      taskLive && mutexLive && !mutexDestroyed && !heldBySelf && !heldByOther && guardFresh
  | .busy =>
      taskLive && mutexLive && !mutexDestroyed && !heldBySelf

/-! ## 2. Busy-outcome guard, step, and two-outcome branch runner -/

/-- Whether `task` currently holds the generation `mutex`. -/
def taskHoldsMutex (s : State) (task : TaskId) (mutex : MutexId) : Bool :=
  s.mutexSat mutex (fun r =>
    match r.holder with
    | some g => s.guardSat g (fun gr => gr.holder == task)
    | none => false)

/-- Preconditions for the busy outcome: task live, generation live (not
destroyed and present), and not currently held by `task`. -/
def canTryLockBusy (s : State) (task : TaskId) (mutex : MutexId) : Bool :=
  s.act task &&
    !s.destroyedMutexes.contains mutex &&
    s.mutexSat mutex (fun _ => true) &&
    !taskHoldsMutex s task mutex

/-- Busy-outcome transition: when admitted, leaves `s` completely unchanged
(no guard minted, no exclusive access, no happens-before edge). -/
def stepTryLockBusy (s : State) (task : TaskId) (mutex : MutexId) : Option State :=
  if canTryLockBusy s task mutex then some s else none

/-- Single conditional-lock step indexed by runtime outcome. -/
def stepTryLock (s : State) (task : TaskId) (mutex : MutexId) (guard : GuardId) :
    TryLockOutcome → Option State
  | .acquired => step s (.lock task mutex guard)
  | .busy => stepTryLockBusy s task mutex

structure BranchCheckResult where
  acquired : State
  busy : State
  deriving DecidableEq, Repr

/-- Check a two-outcome try/timed lock branch: execute `pre` to `mid`, then
check both the `.acquired` outcome followed by `acquiredPost` and the `.busy`
outcome followed by `busyPost`. Succeeds iff both outcomes succeed. -/
def runTryLockBranch (s : State) (pre : List Event)
    (task : TaskId) (mutex : MutexId) (guard : GuardId)
    (acquiredPost busyPost : List Event) : Option BranchCheckResult :=
  (run s pre).bind fun mid =>
    (stepTryLock mid task mutex guard .acquired).bind fun afterAcq =>
      (run afterAcq acquiredPost).bind fun finalAcq =>
        (stepTryLock mid task mutex guard .busy).bind fun afterBusy =>
          (run afterBusy busyPost).map fun finalBusy =>
            { acquired := finalAcq, busy := finalBusy }

/-! ## 3. Requirement 1: busy outcome preserves invariant without granting access
or creating a happens-before edge -/

theorem busy_outcome_is_state_identity {s next : State} {task : TaskId} {mutex : MutexId}
    (accepted : stepTryLockBusy s task mutex = some next) : next = s := by
  unfold stepTryLockBusy at accepted
  split at accepted
  · exact (Option.some.inj accepted).symm
  · contradiction

theorem busy_outcome_preserves_authority {s next : State} {task : TaskId} {mutex : MutexId}
    (accepted : stepTryLockBusy s task mutex = some next) :
    next.authorityTotal = s.authorityTotal := by
  rw [busy_outcome_is_state_identity accepted]

theorem busy_outcome_mints_no_guard {s next : State} {task : TaskId} {mutex : MutexId}
    (accepted : stepTryLockBusy s task mutex = some next) :
    next.guards = s.guards ∧ next.mintedGuards = s.mintedGuards := by
  rw [busy_outcome_is_state_identity accepted]
  exact ⟨rfl, rfl⟩

theorem busy_outcome_grants_no_exclusive_access {s next : State} {task : TaskId}
    {mutex : MutexId} (accepted : stepTryLockBusy s task mutex = some next) :
    next.mutexes = s.mutexes := by
  rw [busy_outcome_is_state_identity accepted]

theorem busy_outcome_creates_no_happens_before_edge {s next : State} {task : TaskId}
    {mutex : MutexId} (accepted : stepTryLockBusy s task mutex = some next)
    (sender receiver : TaskId) (resource : ResourceId) (w : Witness) :
    next.derivable sender receiver resource w = s.derivable sender receiver resource w := by
  rw [busy_outcome_is_state_identity accepted]

/-! ## 4. Requirement 2: reading/writing the protected payload or unlocking on
the busy branch is refused fail-closed -/

theorem busy_branch_unguarded_access_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {f : Footprint} {kind : AccessKind}
    (accepted : stepTryLockBusy s task mutex = some next)
    (protectedBy : s.protectorOf f = some mutex) :
    step next (.access task f kind none) = none := by
  rw [busy_outcome_is_state_identity accepted]
  exact unguarded_access_to_protected_footprint_is_rejected protectedBy

theorem busy_branch_guarded_access_with_unminted_guard_refused {s next : State}
    {task : TaskId} {mutex : MutexId} {guard : GuardId}
    {f : Footprint} {kind : AccessKind}
    (accepted : stepTryLockBusy s task mutex = some next)
    (unminted : s.guardOf guard = none) :
    step next (.access task f kind (some guard)) = none := by
  rw [busy_outcome_is_state_identity accepted]
  simp [step, canAccessGuarded, State.guardSat, unminted]

theorem busy_branch_unlock_with_unminted_guard_refused {s next : State}
    {task : TaskId} {mutex : MutexId} {guard : GuardId}
    (accepted : stepTryLockBusy s task mutex = some next)
    (unminted : s.guardOf guard = none) :
    step next (.unlock task guard) = none := by
  rw [busy_outcome_is_state_identity accepted]
  simp [step, canRelease, State.guardSat, unminted]

theorem busy_branch_error_exit_with_unminted_guard_refused {s next : State}
    {task : TaskId} {mutex : MutexId} {guard : GuardId}
    (accepted : stepTryLockBusy s task mutex = some next)
    (unminted : s.guardOf guard = none) :
    step next (.errorExit task guard) = none := by
  rw [busy_outcome_is_state_identity accepted]
  simp [step, canRelease, State.guardSat, unminted]

/-- Combined busy-branch fail-closed refusal: after an admitted busy outcome
with a protected footprint `f` and an unminted guard `guard`, unguarded reads,
unguarded writes, guarded reads, guarded writes, `unlock`, and `errorExit` are
all refused. -/
theorem busy_branch_payload_access_and_unlock_refused {s next : State}
    {task : TaskId} {mutex : MutexId} {guard : GuardId} {f : Footprint}
    (accepted : stepTryLockBusy s task mutex = some next)
    (protectedBy : s.protectorOf f = some mutex)
    (unminted : s.guardOf guard = none) :
    step next (.access task f .read none) = none ∧
      step next (.access task f .write none) = none ∧
      step next (.access task f .read (some guard)) = none ∧
      step next (.access task f .write (some guard)) = none ∧
      step next (.unlock task guard) = none ∧
      step next (.errorExit task guard) = none := by
  exact ⟨
    busy_branch_unguarded_access_refused accepted protectedBy,
    busy_branch_unguarded_access_refused accepted protectedBy,
    busy_branch_guarded_access_with_unminted_guard_refused accepted unminted,
    busy_branch_guarded_access_with_unminted_guard_refused accepted unminted,
    busy_branch_unlock_with_unminted_guard_refused accepted unminted,
    busy_branch_error_exit_with_unminted_guard_refused accepted unminted
  ⟩

/-! ## 5. Requirement 3: re-entrant try/timed lock refusal (plus liveness
preconditions) -/

theorem reentrant_trylock_busy_refused {s : State} {task : TaskId}
    {mutex : MutexId} {held : GuardId} {mr : MutexRecord} {gr : GuardRecord}
    (mfound : s.mutexOf mutex = some mr)
    (mheld : mr.holder = some held)
    (gfound : s.guardOf held = some gr)
    (owner : gr.holder = task) :
    stepTryLockBusy s task mutex = none := by
  have hholds : taskHoldsMutex s task mutex = true := by
    simp [taskHoldsMutex, State.mutexSat, State.guardSat, mfound, mheld, gfound, owner]
  simp [stepTryLockBusy, canTryLockBusy, hholds]

theorem reentrant_trylock_acquired_refused {s : State} {task : TaskId}
    {mutex : MutexId} {guard held : GuardId} {mr : MutexRecord}
    (mfound : s.mutexOf mutex = some mr)
    (mheld : mr.holder = some held) :
    stepTryLock s task mutex guard .acquired = none := by
  have hsat : s.mutexSat mutex (fun r => r.holder == none) = false := by
    simp [State.mutexSat, mfound, mheld]
  have hcan : canLock s task mutex guard = false := by
    simp only [canLock, hsat, Bool.and_false, Bool.false_and]
  simp only [stepTryLock, step, hcan, Bool.false_eq_true, ↓reduceIte]

/-- Attempting a try/timed lock while `task` already holds `mutex` is refused
under **every** runtime outcome (re-entrant deadlock refusal). -/
theorem reentrant_trylock_both_outcomes_refused {s : State} {task : TaskId}
    {mutex : MutexId} {guard held : GuardId} {mr : MutexRecord} {gr : GuardRecord}
    (mfound : s.mutexOf mutex = some mr)
    (mheld : mr.holder = some held)
    (gfound : s.guardOf held = some gr)
    (owner : gr.holder = task) (outcome : TryLockOutcome) :
    stepTryLock s task mutex guard outcome = none := by
  cases outcome with
  | acquired => exact reentrant_trylock_acquired_refused mfound mheld
  | busy => exact reentrant_trylock_busy_refused mfound mheld gfound owner

theorem trylock_busy_inactive_task_refused {s : State} {task : TaskId} {mutex : MutexId}
    (dead : s.act task = false) :
    stepTryLockBusy s task mutex = none := by
  simp [stepTryLockBusy, canTryLockBusy, dead]

theorem trylock_busy_destroyed_mutex_refused {s : State} {task : TaskId} {mutex : MutexId}
    (dead : s.destroyedMutexes.contains mutex = true) :
    stepTryLockBusy s task mutex = none := by
  simp only [stepTryLockBusy, canTryLockBusy, dead, Bool.not_true, Bool.and_false, Bool.false_and,
    Bool.false_eq_true, ↓reduceIte]

theorem trylock_busy_unknown_mutex_refused {s : State} {task : TaskId} {mutex : MutexId}
    (missing : s.mutexOf mutex = none) :
    stepTryLockBusy s task mutex = none := by
  simp [stepTryLockBusy, canTryLockBusy, State.mutexSat, missing]

/-! ## 6. Two-outcome branching composition -/

theorem branch_refuses_if_acquired_outcome_fails {s : State} {pre acquiredPost busyPost : List Event}
    {task : TaskId} {mutex : MutexId} {guard : GuardId}
    (hfail : (run s pre).bind (fun mid =>
      (stepTryLock mid task mutex guard .acquired).bind (fun afterAcq =>
        run afterAcq acquiredPost)) = none) :
    runTryLockBranch s pre task mutex guard acquiredPost busyPost = none := by
  unfold runTryLockBranch
  cases hpre : run s pre with
  | none => rfl
  | some mid =>
      simp only [hpre, Option.bind_some] at hfail ⊢
      cases hacq : stepTryLock mid task mutex guard .acquired with
      | none => rfl
      | some afterAcq =>
          simp only [hacq, Option.bind_some] at hfail ⊢
          simp [hfail]

theorem branch_refuses_if_busy_outcome_fails {s : State} {pre acquiredPost busyPost : List Event}
    {task : TaskId} {mutex : MutexId} {guard : GuardId}
    (hfail : (run s pre).bind (fun mid =>
      (stepTryLock mid task mutex guard .busy).bind (fun afterBusy =>
        run afterBusy busyPost)) = none) :
    runTryLockBranch s pre task mutex guard acquiredPost busyPost = none := by
  unfold runTryLockBranch
  cases hpre : run s pre with
  | none => rfl
  | some mid =>
      simp only [hpre, Option.bind_some] at hfail ⊢
      cases hacq : stepTryLock mid task mutex guard .acquired with
      | none => rfl
      | some afterAcq =>
          simp only [Option.bind_some]
          cases hpost : run afterAcq acquiredPost with
          | none => rfl
          | some finalAcq =>
              simp only [Option.bind_some]
              cases hbusy : stepTryLock mid task mutex guard .busy with
              | none => rfl
              | some afterBusy =>
                  simp only [hbusy, Option.bind_some] at hfail ⊢
                  simp [hfail]

/-! ## 7. Concrete executable witnesses (both outcomes checked) -/

private def sampleFootprint : Footprint := ⟨1, 0, 8⟩

private def sampleInit : State :=
  { activeTasks := [0]
    holdings := [{ custodian := .task 0, footprint := sampleFootprint, share := fullAccess }]
    custody := [(1, 0)] }

/-- Both acquired (open -> write -> close -> unlock -> destroy) and busy
(no payload access -> destroy) outcomes succeed. -/
theorem witness_both_outcomes_succeed :
    (runTryLockBranch sampleInit
      [.createMutex 0 1 [sampleFootprint] 1]
      0 1 10
      [.openInvariant 0 10, .access 0 sampleFootprint .write (some 10),
       .closeInvariant 0 10 1, .unlock 0 10, .destroyMutex 0 1, .destroy 0 1]
      [.destroyMutex 0 1, .destroy 0 1]).isSome = true := by
  decide

/-- Attempting to read the protected payload on the busy branch fails the whole
branch check. -/
theorem witness_busy_read_fails :
    runTryLockBranch sampleInit
      [.createMutex 0 1 [sampleFootprint] 1]
      0 1 10
      [.unlock 0 10, .destroyMutex 0 1, .destroy 0 1]
      [.access 0 sampleFootprint .read none, .destroyMutex 0 1, .destroy 0 1] = none := by
  decide

/-- Attempting to unlock the unminted guard on the busy branch fails the whole
branch check. -/
theorem witness_busy_unlock_fails :
    runTryLockBranch sampleInit
      [.createMutex 0 1 [sampleFootprint] 1]
      0 1 10
      [.unlock 0 10, .destroyMutex 0 1, .destroy 0 1]
      [.unlock 0 10, .destroyMutex 0 1, .destroy 0 1] = none := by
  decide

end QCore.MutexTryLockBranch
