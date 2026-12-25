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
# Monkey/libevent Event-Loop Registration Custody & Channel Happens-Before Concurrency Model (Card U16)

Formalizes the two load-bearing halves of `mk_event` (`lib/monkey/mk_core/mk_event*.c`)
in Fluent Bit, matching `crates/qcore-contract/src/event_loop_concurrency.rs` and
single-sourced decision vectors at
`crates/qcore-c-gateway/tests/vectors/event_loop_concurrency.vectors.json`
(checked by `QCore.Vectors.EventLoopConcurrencyVectors`):

1. **Event-loop registration custody & bounded seat budget**:
   * Each event loop has a finite seat budget `capacity` (default `256`, matching
     `mk_event_loop_create(size)` / `evl->size` in Monkey) and `occupiedSeats`.
   * `mk_event_add(evl, fd, type, mask, &owner->event)` requires an available seat
     (`occupiedSeats < capacity`) to transition `owner` from `unregistered` to
     `registeredSameLoop` and increment `occupiedSeats`. When the seat budget is
     full (`occupiedSeats ≥ capacity`), `mk_event_add` fails without registering
     `owner`, keeping `owner` `unregistered` and preserving `occupiedSeats`.
   * `mk_event_del(evl, &owner->event)` transitions `registeredSameLoop` back to
     `unregistered` (decrementing `occupiedSeats`), is idempotent on
     `unregistered`, fails closed on a wrong loop (`registeredOtherLoop`), and
     reports `danglingLoopHandle` (`unsafe_`) if `evl` was already destroyed
     while `owner` was registered.
   * Freeing `owner` while registered on a live loop is `unsafe_`
     (`useAfterRelease` — `mk_event_wait`/`mk_event_foreach` will dereference
     freed `struct mk_event *`).
   * Freeing `owner` while `unregistered` is `safe`.
   * Freeing `owner` while registration or loop custody is `unknown` or
     `loopDangling` fails closed (`unknown`).
   * Destroying `evl` while `owner` is registered on `evl` transitions `owner`'s
     loop handle to `loopDangling`.

2. **Event-channel / pipe happens-before synchronization (`parallel-races`)**:
   * A channel write (`mk_pipe_w` / `mk_event_inject`) on thread `T1`
     synchronizes-with a matching channel wakeup/read (`mk_event_wait` +
     `mk_pipe_r`) on thread `T2`, establishing `HappensBefore`.
   * Two conflicting accesses (at least one write) to a shared location are
     `raceFree` (`safe`) iff ordered by `HappensBefore` or protected by a common
     lock; `dataRace` (`unsafe_`) when unordered and unprotected (including
     asymmetric startup-only pipe handoffs where teardown write is unordered, as
     in `flb_lib.c:924` vs `:983`); and `refuseUnknown` (`unknown`) when channel
     or lock identity is unknown.
-/

namespace QCore.EventLoopConcurrency

/-! ## 1. Verdicts, violations, and ordering -/

/-- Default finite seat budget for a Monkey event loop (`mk_event_loop_create(256)`). -/
def defaultEventLoopCapacity : Nat := 256

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Safety violation class for event-loop custody and channel concurrency. -/
inductive ViolationKind where
  | none
  | useAfterRelease
  | danglingLoopHandle
  | dataRace
  deriving DecidableEq, Repr

/-- Numeric rank of verdicts (`safe = 0 < unknown = 1 < unsafe_ = 2`). -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .unknown => 1
  | .unsafe_ => 2

/-- Severity ordering on verdicts (`safe ≤ unknown ≤ unsafe_`). -/
def verdictLe (a b : Verdict) : Bool :=
  verdictRank a ≤ verdictRank b

/-- Join of two verdicts under `safe < unknown < unsafe_`. -/
def verdictJoin (a b : Verdict) : Verdict :=
  match a, b with
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem default_capacity_is_256 : defaultEventLoopCapacity = 256 := rfl

theorem verdict_join_comm (a b : Verdict) : verdictJoin a b = verdictJoin b a := by
  cases a <;> cases b <;> rfl

theorem verdict_join_assoc (a b c : Verdict) :
    verdictJoin (verdictJoin a b) c = verdictJoin a (verdictJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem verdict_join_safe_left (a : Verdict) : verdictJoin .safe a = a := by
  cases a <;> rfl

theorem verdict_join_unsafe_left (a : Verdict) : verdictJoin .unsafe_ a = .unsafe_ := by
  cases a <;> rfl

/-! ## 2. Event-loop registration custody decision tables -/

/-- Abstract registration state of an owner's embedded `struct mk_event`
relative to a target event loop `evl`. -/
inductive RegState where
  | unregistered
  | registeredSameLoop
  | registeredOtherLoop
  | loopDangling
  | unknown
  deriving DecidableEq, Repr

/-- Abstract liveness state of an event loop `evl`. -/
inductive LoopState where
  | live
  | destroyed
  | unknown
  deriving DecidableEq, Repr

/-- Abstract seat-budget status of an event loop (`occupiedSeats < capacity` vs full). -/
inductive SeatStatus where
  | available
  | full
  | unknown
  deriving DecidableEq, Repr

/-- Event-loop custody operations modeled by `mk_event`. -/
inductive EventOp where
  | add
  | del
  | loopDestroy
  deriving DecidableEq, Repr

/-- Decision for freeing `owner` under `(RegState, LoopState)`. -/
inductive FreeDecision where
  | safe
  | unsafeUseAfterRelease
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Verdict projection of `FreeDecision`. -/
def FreeDecision.verdict : FreeDecision → Verdict
  | .safe => .safe
  | .unsafeUseAfterRelease => .unsafe_
  | .refuseUnknown => .unknown

/-- Violation projection of `FreeDecision`. -/
def FreeDecision.violation : FreeDecision → ViolationKind
  | .safe => .none
  | .unsafeUseAfterRelease => .useAfterRelease
  | .refuseUnknown => .none

/-- Fail-closed decision function for freeing an event owner, matching
`event_loop_concurrency::decide_free`. -/
def decideFree (reg : RegState) (loopState : LoopState) : FreeDecision :=
  match reg, loopState with
  | .unregistered, _ => .safe
  | .registeredSameLoop, .live => .unsafeUseAfterRelease
  | .registeredOtherLoop, .live => .unsafeUseAfterRelease
  | .registeredSameLoop, .destroyed => .refuseUnknown
  | .registeredOtherLoop, .destroyed => .refuseUnknown
  | .registeredSameLoop, .unknown => .refuseUnknown
  | .registeredOtherLoop, .unknown => .refuseUnknown
  | .loopDangling, _ => .refuseUnknown
  | .unknown, _ => .refuseUnknown

/-- Result of applying an `EventOp` to a `RegState` under a `SeatStatus`. -/
inductive TransitionDecision where
  | ok (next : RegState)
  | capacityFull (next : RegState)
  | unsafeViolation (next : RegState) (violation : ViolationKind)
  | refuseUnknown (next : RegState)
  deriving DecidableEq, Repr

/-- Next registration state after a transition decision. -/
def TransitionDecision.nextState : TransitionDecision → RegState
  | .ok next => next
  | .capacityFull next => next
  | .unsafeViolation next _ => next
  | .refuseUnknown next => next

/-- Verdict projection of `TransitionDecision`. -/
def TransitionDecision.verdict : TransitionDecision → Verdict
  | .ok _ => .safe
  | .capacityFull _ => .safe
  | .unsafeViolation _ _ => .unsafe_
  | .refuseUnknown _ => .unknown

/-- Violation projection of `TransitionDecision`. -/
def TransitionDecision.violation : TransitionDecision → ViolationKind
  | .ok _ => .none
  | .capacityFull _ => .none
  | .unsafeViolation _ v => v
  | .refuseUnknown _ => .none

/-- Fail-closed registration state transition function, matching
`event_loop_concurrency::decide_register_transition`. -/
def decideRegisterTransition
    (reg : RegState)
    (op : EventOp)
    (seats : SeatStatus) : TransitionDecision :=
  match reg, op, seats with
  | .unregistered, .add, .available => .ok .registeredSameLoop
  | .unregistered, .add, .full => .capacityFull .unregistered
  | .unregistered, .add, .unknown => .refuseUnknown .unknown
  | .registeredSameLoop, .add, _ => .refuseUnknown .registeredSameLoop
  | .registeredOtherLoop, .add, _ => .refuseUnknown .registeredOtherLoop
  | .loopDangling, .add, _ => .refuseUnknown .loopDangling
  | .unknown, .add, _ => .refuseUnknown .unknown
  | .unregistered, .del, _ => .ok .unregistered
  | .registeredSameLoop, .del, _ => .ok .unregistered
  | .registeredOtherLoop, .del, _ => .refuseUnknown .registeredOtherLoop
  | .loopDangling, .del, _ => .unsafeViolation .loopDangling .danglingLoopHandle
  | .unknown, .del, _ => .refuseUnknown .unknown
  | .unregistered, .loopDestroy, _ => .ok .unregistered
  | .registeredSameLoop, .loopDestroy, _ => .ok .loopDangling
  | .registeredOtherLoop, .loopDestroy, _ => .ok .registeredOtherLoop
  | .loopDangling, .loopDestroy, _ => .refuseUnknown .loopDangling
  | .unknown, .loopDestroy, _ => .refuseUnknown .unknown

/-! ### Registration custody decision-table theorems -/

theorem free_unregistered_is_safe (ls : LoopState) :
    decideFree .unregistered ls = .safe := by
  cases ls <;> rfl

theorem free_registered_same_live_is_uaf :
    decideFree .registeredSameLoop .live = .unsafeUseAfterRelease ∧
    (decideFree .registeredSameLoop .live).verdict = .unsafe_ ∧
    (decideFree .registeredSameLoop .live).violation = .useAfterRelease := by
  decide

theorem free_registered_other_live_is_uaf :
    decideFree .registeredOtherLoop .live = .unsafeUseAfterRelease ∧
    (decideFree .registeredOtherLoop .live).verdict = .unsafe_ ∧
    (decideFree .registeredOtherLoop .live).violation = .useAfterRelease := by
  decide

theorem free_unknown_reg_fails_closed (ls : LoopState) :
    decideFree .unknown ls = .refuseUnknown ∧
    (decideFree .unknown ls).verdict = .unknown := by
  cases ls <;> decide

theorem free_dangling_fails_closed (ls : LoopState) :
    decideFree .loopDangling ls = .refuseUnknown ∧
    (decideFree .loopDangling ls).verdict = .unknown := by
  cases ls <;> decide

theorem free_safe_iff_unregistered (reg : RegState) (ls : LoopState) :
    decideFree reg ls = .safe ↔ reg = .unregistered := by
  cases reg <;> cases ls <;> simp [decideFree]

theorem add_from_unregistered_available_registers :
    decideRegisterTransition .unregistered .add .available = .ok .registeredSameLoop := rfl

theorem add_from_unregistered_full_keeps_unregistered :
    decideRegisterTransition .unregistered .add .full = .capacityFull .unregistered ∧
    (decideRegisterTransition .unregistered .add .full).nextState = .unregistered ∧
    decideFree (decideRegisterTransition .unregistered .add .full).nextState .live = .safe := by
  decide

theorem add_from_unregistered_unknown_seats_fails_closed :
    decideRegisterTransition .unregistered .add .unknown = .refuseUnknown .unknown ∧
    (decideRegisterTransition .unregistered .add .unknown).verdict = .unknown := by
  decide

theorem del_from_registered_unregisters (seats : SeatStatus) :
    decideRegisterTransition .registeredSameLoop .del seats = .ok .unregistered := by
  cases seats <;> rfl

theorem del_from_unregistered_idempotent (seats : SeatStatus) :
    decideRegisterTransition .unregistered .del seats = .ok .unregistered := by
  cases seats <;> rfl

theorem del_from_other_loop_fails_closed (seats : SeatStatus) :
    decideRegisterTransition .registeredOtherLoop .del seats = .refuseUnknown .registeredOtherLoop ∧
    (decideRegisterTransition .registeredOtherLoop .del seats).verdict = .unknown := by
  cases seats <;> decide

theorem loop_destroy_registered_dangles (seats : SeatStatus) :
    decideRegisterTransition .registeredSameLoop .loopDestroy seats = .ok .loopDangling := by
  cases seats <;> rfl

theorem del_after_loop_destroy_is_dangling_violation (s1 s2 : SeatStatus) :
    let t1 := decideRegisterTransition .registeredSameLoop .loopDestroy s1
    let t2 := decideRegisterTransition t1.nextState .del s2
    t2 = .unsafeViolation .loopDangling .danglingLoopHandle ∧
    t2.verdict = .unsafe_ ∧
    t2.violation = .danglingLoopHandle := by
  cases s1 <;> cases s2 <;> decide

theorem add_then_del_then_free_is_safe (s2 : SeatStatus) :
    let t1 := decideRegisterTransition .unregistered .add .available
    let t2 := decideRegisterTransition t1.nextState .del s2
    t1.verdict = .safe ∧ t2.verdict = .safe ∧ decideFree t2.nextState .live = .safe := by
  cases s2 <;> decide

theorem add_then_free_is_uaf :
    let t1 := decideRegisterTransition .unregistered .add .available
    decideFree t1.nextState .live = .unsafeUseAfterRelease := by
  decide

theorem unknown_reg_never_transitions_safe (op : EventOp) (seats : SeatStatus) :
    (decideRegisterTransition .unknown op seats).verdict = .unknown := by
  cases op <;> cases seats <;> rfl

/-- Precision ordering on `RegState`: `.unregistered` is the safest known state,
`.unknown` is less precise than `.unregistered`, and registered states on a live
loop are strictly more severe under `decideFree`. -/
theorem free_verdict_monotone_unknown_ge_unregistered (ls : LoopState) :
    verdictLe (decideFree .unregistered ls).verdict (decideFree .unknown ls).verdict = true := by
  cases ls <;> rfl

theorem free_verdict_monotone_registered_live_ge_unknown :
    verdictLe (decideFree .unknown .live).verdict
      (decideFree .registeredSameLoop .live).verdict = true := by
  rfl

/-! ## 3. Channel / pipe happens-before race decision table -/

/-- Access pair kind to a shared memory location across two threads. -/
inductive AccessKind where
  | readRead
  | readWrite
  | writeRead
  | writeWrite
  deriving DecidableEq, Repr

/-- Two accesses conflict iff at least one is a write. -/
def AccessKind.isConflicting : AccessKind → Bool
  | .readRead => false
  | .readWrite => true
  | .writeRead => true
  | .writeWrite => true

/-- Whether two accesses are ordered by channel/pipe `HappensBefore`. -/
inductive ChannelOrderStatus where
  | ordered
  | unordered
  | unknown
  deriving DecidableEq, Repr

/-- Whether two accesses are protected by a common mutex/lock. -/
inductive LockStatus where
  | commonLock
  | noCommonLock
  | unknown
  deriving DecidableEq, Repr

/-- Decision for a pair of accesses under `(AccessKind, ChannelOrderStatus, LockStatus)`. -/
inductive RaceDecision where
  | raceFree
  | dataRace
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Verdict projection of `RaceDecision`. -/
def RaceDecision.verdict : RaceDecision → Verdict
  | .raceFree => .safe
  | .dataRace => .unsafe_
  | .refuseUnknown => .unknown

/-- Violation projection of `RaceDecision`. -/
def RaceDecision.violation : RaceDecision → ViolationKind
  | .raceFree => .none
  | .dataRace => .dataRace
  | .refuseUnknown => .none

/-- Fail-closed race decision function, matching
`event_loop_concurrency::decide_race`. -/
def decideRace
    (access : AccessKind)
    (channelOrder : ChannelOrderStatus)
    (lockStatus : LockStatus) : RaceDecision :=
  if !access.isConflicting then
    .raceFree
  else
    match channelOrder, lockStatus with
    | .ordered, _ => .raceFree
    | _, .commonLock => .raceFree
    | .unordered, .noCommonLock => .dataRace
    | .unknown, .noCommonLock => .refuseUnknown
    | .unordered, .unknown => .refuseUnknown
    | .unknown, .unknown => .refuseUnknown

/-! ### Race decision-table theorems -/

theorem read_read_always_race_free (ch : ChannelOrderStatus) (lk : LockStatus) :
    decideRace .readRead ch lk = .raceFree := by
  cases ch <;> cases lk <;> rfl

theorem ordered_channel_always_race_free (acc : AccessKind) (lk : LockStatus) :
    decideRace acc .ordered lk = .raceFree := by
  cases acc <;> cases lk <;> rfl

theorem common_lock_always_race_free (acc : AccessKind) (ch : ChannelOrderStatus) :
    decideRace acc ch .commonLock = .raceFree := by
  cases acc <;> cases ch <;> rfl

theorem conflicting_unordered_unlocked_is_data_race
    (acc : AccessKind) (h : acc.isConflicting = true) :
    decideRace acc .unordered .noCommonLock = .dataRace ∧
    (decideRace acc .unordered .noCommonLock).verdict = .unsafe_ ∧
    (decideRace acc .unordered .noCommonLock).violation = .dataRace := by
  cases acc <;> simp [AccessKind.isConflicting] at h <;> decide

theorem conflicting_unknown_channel_unlocked_fails_closed
    (acc : AccessKind) (h : acc.isConflicting = true) :
    decideRace acc .unknown .noCommonLock = .refuseUnknown ∧
    (decideRace acc .unknown .noCommonLock).verdict = .unknown := by
  cases acc <;> simp [AccessKind.isConflicting] at h <;> decide

theorem conflicting_unordered_unknown_lock_fails_closed
    (acc : AccessKind) (h : acc.isConflicting = true) :
    decideRace acc .unordered .unknown = .refuseUnknown ∧
    (decideRace acc .unordered .unknown).verdict = .unknown := by
  cases acc <;> simp [AccessKind.isConflicting] at h <;> decide

theorem conflicting_race_free_iff
    (acc : AccessKind) (h : acc.isConflicting = true)
    (ch : ChannelOrderStatus) (lk : LockStatus) :
    decideRace acc ch lk = .raceFree ↔ ch = .ordered ∨ lk = .commonLock := by
  cases acc <;> simp [AccessKind.isConflicting] at h <;>
    cases ch <;> cases lk <;> simp [decideRace, AccessKind.isConflicting]

/-- Severity monotonicity: replacing `.ordered` with `.unknown`, or `.unknown`
with `.unordered`, never decreases the verdict severity of `decideRace`. -/
def channelRank : ChannelOrderStatus → Nat
  | .ordered => 0
  | .unknown => 1
  | .unordered => 2

theorem decide_race_monotone_channel
    (acc : AccessKind) (c1 c2 : ChannelOrderStatus) (lk : LockStatus)
    (hle : channelRank c1 ≤ channelRank c2) :
    verdictLe (decideRace acc c1 lk).verdict (decideRace acc c2 lk).verdict = true := by
  cases acc <;> cases c1 <;> cases c2 <;> cases lk <;>
    simp [channelRank] at hle <;> rfl

/-- Severity monotonicity in lock status (`commonLock ≤ unknown ≤ noCommonLock`). -/
def lockRank : LockStatus → Nat
  | .commonLock => 0
  | .unknown => 1
  | .noCommonLock => 2

theorem decide_race_monotone_lock
    (acc : AccessKind) (ch : ChannelOrderStatus) (l1 l2 : LockStatus)
    (hle : lockRank l1 ≤ lockRank l2) :
    verdictLe (decideRace acc ch l1).verdict (decideRace acc ch l2).verdict = true := by
  cases acc <;> cases ch <;> cases l1 <;> cases l2 <;>
    simp [lockRank] at hle <;> rfl

/-! ## 4. Relational Happens-Before model for event channels / pipes -/

abbrev ThreadId := Nat
abbrev ChannelId := Nat
abbrev LocId := Nat

/-- Trace events for channel/pipe synchronization and shared memory accesses. -/
inductive SyncEvent where
  | channelSend (tid : ThreadId) (ch : ChannelId) (seq : Nat)
  | channelRecv (tid : ThreadId) (ch : ChannelId) (seq : Nat)
  | access (tid : ThreadId) (loc : LocId) (isWrite : Bool)
  deriving DecidableEq, Repr

/-- Executing thread of a `SyncEvent`. -/
def SyncEvent.thread : SyncEvent → ThreadId
  | .channelSend tid _ _ => tid
  | .channelRecv tid _ _ => tid
  | .access tid _ _ => tid

/-- Direct happens-before edge in a trace: either same-thread program order (`po`)
or matching channel send-to-recv synchronization (`sw`). -/
inductive DirectEdge (trace : List SyncEvent) : Nat → Nat → Prop where
  | po {i j : Nat} {ei ej : SyncEvent}
      (hlt : i < j)
      (hi : trace[i]? = some ei)
      (hj : trace[j]? = some ej)
      (hsame : ei.thread = ej.thread) :
      DirectEdge trace i j
  | sw {i j : Nat} {t1 t2 : ThreadId} {ch : ChannelId} {seq : Nat}
      (hlt : i < j)
      (hi : trace[i]? = some (.channelSend t1 ch seq))
      (hj : trace[j]? = some (.channelRecv t2 ch seq)) :
      DirectEdge trace i j

/-- Transitive happens-before relation over trace event indices. -/
inductive HappensBefore (trace : List SyncEvent) : Nat → Nat → Prop where
  | base {i j : Nat} : DirectEdge trace i j → HappensBefore trace i j
  | trans {i j k : Nat} :
      HappensBefore trace i j → HappensBefore trace j k → HappensBefore trace i k

theorem direct_edge_lt {trace : List SyncEvent} {i j : Nat}
    (h : DirectEdge trace i j) : i < j := by
  cases h with
  | po hlt _ _ _ => exact hlt
  | sw hlt _ _ => exact hlt

theorem happens_before_lt {trace : List SyncEvent} {i j : Nat}
    (h : HappensBefore trace i j) : i < j := by
  induction h with
  | base e => exact direct_edge_lt e
  | trans _ _ ih1 ih2 => exact Nat.lt_trans ih1 ih2

theorem happens_before_irrefl {trace : List SyncEvent} (i : Nat) :
    ¬ HappensBefore trace i i := by
  intro h
  exact Nat.lt_irrefl i (happens_before_lt h)

theorem happens_before_asym {trace : List SyncEvent} {i j : Nat}
    (h : HappensBefore trace i j) : ¬ HappensBefore trace j i := by
  intro hrev
  exact Nat.lt_irrefl i (Nat.lt_trans (happens_before_lt h) (happens_before_lt hrev))

theorem happens_before_trans {trace : List SyncEvent} {i j k : Nat}
    (h1 : HappensBefore trace i j) (h2 : HappensBefore trace j k) :
    HappensBefore trace i k :=
  .trans h1 h2

/-- Concrete ordered channel handoff trace:
T1 writes `loc`, sends on channel `ch`, T2 receives on `ch`, then T2 reads `loc`. -/
def orderedHandoffTrace (t1 t2 : ThreadId) (ch : ChannelId) (loc : LocId) : List SyncEvent :=
  [ .access t1 loc true
  , .channelSend t1 ch 0
  , .channelRecv t2 ch 0
  , .access t2 loc false
  ]

theorem ordered_channel_handoff_establishes_hb
    (t1 t2 : ThreadId) (ch : ChannelId) (loc : LocId) :
    HappensBefore (orderedHandoffTrace t1 t2 ch loc) 0 3 := by
  have e01 : DirectEdge (orderedHandoffTrace t1 t2 ch loc) 0 1 :=
    .po (by decide) rfl rfl rfl
  have e12 : DirectEdge (orderedHandoffTrace t1 t2 ch loc) 1 2 :=
    .sw (by decide) rfl rfl
  have e23 : DirectEdge (orderedHandoffTrace t1 t2 ch loc) 2 3 :=
    .po (by decide) rfl rfl rfl
  exact .trans (.trans (.base e01) (.base e12)) (.base e23)

theorem ordered_channel_handoff_is_race_free
    (t1 t2 : ThreadId) (ch : ChannelId) (loc : LocId) :
    HappensBefore (orderedHandoffTrace t1 t2 ch loc) 0 3 ∧
    decideRace .writeRead .ordered .noCommonLock = .raceFree := by
  exact ⟨ordered_channel_handoff_establishes_hb t1 t2 ch loc, rfl⟩

/-- Concrete asymmetric startup-only pipe handoff trace modeling `flb_lib.c:924`
vs `flb_lib.c:983`:
- Index 0: T1 sends startup pipe message on `ch`.
- Index 1: T2 receives startup pipe message on `ch`.
- Index 2: T2 reads shared field `loc` during worker execution.
- Index 3: T1 writes shared field `loc` during teardown with NO reverse channel
  synchronization from T2 back to T1.
When `t1 ≠ t2`, indices 2 and 3 are unordered in both directions. -/
def asymmetricTeardownTrace (t1 t2 : ThreadId) (ch : ChannelId) (loc : LocId) : List SyncEvent :=
  [ .channelSend t1 ch 0
  , .channelRecv t2 ch 0
  , .access t2 loc false
  , .access t1 loc true
  ]

theorem asymmetric_teardown_no_edge_2_3
    {t1 t2 : ThreadId} (hne : t1 ≠ t2) (ch : ChannelId) (loc : LocId) :
    ¬ DirectEdge (asymmetricTeardownTrace t1 t2 ch loc) 2 3 := by
  intro he
  cases he with
  | po _ hi hj hsame =>
      simp [asymmetricTeardownTrace] at hi hj
      subst hi
      subst hj
      simp [SyncEvent.thread] at hsame
      exact hne hsame.symm
  | sw _ hi _ =>
      simp [asymmetricTeardownTrace] at hi

theorem asymmetric_teardown_unordered
    {t1 t2 : ThreadId} (hne : t1 ≠ t2) (ch : ChannelId) (loc : LocId) :
    ¬ HappensBefore (asymmetricTeardownTrace t1 t2 ch loc) 2 3 ∧
    ¬ HappensBefore (asymmetricTeardownTrace t1 t2 ch loc) 3 2 := by
  constructor
  · intro hb
    have haux : ∀ a b, HappensBefore (asymmetricTeardownTrace t1 t2 ch loc) a b →
        a = 2 → b = 3 → False := by
      intro a b h
      induction h with
      | base e =>
          intro ha hb'
          subst ha
          subst hb'
          exact asymmetric_teardown_no_edge_2_3 hne ch loc e
      | @trans x y z h1 h2 _ _ =>
          intro hx hz
          subst hx
          subst hz
          have h1lt : 2 < y := happens_before_lt h1
          have h2lt : y < 3 := happens_before_lt h2
          omega
    exact haux 2 3 hb rfl rfl
  · intro hb
    have hlt := happens_before_lt hb
    omega

theorem asymmetric_teardown_is_data_race
    {t1 t2 : ThreadId} (hne : t1 ≠ t2) (ch : ChannelId) (loc : LocId) :
    ¬ HappensBefore (asymmetricTeardownTrace t1 t2 ch loc) 2 3 ∧
    ¬ HappensBefore (asymmetricTeardownTrace t1 t2 ch loc) 3 2 ∧
    decideRace .readWrite .unordered .noCommonLock = .dataRace := by
  have ⟨h1, h2⟩ := asymmetric_teardown_unordered hne ch loc
  exact ⟨h1, h2, rfl⟩

/-! ## 5. Operational state machine for bounded event-loop registration custody -/

abbrev LoopId := Nat
abbrev OwnerId := Nat

/-- Per-owner registration entry in the operational state machine. -/
inductive OwnerRegEntry where
  | unregistered
  | registered (evl : LoopId)
  | loopDangling
  | unknown
  deriving DecidableEq, Repr

/-- Operational state for tracking event-loop registration custody with a
bounded seat budget (`capacity`, default `256`, and `occupiedSeats`). -/
structure CustodyState where
  reg : OwnerId → OwnerRegEntry
  liveLoop : LoopId → Bool
  capacity : LoopId → Nat
  occupiedSeats : LoopId → Nat
  refused : Bool
  violated : Option ViolationKind

/-- Seat-budget invariant: no loop ever exceeds its finite seat capacity. -/
def seatBudgetInvariant (s : CustodyState) : Prop :=
  ∀ l : LoopId, s.occupiedSeats l ≤ s.capacity l

/-- Initial clean state with explicit per-loop capacity function. -/
def CustodyState.initWithCapacity (liveLoop : LoopId → Bool) (capacity : LoopId → Nat) :
    CustodyState :=
  { reg := fun _ => .unregistered
  , liveLoop := liveLoop
  , capacity := capacity
  , occupiedSeats := fun _ => 0
  , refused := false
  , violated := none
  }

/-- Initial clean state using the default Monkey event-loop capacity (`256` seats). -/
def CustodyState.init (liveLoop : LoopId → Bool) : CustodyState :=
  CustodyState.initWithCapacity liveLoop (fun _ => defaultEventLoopCapacity)

/-- Verdict of an operational custody state (`violated` dominates `refused`). -/
def CustodyState.verdict (s : CustodyState) : Verdict :=
  if s.violated.isSome then .unsafe_
  else if s.refused then .unknown
  else .safe

/-- Operational steps for event-loop registration custody. -/
inductive CustodyStep where
  | eventAdd (evl : LoopId) (owner : OwnerId)
  | eventDel (evl : LoopId) (owner : OwnerId)
  | loopDestroy (evl : LoopId)
  | ownerFree (owner : OwnerId)
  | markUnknown (owner : OwnerId)
  deriving DecidableEq, Repr

/-- Helper to update an owner's registration entry. -/
def updateReg (f : OwnerId → OwnerRegEntry) (owner : OwnerId) (entry : OwnerRegEntry) :
    OwnerId → OwnerRegEntry :=
  fun o => if o == owner then entry else f o

/-- Helper to update a loop's occupied seat count. -/
def updateSeats (f : LoopId → Nat) (evl : LoopId) (n : Nat) : LoopId → Nat :=
  fun l => if l == evl then n else f l

/-- Single operational step; once `violated` or `refused`, remains sticky.
`eventAdd` succeeds only when `occupiedSeats evl < capacity evl` (incrementing
`occupiedSeats evl`); when `occupiedSeats evl ≥ capacity evl` (full budget),
`eventAdd` fails without registering `owner` and preserves `occupiedSeats`.
`eventDel` on a registered owner decrements `occupiedSeats evl`. -/
def stepCustody (s : CustodyState) (op : CustodyStep) : CustodyState :=
  if s.violated.isSome || s.refused then
    s
  else
    match op with
    | .eventAdd evl owner =>
        if !s.liveLoop evl then
          { s with refused := true }
        else
          match s.reg owner with
          | .unregistered =>
              if s.occupiedSeats evl < s.capacity evl then
                { s with
                  reg := updateReg s.reg owner (.registered evl)
                  occupiedSeats := updateSeats s.occupiedSeats evl (s.occupiedSeats evl + 1)
                }
              else
                s
          | _ =>
              { s with refused := true }
    | .eventDel evl owner =>
        match s.reg owner with
        | .unregistered => s
        | .registered evl' =>
            if evl' == evl then
              { s with
                reg := updateReg s.reg owner .unregistered
                occupiedSeats := updateSeats s.occupiedSeats evl (s.occupiedSeats evl - 1)
              }
            else
              { s with refused := true }
        | .loopDangling =>
            { s with violated := some .danglingLoopHandle }
        | .unknown =>
            { s with refused := true }
    | .loopDestroy evl =>
        if !s.liveLoop evl then
          { s with refused := true }
        else
          { s with
            liveLoop := fun l => if l == evl then false else s.liveLoop l
            occupiedSeats := updateSeats s.occupiedSeats evl 0
            reg := fun o =>
              match s.reg o with
              | .registered evl' => if evl' == evl then .loopDangling else .registered evl'
              | other => other
          }
    | .ownerFree owner =>
        match s.reg owner with
        | .unregistered => s
        | .registered evl =>
            if s.liveLoop evl then
              { s with violated := some .useAfterRelease }
            else
              { s with refused := true }
        | .loopDangling =>
            { s with refused := true }
        | .unknown =>
            { s with refused := true }
    | .markUnknown owner =>
        { s with reg := updateReg s.reg owner .unknown }

/-- Run a list of custody steps sequentially. -/
def runCustody (s : CustodyState) : List CustodyStep → CustodyState
  | [] => s
  | step :: rest => runCustody (stepCustody s step) rest

theorem run_custody_append (s : CustodyState) (xs ys : List CustodyStep) :
    runCustody s (xs ++ ys) = runCustody (runCustody s xs) ys := by
  induction xs generalizing s with
  | nil => rfl
  | cons x rest ih => exact ih (stepCustody s x)

theorem init_seat_budget_invariant (liveLoop : LoopId → Bool) (capacity : LoopId → Nat) :
    seatBudgetInvariant (CustodyState.initWithCapacity liveLoop capacity) := by
  intro l
  exact Nat.zero_le _

theorem step_custody_preserves_seat_budget (s : CustodyState) (op : CustodyStep)
    (hinv : seatBudgetInvariant s) :
    seatBudgetInvariant (stepCustody s op) := by
  unfold stepCustody
  by_cases hstop : (s.violated.isSome || s.refused) = true
  · simp only [hstop, ↓reduceIte]
    exact hinv
  · simp only [hstop, Bool.false_eq_true, ↓reduceIte]
    cases op with
    | eventAdd evl owner =>
        dsimp only
        by_cases hlive : (!s.liveLoop evl) = true
        · simp only [hlive, ↓reduceIte]
          exact hinv
        · simp only [hlive, Bool.false_eq_true, ↓reduceIte]
          cases s.reg owner with
          | unregistered =>
              dsimp only
              by_cases hlt : s.occupiedSeats evl < s.capacity evl
              · simp only [hlt, ↓reduceIte]
                intro l
                simp only [updateSeats]
                by_cases hl : (l == evl) = true
                · have heq : l = evl := beq_iff_eq.mp hl
                  subst heq
                  simp only [hl, ↓reduceIte]
                  omega
                · simp only [hl, Bool.false_eq_true, ↓reduceIte]
                  exact hinv l
              · simp only [hlt, ↓reduceIte]
                exact hinv
          | registered _ => exact hinv
          | loopDangling => exact hinv
          | unknown => exact hinv
    | eventDel evl owner =>
        dsimp only
        cases s.reg owner with
        | unregistered => exact hinv
        | registered evl' =>
            dsimp only
            by_cases heq : (evl' == evl) = true
            · simp only [heq, ↓reduceIte]
              intro l
              simp only [updateSeats]
              by_cases hl : (l == evl) = true
              · have hle : l = evl := beq_iff_eq.mp hl
                subst hle
                simp only [hl, ↓reduceIte]
                have h := hinv l
                omega
              · simp only [hl, Bool.false_eq_true, ↓reduceIte]
                exact hinv l
            · simp only [heq, Bool.false_eq_true, ↓reduceIte]
              exact hinv
        | loopDangling => exact hinv
        | unknown => exact hinv
    | loopDestroy evl =>
        dsimp only
        by_cases hlive : (!s.liveLoop evl) = true
        · simp only [hlive, ↓reduceIte]
          exact hinv
        · simp only [hlive, Bool.false_eq_true, ↓reduceIte]
          intro l
          simp only [updateSeats]
          by_cases hl : (l == evl) = true
          · simp only [hl, ↓reduceIte]
            exact Nat.zero_le _
          · simp only [hl, Bool.false_eq_true, ↓reduceIte]
            exact hinv l
    | ownerFree owner =>
        dsimp only
        cases s.reg owner with
        | unregistered => exact hinv
        | registered evl =>
            dsimp only
            by_cases hlive : s.liveLoop evl = true
            · simp only [hlive, ↓reduceIte]
              exact hinv
            · simp only [hlive, Bool.false_eq_true, ↓reduceIte]
              exact hinv
        | loopDangling => exact hinv
        | unknown => exact hinv
    | markUnknown owner => exact hinv

theorem run_custody_preserves_seat_budget (s : CustodyState) (ops : List CustodyStep)
    (hinv : seatBudgetInvariant s) :
    seatBudgetInvariant (runCustody s ops) := by
  induction ops generalizing s with
  | nil => exact hinv
  | cons op rest ih =>
      exact ih (stepCustody s op) (step_custody_preserves_seat_budget s op hinv)

theorem step_custody_preserves_refused (s : CustodyState) (op : CustodyStep)
    (h : s.refused = true) : (stepCustody s op).refused = true := by
  simp [stepCustody, h]

theorem run_custody_preserves_refused (s : CustodyState) (ops : List CustodyStep)
    (h : s.refused = true) : (runCustody s ops).refused = true := by
  induction ops generalizing s with
  | nil => exact h
  | cons op rest ih => exact ih (stepCustody s op) (step_custody_preserves_refused s op h)

theorem step_custody_preserves_violated (s : CustodyState) (op : CustodyStep)
    (h : s.violated.isSome = true) : (stepCustody s op).violated.isSome = true := by
  simp [stepCustody, h]

theorem run_custody_preserves_violated (s : CustodyState) (ops : List CustodyStep)
    (h : s.violated.isSome = true) : (runCustody s ops).violated.isSome = true := by
  induction ops generalizing s with
  | nil => exact h
  | cons op rest ih => exact ih (stepCustody s op) (step_custody_preserves_violated s op h)

theorem custody_refused_never_safe (s : CustodyState) (h : s.refused = true) :
    s.verdict ≠ .safe := by
  unfold CustodyState.verdict
  cases hv : s.violated.isSome <;> simp [h]

theorem custody_violated_is_unsafe (s : CustodyState) (h : s.violated.isSome = true) :
    s.verdict = .unsafe_ := by
  simp [CustodyState.verdict, h]

theorem operational_free_while_registered_is_uaf (evl : LoopId) (owner : OwnerId) :
    let s := runCustody (CustodyState.init (fun l => l == evl))
      [.eventAdd evl owner, .ownerFree owner]
    s.violated = some .useAfterRelease ∧ s.verdict = .unsafe_ := by
  simp [runCustody, stepCustody, CustodyState.init, CustodyState.initWithCapacity,
        defaultEventLoopCapacity, CustodyState.verdict, updateReg]

theorem operational_del_before_free_is_safe (evl : LoopId) (owner : OwnerId) :
    let s := runCustody (CustodyState.init (fun l => l == evl))
      [.eventAdd evl owner, .eventDel evl owner, .ownerFree owner]
    s.verdict = .safe ∧ s.occupiedSeats evl = 0 := by
  simp [runCustody, stepCustody, CustodyState.init, CustodyState.initWithCapacity,
        defaultEventLoopCapacity, CustodyState.verdict, updateReg, updateSeats]

theorem operational_add_when_full_keeps_unregistered_and_capacity
    (evl : LoopId) (owner : OwnerId) :
    let fullState : CustodyState :=
      { CustodyState.init (fun l => l == evl) with
        occupiedSeats := fun l => if l == evl then defaultEventLoopCapacity else 0 }
    let afterAdd := stepCustody fullState (.eventAdd evl owner)
    let afterFree := stepCustody afterAdd (.ownerFree owner)
    afterAdd.reg owner = .unregistered ∧
    afterAdd.occupiedSeats evl = defaultEventLoopCapacity ∧
    afterFree.verdict = .safe := by
  simp [stepCustody, CustodyState.init, CustodyState.initWithCapacity,
        defaultEventLoopCapacity, CustodyState.verdict]

theorem operational_del_wrong_loop_fails_closed
    {evl1 evl2 : LoopId} (hne : evl1 ≠ evl2) (owner : OwnerId) :
    let s := runCustody (CustodyState.init (fun l => l == evl1 || l == evl2))
      [.eventAdd evl1 owner, .eventDel evl2 owner]
    s.refused = true ∧ s.verdict = .unknown := by
  have hbeq : (evl1 == evl2) = false := beq_false_of_ne hne
  simp [runCustody, stepCustody, CustodyState.init, CustodyState.initWithCapacity,
        defaultEventLoopCapacity, CustodyState.verdict, updateReg, hbeq]

theorem operational_loop_destroy_then_del_is_dangling_violation
    (evl : LoopId) (owner : OwnerId) :
    let s := runCustody (CustodyState.init (fun l => l == evl))
      [.eventAdd evl owner, .loopDestroy evl, .eventDel evl owner]
    s.violated = some .danglingLoopHandle ∧ s.verdict = .unsafe_ := by
  simp [runCustody, stepCustody, CustodyState.init, CustodyState.initWithCapacity,
        defaultEventLoopCapacity, CustodyState.verdict, updateReg]

theorem operational_unknown_registration_free_fails_closed
    (evl : LoopId) (owner : OwnerId) :
    let s := runCustody (CustodyState.init (fun l => l == evl))
      [.markUnknown owner, .ownerFree owner]
    s.refused = true ∧ s.verdict = .unknown := by
  simp [runCustody, stepCustody, CustodyState.init, CustodyState.initWithCapacity,
        defaultEventLoopCapacity, CustodyState.verdict, updateReg]

/-! ## 6. Exhaustive finite state-space coverage -/

def allRegStates : List RegState :=
  [.unregistered, .registeredSameLoop, .registeredOtherLoop, .loopDangling, .unknown]

def allLoopStates : List LoopState :=
  [.live, .destroyed, .unknown]

def allSeatStatuses : List SeatStatus :=
  [.available, .full, .unknown]

def allEventOps : List EventOp :=
  [.add, .del, .loopDestroy]

def allAccessKinds : List AccessKind :=
  [.readRead, .readWrite, .writeRead, .writeWrite]

def allChannelOrderStatuses : List ChannelOrderStatus :=
  [.ordered, .unordered, .unknown]

def allLockStatuses : List LockStatus :=
  [.commonLock, .noCommonLock, .unknown]

theorem all_reg_states_complete (r : RegState) : r ∈ allRegStates := by
  cases r <;> simp [allRegStates]

theorem all_loop_states_complete (l : LoopState) : l ∈ allLoopStates := by
  cases l <;> simp [allLoopStates]

theorem all_seat_statuses_complete (st : SeatStatus) : st ∈ allSeatStatuses := by
  cases st <;> simp [allSeatStatuses]

theorem all_event_ops_complete (op : EventOp) : op ∈ allEventOps := by
  cases op <;> simp [allEventOps]

theorem all_access_kinds_complete (a : AccessKind) : a ∈ allAccessKinds := by
  cases a <;> simp [allAccessKinds]

theorem all_channel_order_statuses_complete (c : ChannelOrderStatus) :
    c ∈ allChannelOrderStatuses := by
  cases c <;> simp [allChannelOrderStatuses]

theorem all_lock_statuses_complete (lk : LockStatus) : lk ∈ allLockStatuses := by
  cases lk <;> simp [allLockStatuses]

def allFreeInputs : List (RegState × LoopState) :=
  allRegStates.flatMap fun r => allLoopStates.map fun l => (r, l)

def allTransitionInputs : List (RegState × EventOp × SeatStatus) :=
  allRegStates.flatMap fun r =>
    allEventOps.flatMap fun op =>
      allSeatStatuses.map fun st => (r, op, st)

def allRaceInputs : List (AccessKind × ChannelOrderStatus × LockStatus) :=
  allAccessKinds.flatMap fun a =>
    allChannelOrderStatuses.flatMap fun c =>
      allLockStatuses.map fun lk => (a, c, lk)

theorem all_free_inputs_count : allFreeInputs.length = 15 := by decide

theorem all_transition_inputs_count : allTransitionInputs.length = 45 := by decide

theorem all_race_inputs_count : allRaceInputs.length = 36 := by decide

theorem all_free_inputs_complete (r : RegState) (l : LoopState) :
    (r, l) ∈ allFreeInputs := by
  cases r <;> cases l <;> decide

theorem all_transition_inputs_complete (r : RegState) (op : EventOp) (st : SeatStatus) :
    (r, op, st) ∈ allTransitionInputs := by
  cases r <;> cases op <;> cases st <;> decide

theorem all_race_inputs_complete (a : AccessKind) (c : ChannelOrderStatus) (lk : LockStatus) :
    (a, c, lk) ∈ allRaceInputs := by
  cases a <;> cases c <;> cases lk <;> decide

end QCore.EventLoopConcurrency
