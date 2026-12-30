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

/-! # Card `MUTEX-CONDVAR-WAIT-ADMISSION` (Row R03): two-phase atomic
release-then-fresh-acquire discipline for condition-variable waits

Unlowered `ConditionVariable` on `source.mutex.guard.v1` stays refused at
`Q622` (`QCore.MutexSyncKinds.Ground.blockingWait`).

This module models the checkable two-phase atomic wait discipline over
`QCore.Concurrency.MutexInvariant` without modifying its existing `Event`
inductive or any existing theorem:

* **Phase 1 (Release)**: requires `task` to be active, `mutex` to be live
  (not destroyed and present in `s.mutexes`), and `oldGuard` to be an active,
  closed, borrow-free guard held by `task` on `mutex`. Releases `oldGuard`,
  retiring every guard-scoped fact and borrow of the pre-wait section.
* **Phase 2 (Fresh Acquire)**: acquires `mutex` under `newGuard`, which must
  never have been minted before (`!s.mintedGuards.contains newGuard`).

## Proved properties

1. **Wait with an active borrow is refused** (plus refusals for open
   invariant, wrong mutex, wrong task affinity, dead old guard, inactive task,
   destroyed mutex, and non-fresh new guard).
2. **Reusing the pre-wait guard after wait is refused**: once `oldGuard` is
   minted before wait and wait succeeds, `oldGuard` is absent from `next.guards`,
   so every subsequent read, write, open, unlock, errorExit, or borrow through
   `oldGuard` is refused (`= none`).
3. **A valid wait with a fresh guard preserves the mutex invariant**:
   `authorityTotal` and `holdings` are unchanged, `protectorOf` is unchanged,
   and `newGuard` is minted as a closed, borrow-free, fact-free guard on `mutex`.
4. **Pre-wait section facts are cleared across wait**: `newGuard` carries no
   facts, and any fact held only by `oldGuard` is unusable (`canUseFact = false`,
   `step next (.useFact task fact) = none`) after wait.
5. **Decision-vector binding**: `condvarWaitAdmitted` is bound to
   `qcore_core::mutex_condvar_wait::condvar_wait_admitted` by
   `crates/qcore-core/tests/vectors/mutex_condvar_wait.vectors.json`.
-/

namespace QCore.MutexCondvarWait

open QCore.Concurrency.MutexInvariant

/-! ## 1. Pure precondition decision table -/

/-- Pure precondition table bound to Rust via decision vectors. -/
def condvarWaitAdmitted
    (taskLive mutexLive mutexDestroyed
     oldGuardLive oldGuardHeldByTask oldGuardOnTargetMutex
     oldGuardClosed oldGuardBorrowFree newGuardFresh : Bool) : Bool :=
  taskLive && mutexLive && !mutexDestroyed &&
    oldGuardLive && oldGuardHeldByTask && oldGuardOnTargetMutex &&
    oldGuardClosed && oldGuardBorrowFree && newGuardFresh

/-! ## 2. Two-phase atomic wait guard, effect, and step -/

/-- Preconditions for a two-phase atomic condition-variable wait:
1. `task` is active;
2. `mutex` is live (not destroyed and present);
3. `oldGuard` is live, held by `task`, attached to `mutex`, closed, and borrow-free;
4. `newGuard` has never been minted before. -/
def canCondvarWait (s : State) (task : TaskId) (mutex : MutexId)
    (oldGuard newGuard : GuardId) : Bool :=
  s.act task &&
    !s.destroyedMutexes.contains mutex &&
    s.mutexSat mutex (fun _ => true) &&
    s.guardSat oldGuard (fun g =>
      g.holder == task && g.mutex == mutex && g.phase == .closed && g.borrows.isEmpty) &&
    !s.mintedGuards.contains newGuard

/-- Two-phase atomic effect: release `oldGuard` (retiring its facts and
borrows), then acquire `mutex` under the fresh `newGuard`. -/
def condvarWaitEffect (s : State) (task : TaskId) (mutex : MutexId)
    (oldGuard newGuard : GuardId) : State :=
  lockEffect (releaseEffect s task oldGuard) task mutex newGuard

/-- Atomic condition-variable wait transition. -/
def stepCondvarWait (s : State) (task : TaskId) (mutex : MutexId)
    (oldGuard newGuard : GuardId) : Option State :=
  if canCondvarWait s task mutex oldGuard newGuard then
    some (condvarWaitEffect s task mutex oldGuard newGuard)
  else
    none

/-- Run `pre`, then a two-phase `stepCondvarWait`, then `post`. -/
def runWithCondvarWait (s : State) (pre : List Event)
    (task : TaskId) (mutex : MutexId) (oldGuard newGuard : GuardId)
    (post : List Event) : Option State :=
  (run s pre).bind fun mid =>
    (stepCondvarWait mid task mutex oldGuard newGuard).bind fun afterWait =>
      run afterWait post

/-! ## 3. Requirement (a): wait with an active borrow (and other Phase-1
precondition violations) is refused -/

/-- A wait attempted while `oldGuard` still has an active borrow is refused. -/
theorem wait_with_active_borrow_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {gr : GuardRecord}
    {b : BorrowId} {bs : List BorrowId}
    (gfound : s.guardOf oldGuard = some gr)
    (hasBorrow : gr.borrows = b :: bs) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hguard : s.guardSat oldGuard (fun g =>
      g.holder == task && g.mutex == mutex && g.phase == .closed && g.borrows.isEmpty) = false := by
    simp [State.guardSat, gfound, hasBorrow]
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, hguard, Bool.and_false, Bool.false_and]
  simp [stepCondvarWait, hcan]

/-- A wait attempted while `oldGuard`'s invariant is still open is refused. -/
theorem wait_with_open_invariant_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {gr : GuardRecord}
    (gfound : s.guardOf oldGuard = some gr)
    (isOpen : gr.phase = .opened) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hguard : s.guardSat oldGuard (fun g =>
      g.holder == task && g.mutex == mutex && g.phase == .closed && g.borrows.isEmpty) = false := by
    simp [State.guardSat, gfound, isOpen]
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, hguard, Bool.and_false, Bool.false_and]
  simp [stepCondvarWait, hcan]

/-- A wait naming a mutex different from `oldGuard`'s mutex is refused. -/
theorem wait_with_wrong_mutex_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {gr : GuardRecord}
    (gfound : s.guardOf oldGuard = some gr)
    (wrongMutex : gr.mutex ≠ mutex) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hneq : (gr.mutex == mutex) = false := beq_false_of_ne wrongMutex
  have hguard : s.guardSat oldGuard (fun g =>
      g.holder == task && g.mutex == mutex && g.phase == .closed && g.borrows.isEmpty) = false := by
    simp [State.guardSat, gfound, hneq]
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, hguard, Bool.and_false, Bool.false_and]
  simp [stepCondvarWait, hcan]

/-- A wait attempted by a task that does not hold `oldGuard` is refused. -/
theorem wait_with_wrong_task_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {gr : GuardRecord}
    (gfound : s.guardOf oldGuard = some gr)
    (wrongTask : gr.holder ≠ task) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hneq : (gr.holder == task) = false := beq_false_of_ne wrongTask
  have hguard : s.guardSat oldGuard (fun g =>
      g.holder == task && g.mutex == mutex && g.phase == .closed && g.borrows.isEmpty) = false := by
    simp [State.guardSat, gfound, hneq]
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, hguard, Bool.and_false, Bool.false_and]
  simp [stepCondvarWait, hcan]

/-- A wait with a dead or unminted `oldGuard` is refused. -/
theorem wait_with_dead_guard_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (dead : s.guardOf oldGuard = none) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hguard : s.guardSat oldGuard (fun g =>
      g.holder == task && g.mutex == mutex && g.phase == .closed && g.borrows.isEmpty) = false := by
    simp [State.guardSat, dead]
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, hguard, Bool.and_false, Bool.false_and]
  simp [stepCondvarWait, hcan]

/-- A wait by an inactive task is refused. -/
theorem wait_with_inactive_task_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (inactive : s.act task = false) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  simp [stepCondvarWait, canCondvarWait, inactive]

/-- A wait on a destroyed mutex generation is refused. -/
theorem wait_with_destroyed_mutex_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (destroyed : s.destroyedMutexes.contains mutex = true) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, destroyed, Bool.not_true, Bool.and_false, Bool.false_and]
  simp [stepCondvarWait, hcan]

/-- A wait supplying a previously-minted `newGuard` is refused. -/
theorem wait_with_non_fresh_guard_refused {s : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (notFresh : s.mintedGuards.contains newGuard = true) :
    stepCondvarWait s task mutex oldGuard newGuard = none := by
  have hcan : canCondvarWait s task mutex oldGuard newGuard = false := by
    simp only [canCondvarWait, notFresh, Bool.not_true, Bool.and_false]
  simp [stepCondvarWait, hcan]

/-! ## 4. Requirement (b): reusing the pre-wait guard after wait is refused -/

private theorem find?_filter_ne_none (gs : List GuardRecord) (oldGuard : GuardId) :
    (gs.filter (fun r => r.id != oldGuard)).find? (fun r => r.id == oldGuard) = none := by
  induction gs with
  | nil => rfl
  | cons g rest ih =>
      simp only [List.filter_cons]
      by_cases h : g.id == oldGuard
      · have hne : (g.id != oldGuard) = false := by simp [bne, h]
        simp [hne, ih]
      · have hne : (g.id != oldGuard) = true := by simp [bne, h]
        simp [hne, h, ih]

/-- After an admitted wait where `oldGuard` was already minted (hence
`newGuard ≠ oldGuard`), `oldGuard` is absent from `next.guards`. -/
theorem old_guard_absent_after_wait {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    next.guardOf oldGuard = none := by
  unfold stepCondvarWait at accepted
  split at accepted
  · rename_i hcan
    have hfresh : s.mintedGuards.contains newGuard = false := by
      simp only [canCondvarWait, Bool.and_eq_true, Bool.not_eq_true'] at hcan
      exact hcan.2
    have hne : (newGuard == oldGuard) = false := by
      cases h : (newGuard == oldGuard)
      · rfl
      · have heq : newGuard = oldGuard := eq_of_beq h
        subst heq
        rw [oldMinted] at hfresh
        contradiction
    have hnext : next = condvarWaitEffect s task mutex oldGuard newGuard :=
      (Option.some.inj accepted).symm
    rw [hnext]
    simp only [condvarWaitEffect, lockEffect, releaseEffect, State.guardOf,
      List.find?_cons, hne]
    exact find?_filter_ne_none s.guards oldGuard
  · contradiction

theorem stale_old_guard_access_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {f : Footprint} {kind : AccessKind}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    step next (.access task f kind (some oldGuard)) = none := by
  have habs := old_guard_absent_after_wait accepted oldMinted
  simp [step, canAccessGuarded, State.guardSat, habs]

theorem stale_old_guard_open_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    step next (.openInvariant task oldGuard) = none := by
  have habs := old_guard_absent_after_wait accepted oldMinted
  simp [step, canOpen, State.guardSat, habs]

theorem stale_old_guard_unlock_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    step next (.unlock task oldGuard) = none := by
  have habs := old_guard_absent_after_wait accepted oldMinted
  simp [step, canRelease, State.guardSat, habs]

theorem stale_old_guard_error_exit_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    step next (.errorExit task oldGuard) = none := by
  have habs := old_guard_absent_after_wait accepted oldMinted
  simp [step, canRelease, State.guardSat, habs]

theorem stale_old_guard_borrow_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {f : Footprint} {b : BorrowId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    step next (.borrowUnderGuard task oldGuard f b) = none := by
  have habs := old_guard_absent_after_wait accepted oldMinted
  simp [step, canBorrow, State.guardSat, habs]

/-- Combined refusal: after an admitted wait, reusing `oldGuard` for read,
write, openInvariant, unlock, errorExit, or borrow is refused. -/
theorem stale_old_guard_reuse_refused {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {f : Footprint} {b : BorrowId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (oldMinted : s.mintedGuards.contains oldGuard = true) :
    step next (.access task f .read (some oldGuard)) = none ∧
      step next (.access task f .write (some oldGuard)) = none ∧
      step next (.openInvariant task oldGuard) = none ∧
      step next (.unlock task oldGuard) = none ∧
      step next (.errorExit task oldGuard) = none ∧
      step next (.borrowUnderGuard task oldGuard f b) = none := by
  exact ⟨
    stale_old_guard_access_refused accepted oldMinted,
    stale_old_guard_access_refused accepted oldMinted,
    stale_old_guard_open_refused accepted oldMinted,
    stale_old_guard_unlock_refused accepted oldMinted,
    stale_old_guard_error_exit_refused accepted oldMinted,
    stale_old_guard_borrow_refused accepted oldMinted
  ⟩

/-! ## 5. Requirement (c): a valid wait with a fresh guard preserves the mutex
invariant -/

theorem condvar_wait_preserves_holdings {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next) :
    next.holdings = s.holdings := by
  unfold stepCondvarWait at accepted
  split at accepted
  · have hnext : next = condvarWaitEffect s task mutex oldGuard newGuard :=
      (Option.some.inj accepted).symm
    rw [hnext]
    rfl
  · contradiction

/-- Parked and task authority total is conserved across a condition-variable wait. -/
theorem condvar_wait_preserves_authority {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next) :
    next.authorityTotal = s.authorityTotal := by
  unfold State.authorityTotal
  rw [condvar_wait_preserves_holdings accepted]

private theorem map_preserves_protector (ms : List MutexRecord) (f : Footprint)
    (upd : MutexRecord → MutexRecord)
    (hid : ∀ r, (upd r).id = r.id)
    (hprot : ∀ r, (upd r).protects = r.protects) :
    ((ms.map upd).find? (fun r => r.protects.any (fun d => d.overlaps f))).map (fun r => r.id) =
      (ms.find? (fun r => r.protects.any (fun d => d.overlaps f))).map (fun r => r.id) := by
  induction ms with
  | nil => rfl
  | cons m rest ih =>
      simp only [List.map_cons, List.find?_cons, hprot m]
      split
      · simp [hid m]
      · exact ih

/-- Protected-footprint ownership (`protectorOf`) is preserved across wait. -/
theorem condvar_wait_preserves_protector {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (f : Footprint) :
    next.protectorOf f = s.protectorOf f := by
  unfold stepCondvarWait at accepted
  split at accepted
  · have hnext : next = condvarWaitEffect s task mutex oldGuard newGuard :=
      (Option.some.inj accepted).symm
    rw [hnext]
    unfold State.protectorOf condvarWaitEffect lockEffect releaseEffect
    simp only
    rw [map_preserves_protector _ f _ (by intro r; split <;> rfl) (by intro r; split <;> rfl)]
    rw [map_preserves_protector _ f _ (by intro r; split <;> rfl) (by intro r; split <;> rfl)]
  · contradiction

/-- A valid wait mints `newGuard` as an active, closed, borrow-free, fact-free
guard on `mutex` and records `newGuard` in `mintedGuards`. -/
theorem condvar_wait_mints_fresh_guard {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next) :
    next.guardOf newGuard = some {
        id := newGuard, mutex := mutex, holder := task,
        phase := .closed, borrows := [], facts := [], written := []
      } ∧
      next.mintedGuards.contains newGuard = true := by
  unfold stepCondvarWait at accepted
  split at accepted
  · have hnext : next = condvarWaitEffect s task mutex oldGuard newGuard :=
      (Option.some.inj accepted).symm
    rw [hnext]
    simp [condvarWaitEffect, lockEffect, releaseEffect, State.guardOf]
  · contradiction

/-! ## 6. Requirement (d): pre-wait section facts are cleared across wait -/

/-- The fresh post-wait guard starts with an empty fact set. -/
theorem new_guard_has_no_facts_after_wait {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {gr : GuardRecord}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (found : next.guardOf newGuard = some gr) :
    gr.facts = [] := by
  have hm := (condvar_wait_mints_fresh_guard accepted).1
  rw [hm] at found
  cases Option.some.inj found
  rfl

private theorem filter_guards_no_fact (gs : List GuardRecord) (oldGuard : GuardId)
    (task : TaskId) (fact : FactId)
    (onlyOld : ∀ g ∈ gs, g.id ≠ oldGuard → g.holder = task → g.keeps fact = false) :
    (gs.filter (fun r => r.id != oldGuard)).any (fun g => g.holder == task && g.keeps fact) =
      false := by
  induction gs with
  | nil => rfl
  | cons g rest ih =>
      simp only [List.filter_cons]
      by_cases h : g.id == oldGuard
      · have hne : (g.id != oldGuard) = false := by simp [bne, h]
        simp only [hne, Bool.false_eq_true, ↓reduceIte]
        exact ih (fun x hx => onlyOld x (List.mem_cons_of_mem _ hx))
      · have hne : (g.id != oldGuard) = true := by simp [bne, h]
        simp only [hne, ↓reduceIte, List.any_cons, Bool.or_eq_false_iff]
        constructor
        · by_cases hhold : g.holder == task
          · have hheq : g.holder = task := eq_of_beq hhold
            have hgid : g.id ≠ oldGuard := by
              intro heq
              subst heq
              simp at h
            have hkf := onlyOld g (List.mem_cons_self) hgid hheq
            simp [hhold, hkf]
          · simp [hhold]
        · exact ih (fun x hx => onlyOld x (List.mem_cons_of_mem _ hx))

/-- Any fact belonging solely to the pre-wait guard `oldGuard` is cleared
across wait and cannot be used afterward (`step next (.useFact task fact) = none`). -/
theorem pre_wait_facts_cleared_across_wait {s next : State} {task : TaskId}
    {mutex : MutexId} {oldGuard newGuard : GuardId} {fact : FactId}
    (accepted : stepCondvarWait s task mutex oldGuard newGuard = some next)
    (onlyOld : ∀ g ∈ s.guards, g.id ≠ oldGuard → g.holder = task → g.keeps fact = false) :
    step next (.useFact task fact) = none := by
  unfold stepCondvarWait at accepted
  split at accepted
  · have hnext : next = condvarWaitEffect s task mutex oldGuard newGuard :=
      (Option.some.inj accepted).symm
    rw [hnext]
    have hrest := filter_guards_no_fact s.guards oldGuard task fact onlyOld
    have hany : (condvarWaitEffect s task mutex oldGuard newGuard).guards.any
        (fun g => g.holder == task && g.keeps fact) = false := by
      simp only [condvarWaitEffect, lockEffect, releaseEffect, List.any_cons,
        GuardRecord.keeps, List.any_nil, Bool.and_false, Bool.false_or]
      exact hrest
    simp [step, canUseFact, hany]
  · contradiction

/-! ## 7. Executable witnesses -/

private def sampleFootprint : Footprint := { resource := 1, start := 0, stop := 16 }

private def sampleInitState : State :=
  { activeTasks := [0]
    holdings := [{ custodian := .task 0, footprint := sampleFootprint, share := fullAccess }]
    custody := [(1, 0)] }

private def samplePrefix : List Event :=
  [ .createMutex 0 1 [sampleFootprint] 100
  , .lock 0 1 10
  , .openInvariant 0 10
  , .access 0 sampleFootprint .write (some 10)
  , .closeInvariant 0 10 100
  , .assertFact 0 10 sampleFootprint 50 ]

theorem witness_valid_condvar_wait_succeeds :
    (runWithCondvarWait sampleInitState samplePrefix 0 1 10 11
      [ .access 0 sampleFootprint .read (some 11)
      , .openInvariant 0 11
      , .access 0 sampleFootprint .write (some 11)
      , .closeInvariant 0 11 100
      , .unlock 0 11
      , .destroyMutex 0 1 ]).isSome = true := by
  decide

theorem witness_wait_with_borrow_fails :
    runWithCondvarWait sampleInitState
      (samplePrefix ++ [.borrowUnderGuard 0 10 sampleFootprint 7])
      0 1 10 11 [.unlock 0 11] = none := by
  decide

theorem witness_post_wait_old_guard_access_fails :
    runWithCondvarWait sampleInitState samplePrefix 0 1 10 11
      [.access 0 sampleFootprint .read (some 10), .unlock 0 11] = none := by
  decide

theorem witness_post_wait_stale_fact_fails :
    runWithCondvarWait sampleInitState samplePrefix 0 1 10 11
      [.useFact 0 50, .unlock 0 11] = none := by
  decide

end QCore.MutexCondvarWait
