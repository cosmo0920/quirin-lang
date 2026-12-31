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

//! `CTP-6` — CT14 proof leg ("Child finishes but parent has not joined — No
//! restored parent authority"), bound over `QCore.Ct14CompletedUnjoinedCustody`
//! (`proof/AuditCt14CompletedUnjoinedCustody.lean`).
//!
//! Card `CTP-6` gives CT14 its own distinct source artifact (route c):
//! `compiler/tests/fixtures/ct/CT14/case.qr` allocates buffer `1` with payload
//! `7`, moves it to `worker`, which writes `42` and returns `move buffer` into
//! the completion capsule; the parent joins, reads `42`, drops, and returns
//! `42`. This produces an 8-event F02 trace distinct from both CT01's 7-event
//! `roundTrip` and CT12's 5-event creation-failure trace.
//!
//! This leg binds `QCore.Ct14CompletedUnjoinedCustody` to CT14's own artifact:
//! 1. compiles `fixtures/ct/CT14/case.qr` through `compile_files`, executes
//!    the checked `TaskModule`, derives `AdmittedCausalOrder::derive`, and
//!    verifies the exact 8-event trace and Lean-proved digest
//!    (`CT14_LEAN_TRACE_DIGEST`, distinct from CT01's digest);
//! 2. runs the clause-for-clause transcription of
//!    `dischargesCompletedUnjoinedCustody` over every F02-admitted
//!    linearization;
//! 3. verifies the six Lean-proved trace refusal mutants are refused;
//! 4. verifies CT14's two Q600 refusal controls (`read_before_join.qr`,
//!    `drop_before_join.qr`) fail at Q600, matching
//!    `ct14_completed_unjoined_parent_has_no_authority`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, admitted_linearizations, relate,
};

const CT14_SOURCE: &str = include_str!("fixtures/ct/CT14/case.qr");
const CT14_READ_BEFORE_JOIN_CONTROL: &str = include_str!("fixtures/ct/CT14/read_before_join.qr");
const CT14_DROP_BEFORE_JOIN_CONTROL: &str = include_str!("fixtures/ct/CT14/drop_before_join.qr");

/// `QCore.Ct14CompletedUnjoinedCustody.ct14_trace_digest`, proved by the Lean
/// kernel on CT14's 8-event trace (distinct from CT01's `13023433800416048247`).
const CT14_LEAN_TRACE_DIGEST: u64 = 5713052221730004585;

const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT14's trace carries no negative payload")
}

fn encode_outcome(outcome: &ObservedOutcome) -> u64 {
    match outcome {
        ObservedOutcome::Unit => 0,
        ObservedOutcome::I32(value) => 1 + 4 * natural(*value),
        ObservedOutcome::Buffer(buffer) => 2 + 4 * buffer,
        other => panic!("unexpected outcome in CT14 trace: {other:?}"),
    }
}

fn encode_event(event: &ObservedEvent) -> u64 {
    match event {
        ObservedEvent::Allocated {
            task,
            buffer,
            payload,
        } => 1 + 16 * (task + 8 * (buffer + 64 * natural(*payload))),
        ObservedEvent::AllocationFailed { task } => 2 + 16 * task,
        ObservedEvent::Spawned { child, worker } => 3 + 16 * (child + 8 * worker),
        ObservedEvent::CreationFailed { worker } => 4 + 16 * worker,
        ObservedEvent::Read {
            task,
            buffer,
            value,
        } => 5 + 16 * (task + 8 * (buffer + 64 * natural(*value))),
        ObservedEvent::Written {
            task,
            buffer,
            value,
        } => 11 + 16 * (task + 8 * (buffer + 64 * natural(*value))),
        ObservedEvent::Dropped { task, buffer } => 6 + 16 * (task + 8 * buffer),
        ObservedEvent::Loaned { borrower, buffer } => 7 + 16 * (borrower + 8 * buffer),
        ObservedEvent::Returned { borrower, buffer } => 8 + 16 * (borrower + 8 * buffer),
        ObservedEvent::Completed { task, outcome } => 9 + 16 * (task + 8 * encode_outcome(outcome)),
        ObservedEvent::Joined { child } => 10 + 16 * child,
        ObservedEvent::JoinFailed { child } => 12 + 16 * child,
        ObservedEvent::TypedAllocated { .. }
        | ObservedEvent::TypedRead { .. }
        | ObservedEvent::TypedWritten { .. } => {
            panic!("typed payload events are outside CT14's trace")
        }
    }
}

fn mix_trace(trace: &[ObservedEvent]) -> u64 {
    trace.iter().fold(TRACE_SEED, |accumulator, event| {
        accumulator
            .wrapping_mul(TRACE_MUL)
            .wrapping_add(encode_event(event))
            .wrapping_add(1)
    })
}

fn allocation() -> ObservedEvent {
    ObservedEvent::Allocated {
        task: 0,
        buffer: 1,
        payload: 7,
    }
}

fn creation() -> ObservedEvent {
    ObservedEvent::Spawned {
        child: 1,
        worker: 0,
    }
}

fn child_write() -> ObservedEvent {
    ObservedEvent::Written {
        task: 1,
        buffer: 1,
        value: 42,
    }
}

fn child_return() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::Buffer(1),
    }
}

fn collection() -> ObservedEvent {
    ObservedEvent::Joined { child: 1 }
}

fn read_back() -> ObservedEvent {
    ObservedEvent::Read {
        task: 0,
        buffer: 1,
        value: 42,
    }
}

fn release() -> ObservedEvent {
    ObservedEvent::Dropped { task: 0, buffer: 1 }
}

fn root_result() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::I32(42),
    }
}

fn reference_run() -> Vec<ObservedEvent> {
    vec![
        allocation(),
        creation(),
        child_write(),
        child_return(),
        collection(),
        read_back(),
        release(),
        root_result(),
    ]
}

fn parent_order() -> Vec<ObservedEvent> {
    vec![
        allocation(),
        creation(),
        collection(),
        read_back(),
        release(),
        root_result(),
    ]
}

fn child_order() -> Vec<ObservedEvent> {
    vec![child_write(), child_return()]
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

fn is_parent_buffer_access(event: &ObservedEvent) -> bool {
    matches!(
        event,
        ObservedEvent::Read {
            task: 0,
            buffer: 1,
            ..
        } | ObservedEvent::Written {
            task: 0,
            buffer: 1,
            ..
        } | ObservedEvent::Dropped { task: 0, buffer: 1 }
    )
}

fn completion_precedes_join(trace: &[ObservedEvent]) -> bool {
    let c_idx = trace
        .iter()
        .position(|e| matches!(e, ObservedEvent::Completed { task: 1, .. }));
    let j_idx = trace
        .iter()
        .position(|e| matches!(e, ObservedEvent::Joined { child: 1 }));
    matches!((c_idx, j_idx), (Some(c), Some(j)) if c < j)
}

fn no_parent_buffer_access_before_join(trace: &[ObservedEvent]) -> bool {
    let Some(j_idx) = trace
        .iter()
        .position(|e| matches!(e, ObservedEvent::Joined { child: 1 }))
    else {
        return false;
    };
    trace
        .iter()
        .enumerate()
        .filter(|(_, e)| is_parent_buffer_access(e))
        .all(|(idx, _)| j_idx < idx)
}

/// Clause-for-clause transcription of
/// `QCore.Ct14CompletedUnjoinedCustody.dischargesCompletedUnjoinedCustody`.
fn discharges_completed_unjoined_custody(trace: &[ObservedEvent]) -> bool {
    trace.len() == 8
        && projection(trace, 0) == parent_order()
        && projection(trace, 1) == child_order()
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Allocated { buffer: 1, .. }))
            .count()
            == 1
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Dropped { buffer: 1, .. }))
            .count()
            == 1
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Completed { task: 1, .. }))
            .count()
            == 1
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Joined { child: 1 }))
            .count()
            == 1
        && completion_precedes_join(trace)
        && no_parent_buffer_access_before_join(trace)
}

#[test]
fn ct14_artifact_is_the_lean_proved_completed_unjoined_custody_shape() {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT14_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT14 must compile as an accepted ScopedOwnedTasksV1 module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT14 must lower to a checked task module");
    let observation = execute_task_module(checked, &TaskExecutionScript::default())
        .expect("CT14 default reference execution must succeed");
    let order = AdmittedCausalOrder::derive(&observation)
        .expect("CT14's 8-event trace must derive under F02");

    assert_eq!(order.events(), reference_run().as_slice());
    assert_eq!(
        mix_trace(order.events()),
        CT14_LEAN_TRACE_DIGEST,
        "CT14 artifact trace must reproduce QCore.Ct14CompletedUnjoinedCustody.ct14_trace_digest"
    );
    assert!(discharges_completed_unjoined_custody(order.events()));

    // Every F02-admitted linearization discharges the property.
    let linearizations =
        admitted_linearizations(&order, 100_000).expect("bounded linearization enumeration");
    assert!(!linearizations.is_empty());
    for candidate in &linearizations {
        assert!(relate(&order, candidate).is_ok());
        assert!(
            discharges_completed_unjoined_custody(candidate),
            "admitted linearization must discharge CT14 custody property: {candidate:?}"
        );
    }

    // Six Lean-proved refusal controls (non-vacuity).
    let mutants: &[(&str, Vec<ObservedEvent>)] = &[
        (
            "parent_read_after_child_completion_before_join",
            vec![
                allocation(),
                creation(),
                child_write(),
                child_return(),
                read_back(),
                collection(),
                release(),
                root_result(),
            ],
        ),
        (
            "parent_drop_after_child_completion_before_join",
            vec![
                allocation(),
                creation(),
                child_write(),
                child_return(),
                release(),
                collection(),
                read_back(),
                root_result(),
            ],
        ),
        (
            "join_before_child_completion",
            vec![
                allocation(),
                creation(),
                child_write(),
                collection(),
                child_return(),
                read_back(),
                release(),
                root_result(),
            ],
        ),
        (
            "missing_join",
            vec![
                allocation(),
                creation(),
                child_write(),
                child_return(),
                read_back(),
                release(),
                root_result(),
            ],
        ),
        (
            "double_release",
            vec![
                allocation(),
                creation(),
                child_write(),
                child_return(),
                collection(),
                read_back(),
                release(),
                release(),
                root_result(),
            ],
        ),
        (
            "stale_initial_payload_read",
            vec![
                allocation(),
                creation(),
                child_write(),
                child_return(),
                collection(),
                ObservedEvent::Read {
                    task: 0,
                    buffer: 1,
                    value: 7,
                },
                release(),
                root_result(),
            ],
        ),
    ];
    for (name, mutant) in mutants {
        assert!(
            !discharges_completed_unjoined_custody(mutant),
            "mutant `{name}` must be refused by CT14 decision procedure"
        );
    }

    // Q600 refusal controls: parent read/drop before join are statically refused,
    // matching `QCore.Ct14CompletedUnjoinedCustody.ct14_completed_unjoined_parent_has_no_authority`.
    for (name, source) in [
        ("read_before_join.qr", CT14_READ_BEFORE_JOIN_CONTROL),
        ("drop_before_join.qr", CT14_DROP_BEFORE_JOIN_CONTROL),
    ] {
        let errors = compile_files(&[SourceFile::new(name, source)], &CompileOptions::default())
            .expect_err("before-join parent buffer use must refuse at Q600");
        assert!(
            errors
                .iter()
                .any(|e| e.code == "Q600" && e.message.contains("not an initialized owned buffer")),
            "{name}: expected Q600 refusal, got {errors:?}"
        );
    }
}
