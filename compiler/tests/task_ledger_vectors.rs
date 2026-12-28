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

//! Card TASK-TRACE-LEDGER-ACCEPTANCE: `ScopedTaskLedger` against
//! `QCore.TaskLedger`.
//!
//! Each row of `task_ledger.vectors.json` is a list of steps on a new ledger.
//! `QCore.Vectors.TaskLedgerVectors` decides every row in Lean; this test takes
//! the same steps in Rust and requires the same reply to each — a refusal with
//! the same name and operands, or the same capsule — and the same state of every
//! probed identity at the end. A refused step must leave the ledger as it was.
//!
//! The rows are a sample: that the two agree on every history is not proved.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_core::scoped_tasks::{
    CompletionCapsule, Custodian, LeaseRange, LedgerStep, MAX_READERS, MAX_WRITERS, ResourceState,
    ScopedTaskLedger, ShareHolder, TaskLedgerError, TaskOutcome, TaskState,
};
use std::collections::BTreeSet;

/// A constructor value of one row.
#[derive(Clone, Copy)]
struct Value<'a> {
    value: CtorValue<'a>,
    id: &'a str,
}

impl<'a> Value<'a> {
    fn name(self) -> &'a str {
        self.value.ctor
    }

    fn at(self, index: usize) -> Value<'a> {
        Value {
            value: self.value.arg_ctor(index, self.id),
            id: self.id,
        }
    }

    fn nat(self, index: usize) -> u64 {
        u64::try_from(self.value.arg_int(index, self.id)).expect("a natural number")
    }

    fn share(self, index: usize) -> u32 {
        u32::try_from(self.nat(index)).expect("a share")
    }

    /// The `cons` cells of a list; each element is argument 0 of its cell.
    fn cells(mut self) -> Vec<Value<'a>> {
        let mut out = Vec::new();
        while self.name() == "cons" {
            out.push(self);
            self = self.at(1);
        }
        assert_eq!(self.name(), "nil", "{}", self.id);
        out
    }

    fn nats(self) -> Vec<u64> {
        self.cells().into_iter().map(|cell| cell.nat(0)).collect()
    }

    fn list<T>(self, read: impl Fn(Value<'a>) -> T) -> Vec<T> {
        self.cells()
            .into_iter()
            .map(|cell| read(cell.at(0)))
            .collect()
    }

    fn range(self) -> LeaseRange {
        LeaseRange {
            low: self.nat(0),
            high: self.nat(1),
        }
    }

    fn option<T>(self, read: impl Fn(Value<'a>) -> T) -> Option<T> {
        match self.name() {
            "none" => None,
            "some" => Some(read(self.at(0))),
            other => panic!("{}: unknown option {other}", self.id),
        }
    }
}

/// Label 0 is the empty one.
fn label(number: u64) -> String {
    match number {
        0 => String::new(),
        other => format!("E{other}"),
    }
}

fn outcome(value: Value<'_>) -> TaskOutcome {
    let scalar = |value: Value<'_>| {
        TaskOutcome::I32(i32::try_from(value.value.arg_int(0, value.id)).expect("an i32"))
    };
    match value.name() {
        "unit" => TaskOutcome::Unit,
        "scalar" => scalar(value),
        "buffer" => TaskOutcome::OwnedBuffer(value.nat(0)),
        "error" => TaskOutcome::Error(label(value.nat(0))),
        "errorWithBuffer" => TaskOutcome::ErrorWithBuffer {
            tag: label(value.nat(0)),
            buffer: value.nat(1),
        },
        "record" => TaskOutcome::Record(value.at(0).list(|leaf| match leaf.name() {
            "scalar" => scalar(leaf),
            "buffer" => TaskOutcome::OwnedBuffer(leaf.nat(0)),
            "other" => TaskOutcome::Unit,
            other => panic!("{}: unknown leaf {other}", leaf.id),
        })),
        "aborted" => TaskOutcome::JoinAborted {
            child: value.nat(0),
        },
        other => panic!("{}: unknown outcome {other}", value.id),
    }
}

fn refusal(value: Value<'_>) -> TaskLedgerError {
    use TaskLedgerError as E;
    let nat = |index| value.nat(index);
    match value.name() {
        "unknownTask" => E::UnknownTask(nat(0)),
        "inactiveTask" => E::InactiveTask(nat(0)),
        "duplicateTask" => E::DuplicateTask(nat(0)),
        "duplicateResource" => E::DuplicateResource(nat(0)),
        "notCustodian" => E::NotCustodian {
            task: nat(0),
            resource: nat(1),
        },
        "duplicateScope" => E::DuplicateScope(nat(0)),
        "unknownScope" => E::UnknownScope(nat(0)),
        "closedScope" => E::ClosedScope(nat(0)),
        "wrongScopeOwner" => E::WrongScopeOwner(nat(0)),
        "scopeNotInnermost" => E::ScopeNotInnermost(nat(0)),
        "scopeBusy" => E::ScopeBusy(nat(0)),
        "duplicateReservation" => E::DuplicateReservation(nat(0)),
        "unknownReservation" => E::UnknownReservation(nat(0)),
        "reservationResolved" => E::ReservationResolved(nat(0)),
        "wrongCreator" => E::WrongCreator,
        "duplicateCapture" => E::DuplicateCapture(nat(0)),
        "duplicateHandle" => E::DuplicateHandle(nat(0)),
        "unknownHandle" => E::UnknownHandle(nat(0)),
        "handleConsumed" => E::HandleConsumed(nat(0)),
        "childNotCompleted" => E::ChildNotCompleted(nat(0)),
        "rootCompletion" => E::RootCompletion,
        "taskBusy" => E::TaskBusy(nat(0)),
        "completionResourceMismatch" => E::CompletionResourceMismatch,
        "emptyErrorLabel" => E::EmptyErrorLabel,
        "loanOutstanding" => E::LoanOutstanding {
            resource: nat(0),
            outstanding: value.share(1),
            borrowers: value.at(2).nats(),
        },
        "shareExceedsAuthority" => E::ShareExceedsAuthority {
            resource: nat(0),
            outstanding: value.share(1),
            requested: value.share(2),
        },
        "invalidShare" => E::InvalidShare {
            resource: nat(0),
            requested: value.share(1),
        },
        "tooManyReaders" => E::TooManyReaders {
            resource: nat(0),
            limit: MAX_READERS,
        },
        "notReadable" => E::NotReadable {
            task: nat(0),
            resource: nat(1),
        },
        "leaseOutstanding" => E::LeaseOutstanding {
            resource: nat(0),
            ranges: value.at(1).list(Value::range),
            holders: value.at(2).nats(),
        },
        "overlappingLeases" => E::OverlappingLeases {
            resource: nat(0),
            requested: value.at(1).range(),
            held: value.at(2).range(),
        },
        "invalidLease" => E::InvalidLease {
            resource: nat(0),
            requested: value.at(1).range(),
        },
        "tooManyWriters" => E::TooManyWriters {
            resource: nat(0),
            limit: MAX_WRITERS,
        },
        "joinFailed" => E::JoinFailed(nat(0)),
        other => panic!("{}: unknown refusal {other}", value.id),
    }
}

/// A step's reply: a join's capsule, or the refusal.
type Reply = Result<Option<CompletionCapsule>, TaskLedgerError>;

fn reply(value: Value<'_>) -> Reply {
    match value.name() {
        "done" => Ok(None),
        "collected" => {
            let capsule = value.at(0);
            Ok(Some(CompletionCapsule {
                outcome: outcome(capsule.at(0)),
                resources: capsule.at(1).nats(),
            }))
        }
        "refused" => Err(refusal(value.at(0))),
        other => panic!("{}: unknown reply {other}", value.id),
    }
}

fn take(ledger: &mut ScopedTaskLedger, step: Value<'_>) -> Reply {
    let nat = |index| step.nat(index);
    let step = match step.name() {
        "use" => LedgerStep::Use {
            task: nat(0),
            resource: nat(1),
        },
        "read" => LedgerStep::Read {
            task: nat(0),
            resource: nat(1),
        },
        "acquire" => LedgerStep::Acquire {
            task: nat(0),
            resource: nat(1),
        },
        "drop" => LedgerStep::Drop {
            task: nat(0),
            resource: nat(1),
        },
        "enterScope" => LedgerStep::EnterScope {
            task: nat(0),
            scope: nat(1),
        },
        "exitScope" => LedgerStep::ExitScope {
            task: nat(0),
            scope: nat(1),
        },
        "reserve" => LedgerStep::Reserve {
            creator: nat(0),
            scope: nat(1),
            reservation: nat(2),
            resources: step.at(3).nats(),
            loans: step.at(4).list(|loan| (loan.nat(0), loan.share(1))),
            leases: step.at(5).list(|lease| (lease.nat(0), lease.at(1).range())),
        },
        "rollback" => LedgerStep::Rollback {
            creator: nat(0),
            reservation: nat(1),
        },
        "commit" => LedgerStep::Commit {
            creator: nat(0),
            reservation: nat(1),
            child: nat(2),
            handle: nat(3),
        },
        "complete" => LedgerStep::Complete {
            child: nat(0),
            outcome: outcome(step.at(1)),
            resources: step.at(2).nats(),
        },
        "join" => LedgerStep::Join {
            creator: nat(0),
            handle: nat(1),
        },
        "failJoin" => LedgerStep::FailJoin {
            creator: nat(0),
            handle: nat(1),
        },
        other => panic!("{}: unknown step {other}", step.id),
    };
    ledger.apply(&step)
}

fn holder(value: Value<'_>) -> ShareHolder {
    match value.name() {
        "borrower" => ShareHolder::Borrower(value.nat(0)),
        "pending" => ShareHolder::Pending(value.nat(0)),
        other => panic!("{}: unknown holder {other}", value.id),
    }
}

fn resource(value: Value<'_>) -> ResourceState {
    match value.name() {
        "live" => {
            let custodian = value.at(0);
            ResourceState::Live(match custodian.name() {
                "task" => Custodian::Task(custodian.nat(0)),
                "reservation" => Custodian::Reservation(custodian.nat(0)),
                "capsule" => Custodian::Capsule(custodian.nat(0)),
                other => panic!("{}: unknown custodian {other}", value.id),
            })
        }
        "dropped" => ResourceState::Dropped,
        "loaned" => ResourceState::Loaned {
            owner: value.nat(0),
            shares: value
                .at(1)
                .list(|entry| (holder(entry.at(0)), entry.share(1))),
        },
        "leased" => ResourceState::WriteLeased {
            owner: value.nat(0),
            leases: value
                .at(1)
                .list(|entry| (holder(entry.at(0)), entry.at(1).range())),
        },
        other => panic!("{}: unknown state {other}", value.id),
    }
}

fn phase(value: Value<'_>) -> TaskState {
    match value.name() {
        "active" => TaskState::Active,
        "completed" => TaskState::Completed,
        "joined" => TaskState::Joined,
        other => panic!("{}: unknown phase {other}", value.id),
    }
}

/// The name of a refusal, for the coverage check.
fn kind(error: &TaskLedgerError) -> String {
    let text = format!("{error:?}");
    let end = text.find([' ', '(']).unwrap_or(text.len());
    text[..end].to_owned()
}

fn check(row: &VectorRow, refused: &mut BTreeSet<String>) -> usize {
    let id = row.id.as_str();
    let read = |value| Value { value, id };
    let expected = read(row.expected_ctor());
    let steps = read(row.ctor("steps")).list(|step| step);
    let replies = expected.at(0).list(reply);
    assert_eq!(steps.len(), replies.len(), "{id}");
    let mut ledger = ScopedTaskLedger::default();
    for (index, (step, expected)) in steps.iter().zip(&replies).enumerate() {
        let before = ledger.clone();
        let found = take(&mut ledger, *step);
        assert_eq!(&found, expected, "{id}: step {index}, {}", step.name());
        if let Err(error) = found {
            assert_eq!(ledger, before, "{id}: step {index} was refused and changed");
            refused.insert(kind(&error));
        }
    }
    let probes = read(row.ctor("probes")).nats();
    let resources = expected.at(1).list(|state| state.option(resource));
    let tasks = expected.at(2).list(|state| state.option(phase));
    assert_eq!((probes.len(), probes.len()), (resources.len(), tasks.len()));
    for ((&probe, state), task) in probes.iter().zip(resources).zip(tasks) {
        assert_eq!(ledger.resource_state(probe), state, "{id}: {probe}");
        assert_eq!(ledger.task_state(probe), task, "{id}: {probe}");
    }
    steps.len()
}

#[test]
fn the_ledger_replies_like_the_lean_ledger() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/task_ledger.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.TaskLedger");
    let (mut rows, mut steps, mut refused) = (0, 0, BTreeSet::new());
    for table in &file.tables {
        for row in &table.vectors {
            rows += 1;
            steps += check(row, &mut refused);
        }
    }
    // Every refusal but `LoanNotOutstanding` and `LeaseNotOutstanding`. Those
    // two guard the ledger's own records, and no list of steps is known to
    // reach them.
    assert_eq!((rows, steps, refused.len()), (167, 2623, 34), "{refused:?}");
}

/// A recording ledger decides like any other and keeps exactly the admitted
/// calls, the check that a drop makes itself not among them.
#[test]
fn a_recording_ledger_keeps_the_admitted_steps() {
    let mut ledger = ScopedTaskLedger::recording();
    ledger.acquire(0, 1).unwrap();
    ledger.acquire(0, 1).unwrap_err();
    ledger.use_resource(0, 1).unwrap();
    ledger.read_resource(0, 2).unwrap_err();
    ledger.drop_resource(0, 1).unwrap();
    ledger.enter_scope(0, 10).unwrap();
    ledger.reserve(0, 10, 3, &[1]).unwrap_err();
    ledger.exit_scope(0, 10).unwrap();
    let steps = [
        LedgerStep::Acquire {
            task: 0,
            resource: 1,
        },
        LedgerStep::Use {
            task: 0,
            resource: 1,
        },
        LedgerStep::Drop {
            task: 0,
            resource: 1,
        },
        LedgerStep::EnterScope { task: 0, scope: 10 },
        LedgerStep::ExitScope { task: 0, scope: 10 },
    ];
    assert_eq!(ledger.recorded_steps(), steps);
    let mut plain = ScopedTaskLedger::default();
    for step in &steps {
        assert_eq!(plain.apply(step), Ok(None));
    }
    assert!(plain.recorded_steps().is_empty());
}
