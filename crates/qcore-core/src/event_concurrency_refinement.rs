// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Unified refinement type for **libevent**, **mk_core (`mk_event`)**, and
//! **libco (`flb_coro`)** event-loop and cooperative-coroutine concurrency.
//!
//! [`EventConcurrencyRefinementType`] derives from [`BaseRefinementType`]
//! (implementing [`DerivedRefinementType`]) so its bounded event-loop seat
//! budget (`0..=capacity`, default `256`) composes directly with
//! [`crate::value_refinement::ValueRefinementType`] and
//! [`crate::array_refinement::IndexRefinement`], while tracking:
//!
//! 1. **Event-loop registration custody & bounded seats** (`libevent` + `mk_core`):
//!    - Freeing an owner while registered on a live loop -> `Unsafe(UseAfterRelease)`.
//!    - Unmatched removal on a different loop -> poisons the registration until
//!      loop destruction (`Unknown(UnmatchedRemovalPoisoned)`).
//!    - Operating on a destroyed loop -> `Unsafe(DanglingLoopHandle)`.
//!    - Exceeding the finite loop seat budget -> `Unknown`/`Unsafe(SeatBudgetExhausted)`.
//! 2. **Cross-thread loop affinity & channel happens-before** (`libevent` vs `mk_core`):
//!    - `mk_core` (`mk_event_loop`) is single-threaded: unsynchronized cross-thread
//!      loop mutation -> `Unsafe(CrossThreadLoopRace)`; channel/pipe sync
//!      (`CrossThreadSynced`) -> `Safe`.
//!    - `libevent` (`event_base`) with `evthread_use_pthreads()` (`evthread_locked = true`)
//!      allows locked cross-thread operations (`Safe`); without `evthread` locking,
//!      unsynchronized cross-thread mutation -> `Unsafe(CrossThreadLoopRace)`.
//! 3. **Cooperative coroutine lifecycle, thread pinning & yield-point re-entrancy** (`libco` / `flb_coro`):
//!    - Switching or deleting a coroutine from a different OS thread ->
//!      `Unsafe(CrossThreadCoroSwitch)`.
//!    - Deleting the primary thread context (`co_active()`) or a currently running
//!      coroutine -> `Unsafe(DeleteActiveOrPrimaryCoro)`.
//!    - Resuming (`co_switch`) a destroyed coroutine -> `Unsafe(ResumeDestroyedCoro)`.
//!    - Calling `co_create` / `co_switch` inside an async signal handler ->
//!      `Unsafe(AsyncSignalUnsafeCoroOp)`.
//!    - Using a non-owned borrowed pointer across a cooperative yield point
//!      (`co_switch` / `flb_coro_yield`) without re-validation -> fail-closed
//!      `Unknown(YieldInvalidatedBorrow)`.
//!
//! Mirrors `proof/QCore/EventConcurrencyRefinement.lean` (zero `sorry`, zero
//! project axioms).

use crate::array_refinement::RefinementVerdict;
use crate::c_header_emit::{CHeader, CUnitBuilder, ComposeError};
use crate::value_refinement::{
    DerivedRefinementType, IntDomain, QuirinRefinement, QuirinRefinementKind, RefinementBase,
    ValueInterval,
};

/// Default finite seat budget for an `mk_core` / `mk_event` loop.
pub const DEFAULT_EVENT_LOOP_SEAT_CAPACITY: i128 = 256;

/// Join-ordered fail-closed verdict (`Safe < Unknown < Unsafe`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventConcurrencyVerdict {
    Safe,
    Unknown,
    Unsafe,
}

impl EventConcurrencyVerdict {
    /// Monotone fail-closed join (`Safe < Unknown < Unsafe`).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unsafe, _) | (_, Self::Unsafe) => Self::Unsafe,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Safe, Self::Safe) => Self::Safe,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "Safe",
            Self::Unknown => "Unknown",
            Self::Unsafe => "Unsafe",
        }
    }
}

/// Specific event-loop or coroutine concurrency violation kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventConcurrencyViolation {
    None,
    UseAfterRelease,
    DanglingLoopHandle,
    UnmatchedRemovalPoisoned,
    SeatBudgetExhausted,
    CrossThreadLoopRace,
    CrossThreadCoroSwitch,
    DeleteActiveOrPrimaryCoro,
    ResumeDestroyedCoro,
    YieldInvalidatedBorrow,
    AsyncSignalUnsafeCoroOp,
}

impl EventConcurrencyViolation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::UseAfterRelease => "use-after-release",
            Self::DanglingLoopHandle => "dangling-loop-handle",
            Self::UnmatchedRemovalPoisoned => "unmatched-removal-poisoned",
            Self::SeatBudgetExhausted => "seat-budget-exhausted",
            Self::CrossThreadLoopRace => "cross-thread-loop-race",
            Self::CrossThreadCoroSwitch => "cross-thread-coro-switch",
            Self::DeleteActiveOrPrimaryCoro => "delete-active-or-primary-coro",
            Self::ResumeDestroyedCoro => "resume-destroyed-coro",
            Self::YieldInvalidatedBorrow => "yield-invalidated-borrow",
            Self::AsyncSignalUnsafeCoroOp => "async-signal-unsafe-coro-op",
        }
    }
}

/// Event/concurrency runtime backend being refined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventBackendKind {
    /// `libevent` (`event_base`). `evthread_locked == true` models
    /// `evthread_use_pthreads()` / `evthread_use_windows_threads()`.
    Libevent { evthread_locked: bool },
    /// `mk_core` (`mk_event` epoll/kqueue/poll/select/libevent wrapper).
    /// Always single-threaded loop affinity unless externally synchronized.
    MkCore,
    /// `libco` / `flb_coro` cooperative coroutines (`-DLIBCO_MP` TLS active handle).
    Libco { mp_tls: bool },
    /// Composed event loop + cooperative coroutines on each worker thread.
    Composed {
        loop_evthread_locked: bool,
        coro_mp_tls: bool,
    },
}

impl EventBackendKind {
    /// Whether the event loop itself has internal mutex locking for cross-thread
    /// `add`/`del`/`active` calls.
    #[must_use]
    pub const fn loop_is_internally_locked(self) -> bool {
        match self {
            Self::Libevent { evthread_locked } => evthread_locked,
            Self::MkCore => false,
            Self::Libco { .. } => false,
            Self::Composed {
                loop_evthread_locked,
                ..
            } => loop_evthread_locked,
        }
    }

    /// Whether libco uses thread-local storage (`-DLIBCO_MP`) for active context.
    #[must_use]
    pub const fn coro_has_mp_tls(self) -> bool {
        match self {
            Self::Libco { mp_tls } => mp_tls,
            Self::Composed { coro_mp_tls, .. } => coro_mp_tls,
            Self::Libevent { .. } | Self::MkCore => false,
        }
    }
}

/// Liveness of an event loop handle (`event_base` or `mk_event_loop`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoopLifecycleState {
    Live,
    Destroyed,
    Unknown,
}

impl LoopLifecycleState {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Live, Self::Live) => Self::Live,
            (Self::Destroyed, Self::Destroyed) => Self::Destroyed,
            _ => Self::Unknown,
        }
    }
}

/// Abstract registration state of an event object (`struct event` / `struct mk_event`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventRegState {
    Unregistered,
    RegisteredSameLoop,
    RegisteredOtherLoop,
    /// Unmatched removal through a non-owning loop cleared local flags while
    /// leaving the kernel interest entry live until loop destroy.
    Poisoned,
    LoopDangling,
    Unknown,
}

impl EventRegState {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unregistered, Self::Unregistered) => Self::Unregistered,
            (Self::RegisteredSameLoop, Self::RegisteredSameLoop) => Self::RegisteredSameLoop,
            (Self::RegisteredOtherLoop, Self::RegisteredOtherLoop) => Self::RegisteredOtherLoop,
            (Self::Poisoned, _) | (_, Self::Poisoned) => Self::Poisoned,
            (Self::LoopDangling, _) | (_, Self::LoopDangling) => Self::LoopDangling,
            _ => Self::Unknown,
        }
    }
}

/// Lifecycle state of a `libco` / `flb_coro` coroutine handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoroLifecycleState {
    /// Primary thread context returned by `co_active()` — never owned, never deletable.
    Primary,
    /// Newly allocated via `co_create` / `flb_coro_create`, not yet switched into.
    Created,
    /// Currently executing on this OS thread.
    Running,
    /// Cooperatively yielded (`co_switch` / `flb_coro_yield`), resumable or deletable.
    Suspended,
    /// Freed via `co_delete` / `flb_coro_destroy`.
    Destroyed,
    Unknown,
}

impl CoroLifecycleState {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Primary, Self::Primary) => Self::Primary,
            (Self::Created, Self::Created) => Self::Created,
            (Self::Running, Self::Running) => Self::Running,
            (Self::Suspended, Self::Suspended) => Self::Suspended,
            (Self::Destroyed, Self::Destroyed) => Self::Destroyed,
            _ => Self::Unknown,
        }
    }
}

/// Thread-affinity and synchronization relationship for an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreadAffinity {
    /// Strictly pinned to the creator / single OS thread.
    SingleThreadPinned,
    /// Executing on the same OS thread that owns the event loop.
    SameLoopThread,
    /// Cross-thread operation ordered by channel/pipe happens-before or mutex.
    CrossThreadSynced,
    /// Cross-thread operation without synchronization.
    CrossThreadUnsynced,
    Unknown,
}

impl ThreadAffinity {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::CrossThreadUnsynced, _) | (_, Self::CrossThreadUnsynced) => {
                Self::CrossThreadUnsynced
            }
            (Self::SingleThreadPinned, Self::SingleThreadPinned) => Self::SingleThreadPinned,
            (Self::SameLoopThread, Self::SameLoopThread) => Self::SameLoopThread,
            (Self::SingleThreadPinned, Self::SameLoopThread)
            | (Self::SameLoopThread, Self::SingleThreadPinned) => Self::SameLoopThread,
            (Self::CrossThreadSynced, Self::CrossThreadSynced) => Self::CrossThreadSynced,
            _ => Self::Unknown,
        }
    }
}

/// Validity of a pointer/borrow across cooperative `libco` yield points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YieldBorrowState {
    /// Owned exclusively by the coroutine frame (survives yield).
    OwnedByFrame,
    /// Borrowed in the current turn before any `co_switch` / `flb_coro_yield`.
    BorrowedFresh,
    /// Borrowed before a yield point and NOT re-validated after resume.
    InvalidatedAcrossYield,
    /// Explicitly re-validated or re-fetched after resume.
    Revalidated,
    Unknown,
}

impl YieldBorrowState {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::InvalidatedAcrossYield, _) | (_, Self::InvalidatedAcrossYield) => {
                Self::InvalidatedAcrossYield
            }
            (Self::OwnedByFrame, Self::OwnedByFrame) => Self::OwnedByFrame,
            (Self::BorrowedFresh, Self::BorrowedFresh) => Self::BorrowedFresh,
            (Self::Revalidated, Self::Revalidated) => Self::Revalidated,
            (Self::BorrowedFresh, Self::Revalidated) | (Self::Revalidated, Self::BorrowedFresh) => {
                Self::Revalidated
            }
            _ => Self::Unknown,
        }
    }
}

/// Decision triple returned by every [`EventConcurrencyRefinementType`] check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventConcurrencyDecision {
    pub verdict: EventConcurrencyVerdict,
    pub violation: EventConcurrencyViolation,
}

impl EventConcurrencyDecision {
    pub const SAFE: Self = Self {
        verdict: EventConcurrencyVerdict::Safe,
        violation: EventConcurrencyViolation::None,
    };

    #[must_use]
    pub const fn unknown(violation: EventConcurrencyViolation) -> Self {
        Self {
            verdict: EventConcurrencyVerdict::Unknown,
            violation,
        }
    }

    #[must_use]
    pub const fn unsafe_(violation: EventConcurrencyViolation) -> Self {
        Self {
            verdict: EventConcurrencyVerdict::Unsafe,
            violation,
        }
    }
}

/// Unified refinement type for `libevent`, `mk_core` (`mk_event`), and `libco`
/// (`flb_coro`) concurrency, derived over [`BaseRefinementType`].
///
/// The embedded `seat_base: BaseRefinementType` tracks the event loop's
/// occupied-seat interval (`[lo, hi] ⊆ [0, seat_capacity]`) in `IntDomain::U32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventConcurrencyRefinementType {
    /// Base refinement type tracking occupied loop seats (`0..=seat_capacity`).
    pub seat_base: RefinementBase,
    /// Maximum finite seat capacity of the loop (default `256`).
    pub seat_capacity: i128,
    pub backend: EventBackendKind,
    pub loop_state: LoopLifecycleState,
    pub reg_state: EventRegState,
    pub coro_state: CoroLifecycleState,
    pub affinity: ThreadAffinity,
    pub yield_epoch: u64,
    pub borrow_state: YieldBorrowState,
}

impl DerivedRefinementType for EventConcurrencyRefinementType {
    fn base(&self) -> &RefinementBase {
        &self.seat_base
    }

    fn from_base(base: RefinementBase) -> Self {
        Self {
            seat_base: base,
            seat_capacity: DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
            backend: EventBackendKind::MkCore,
            loop_state: LoopLifecycleState::Live,
            reg_state: EventRegState::Unregistered,
            coro_state: CoroLifecycleState::Unknown,
            affinity: ThreadAffinity::SameLoopThread,
            yield_epoch: 0,
            borrow_state: YieldBorrowState::OwnedByFrame,
        }
    }
}

impl QuirinRefinement for EventConcurrencyRefinementType {
    fn refinement_kind(&self) -> QuirinRefinementKind {
        QuirinRefinementKind::EventConcurrency
    }

    fn refinement_verdict(&self) -> RefinementVerdict {
        let loop_conc = Self::check_loop_concurrency(self.backend, self.affinity).verdict;
        let borrow = self.check_yield_borrow_use().verdict;
        let seats = match (self.seat_base.interval.lo, self.seat_base.interval.hi) {
            (Some(lo), Some(hi)) if lo >= 0 && hi <= self.seat_capacity => {
                EventConcurrencyVerdict::Safe
            }
            (Some(lo), _) if lo > self.seat_capacity => EventConcurrencyVerdict::Unsafe,
            _ => EventConcurrencyVerdict::Unknown,
        };
        let combined = loop_conc.join(borrow).join(seats);
        match combined {
            EventConcurrencyVerdict::Safe => RefinementVerdict::Safe,
            EventConcurrencyVerdict::Unknown => RefinementVerdict::Unknown,
            EventConcurrencyVerdict::Unsafe => RefinementVerdict::Unsafe,
        }
    }

    fn register_c_prelude(&self, builder: &mut CUnitBuilder) -> Result<(), ComposeError> {
        builder.include_all([
            CHeader::StdBool,
            CHeader::StdDef,
            CHeader::StdInt,
            CHeader::StdLib,
        ]);
        builder.add_prelude(
            crate::event_concurrency_c_emit::EVENT_CONCURRENCY_PRELUDE_ID,
            crate::event_concurrency_c_emit::EVENT_CONCURRENCY_PRELUDE_BODY,
        )?;
        Ok(())
    }
}

impl EventConcurrencyRefinementType {
    /// Fresh `mk_core` (`mk_event`) loop state with `0` occupied seats and
    /// bounded `capacity` (e.g. `256`).
    #[must_use]
    pub const fn mk_core_loop(capacity: i128) -> Self {
        Self {
            seat_base: RefinementBase::exact(IntDomain::U32, 0),
            seat_capacity: capacity,
            backend: EventBackendKind::MkCore,
            loop_state: LoopLifecycleState::Live,
            reg_state: EventRegState::Unregistered,
            coro_state: CoroLifecycleState::Unknown,
            affinity: ThreadAffinity::SameLoopThread,
            yield_epoch: 0,
            borrow_state: YieldBorrowState::OwnedByFrame,
        }
    }

    /// Fresh `libevent` (`event_base`) state.
    #[must_use]
    pub const fn libevent_loop(evthread_locked: bool, capacity: i128) -> Self {
        Self {
            seat_base: RefinementBase::exact(IntDomain::U32, 0),
            seat_capacity: capacity,
            backend: EventBackendKind::Libevent { evthread_locked },
            loop_state: LoopLifecycleState::Live,
            reg_state: EventRegState::Unregistered,
            coro_state: CoroLifecycleState::Unknown,
            affinity: ThreadAffinity::SameLoopThread,
            yield_epoch: 0,
            borrow_state: YieldBorrowState::OwnedByFrame,
        }
    }

    /// Fresh `libco` / `flb_coro` coroutine state.
    #[must_use]
    pub const fn libco_coro(mp_tls: bool, coro_state: CoroLifecycleState) -> Self {
        Self {
            seat_base: RefinementBase::exact(IntDomain::U32, 0),
            seat_capacity: DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
            backend: EventBackendKind::Libco { mp_tls },
            loop_state: LoopLifecycleState::Unknown,
            reg_state: EventRegState::Unregistered,
            coro_state,
            affinity: ThreadAffinity::SingleThreadPinned,
            yield_epoch: 0,
            borrow_state: YieldBorrowState::BorrowedFresh,
        }
    }

    /// Composed `mk_core`/`libevent` + `libco` state on a worker thread.
    #[must_use]
    pub const fn composed(
        loop_evthread_locked: bool,
        coro_mp_tls: bool,
        capacity: i128,
        coro_state: CoroLifecycleState,
    ) -> Self {
        Self {
            seat_base: RefinementBase::exact(IntDomain::U32, 0),
            seat_capacity: capacity,
            backend: EventBackendKind::Composed {
                loop_evthread_locked,
                coro_mp_tls,
            },
            loop_state: LoopLifecycleState::Live,
            reg_state: EventRegState::Unregistered,
            coro_state,
            affinity: ThreadAffinity::SameLoopThread,
            yield_epoch: 0,
            borrow_state: YieldBorrowState::BorrowedFresh,
        }
    }

    /// Check whether a concurrent event-loop operation (`add`, `del`, `wait`,
    /// `inject`) is race-free under `(backend, affinity)`.
    #[must_use]
    pub const fn check_loop_concurrency(
        backend: EventBackendKind,
        affinity: ThreadAffinity,
    ) -> EventConcurrencyDecision {
        match affinity {
            ThreadAffinity::SingleThreadPinned
            | ThreadAffinity::SameLoopThread
            | ThreadAffinity::CrossThreadSynced => EventConcurrencyDecision::SAFE,
            ThreadAffinity::CrossThreadUnsynced => {
                if backend.loop_is_internally_locked() {
                    EventConcurrencyDecision::SAFE
                } else {
                    EventConcurrencyDecision::unsafe_(
                        EventConcurrencyViolation::CrossThreadLoopRace,
                    )
                }
            }
            ThreadAffinity::Unknown => {
                EventConcurrencyDecision::unknown(EventConcurrencyViolation::CrossThreadLoopRace)
            }
        }
    }

    /// Register an event on the loop (`mk_event_add` / `event_add`), checking
    /// loop liveness, thread affinity, and bounded seat capacity.
    #[must_use]
    pub fn check_register(mut self) -> (EventConcurrencyDecision, Self) {
        let conc = Self::check_loop_concurrency(self.backend, self.affinity);
        if conc.verdict != EventConcurrencyVerdict::Safe {
            return (conc, self);
        }
        match self.loop_state {
            LoopLifecycleState::Destroyed => {
                self.reg_state = EventRegState::LoopDangling;
                return (
                    EventConcurrencyDecision::unsafe_(
                        EventConcurrencyViolation::DanglingLoopHandle,
                    ),
                    self,
                );
            }
            LoopLifecycleState::Unknown => {
                return (
                    EventConcurrencyDecision::unknown(
                        EventConcurrencyViolation::DanglingLoopHandle,
                    ),
                    self,
                );
            }
            LoopLifecycleState::Live => {}
        }
        if matches!(
            self.reg_state,
            EventRegState::Poisoned | EventRegState::LoopDangling
        ) {
            return (
                EventConcurrencyDecision::unknown(
                    EventConcurrencyViolation::UnmatchedRemovalPoisoned,
                ),
                self,
            );
        }
        match (self.seat_base.interval.lo, self.seat_base.interval.hi) {
            (Some(lo), Some(hi)) => {
                if hi < self.seat_capacity {
                    self.seat_base.interval = ValueInterval::range(lo + 1, hi + 1);
                    self.reg_state = EventRegState::RegisteredSameLoop;
                    (EventConcurrencyDecision::SAFE, self)
                } else if lo >= self.seat_capacity {
                    (
                        EventConcurrencyDecision::unsafe_(
                            EventConcurrencyViolation::SeatBudgetExhausted,
                        ),
                        self,
                    )
                } else {
                    (
                        EventConcurrencyDecision::unknown(
                            EventConcurrencyViolation::SeatBudgetExhausted,
                        ),
                        self,
                    )
                }
            }
            _ => (
                EventConcurrencyDecision::unknown(EventConcurrencyViolation::SeatBudgetExhausted),
                self,
            ),
        }
    }

    /// Unregister an event from the loop (`mk_event_del` / `event_del`).
    /// `same_loop == false` models unmatched removal through a non-owning loop,
    /// which poisons the registration until loop destruction.
    #[must_use]
    pub fn check_unregister(mut self, same_loop: bool) -> (EventConcurrencyDecision, Self) {
        let conc = Self::check_loop_concurrency(self.backend, self.affinity);
        if conc.verdict != EventConcurrencyVerdict::Safe {
            return (conc, self);
        }
        match self.loop_state {
            LoopLifecycleState::Destroyed => {
                self.reg_state = EventRegState::LoopDangling;
                return (
                    EventConcurrencyDecision::unsafe_(
                        EventConcurrencyViolation::DanglingLoopHandle,
                    ),
                    self,
                );
            }
            LoopLifecycleState::Unknown => {
                return (
                    EventConcurrencyDecision::unknown(
                        EventConcurrencyViolation::DanglingLoopHandle,
                    ),
                    self,
                );
            }
            LoopLifecycleState::Live => {}
        }
        if !same_loop
            && matches!(
                self.reg_state,
                EventRegState::RegisteredSameLoop | EventRegState::RegisteredOtherLoop
            )
        {
            self.reg_state = EventRegState::Poisoned;
            return (
                EventConcurrencyDecision::unknown(
                    EventConcurrencyViolation::UnmatchedRemovalPoisoned,
                ),
                self,
            );
        }
        match self.reg_state {
            EventRegState::Unregistered => (EventConcurrencyDecision::SAFE, self),
            EventRegState::RegisteredSameLoop => {
                if let (Some(lo), Some(hi)) =
                    (self.seat_base.interval.lo, self.seat_base.interval.hi)
                {
                    self.seat_base.interval =
                        ValueInterval::range((lo - 1).max(0), (hi - 1).max(0));
                }
                self.reg_state = EventRegState::Unregistered;
                (EventConcurrencyDecision::SAFE, self)
            }
            EventRegState::RegisteredOtherLoop | EventRegState::Poisoned => {
                self.reg_state = EventRegState::Poisoned;
                (
                    EventConcurrencyDecision::unknown(
                        EventConcurrencyViolation::UnmatchedRemovalPoisoned,
                    ),
                    self,
                )
            }
            EventRegState::LoopDangling => (
                EventConcurrencyDecision::unsafe_(EventConcurrencyViolation::DanglingLoopHandle),
                self,
            ),
            EventRegState::Unknown => (
                EventConcurrencyDecision::unknown(
                    EventConcurrencyViolation::UnmatchedRemovalPoisoned,
                ),
                self,
            ),
        }
    }

    /// Check freeing the owner object containing the embedded event handle.
    #[must_use]
    pub const fn check_owner_free(&self) -> EventConcurrencyDecision {
        match (self.reg_state, self.loop_state) {
            (EventRegState::Unregistered, _) => EventConcurrencyDecision::SAFE,
            (
                EventRegState::RegisteredSameLoop | EventRegState::RegisteredOtherLoop,
                LoopLifecycleState::Live,
            ) => EventConcurrencyDecision::unsafe_(EventConcurrencyViolation::UseAfterRelease),
            (EventRegState::Poisoned, LoopLifecycleState::Live) => {
                EventConcurrencyDecision::unsafe_(EventConcurrencyViolation::UseAfterRelease)
            }
            (_, LoopLifecycleState::Destroyed) => EventConcurrencyDecision::SAFE,
            _ => EventConcurrencyDecision::unknown(EventConcurrencyViolation::UseAfterRelease),
        }
    }

    /// Destroy the event loop (`mk_event_loop_destroy` / `event_base_free`).
    /// Drops all registrations held by the loop (including poisoned ones).
    #[must_use]
    pub fn check_loop_destroy(mut self) -> (EventConcurrencyDecision, Self) {
        let conc = Self::check_loop_concurrency(self.backend, self.affinity);
        if conc.verdict != EventConcurrencyVerdict::Safe {
            return (conc, self);
        }
        match self.loop_state {
            LoopLifecycleState::Destroyed => (
                EventConcurrencyDecision::unsafe_(EventConcurrencyViolation::DanglingLoopHandle),
                self,
            ),
            LoopLifecycleState::Unknown => (
                EventConcurrencyDecision::unknown(EventConcurrencyViolation::DanglingLoopHandle),
                self,
            ),
            LoopLifecycleState::Live => {
                self.loop_state = LoopLifecycleState::Destroyed;
                self.seat_base.interval = ValueInterval::exact(0);
                self.reg_state = match self.reg_state {
                    EventRegState::Unregistered => EventRegState::Unregistered,
                    EventRegState::RegisteredSameLoop | EventRegState::Poisoned => {
                        EventRegState::LoopDangling
                    }
                    other => other,
                };
                (EventConcurrencyDecision::SAFE, self)
            }
        }
    }

    /// Check cooperative coroutine switch (`co_switch` / `flb_coro_yield`).
    /// Enforces thread pinning (`SingleThreadPinned` / `SameLoopThread`),
    /// non-destroyed target, async-signal safety, and advances `yield_epoch`,
    /// invalidating any `BorrowedFresh` pointers across the yield boundary.
    #[must_use]
    pub fn check_coro_switch(
        mut self,
        in_signal_handler: bool,
    ) -> (EventConcurrencyDecision, Self) {
        if in_signal_handler {
            return (
                EventConcurrencyDecision::unsafe_(
                    EventConcurrencyViolation::AsyncSignalUnsafeCoroOp,
                ),
                self,
            );
        }
        match self.affinity {
            ThreadAffinity::SingleThreadPinned | ThreadAffinity::SameLoopThread => {}
            ThreadAffinity::CrossThreadUnsynced | ThreadAffinity::CrossThreadSynced => {
                // libco stacks are strictly thread-pinned even if synchronized!
                return (
                    EventConcurrencyDecision::unsafe_(
                        EventConcurrencyViolation::CrossThreadCoroSwitch,
                    ),
                    self,
                );
            }
            ThreadAffinity::Unknown => {
                return (
                    EventConcurrencyDecision::unknown(
                        EventConcurrencyViolation::CrossThreadCoroSwitch,
                    ),
                    self,
                );
            }
        }
        match self.coro_state {
            CoroLifecycleState::Destroyed => (
                EventConcurrencyDecision::unsafe_(EventConcurrencyViolation::ResumeDestroyedCoro),
                self,
            ),
            CoroLifecycleState::Unknown => (
                EventConcurrencyDecision::unknown(EventConcurrencyViolation::ResumeDestroyedCoro),
                self,
            ),
            CoroLifecycleState::Created
            | CoroLifecycleState::Running
            | CoroLifecycleState::Suspended
            | CoroLifecycleState::Primary => {
                self.coro_state = match self.coro_state {
                    CoroLifecycleState::Running => CoroLifecycleState::Suspended,
                    CoroLifecycleState::Created | CoroLifecycleState::Suspended => {
                        CoroLifecycleState::Running
                    }
                    CoroLifecycleState::Primary => CoroLifecycleState::Primary,
                    other => other,
                };
                self.yield_epoch = self.yield_epoch.saturating_add(1);
                if matches!(
                    self.borrow_state,
                    YieldBorrowState::BorrowedFresh | YieldBorrowState::Revalidated
                ) {
                    self.borrow_state = YieldBorrowState::InvalidatedAcrossYield;
                }
                (EventConcurrencyDecision::SAFE, self)
            }
        }
    }

    /// Check deleting a coroutine (`co_delete` / `flb_coro_destroy`).
    #[must_use]
    pub fn check_coro_delete(mut self) -> (EventConcurrencyDecision, Self) {
        match self.affinity {
            ThreadAffinity::SingleThreadPinned | ThreadAffinity::SameLoopThread => {}
            ThreadAffinity::CrossThreadUnsynced | ThreadAffinity::CrossThreadSynced => {
                return (
                    EventConcurrencyDecision::unsafe_(
                        EventConcurrencyViolation::CrossThreadCoroSwitch,
                    ),
                    self,
                );
            }
            ThreadAffinity::Unknown => {
                return (
                    EventConcurrencyDecision::unknown(
                        EventConcurrencyViolation::CrossThreadCoroSwitch,
                    ),
                    self,
                );
            }
        }
        match self.coro_state {
            CoroLifecycleState::Primary | CoroLifecycleState::Running => (
                EventConcurrencyDecision::unsafe_(
                    EventConcurrencyViolation::DeleteActiveOrPrimaryCoro,
                ),
                self,
            ),
            CoroLifecycleState::Destroyed => (
                EventConcurrencyDecision::unsafe_(EventConcurrencyViolation::UseAfterRelease),
                self,
            ),
            CoroLifecycleState::Created | CoroLifecycleState::Suspended => {
                self.coro_state = CoroLifecycleState::Destroyed;
                (EventConcurrencyDecision::SAFE, self)
            }
            CoroLifecycleState::Unknown => (
                EventConcurrencyDecision::unknown(
                    EventConcurrencyViolation::DeleteActiveOrPrimaryCoro,
                ),
                self,
            ),
        }
    }

    /// Check dereferencing a pointer held by a coroutine across a yield point.
    #[must_use]
    pub const fn check_yield_borrow_use(&self) -> EventConcurrencyDecision {
        match self.borrow_state {
            YieldBorrowState::OwnedByFrame
            | YieldBorrowState::BorrowedFresh
            | YieldBorrowState::Revalidated => EventConcurrencyDecision::SAFE,
            YieldBorrowState::InvalidatedAcrossYield | YieldBorrowState::Unknown => {
                EventConcurrencyDecision::unknown(EventConcurrencyViolation::YieldInvalidatedBorrow)
            }
        }
    }

    /// Re-validate a borrowed pointer after resuming from a yield point.
    #[must_use]
    pub const fn revalidate_borrow(mut self) -> Self {
        self.borrow_state = YieldBorrowState::Revalidated;
        self
    }

    /// Conservative abstract join for CFG branch merges (fail-closed).
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        let seat_base = self
            .seat_base
            .join(other.seat_base)
            .unwrap_or_else(|| RefinementBase::of_domain(IntDomain::U32));
        Self {
            seat_base,
            seat_capacity: self.seat_capacity.min(other.seat_capacity),
            backend: self.backend,
            loop_state: self.loop_state.join(other.loop_state),
            reg_state: self.reg_state.join(other.reg_state),
            coro_state: self.coro_state.join(other.coro_state),
            affinity: self.affinity.join(other.affinity),
            yield_epoch: self.yield_epoch.max(other.yield_epoch),
            borrow_state: self.borrow_state.join(other.borrow_state),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mk_core_register_unregister_free_safe_and_uaf_unsafe() {
        let st = EventConcurrencyRefinementType::mk_core_loop(256);
        let (d1, st) = st.check_register();
        assert_eq!(d1, EventConcurrencyDecision::SAFE);
        assert_eq!(st.seat_base.interval, ValueInterval::exact(1));

        // Free while registered on live loop -> Unsafe(UseAfterRelease)
        let free_bad = st.check_owner_free();
        assert_eq!(free_bad.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(
            free_bad.violation,
            EventConcurrencyViolation::UseAfterRelease
        );

        // Unregister on same loop -> Safe, then free -> Safe
        let (d2, st) = st.check_unregister(true);
        assert_eq!(d2, EventConcurrencyDecision::SAFE);
        assert_eq!(st.seat_base.interval, ValueInterval::exact(0));
        assert_eq!(st.check_owner_free(), EventConcurrencyDecision::SAFE);
    }

    #[test]
    fn mk_core_unmatched_del_poisons_until_loop_destroy() {
        let st = EventConcurrencyRefinementType::mk_core_loop(256);
        let (_, st) = st.check_register();
        let (d_unmatched, st) = st.check_unregister(false);
        assert_eq!(d_unmatched.verdict, EventConcurrencyVerdict::Unknown);
        assert_eq!(
            d_unmatched.violation,
            EventConcurrencyViolation::UnmatchedRemovalPoisoned
        );
        assert_eq!(st.reg_state, EventRegState::Poisoned);
        // Freeing while poisoned on live loop is Unsafe
        assert_eq!(
            st.check_owner_free().verdict,
            EventConcurrencyVerdict::Unsafe
        );
        // Destroying the loop clears live-loop UAF risk
        let (d_destroy, st) = st.check_loop_destroy();
        assert_eq!(d_destroy, EventConcurrencyDecision::SAFE);
        assert_eq!(st.check_owner_free(), EventConcurrencyDecision::SAFE);
    }

    #[test]
    fn mk_core_seat_budget_exhaustion_detected() {
        let st = EventConcurrencyRefinementType::mk_core_loop(1);
        let (d1, st) = st.check_register();
        assert_eq!(d1, EventConcurrencyDecision::SAFE);
        let (d2, _) = st.check_register();
        assert_eq!(d2.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(d2.violation, EventConcurrencyViolation::SeatBudgetExhausted);
    }

    #[test]
    fn libevent_evthread_locked_vs_mk_core_cross_thread() {
        let mk_race = EventConcurrencyRefinementType::check_loop_concurrency(
            EventBackendKind::MkCore,
            ThreadAffinity::CrossThreadUnsynced,
        );
        assert_eq!(mk_race.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(
            mk_race.violation,
            EventConcurrencyViolation::CrossThreadLoopRace
        );

        let mk_channel_sync = EventConcurrencyRefinementType::check_loop_concurrency(
            EventBackendKind::MkCore,
            ThreadAffinity::CrossThreadSynced,
        );
        assert_eq!(mk_channel_sync, EventConcurrencyDecision::SAFE);

        let le_locked = EventConcurrencyRefinementType::check_loop_concurrency(
            EventBackendKind::Libevent {
                evthread_locked: true,
            },
            ThreadAffinity::CrossThreadUnsynced,
        );
        assert_eq!(le_locked, EventConcurrencyDecision::SAFE);

        let le_unlocked = EventConcurrencyRefinementType::check_loop_concurrency(
            EventBackendKind::Libevent {
                evthread_locked: false,
            },
            ThreadAffinity::CrossThreadUnsynced,
        );
        assert_eq!(le_unlocked.verdict, EventConcurrencyVerdict::Unsafe);
    }

    #[test]
    fn libco_lifecycle_thread_pinning_and_yield_invalidation() {
        // Primary context cannot be deleted
        let primary = EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Primary);
        let (d_del, _) = primary.check_coro_delete();
        assert_eq!(d_del.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(
            d_del.violation,
            EventConcurrencyViolation::DeleteActiveOrPrimaryCoro
        );

        // Created -> switch -> Running -> switch (yield) -> Suspended -> delete -> Destroyed
        let coro = EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Created);
        let (d1, coro) = coro.check_coro_switch(false);
        assert_eq!(d1, EventConcurrencyDecision::SAFE);
        assert_eq!(coro.coro_state, CoroLifecycleState::Running);
        assert_eq!(coro.yield_epoch, 1);
        // Borrowed pointer across yield is invalidated until re-validated
        assert_eq!(
            coro.check_yield_borrow_use().verdict,
            EventConcurrencyVerdict::Unknown
        );
        let coro = coro.revalidate_borrow();
        assert_eq!(
            coro.check_yield_borrow_use(),
            EventConcurrencyDecision::SAFE
        );

        // Self-delete while running -> Unsafe
        let (d_self_del, _) = coro.check_coro_delete();
        assert_eq!(d_self_del.verdict, EventConcurrencyVerdict::Unsafe);

        // Yield back -> Suspended -> delete -> Safe -> resume destroyed -> Unsafe
        let (d_yield, coro) = coro.check_coro_switch(false);
        assert_eq!(d_yield, EventConcurrencyDecision::SAFE);
        assert_eq!(coro.coro_state, CoroLifecycleState::Suspended);
        let (d_free, coro) = coro.check_coro_delete();
        assert_eq!(d_free, EventConcurrencyDecision::SAFE);
        let (d_uaf, _) = coro.check_coro_switch(false);
        assert_eq!(d_uaf.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(
            d_uaf.violation,
            EventConcurrencyViolation::ResumeDestroyedCoro
        );

        // Cross-thread switch is ALWAYS Unsafe even if CrossThreadSynced
        let mut cross =
            EventConcurrencyRefinementType::libco_coro(true, CoroLifecycleState::Suspended);
        cross.affinity = ThreadAffinity::CrossThreadSynced;
        let (d_cross, _) = cross.check_coro_switch(false);
        assert_eq!(d_cross.verdict, EventConcurrencyVerdict::Unsafe);
        assert_eq!(
            d_cross.violation,
            EventConcurrencyViolation::CrossThreadCoroSwitch
        );
    }

    #[test]
    fn join_is_fail_closed() {
        let a = EventConcurrencyRefinementType::mk_core_loop(256);
        let (_, b) = a.check_register();
        let joined = a.join(&b);
        assert_eq!(joined.reg_state, EventRegState::Unknown);
        assert_eq!(
            joined.check_owner_free().verdict,
            EventConcurrencyVerdict::Unknown
        );
    }
}
