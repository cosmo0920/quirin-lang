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
# Fail-closed mutex and thread-identity sync boundary (`RSCM-MUTEX-THREAD-IDENTITY-SYNC`)

Formalizes the fail-closed conformance boundary for card
**RSCM-MUTEX-THREAD-IDENTITY-SYNC** (mutex lock/unlock/init/destroy roles and
thread-identity calls `pthread_self`/`pthread_equal` vs. declared
`resource_thread_sync` operations):

1. **Closed `resource_thread_sync` vocabulary (`SyncCallKind`,
   `threadSyncRoleAdmitted`)**:
   * Only the six census-bound operations (`cond_wait`, `cond_timedwait`,
     `cond_signal`, `cond_init`, `cond_destroy`, `join`) are admitted as
     `resource_thread_sync` roles.
   * Mutex operations (`pthread_mutex_lock`, `pthread_mutex_unlock`,
     `pthread_mutex_init`, `pthread_mutex_destroy`), thread-identity operations
     (`pthread_self`, `pthread_equal`), and constraint-27-refused broadcast
     (`pthread_cond_broadcast`) are not admitted as `resource_thread_sync`
     roles.
2. **Fail-closed contract, liveness, and census-discharge boundary
   (`callSiteVerdict`, `blockVerdict`)**:
   * An uncontracted mutex or thread-identity call always produces
     `Verdict.unknown` (never `Verdict.safe`), even when surrounding heap
     allocations are balanced.
   * A `resource_thread_sync` call without run-wide census discharge
     (`discharged = false`) always produces `Verdict.unknown` (never
     `Verdict.safe`).
   * A contracted `resource_borrowed` mutex call on an already released
     heap-allocated mutex produces `Verdict.unsafe_` (`UseAfterRelease`, never
     `Verdict.safe`).
   * Contracted `resource_borrowed` mutex lock/unlock or thread-identity calls
     never discharge a leaked heap allocation (`blockVerdict` stays
     `Verdict.unsafe_`, never `Verdict.safe`).
   * Contracted `resource_borrowed` mutex lock/unlock (and thread-identity)
     calls on live/stack storage around a balanced `q_alloc`/`q_free` certify
     `Verdict.safe`.
3. **Lock/unlock pair composition (`lockUnlockPairVerdict`)**:
   * A lock/unlock pair certifies `Verdict.safe` if and only if both calls are
     soundly contracted on live/stack storage and the enclosed heap custody is
     balanced.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (`thread_sync_clause`)
* `crates/qcore-c-gateway/src/condvar_census/declared_roles.rs` (`ThreadSyncRoles`)
* `crates/qcore-c-gateway/src/legacy_literal_premise.rs` (`thread_sync` refusal)
* `crates/qcore-c-gateway/src/sync_run_facts.rs` (`RunSyncFacts`)
* `crates/qcore-c-gateway/tests/rscm_mutex_thread_identity_sync.rs`
-/

namespace QCore.RscmMutexThreadIdentitySync

/-! ## 1. Sync operation kinds and closed `resource_thread_sync` vocabulary -/

/-- Synchronization and thread-identity call kinds considered by card
    `RSCM-MUTEX-THREAD-IDENTITY-SYNC`. -/
inductive SyncCallKind where
  /-- `pthread_cond_wait` (`resource_thread_sync(..., cond_wait)`). -/
  | condWait
  /-- `pthread_cond_timedwait` (`resource_thread_sync(..., cond_timedwait)`). -/
  | condTimedWait
  /-- `pthread_cond_signal` (`resource_thread_sync(..., cond_signal)`). -/
  | condSignal
  /-- `pthread_cond_init` (`resource_thread_sync(..., cond_init)`). -/
  | condInit
  /-- `pthread_cond_destroy` (`resource_thread_sync(..., cond_destroy)`). -/
  | condDestroy
  /-- `pthread_join` / `thrd_join` (`resource_thread_sync(..., join)`). -/
  | join
  /-- `pthread_mutex_lock`. -/
  | mutexLock
  /-- `pthread_mutex_unlock`. -/
  | mutexUnlock
  /-- `pthread_mutex_init`. -/
  | mutexInit
  /-- `pthread_mutex_destroy`. -/
  | mutexDestroy
  /-- `pthread_self`. -/
  | threadSelf
  /-- `pthread_equal`. -/
  | threadEqual
  /-- `pthread_cond_broadcast` (kept refused by constraint 27). -/
  | condBroadcast
  deriving DecidableEq, Repr

/-- Whether `k` is admitted as a `resource_thread_sync` role in the contract
    loader and `ThreadSyncRoles`. -/
def threadSyncRoleAdmitted : SyncCallKind → Bool
  | .condWait => true
  | .condTimedWait => true
  | .condSignal => true
  | .condInit => true
  | .condDestroy => true
  | .join => true
  | .mutexLock => false
  | .mutexUnlock => false
  | .mutexInit => false
  | .mutexDestroy => false
  | .threadSelf => false
  | .threadEqual => false
  | .condBroadcast => false

/-- Whether `k` is a mutex lifecycle/locking operation. -/
def isMutexOp : SyncCallKind → Bool
  | .mutexLock | .mutexUnlock | .mutexInit | .mutexDestroy => true
  | _ => false

/-- Whether `k` is a thread-identity operation (`pthread_self`, `pthread_equal`). -/
def isThreadIdentityOp : SyncCallKind → Bool
  | .threadSelf | .threadEqual => true
  | _ => false

theorem mutex_ops_not_thread_sync_role (k : SyncCallKind) (h : isMutexOp k = true) :
    threadSyncRoleAdmitted k = false := by
  cases k <;> simp_all [isMutexOp, threadSyncRoleAdmitted]

theorem thread_identity_ops_not_thread_sync_role (k : SyncCallKind)
    (h : isThreadIdentityOp k = true) :
    threadSyncRoleAdmitted k = false := by
  cases k <;> simp_all [isThreadIdentityOp, threadSyncRoleAdmitted]

theorem cond_broadcast_not_thread_sync_role :
    threadSyncRoleAdmitted .condBroadcast = false := rfl

theorem thread_sync_role_admitted_iff (k : SyncCallKind) :
    threadSyncRoleAdmitted k = true ↔
      k = .condWait ∨ k = .condTimedWait ∨ k = .condSignal ∨
      k = .condInit ∨ k = .condDestroy ∨ k = .join := by
  cases k <;> simp [threadSyncRoleAdmitted]

/-! ## 2. Verdict lattice and custody/contract boundary model -/

/-- Three-point verdict lattice (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join in the verdict lattice (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Contract standing of a mutex, thread-identity, or thread-sync callee. -/
inductive CalleeStanding where
  /-- No contract in force in the active `ResourceContracts` environment. -/
  | uncontracted
  /-- Contracted with `resource_borrowed` on all parameters and
      `resource_return_none()` (custody-only statement). -/
  | contractedBorrowed
  /-- Contracted with `requires resource_thread_sync(...)`; `discharged`
      records whether run-wide `RunSyncFacts` discharged every site of
      `(caller, callee)`. -/
  | contractedThreadSync (discharged : Bool)
  deriving DecidableEq, Repr

/-- Liveness state of the pointed-to mutex/sync storage at the call site
    (or scalar-only arguments for `pthread_self`/`pthread_equal`). -/
inductive MutexObjectState where
  /-- Live caller-owned stack/global/heap storage, or scalar-only arguments. -/
  | liveOrStack
  /-- Already released heap storage (`UseAfterRelease` on any borrowed use). -/
  | released
  deriving DecidableEq, Repr

/-- Heap custody balance of allocations in the enclosing function body. -/
inductive HeapBalance where
  /-- Every allocated object is released along all paths (e.g. `q_alloc` + `q_free`). -/
  | balanced
  /-- At least one allocated object is leaked on exit (`Leak`). -/
  | leaked
  deriving DecidableEq, Repr

/-- Verdict contributed by the enclosing function's heap balance. -/
def heapVerdict : HeapBalance → Verdict
  | .balanced => .safe
  | .leaked => .unsafe_

/-- Fail-closed verdict for a single mutex, thread-identity, or thread-sync call site. -/
def callSiteVerdict (standing : CalleeStanding) (obj : MutexObjectState) : Verdict :=
  match standing with
  | .uncontracted => .unknown
  | .contractedBorrowed =>
    match obj with
    | .liveOrStack => .safe
    | .released => .unsafe_
  | .contractedThreadSync false => .unknown
  | .contractedThreadSync true =>
    match obj with
    | .liveOrStack => .safe
    | .released => .unsafe_

/-- Verdict of a function body combining a call site with its heap custody balance. -/
def blockVerdict
    (standing : CalleeStanding)
    (obj : MutexObjectState)
    (heap : HeapBalance) : Verdict :=
  joinVerdict (callSiteVerdict standing obj) (heapVerdict heap)

/-- Verdict of a lock/unlock pair enclosing a heap custody block. -/
def lockUnlockPairVerdict
    (lockStanding : CalleeStanding)
    (lockObj : MutexObjectState)
    (unlockStanding : CalleeStanding)
    (unlockObj : MutexObjectState)
    (heap : HeapBalance) : Verdict :=
  joinVerdict
    (joinVerdict (callSiteVerdict lockStanding lockObj) (callSiteVerdict unlockStanding unlockObj))
    (heapVerdict heap)

/-! ## 3. Negative fail-closed boundary theorems -/

theorem uncontracted_call_is_unknown (obj : MutexObjectState) :
    callSiteVerdict .uncontracted obj = .unknown := rfl

theorem uncontracted_call_never_safe (obj : MutexObjectState) (heap : HeapBalance) :
    blockVerdict .uncontracted obj heap ≠ .safe := by
  cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]

theorem undischarged_thread_sync_is_unknown (obj : MutexObjectState) :
    callSiteVerdict (.contractedThreadSync false) obj = .unknown := rfl

theorem undischarged_thread_sync_never_safe (obj : MutexObjectState) (heap : HeapBalance) :
    blockVerdict (.contractedThreadSync false) obj heap ≠ .safe := by
  cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]

theorem released_mutex_borrowed_call_is_unsafe :
    callSiteVerdict .contractedBorrowed .released = .unsafe_ := rfl

theorem released_mutex_call_never_safe (standing : CalleeStanding) (heap : HeapBalance) :
    blockVerdict standing .released heap ≠ .safe := by
  cases standing with
  | uncontracted => cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]
  | contractedBorrowed => cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]
  | contractedThreadSync d =>
    cases d <;> cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]

theorem contracted_borrowed_does_not_discharge_leak (obj : MutexObjectState) :
    blockVerdict .contractedBorrowed obj .leaked = .unsafe_ := by
  cases obj <;> rfl

theorem leaked_heap_never_safe (standing : CalleeStanding) (obj : MutexObjectState) :
    blockVerdict standing obj .leaked ≠ .safe := by
  cases standing with
  | uncontracted => simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]
  | contractedBorrowed => cases obj <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]
  | contractedThreadSync d =>
    cases d <;> cases obj <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]

/-! ## 4. Positive controls and full characterization -/

theorem contracted_borrowed_balanced_certifies_safe :
    blockVerdict .contractedBorrowed .liveOrStack .balanced = .safe := rfl

theorem discharged_thread_sync_balanced_certifies_safe :
    blockVerdict (.contractedThreadSync true) .liveOrStack .balanced = .safe := rfl

theorem block_safe_iff
    (standing : CalleeStanding) (obj : MutexObjectState) (heap : HeapBalance) :
    blockVerdict standing obj heap = .safe ↔
      (standing = .contractedBorrowed ∨ standing = .contractedThreadSync true) ∧
      obj = .liveOrStack ∧
      heap = .balanced := by
  cases standing with
  | uncontracted =>
    cases obj <;> cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]
  | contractedBorrowed =>
    cases obj <;> cases heap <;> simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]
  | contractedThreadSync d =>
    cases d <;> cases obj <;> cases heap <;>
      simp [blockVerdict, callSiteVerdict, heapVerdict, joinVerdict]

/-! ## 5. Lock/unlock pair composition theorems -/

theorem joinVerdict_eq_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem uncontracted_lock_pair_never_safe
    (lockObj : MutexObjectState)
    (unlockStanding : CalleeStanding)
    (unlockObj : MutexObjectState)
    (heap : HeapBalance) :
    lockUnlockPairVerdict .uncontracted lockObj unlockStanding unlockObj heap ≠ .safe := by
  intro h
  rw [lockUnlockPairVerdict, joinVerdict_eq_safe_iff, joinVerdict_eq_safe_iff] at h
  exact (by simp [callSiteVerdict] : callSiteVerdict .uncontracted lockObj ≠ .safe) h.1.1

theorem uncontracted_unlock_pair_never_safe
    (lockStanding : CalleeStanding)
    (lockObj : MutexObjectState)
    (unlockObj : MutexObjectState)
    (heap : HeapBalance) :
    lockUnlockPairVerdict lockStanding lockObj .uncontracted unlockObj heap ≠ .safe := by
  intro h
  rw [lockUnlockPairVerdict, joinVerdict_eq_safe_iff, joinVerdict_eq_safe_iff] at h
  exact (by simp [callSiteVerdict] : callSiteVerdict .uncontracted unlockObj ≠ .safe) h.1.2

theorem contracted_lock_unlock_pair_with_leak_never_safe
    (lockObj unlockObj : MutexObjectState) :
    lockUnlockPairVerdict .contractedBorrowed lockObj .contractedBorrowed unlockObj .leaked ≠ .safe := by
  intro h
  rw [lockUnlockPairVerdict, joinVerdict_eq_safe_iff] at h
  exact (by simp [heapVerdict] : heapVerdict .leaked ≠ .safe) h.2

theorem contracted_lock_unlock_pair_balanced_certifies_safe :
    lockUnlockPairVerdict .contractedBorrowed .liveOrStack .contractedBorrowed .liveOrStack .balanced =
      .safe := rfl

end QCore.RscmMutexThreadIdentitySync
