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

/-! # Card CONF-13: the synchronization kinds `CheckedMutexInvariantV1` refuses

`CONF-MUTEX-SYNC-KINDS` asks, for each `UnsupportedSynchronization` kind,
either an admission (source form, checker rule, Lean theorem, sanitized
native run) or a refusal whose soundness reason is recorded in spec §L16.
This card keeps **every** kind refused and states the reason for each. This
module is the Lean half of that decision.

* §1. The nine kinds, the refusal **ground** of each, and the disposition,
  which is `refused` for every kind. `refusalGround` is the function
  `qcore_core::mutex_sync_kinds::refusal_ground` implements, bound to it by
  `crates/qcore-core/tests/vectors/mutex_sync_kinds.vectors.json`.
* §2. The **source forms**. `source.mutex.guard.v1` lowers two forms to a
  represented refusal: the unranked nested section (card `CT33-RANKS`) and,
  new here, `wait MUTEX with GUARD;`, a condition-variable wait. `formKind` is
  the frontend's table, bound by the same vector file, and every form lands
  on a refused kind.
* §3. A represented refusal refuses the **whole trace**: no prefix before it
  and no suffix after it can make the model accept a trace that carries one.
* §4. The model facts the grounds rest on. The model has **no blocking
  state**: a `Lock` of a generation some guard already holds is refused, not
  parked. That one fact is why a condition-variable wait (which blocks), a
  recursive re-acquisition (which re-enters a held generation) and a
  reader/writer lock (whose readers hold one generation together) have no
  reading in this model, and it is also why the model says nothing about
  deadlock: a state in which a task waits for a lock is not representable,
  so deadlock freedom is out of scope rather than proved. A wait's only
  checkable reading, release-then-fresh-acquire, needs a closed, borrow-free
  guard and mints a guard identity never used before.

## Not proved here

Deadlock freedom, under the rank discipline or otherwise; that the emitted C
realises any of these primitives; and the Lean-to-Rust correspondence, which
is maintained by review and the decision vectors (constraint 28). -/

namespace QCore.MutexSyncKinds

open QCore.Concurrency.MutexInvariant

/-! ## 1. Kinds, grounds and disposition -/

/-- `qcore_core::mutex_invariant::UnsupportedSynchronization`, constructor for
constructor. -/
inductive SyncKind where
  | conditionVariable
  | tryLock
  | timedLock
  | readerWriterLock
  | upgradeableGuard
  | nestedProtectingMutex
  | recursiveAcquisition
  | lockRankDeclaration
  | completionCapsuleComposition
  deriving DecidableEq, Repr

/-- Why a kind is refused rather than approximated. -/
inductive Ground where
  /-- The construct blocks until another task acts. The model has no blocking
  state (§4), and its only checkable reading needs a parent/child
  interleaving the mutex C backend does not render. -/
  | blockingWait
  /-- The construct's result is a run-time outcome. The source lowering
  produces one linear trace and the model has no branch, so the outcome the
  trace does not record would go unchecked. -/
  | outcomeBranch
  /-- The construct lets several guards hold one generation. A generation has
  one holder and parks one full share. -/
  | sharedHolders
  /-- The construct re-enters a generation its task already holds; the model
  refuses a `Lock` of a held generation (§4). -/
  | reentrantHolder
  /-- Nesting without a declared lock order: admitted only under the
  `CT33-RANKS` discipline, which is the order the core then checks. -/
  | undeclaredOrder
  /-- A rank that is dynamic, propagated through a call, or otherwise not a
  module-level constant the discipline can compare. -/
  | undecidableRank
  /-- Authority held by a completed, unjoined task: the mutex model has no
  completion capsule (`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`). -/
  | capsuleAuthority
  deriving DecidableEq, Repr

def refusalGround : SyncKind → Ground
  | .conditionVariable => .blockingWait
  | .tryLock => .outcomeBranch
  | .timedLock => .outcomeBranch
  | .readerWriterLock => .sharedHolders
  | .upgradeableGuard => .sharedHolders
  | .nestedProtectingMutex => .undeclaredOrder
  | .recursiveAcquisition => .reentrantHolder
  | .lockRankDeclaration => .undecidableRank
  | .completionCapsuleComposition => .capsuleAuthority

inductive Disposition where
  | admitted
  | refused
  deriving DecidableEq, Repr

/-- This card admits no kind. -/
def disposition (_ : SyncKind) : Disposition := .refused

theorem every_kind_is_refused (kind : SyncKind) : disposition kind = .refused := rfl

/-- Each ground is the reason of some kind: none is vacuous. -/
theorem every_ground_is_used (ground : Ground) : ∃ kind, refusalGround kind = ground := by
  cases ground
  · exact ⟨.conditionVariable, rfl⟩
  · exact ⟨.tryLock, rfl⟩
  · exact ⟨.readerWriterLock, rfl⟩
  · exact ⟨.recursiveAcquisition, rfl⟩
  · exact ⟨.nestedProtectingMutex, rfl⟩
  · exact ⟨.lockRankDeclaration, rfl⟩
  · exact ⟨.completionCapsuleComposition, rfl⟩

/-! ## 2. Source forms -/

/-- The `source.mutex.guard.v1` forms that lower to a represented refusal. -/
inductive SourceForm where
  /-- `with lock M as G { … }` nested in another section of an unranked
  module (card `CT33-RANKS`). -/
  | unrankedNestedSection
  /-- `wait MUTEX with GUARD;`: a condition-variable wait (card CONF-13).
  `wait MUTEX;` alone is waiter registration and is not this form. -/
  | waitWithGuard
  deriving DecidableEq, Repr

def formKind : SourceForm → SyncKind
  | .unrankedNestedSection => .nestedProtectingMutex
  | .waitWithGuard => .conditionVariable

/-- Every source form lowers to a refused kind: no form is admitted. -/
theorem every_source_form_lowers_to_a_refusal (form : SourceForm) :
    disposition (formKind form) = .refused := rfl

/-- The two forms name different kinds, so the lowering never conflates a
condition-variable wait with an unranked nesting. -/
theorem source_forms_are_distinguished : formKind .unrankedNestedSection ≠ formKind .waitWithGuard := by
  decide

/-! ## 3. A represented refusal refuses the whole trace -/

theorem run_append (s : State) (pre post : List Event) :
    run s (pre ++ post) = (run s pre).bind (fun mid => run mid post) := by
  induction pre generalizing s with
  | nil => rfl
  | cons event rest ih =>
      simp only [List.cons_append, run]
      cases step s event with
      | none => rfl
      | some next => exact ih next

/-- Whatever precedes or follows it, a trace carrying a represented refusal
is not accepted. -/
theorem an_unsupported_construct_refuses_the_whole_trace (s : State)
    (pre post : List Event) (task : TaskId) :
    run s (pre ++ Event.unsupportedConstruct task :: post) = none := by
  rw [run_append]
  cases run s pre with
  | none => rfl
  | some mid => rfl

/-! ## 4. The model facts behind the grounds -/

/-- **No blocking state.** A `Lock` of a generation some guard holds is
refused, whichever task holds it: the model never parks a task waiting for a
lock. This is the ground of `blockingWait`, `reentrantHolder` and
`sharedHolders`, and the reason deadlock freedom is out of scope here. -/
theorem lock_of_a_held_generation_is_refused {s : State} {task : TaskId}
    {mutex : MutexId} {guard held : GuardId} {record : MutexRecord}
    (found : s.mutexOf mutex = some record) (busy : record.holder = some held) :
    step s (.lock task mutex guard) = none := by
  have hsat : s.mutexSat mutex (fun r => r.holder == none) = false := by
    simp [State.mutexSat, found, busy]
  have refused : canLock s task mutex guard = false := by
    simp only [canLock, hsat, Bool.and_false, Bool.false_and]
  simp only [step, refused, Bool.false_eq_true, ↓reduceIte]

/-- A wait's only checkable reading is release-then-fresh-acquire, and that
reading is accepted only when the released guard is closed and borrow-free
and the reacquiring guard is an identity never minted before — so every fact
and borrow of the first section is gone after it. -/
theorem a_wait_read_as_release_then_acquire_needs_a_closed_guard
    {s s' : State} {task : TaskId} {guard fresh : GuardId} {mutex : MutexId}
    (accepted : run s [.unlock task guard, .lock task mutex fresh] = some s') :
    canRelease s task guard = true ∧ s.mintedGuards.contains fresh = false := by
  by_cases hr : canRelease s task guard = true
  · refine ⟨hr, ?_⟩
    by_cases hl : canLock (releaseEffect s task guard) task mutex fresh = true
    · simp only [canLock, Bool.and_eq_true, Bool.not_eq_true'] at hl
      exact hl.2
    · simp [run, step, hr, hl] at accepted
  · simp [run, step, hr] at accepted

end QCore.MutexSyncKinds
