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
# Unified Event-Loop & Coroutine Concurrency Refinement (`QCore.EventConcurrencyRefinement`)

Formal Lean 4 parity model for `qcore_core::event_concurrency_refinement::EventConcurrencyRefinementType`,
unifying **libevent**, **mk_core (`mk_event`)**, and **libco (`flb_coro`)** concurrency
over `RefinementBase` (`seat_lo..seat_hi ⊆ 0..seat_capacity`):

- Fail-closed verdict lattice (`safe < unknown < unsafe_`)
- Backend thread-safety distinction (`libevent` with `evthread_locked` vs `mk_core` single-thread)
- Bounded seat budget & registration custody (free while registered/poisoned on live loop -> `unsafe_`)
- Unmatched-removal poisoning (cleared only by loop destroy)
- `libco` strict OS-thread pinning (cross-thread switch/delete always `unsafe_`, even if synced)
- `libco` primary/running delete (`unsafe_`), destroyed resume (`unsafe_`), async-signal safety (`unsafe_`)
- Cooperative yield-point borrow invalidation (fail-closed `unknown` until re-validated)
-/

namespace QCore.EventConcurrencyRefinement

inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

inductive Violation where
  | none
  | useAfterRelease
  | danglingLoopHandle
  | unmatchedRemovalPoisoned
  | seatBudgetExhausted
  | crossThreadLoopRace
  | crossThreadCoroSwitch
  | deleteActiveOrPrimaryCoro
  | resumeDestroyedCoro
  | yieldInvalidatedBorrow
  | asyncSignalUnsafeCoroOp
  deriving DecidableEq, Repr

inductive EventBackendKind where
  | libevent (evthreadLocked : Bool)
  | mkCore
  | libco (mpTls : Bool)
  | composed (loopEvthreadLocked : Bool) (coroMpTls : Bool)
  deriving DecidableEq, Repr

def EventBackendKind.loopIsInternallyLocked : EventBackendKind → Bool
  | .libevent locked => locked
  | .mkCore => false
  | .libco _ => false
  | .composed locked _ => locked

inductive LoopLifecycleState where
  | live
  | destroyed
  | unknown
  deriving DecidableEq, Repr

inductive EventRegState where
  | unregistered
  | registeredSameLoop
  | registeredOtherLoop
  | poisoned
  | loopDangling
  | unknown
  deriving DecidableEq, Repr

inductive CoroLifecycleState where
  | primary
  | created
  | running
  | suspended
  | destroyed
  | unknown
  deriving DecidableEq, Repr

inductive ThreadAffinity where
  | singleThreadPinned
  | sameLoopThread
  | crossThreadSynced
  | crossThreadUnsynced
  | unknown
  deriving DecidableEq, Repr

inductive YieldBorrowState where
  | ownedByFrame
  | borrowedFresh
  | invalidatedAcrossYield
  | revalidated
  | unknown
  deriving DecidableEq, Repr

structure Decision where
  verdict : Verdict
  violation : Violation
  deriving DecidableEq, Repr

def checkLoopConcurrency (backend : EventBackendKind) (affinity : ThreadAffinity) : Decision :=
  match affinity with
  | .singleThreadPinned | .sameLoopThread | .crossThreadSynced => ⟨.safe, .none⟩
  | .crossThreadUnsynced =>
    if backend.loopIsInternallyLocked then ⟨.safe, .none⟩
    else ⟨.unsafe_, .crossThreadLoopRace⟩
  | .unknown => ⟨.unknown, .crossThreadLoopRace⟩

def checkOwnerFree (reg : EventRegState) (loop : LoopLifecycleState) : Decision :=
  match reg, loop with
  | .unregistered, _ => ⟨.safe, .none⟩
  | .registeredSameLoop, .live
  | .registeredOtherLoop, .live
  | .poisoned, .live => ⟨.unsafe_, .useAfterRelease⟩
  | _, .destroyed => ⟨.safe, .none⟩
  | _, _ => ⟨.unknown, .useAfterRelease⟩

def checkCoroSwitch (coro : CoroLifecycleState) (affinity : ThreadAffinity)
    (inSignalHandler : Bool) : Decision :=
  if inSignalHandler then ⟨.unsafe_, .asyncSignalUnsafeCoroOp⟩
  else match affinity with
    | .crossThreadUnsynced | .crossThreadSynced => ⟨.unsafe_, .crossThreadCoroSwitch⟩
    | .unknown => ⟨.unknown, .crossThreadCoroSwitch⟩
    | .singleThreadPinned | .sameLoopThread =>
      match coro with
      | .destroyed => ⟨.unsafe_, .resumeDestroyedCoro⟩
      | .unknown => ⟨.unknown, .resumeDestroyedCoro⟩
      | .primary | .created | .running | .suspended => ⟨.safe, .none⟩

def checkCoroDelete (coro : CoroLifecycleState) (affinity : ThreadAffinity) : Decision :=
  match affinity with
  | .crossThreadUnsynced | .crossThreadSynced => ⟨.unsafe_, .crossThreadCoroSwitch⟩
  | .unknown => ⟨.unknown, .crossThreadCoroSwitch⟩
  | .singleThreadPinned | .sameLoopThread =>
    match coro with
    | .primary | .running => ⟨.unsafe_, .deleteActiveOrPrimaryCoro⟩
    | .destroyed => ⟨.unsafe_, .useAfterRelease⟩
    | .created | .suspended => ⟨.safe, .none⟩
    | .unknown => ⟨.unknown, .deleteActiveOrPrimaryCoro⟩

def checkYieldBorrowUse : YieldBorrowState → Decision
  | .ownedByFrame | .borrowedFresh | .revalidated => ⟨.safe, .none⟩
  | .invalidatedAcrossYield | .unknown => ⟨.unknown, .yieldInvalidatedBorrow⟩

def borrowAfterYield : YieldBorrowState → YieldBorrowState
  | .borrowedFresh | .revalidated => .invalidatedAcrossYield
  | other => other

def checkSeatRegister (lo hi cap : Int) : Decision :=
  if hi < cap then ⟨.safe, .none⟩
  else if lo ≥ cap then ⟨.unsafe_, .seatBudgetExhausted⟩
  else ⟨.unknown, .seatBudgetExhausted⟩

/-! ## Core Soundness Theorems -/

theorem verdict_join_comm (a b : Verdict) : Verdict.join a b = Verdict.join b a := by
  cases a <;> cases b <;> rfl

theorem verdict_join_assoc (a b c : Verdict) :
    Verdict.join (Verdict.join a b) c = Verdict.join a (Verdict.join b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem verdict_join_unsafe_left (a : Verdict) : Verdict.join .unsafe_ a = .unsafe_ := by
  cases a <;> rfl

theorem verdict_join_unknown_never_safe (a : Verdict) : Verdict.join .unknown a ≠ .safe := by
  cases a <;> decide

theorem mk_core_cross_thread_unsynced_unsafe :
    (checkLoopConcurrency .mkCore .crossThreadUnsynced).verdict = .unsafe_ := rfl

theorem mk_core_channel_synced_safe :
    (checkLoopConcurrency .mkCore .crossThreadSynced).verdict = .safe := rfl

theorem libevent_evthread_locked_safe :
    (checkLoopConcurrency (.libevent true) .crossThreadUnsynced).verdict = .safe := rfl

theorem libevent_unlocked_cross_thread_unsafe :
    (checkLoopConcurrency (.libevent false) .crossThreadUnsynced).verdict = .unsafe_ := rfl

theorem free_registered_live_unsafe :
    (checkOwnerFree .registeredSameLoop .live).verdict = .unsafe_ := rfl

theorem free_poisoned_live_unsafe :
    (checkOwnerFree .poisoned .live).verdict = .unsafe_ := rfl

theorem free_after_loop_destroy_safe (r : EventRegState) :
    (checkOwnerFree r .destroyed).verdict = .safe := by
  cases r <;> rfl

theorem coro_cross_thread_switch_always_unsafe (c : CoroLifecycleState) (sig : Bool) :
    (checkCoroSwitch c .crossThreadSynced sig).verdict = .unsafe_ := by
  cases sig <;> rfl

theorem coro_signal_handler_switch_unsafe (c : CoroLifecycleState) (a : ThreadAffinity) :
    (checkCoroSwitch c a true).verdict = .unsafe_ := rfl

theorem coro_delete_primary_unsafe :
    (checkCoroDelete .primary .singleThreadPinned).verdict = .unsafe_ := rfl

theorem coro_delete_running_unsafe :
    (checkCoroDelete .running .singleThreadPinned).verdict = .unsafe_ := rfl

theorem coro_resume_destroyed_unsafe :
    (checkCoroSwitch .destroyed .singleThreadPinned false).verdict = .unsafe_ := rfl

theorem yield_invalidates_fresh_borrow :
    (checkYieldBorrowUse (borrowAfterYield .borrowedFresh)).verdict = .unknown := rfl

theorem yield_preserves_frame_owned :
    (checkYieldBorrowUse (borrowAfterYield .ownedByFrame)).verdict = .safe := rfl

theorem seat_budget_full_rejects_register (cap : Int) :
    (checkSeatRegister cap cap cap).verdict = .unsafe_ := by
  unfold checkSeatRegister
  have h1 : ¬ (cap < cap) := Int.lt_irrefl cap
  simp [h1]

end QCore.EventConcurrencyRefinement
