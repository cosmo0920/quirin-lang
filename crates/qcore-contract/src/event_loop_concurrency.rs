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

//! Card U16: Monkey/libevent Event-Loop Registration Custody & Channel
//! Happens-Before Concurrency Model.
//!
//! Models the two load-bearing halves of `mk_event`
//! (`lib/monkey/mk_core/mk_event*.c`) in Fluent Bit:
//!
//! 1. **Event-loop registration custody with bounded seat budget**
//!    (default [`DEFAULT_EVENT_LOOP_CAPACITY`] = 256 seats, matching
//!    `mk_event_loop_create(size)` / `evl->size`):
//!    - `resource_event_registered(evl, owner)`
//!    - `resource_event_unregistered(evl, owner)`
//! 2. **Event-channel / pipe happens-before synchronization** (`parallel-races`):
//!    - `concurrency_channel_sync(ch, send|recv)`
//!
//! The decision functions [`decide_free`], [`decide_register_transition`], and
//! [`decide_race`] mirror `QCore.EventLoopConcurrency`
//! (`proof/QCore/EventLoopConcurrency.lean`), bound via single-sourced JSON
//! vectors at
//! `crates/qcore-c-gateway/tests/vectors/event_loop_concurrency.vectors.json`.

use std::fmt;

/// Default finite seat budget for a Monkey event loop (`mk_event_loop_create(256)`),
/// mirroring `QCore.EventLoopConcurrency.defaultEventLoopCapacity`.
pub const DEFAULT_EVENT_LOOP_CAPACITY: usize = 256;

/// Canonical predicate name for registering an owner's event in an event loop.
pub const PREDICATE_EVENT_REGISTERED: &str = "resource_event_registered";

/// Canonical predicate name for deregistering an owner's event from an event loop.
pub const PREDICATE_EVENT_UNREGISTERED: &str = "resource_event_unregistered";

/// Canonical predicate name for channel/pipe happens-before synchronization.
pub const PREDICATE_CHANNEL_SYNC: &str = "concurrency_channel_sync";

/// Synchronization direction for `concurrency_channel_sync(ch, send|recv)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelSyncDirection {
    /// Channel write / signal (`mk_pipe_w` / `mk_event_inject`).
    Send,
    /// Channel wakeup / read (`mk_event_wait` + `mk_pipe_r`).
    Recv,
}

/// Parsed and validated event-loop custody or channel synchronization clause.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EventLoopConcurrencyClause {
    /// `resource_event_registered(evl, owner)`
    EventRegistered {
        evl_param: usize,
        evl_name: String,
        owner_param: usize,
        owner_name: String,
    },
    /// `resource_event_unregistered(evl, owner)`
    EventUnregistered {
        evl_param: usize,
        evl_name: String,
        owner_param: usize,
        owner_name: String,
    },
    /// `concurrency_channel_sync(ch, send|recv)`
    ChannelSync {
        channel_param: usize,
        channel_name: String,
        direction: ChannelSyncDirection,
    },
}

/// Join-ordered verdict (`Safe < Unknown < Unsafe`), mirroring
/// `QCore.EventLoopConcurrency.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

impl Verdict {
    /// Join of two verdicts under `Safe < Unknown < Unsafe`.
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unsafe, _) | (_, Self::Unsafe) => Self::Unsafe,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Safe, Self::Safe) => Self::Safe,
        }
    }
}

/// Safety violation class, mirroring `QCore.EventLoopConcurrency.ViolationKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViolationKind {
    None,
    UseAfterRelease,
    DanglingLoopHandle,
    DataRace,
}

/// Abstract registration state of an owner's embedded `struct mk_event`,
/// mirroring `QCore.EventLoopConcurrency.RegState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RegState {
    Unregistered,
    RegisteredSameLoop,
    RegisteredOtherLoop,
    LoopDangling,
    Unknown,
}

/// Abstract liveness state of an event loop `evl`, mirroring
/// `QCore.EventLoopConcurrency.LoopState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoopState {
    Live,
    Destroyed,
    Unknown,
}

/// Abstract seat-budget status of an event loop (`occupiedSeats < capacity` vs
/// full), mirroring `QCore.EventLoopConcurrency.SeatStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeatStatus {
    Available,
    Full,
    Unknown,
}

/// Event-loop custody operations, mirroring `QCore.EventLoopConcurrency.EventOp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventOp {
    Add,
    Del,
    LoopDestroy,
}

/// Decision for freeing `owner` under `(RegState, LoopState)`, mirroring
/// `QCore.EventLoopConcurrency.FreeDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FreeDecision {
    Safe,
    UnsafeUseAfterRelease,
    RefuseUnknown,
}

impl FreeDecision {
    pub const fn verdict(self) -> Verdict {
        match self {
            Self::Safe => Verdict::Safe,
            Self::UnsafeUseAfterRelease => Verdict::Unsafe,
            Self::RefuseUnknown => Verdict::Unknown,
        }
    }

    pub const fn violation(self) -> ViolationKind {
        match self {
            Self::Safe | Self::RefuseUnknown => ViolationKind::None,
            Self::UnsafeUseAfterRelease => ViolationKind::UseAfterRelease,
        }
    }
}

/// Result of applying an [`EventOp`] to a [`RegState`] under a [`SeatStatus`],
/// mirroring `QCore.EventLoopConcurrency.TransitionDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransitionDecision {
    Ok(RegState),
    CapacityFull(RegState),
    UnsafeViolation(RegState, ViolationKind),
    RefuseUnknown(RegState),
}

impl TransitionDecision {
    pub const fn next_state(self) -> RegState {
        match self {
            Self::Ok(next)
            | Self::CapacityFull(next)
            | Self::UnsafeViolation(next, _)
            | Self::RefuseUnknown(next) => next,
        }
    }

    pub const fn verdict(self) -> Verdict {
        match self {
            Self::Ok(_) | Self::CapacityFull(_) => Verdict::Safe,
            Self::UnsafeViolation(_, _) => Verdict::Unsafe,
            Self::RefuseUnknown(_) => Verdict::Unknown,
        }
    }

    pub const fn violation(self) -> ViolationKind {
        match self {
            Self::Ok(_) | Self::CapacityFull(_) | Self::RefuseUnknown(_) => ViolationKind::None,
            Self::UnsafeViolation(_, v) => v,
        }
    }
}

/// Access pair kind to a shared memory location across two threads, mirroring
/// `QCore.EventLoopConcurrency.AccessKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessKind {
    ReadRead,
    ReadWrite,
    WriteRead,
    WriteWrite,
}

impl AccessKind {
    /// Two accesses conflict iff at least one is a write.
    pub const fn is_conflicting(self) -> bool {
        !matches!(self, Self::ReadRead)
    }
}

/// Whether two accesses are ordered by channel/pipe `HappensBefore`, mirroring
/// `QCore.EventLoopConcurrency.ChannelOrderStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelOrderStatus {
    Ordered,
    Unordered,
    Unknown,
}

/// Whether two accesses are protected by a common lock, mirroring
/// `QCore.EventLoopConcurrency.LockStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LockStatus {
    CommonLock,
    NoCommonLock,
    Unknown,
}

/// Decision for a pair of accesses under
/// `(AccessKind, ChannelOrderStatus, LockStatus)`, mirroring
/// `QCore.EventLoopConcurrency.RaceDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RaceDecision {
    RaceFree,
    DataRace,
    RefuseUnknown,
}

impl RaceDecision {
    pub const fn verdict(self) -> Verdict {
        match self {
            Self::RaceFree => Verdict::Safe,
            Self::DataRace => Verdict::Unsafe,
            Self::RefuseUnknown => Verdict::Unknown,
        }
    }

    pub const fn violation(self) -> ViolationKind {
        match self {
            Self::RaceFree | Self::RefuseUnknown => ViolationKind::None,
            Self::DataRace => ViolationKind::DataRace,
        }
    }
}

/// Bounded event-loop seat budget tracker mirroring
/// `QCore.EventLoopConcurrency.CustodyState` capacity/occupancy fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoundedLoopSeats {
    pub capacity: usize,
    pub occupied_seats: usize,
}

impl Default for BoundedLoopSeats {
    fn default() -> Self {
        Self::new(DEFAULT_EVENT_LOOP_CAPACITY)
    }
}

impl BoundedLoopSeats {
    pub const fn new(capacity: usize) -> Self {
        Self {
            capacity,
            occupied_seats: 0,
        }
    }

    pub const fn status(self) -> SeatStatus {
        if self.occupied_seats < self.capacity {
            SeatStatus::Available
        } else {
            SeatStatus::Full
        }
    }

    /// Attempts to reserve a seat for `mk_event_add`, preserving
    /// `occupied_seats <= capacity`.
    pub fn try_add(&mut self) -> bool {
        if self.occupied_seats < self.capacity {
            self.occupied_seats += 1;
            true
        } else {
            false
        }
    }

    /// Releases a seat on `mk_event_del` of a registered owner.
    pub fn release_seat(&mut self) {
        self.occupied_seats = self.occupied_seats.saturating_sub(1);
    }
}

/// Validation and parse errors for event-loop custody and channel sync clauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventLoopConcurrencyError {
    ParameterSignatureMismatch {
        names: usize,
        types: usize,
    },
    MalformedClause(String),
    UnexpectedPredicate(String),
    WrongArity {
        predicate: String,
        expected: usize,
        actual: usize,
    },
    MalformedIdentifier(String),
    UnknownParameter(String),
    DuplicateParameter(String),
    NonPointerParameter {
        name: String,
        ty: String,
    },
    InvalidSyncDirection(String),
}

impl fmt::Display for EventLoopConcurrencyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParameterSignatureMismatch { names, types } => write!(
                f,
                "parameter signature mismatch: {names} names vs {types} types"
            ),
            Self::MalformedClause(text) => {
                write!(f, "malformed event-loop concurrency clause: `{text}`")
            }
            Self::UnexpectedPredicate(pred) => write!(
                f,
                "unexpected predicate `{pred}`: expected `{PREDICATE_EVENT_REGISTERED}`, `{PREDICATE_EVENT_UNREGISTERED}`, or `{PREDICATE_CHANNEL_SYNC}`"
            ),
            Self::WrongArity {
                predicate,
                expected,
                actual,
            } => write!(
                f,
                "predicate `{predicate}` expects {expected} argument(s), found {actual}"
            ),
            Self::MalformedIdentifier(ident) => {
                write!(f, "malformed parameter identifier `{ident}`")
            }
            Self::UnknownParameter(name) => write!(f, "unknown parameter `{name}`"),
            Self::DuplicateParameter(name) => {
                write!(
                    f,
                    "event loop and owner arguments cannot both name parameter `{name}`"
                )
            }
            Self::NonPointerParameter { name, ty } => write!(
                f,
                "parameter `{name}` must have a depth-one pointer type, not `{ty}`"
            ),
            Self::InvalidSyncDirection(dir) => write!(
                f,
                "invalid channel sync direction `{dir}`: expected `send` or `recv`"
            ),
        }
    }
}

impl std::error::Error for EventLoopConcurrencyError {}

fn is_valid_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_depth_one_pointer_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    let Some(rest) = trimmed
        .strip_prefix("ptr<mut,")
        .or_else(|| trimmed.strip_prefix("ptr<const,"))
    else {
        return false;
    };
    let Some(inner) = rest.strip_suffix('>') else {
        return false;
    };
    let inner = inner.trim();
    !inner.is_empty() && !inner.starts_with("ptr<")
}

fn strip_clause_prefix(clause: &str) -> &str {
    let mut s = clause.trim();
    if let Some(stripped) = s.strip_suffix(';') {
        s = stripped.trim();
    }
    if let Some(rest) = s.strip_prefix("ensures")
        && rest.starts_with(char::is_whitespace)
    {
        s = rest.trim();
        if let Some(after_normal) = s.strip_prefix("normal")
            && after_normal.starts_with(char::is_whitespace)
        {
            s = after_normal.trim();
        }
    } else if let Some(rest) = s.strip_prefix("requires")
        && rest.starts_with(char::is_whitespace)
    {
        s = rest.trim();
    }
    s
}

fn resolve_param_index(
    name: &str,
    param_names: &[&str],
) -> Result<usize, EventLoopConcurrencyError> {
    if !is_valid_ident(name) {
        return Err(EventLoopConcurrencyError::MalformedIdentifier(
            name.to_owned(),
        ));
    }
    param_names
        .iter()
        .position(|p| p.trim() == name)
        .ok_or_else(|| EventLoopConcurrencyError::UnknownParameter(name.to_owned()))
}

/// Parses and validates a contract clause for:
/// - `resource_event_registered(evl, owner)`
/// - `resource_event_unregistered(evl, owner)`
/// - `concurrency_channel_sync(ch, send|recv)`
///
/// Accepts both bare predicate forms and full `ensures [normal] ...;` /
/// `requires ...;` forms.
pub fn parse_event_loop_concurrency_clause(
    clause: &str,
    param_names: &[&str],
    param_types: &[&str],
) -> Result<EventLoopConcurrencyClause, EventLoopConcurrencyError> {
    if param_names.len() != param_types.len() {
        return Err(EventLoopConcurrencyError::ParameterSignatureMismatch {
            names: param_names.len(),
            types: param_types.len(),
        });
    }

    let body = strip_clause_prefix(clause);
    let Some(open_idx) = body.find('(') else {
        return Err(EventLoopConcurrencyError::MalformedClause(
            clause.to_owned(),
        ));
    };
    if !body.ends_with(')') {
        return Err(EventLoopConcurrencyError::MalformedClause(
            clause.to_owned(),
        ));
    }

    let pred = body[..open_idx].trim();
    let args_str = body[open_idx + 1..body.len() - 1].trim();
    let args: Vec<&str> = if args_str.is_empty() {
        Vec::new()
    } else {
        args_str.split(',').map(str::trim).collect()
    };

    match pred {
        PREDICATE_EVENT_REGISTERED | PREDICATE_EVENT_UNREGISTERED => {
            if args.len() != 2 {
                return Err(EventLoopConcurrencyError::WrongArity {
                    predicate: pred.to_owned(),
                    expected: 2,
                    actual: args.len(),
                });
            }
            let evl_name = args[0];
            let owner_name = args[1];
            let evl_param = resolve_param_index(evl_name, param_names)?;
            let owner_param = resolve_param_index(owner_name, param_names)?;
            if evl_param == owner_param {
                return Err(EventLoopConcurrencyError::DuplicateParameter(
                    evl_name.to_owned(),
                ));
            }
            let evl_ty = param_types[evl_param];
            if !is_depth_one_pointer_type(evl_ty) {
                return Err(EventLoopConcurrencyError::NonPointerParameter {
                    name: evl_name.to_owned(),
                    ty: evl_ty.to_owned(),
                });
            }
            let owner_ty = param_types[owner_param];
            if !is_depth_one_pointer_type(owner_ty) {
                return Err(EventLoopConcurrencyError::NonPointerParameter {
                    name: owner_name.to_owned(),
                    ty: owner_ty.to_owned(),
                });
            }

            if pred == PREDICATE_EVENT_REGISTERED {
                Ok(EventLoopConcurrencyClause::EventRegistered {
                    evl_param,
                    evl_name: evl_name.to_owned(),
                    owner_param,
                    owner_name: owner_name.to_owned(),
                })
            } else {
                Ok(EventLoopConcurrencyClause::EventUnregistered {
                    evl_param,
                    evl_name: evl_name.to_owned(),
                    owner_param,
                    owner_name: owner_name.to_owned(),
                })
            }
        }
        PREDICATE_CHANNEL_SYNC => {
            if args.len() != 2 {
                return Err(EventLoopConcurrencyError::WrongArity {
                    predicate: pred.to_owned(),
                    expected: 2,
                    actual: args.len(),
                });
            }
            let channel_name = args[0];
            let dir_word = args[1];
            let channel_param = resolve_param_index(channel_name, param_names)?;
            let direction = match dir_word {
                "send" => ChannelSyncDirection::Send,
                "recv" => ChannelSyncDirection::Recv,
                other => {
                    return Err(EventLoopConcurrencyError::InvalidSyncDirection(
                        other.to_owned(),
                    ));
                }
            };
            Ok(EventLoopConcurrencyClause::ChannelSync {
                channel_param,
                channel_name: channel_name.to_owned(),
                direction,
            })
        }
        other => Err(EventLoopConcurrencyError::UnexpectedPredicate(
            other.to_owned(),
        )),
    }
}

/// Fail-closed decision function for freeing an event owner, mirroring
/// `QCore.EventLoopConcurrency.decideFree`.
pub const fn decide_free(reg: RegState, loop_state: LoopState) -> FreeDecision {
    match (reg, loop_state) {
        (RegState::Unregistered, _) => FreeDecision::Safe,
        (RegState::RegisteredSameLoop | RegState::RegisteredOtherLoop, LoopState::Live) => {
            FreeDecision::UnsafeUseAfterRelease
        }
        (
            RegState::RegisteredSameLoop | RegState::RegisteredOtherLoop,
            LoopState::Destroyed | LoopState::Unknown,
        )
        | (RegState::LoopDangling, _)
        | (RegState::Unknown, _) => FreeDecision::RefuseUnknown,
    }
}

/// Fail-closed registration state transition function with bounded seat-budget
/// check, mirroring `QCore.EventLoopConcurrency.decideRegisterTransition`.
pub const fn decide_register_transition(
    reg: RegState,
    op: EventOp,
    seats: SeatStatus,
) -> TransitionDecision {
    match (reg, op, seats) {
        (RegState::Unregistered, EventOp::Add, SeatStatus::Available) => {
            TransitionDecision::Ok(RegState::RegisteredSameLoop)
        }
        (RegState::Unregistered, EventOp::Add, SeatStatus::Full) => {
            TransitionDecision::CapacityFull(RegState::Unregistered)
        }
        (RegState::Unregistered, EventOp::Add, SeatStatus::Unknown) => {
            TransitionDecision::RefuseUnknown(RegState::Unknown)
        }
        (RegState::RegisteredSameLoop, EventOp::Add, _) => {
            TransitionDecision::RefuseUnknown(RegState::RegisteredSameLoop)
        }
        (RegState::RegisteredOtherLoop, EventOp::Add, _) => {
            TransitionDecision::RefuseUnknown(RegState::RegisteredOtherLoop)
        }
        (RegState::LoopDangling, EventOp::Add, _) => {
            TransitionDecision::RefuseUnknown(RegState::LoopDangling)
        }
        (RegState::Unknown, EventOp::Add, _) => {
            TransitionDecision::RefuseUnknown(RegState::Unknown)
        }
        (RegState::Unregistered, EventOp::Del, _)
        | (RegState::RegisteredSameLoop, EventOp::Del, _) => {
            TransitionDecision::Ok(RegState::Unregistered)
        }
        (RegState::RegisteredOtherLoop, EventOp::Del, _) => {
            TransitionDecision::RefuseUnknown(RegState::RegisteredOtherLoop)
        }
        (RegState::LoopDangling, EventOp::Del, _) => TransitionDecision::UnsafeViolation(
            RegState::LoopDangling,
            ViolationKind::DanglingLoopHandle,
        ),
        (RegState::Unknown, EventOp::Del, _) => {
            TransitionDecision::RefuseUnknown(RegState::Unknown)
        }
        (RegState::Unregistered, EventOp::LoopDestroy, _) => {
            TransitionDecision::Ok(RegState::Unregistered)
        }
        (RegState::RegisteredSameLoop, EventOp::LoopDestroy, _) => {
            TransitionDecision::Ok(RegState::LoopDangling)
        }
        (RegState::RegisteredOtherLoop, EventOp::LoopDestroy, _) => {
            TransitionDecision::Ok(RegState::RegisteredOtherLoop)
        }
        (RegState::LoopDangling, EventOp::LoopDestroy, _) => {
            TransitionDecision::RefuseUnknown(RegState::LoopDangling)
        }
        (RegState::Unknown, EventOp::LoopDestroy, _) => {
            TransitionDecision::RefuseUnknown(RegState::Unknown)
        }
    }
}

/// Fail-closed race decision function for channel/pipe happens-before
/// synchronization, mirroring `QCore.EventLoopConcurrency.decideRace`.
pub const fn decide_race(
    access: AccessKind,
    channel_order: ChannelOrderStatus,
    lock_status: LockStatus,
) -> RaceDecision {
    if !access.is_conflicting() {
        return RaceDecision::RaceFree;
    }
    match (channel_order, lock_status) {
        (ChannelOrderStatus::Ordered, _) | (_, LockStatus::CommonLock) => RaceDecision::RaceFree,
        (ChannelOrderStatus::Unordered, LockStatus::NoCommonLock) => RaceDecision::DataRace,
        (ChannelOrderStatus::Unknown, LockStatus::NoCommonLock)
        | (ChannelOrderStatus::Unordered, LockStatus::Unknown)
        | (ChannelOrderStatus::Unknown, LockStatus::Unknown) => RaceDecision::RefuseUnknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS_JSON: &str =
        include_str!("../../qcore-c-gateway/tests/vectors/event_loop_concurrency.vectors.json");

    fn parse_reg_state(s: &str) -> RegState {
        match s {
            "unregistered" => RegState::Unregistered,
            "registeredSameLoop" => RegState::RegisteredSameLoop,
            "registeredOtherLoop" => RegState::RegisteredOtherLoop,
            "loopDangling" => RegState::LoopDangling,
            "unknown" => RegState::Unknown,
            other => panic!("unknown RegState `{other}`"),
        }
    }

    fn parse_loop_state(s: &str) -> LoopState {
        match s {
            "live" => LoopState::Live,
            "destroyed" => LoopState::Destroyed,
            "unknown" => LoopState::Unknown,
            other => panic!("unknown LoopState `{other}`"),
        }
    }

    fn parse_event_op(s: &str) -> EventOp {
        match s {
            "add" => EventOp::Add,
            "del" => EventOp::Del,
            "loopDestroy" => EventOp::LoopDestroy,
            other => panic!("unknown EventOp `{other}`"),
        }
    }

    fn parse_seat_status(s: &str) -> SeatStatus {
        match s {
            "available" => SeatStatus::Available,
            "full" => SeatStatus::Full,
            "unknown" => SeatStatus::Unknown,
            other => panic!("unknown SeatStatus `{other}`"),
        }
    }

    fn parse_violation_kind(s: &str) -> ViolationKind {
        match s {
            "none" => ViolationKind::None,
            "useAfterRelease" => ViolationKind::UseAfterRelease,
            "danglingLoopHandle" => ViolationKind::DanglingLoopHandle,
            "dataRace" => ViolationKind::DataRace,
            other => panic!("unknown ViolationKind `{other}`"),
        }
    }

    fn parse_free_decision(s: &str) -> FreeDecision {
        match s {
            "safe" => FreeDecision::Safe,
            "unsafeUseAfterRelease" => FreeDecision::UnsafeUseAfterRelease,
            "refuseUnknown" => FreeDecision::RefuseUnknown,
            other => panic!("unknown FreeDecision `{other}`"),
        }
    }

    fn parse_transition_decision(val: &Value) -> TransitionDecision {
        let ctor = val["ctor"]
            .as_str()
            .expect("TransitionDecision ctor must be a string");
        let args = val["args"]
            .as_array()
            .expect("TransitionDecision args must be an array");
        match ctor {
            "ok" => {
                assert_eq!(args.len(), 1);
                TransitionDecision::Ok(parse_reg_state(args[0].as_str().expect("reg state")))
            }
            "capacityFull" => {
                assert_eq!(args.len(), 1);
                TransitionDecision::CapacityFull(parse_reg_state(
                    args[0].as_str().expect("reg state"),
                ))
            }
            "unsafeViolation" => {
                assert_eq!(args.len(), 2);
                TransitionDecision::UnsafeViolation(
                    parse_reg_state(args[0].as_str().expect("reg state")),
                    parse_violation_kind(args[1].as_str().expect("violation kind")),
                )
            }
            "refuseUnknown" => {
                assert_eq!(args.len(), 1);
                TransitionDecision::RefuseUnknown(parse_reg_state(
                    args[0].as_str().expect("reg state"),
                ))
            }
            other => panic!("unknown TransitionDecision ctor `{other}`"),
        }
    }

    fn parse_access_kind(s: &str) -> AccessKind {
        match s {
            "readRead" => AccessKind::ReadRead,
            "readWrite" => AccessKind::ReadWrite,
            "writeRead" => AccessKind::WriteRead,
            "writeWrite" => AccessKind::WriteWrite,
            other => panic!("unknown AccessKind `{other}`"),
        }
    }

    fn parse_channel_order(s: &str) -> ChannelOrderStatus {
        match s {
            "ordered" => ChannelOrderStatus::Ordered,
            "unordered" => ChannelOrderStatus::Unordered,
            "unknown" => ChannelOrderStatus::Unknown,
            other => panic!("unknown ChannelOrderStatus `{other}`"),
        }
    }

    fn parse_lock_status(s: &str) -> LockStatus {
        match s {
            "commonLock" => LockStatus::CommonLock,
            "noCommonLock" => LockStatus::NoCommonLock,
            "unknown" => LockStatus::Unknown,
            other => panic!("unknown LockStatus `{other}`"),
        }
    }

    fn parse_race_decision(s: &str) -> RaceDecision {
        match s {
            "raceFree" => RaceDecision::RaceFree,
            "dataRace" => RaceDecision::DataRace,
            "refuseUnknown" => RaceDecision::RefuseUnknown,
            other => panic!("unknown RaceDecision `{other}`"),
        }
    }

    /// Single-source decision vectors
    /// (`crates/qcore-c-gateway/tests/vectors/event_loop_concurrency.vectors.json`),
    /// bound to `QCore.Vectors.EventLoopConcurrencyVectors`.
    #[test]
    fn decision_vectors_match_lean_proof() {
        let root: Value = serde_json::from_str(VECTORS_JSON)
            .expect("event_loop_concurrency.vectors.json must parse as valid JSON");
        assert_eq!(root["schema_version"].as_u64(), Some(1));
        assert_eq!(root["module"].as_str(), Some("event_loop_concurrency"));
        assert_eq!(
            root["lean_module"].as_str(),
            Some("QCore.EventLoopConcurrency")
        );

        let tables = root["tables"]
            .as_array()
            .expect("`tables` must be a JSON array");
        assert_eq!(tables.len(), 3);

        let mut saw_free = false;
        let mut saw_transition = false;
        let mut saw_race = false;

        for table in tables {
            let name = table["name"].as_str().expect("table name");
            let vectors = table["vectors"].as_array().expect("table vectors");
            let expected_count = table["expected_count"]
                .as_u64()
                .expect("expected_count must be present") as usize;
            assert_eq!(
                vectors.len(),
                expected_count,
                "table `{name}` vector count mismatch"
            );

            match name {
                "free_decision" => {
                    saw_free = true;
                    assert_eq!(vectors.len(), 15);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let inp = &vec["input"];
                        let reg = parse_reg_state(inp["reg_state"].as_str().expect("reg_state"));
                        let ls = parse_loop_state(inp["loop_state"].as_str().expect("loop_state"));
                        let expected = parse_free_decision(vec["expected"].as_str().expect("exp"));
                        assert_eq!(decide_free(reg, ls), expected, "vector `{id}` mismatch");
                    }
                }
                "register_transition" => {
                    saw_transition = true;
                    assert_eq!(vectors.len(), 45);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let inp = &vec["input"];
                        let reg = parse_reg_state(inp["reg_state"].as_str().expect("reg_state"));
                        let op = parse_event_op(inp["event_op"].as_str().expect("event_op"));
                        let seats =
                            parse_seat_status(inp["seat_status"].as_str().expect("seat_status"));
                        let expected = parse_transition_decision(&vec["expected"]);
                        assert_eq!(
                            decide_register_transition(reg, op, seats),
                            expected,
                            "vector `{id}` mismatch"
                        );
                    }
                }
                "race_decision" => {
                    saw_race = true;
                    assert_eq!(vectors.len(), 36);
                    for vec in vectors {
                        let id = vec["id"].as_str().expect("vector id");
                        let inp = &vec["input"];
                        let acc =
                            parse_access_kind(inp["access_kind"].as_str().expect("access_kind"));
                        let ch = parse_channel_order(
                            inp["channel_order"].as_str().expect("channel_order"),
                        );
                        let lk =
                            parse_lock_status(inp["lock_status"].as_str().expect("lock_status"));
                        let expected = parse_race_decision(vec["expected"].as_str().expect("exp"));
                        assert_eq!(decide_race(acc, ch, lk), expected, "vector `{id}` mismatch");
                    }
                }
                other => panic!("unexpected vector table `{other}`"),
            }
        }

        assert!(saw_free && saw_transition && saw_race);
    }

    #[test]
    fn parse_valid_clauses() {
        let names = ["evl", "owner", "ch"];
        let types = ["ptr<mut, u8>", "ptr<mut, u8>", "i32"];

        let reg = parse_event_loop_concurrency_clause(
            "ensures normal resource_event_registered(evl, owner);",
            &names,
            &types,
        )
        .expect("resource_event_registered should parse");
        assert_eq!(
            reg,
            EventLoopConcurrencyClause::EventRegistered {
                evl_param: 0,
                evl_name: "evl".into(),
                owner_param: 1,
                owner_name: "owner".into(),
            }
        );

        let unreg = parse_event_loop_concurrency_clause(
            "resource_event_unregistered(evl, owner)",
            &names,
            &types,
        )
        .expect("resource_event_unregistered should parse");
        assert_eq!(
            unreg,
            EventLoopConcurrencyClause::EventUnregistered {
                evl_param: 0,
                evl_name: "evl".into(),
                owner_param: 1,
                owner_name: "owner".into(),
            }
        );

        let send = parse_event_loop_concurrency_clause(
            "ensures concurrency_channel_sync(ch, send);",
            &names,
            &types,
        )
        .expect("concurrency_channel_sync send should parse");
        assert_eq!(
            send,
            EventLoopConcurrencyClause::ChannelSync {
                channel_param: 2,
                channel_name: "ch".into(),
                direction: ChannelSyncDirection::Send,
            }
        );

        let recv = parse_event_loop_concurrency_clause(
            "requires concurrency_channel_sync(ch, recv);",
            &names,
            &types,
        )
        .expect("concurrency_channel_sync recv should parse");
        assert_eq!(
            recv,
            EventLoopConcurrencyClause::ChannelSync {
                channel_param: 2,
                channel_name: "ch".into(),
                direction: ChannelSyncDirection::Recv,
            }
        );
    }

    #[test]
    fn reject_invalid_clauses_fail_closed() {
        let names = ["evl", "owner", "fd"];
        let types = ["ptr<mut, u8>", "ptr<mut, u8>", "i32"];

        assert!(matches!(
            parse_event_loop_concurrency_clause(
                "resource_event_registered(evl, evl)",
                &names,
                &types
            ),
            Err(EventLoopConcurrencyError::DuplicateParameter(_))
        ));
        assert!(matches!(
            parse_event_loop_concurrency_clause(
                "resource_event_registered(fd, owner)",
                &names,
                &types
            ),
            Err(EventLoopConcurrencyError::NonPointerParameter { .. })
        ));
        assert!(matches!(
            parse_event_loop_concurrency_clause(
                "concurrency_channel_sync(fd, both)",
                &names,
                &types
            ),
            Err(EventLoopConcurrencyError::InvalidSyncDirection(_))
        ));
        assert!(matches!(
            parse_event_loop_concurrency_clause("resource_event_registered(evl)", &names, &types),
            Err(EventLoopConcurrencyError::WrongArity {
                expected: 2,
                actual: 1,
                ..
            })
        ));
        assert!(matches!(
            parse_event_loop_concurrency_clause("unknown_pred(evl, owner)", &names, &types),
            Err(EventLoopConcurrencyError::UnexpectedPredicate(_))
        ));
    }

    #[test]
    fn bounded_seat_budget_and_asymmetric_teardown_scenarios() {
        let mut seats = BoundedLoopSeats::default();
        assert_eq!(seats.capacity, DEFAULT_EVENT_LOOP_CAPACITY);
        assert_eq!(seats.status(), SeatStatus::Available);

        for _ in 0..DEFAULT_EVENT_LOOP_CAPACITY {
            assert!(seats.try_add());
        }
        assert_eq!(seats.occupied_seats, DEFAULT_EVENT_LOOP_CAPACITY);
        assert_eq!(seats.status(), SeatStatus::Full);
        assert!(!seats.try_add());
        assert_eq!(seats.occupied_seats, DEFAULT_EVENT_LOOP_CAPACITY);

        let full_add =
            decide_register_transition(RegState::Unregistered, EventOp::Add, seats.status());
        assert_eq!(
            full_add,
            TransitionDecision::CapacityFull(RegState::Unregistered)
        );
        assert_eq!(
            decide_free(full_add.next_state(), LoopState::Live),
            FreeDecision::Safe
        );

        seats.release_seat();
        assert_eq!(seats.status(), SeatStatus::Available);

        // Asymmetric startup-only pipe handoff (e.g. flb_lib.c:924 vs :983):
        // teardown write is unordered and unlocked -> DataRace (Unsafe).
        let teardown_race = decide_race(
            AccessKind::ReadWrite,
            ChannelOrderStatus::Unordered,
            LockStatus::NoCommonLock,
        );
        assert_eq!(teardown_race, RaceDecision::DataRace);
        assert_eq!(teardown_race.verdict(), Verdict::Unsafe);
        assert_eq!(teardown_race.violation(), ViolationKind::DataRace);
    }
}
