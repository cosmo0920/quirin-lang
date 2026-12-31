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

//! CTP-1 — CT12 proof leg ("Create fails before any child starts — Capture
//! state restored; no task obligation"), bound over the extended F02 failure
//! alphabet (`QCore.TaskTraceFailures`, `QCore.Ct12CreationFailure`).
//!
//! Under the default script CT12 produces CT01's 7-event `roundTrip`. Under
//! `spawn_outcomes: [false]`, CT12's own artifact produces a distinct 5-event
//! single-actor trace whose `CreationFailed` event is attributed to `ROOT_TASK`
//! (0) under P3 (flat scopes).

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, admitted_linearizations, relate,
};

const CT12_SOURCE: &str = include_str!("fixtures/ct/CT12/case.qr");

/// `QCore.Ct12CreationFailure.ct12_trace_digest`, proved by the Lean kernel on
/// CT12's 5-event creation-failure trace (distinct from CT01's 7-event digest
/// `13023433800416048247`).
const CT12_LEAN_TRACE_DIGEST: u64 = 5748388844315545111;

const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT12's trace carries no negative payload")
}

fn error_tag_code(tag: &str) -> u64 {
    match tag {
        "AllocError" => 1,
        "SpawnError" => 2,
        "WorkerError::Failed" => 3,
        "Recovery::Failed" => 4,
        other => panic!("unexpected error tag in F02 failure alphabet: {other}"),
    }
}

fn encode_outcome(outcome: &ObservedOutcome) -> u64 {
    match outcome {
        ObservedOutcome::Unit => 0,
        ObservedOutcome::I32(value) => 1 + 4 * natural(*value),
        ObservedOutcome::Buffer(buffer) => 2 + 4 * buffer,
        ObservedOutcome::Error(tag) => 3 + 4 * (2 * error_tag_code(tag)),
        ObservedOutcome::ErrorWithBuffer { tag, buffer } => {
            3 + 4 * (1 + 2 * (error_tag_code(tag) + 64 * buffer))
        }
        ObservedOutcome::Fixed { .. } => {
            panic!("fixed-width outcomes are outside CT12's trace")
        }
        ObservedOutcome::Record(_) => {
            panic!("record outcomes are outside CT12's trace")
        }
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
            panic!("typed payload events are outside CT12's trace")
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
        payload: 42,
    }
}

fn failed_create() -> ObservedEvent {
    ObservedEvent::CreationFailed { worker: 0 }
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
        failed_create(),
        read_back(),
        release(),
        root_result(),
    ]
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

/// Transcribes `QCore.Ct12CreationFailure.dischargesCreationFailure`.
fn discharges_creation_failure(trace: &[ObservedEvent]) -> bool {
    let allocations = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Allocated { buffer: 1, .. }))
        .count();
    let releases = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Dropped { buffer: 1, .. }))
        .count();
    let failures = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::CreationFailed { .. }))
        .count();
    let spawns = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Spawned { .. }))
        .count();
    let joins = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Joined { .. }))
        .count();
    trace.len() == 5
        && projection(trace, 0) == reference_run()
        && allocations == 1
        && releases == 1
        && failures == 1
        && spawns == 0
        && joins == 0
}

fn ct12_events(script: &TaskExecutionScript) -> Vec<ObservedEvent> {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT12_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT12 is a mapped, accepted task module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT12 lowers to a checked task module");
    let observation = execute_task_module(checked, script).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    order.events().to_vec()
}

#[test]
fn ct12_artifact_is_the_lean_proved_creation_failure_shape() {
    let script = TaskExecutionScript {
        spawn_outcomes: vec![false],
        allocation_outcomes: Vec::new(),
        join_outcomes: vec![],
    };
    let events = ct12_events(&script);
    assert_eq!(events, reference_run());
    assert_eq!(mix_trace(&events), CT12_LEAN_TRACE_DIGEST);
    assert!(discharges_creation_failure(&events));
    let order = AdmittedCausalOrder::declare(events.clone()).unwrap();
    assert!(relate(&order, &events).is_ok());
    let admitted = admitted_linearizations(&order, 10_000).unwrap();
    assert_eq!(admitted, vec![reference_run()]);
}

#[test]
fn the_procedure_refuses_the_lean_named_mutations_and_default_arm() {
    // Control: the default (successful spawn) run of CT12 is CT01's roundTrip
    // and must NOT satisfy CT12's creation-failure procedure.
    let default_events = ct12_events(&TaskExecutionScript::default());
    assert!(!discharges_creation_failure(&default_events));
    assert_ne!(mix_trace(&default_events), CT12_LEAN_TRACE_DIGEST);

    let spawned_child = vec![
        allocation(),
        ObservedEvent::Spawned {
            child: 1,
            worker: 0,
        },
        read_back(),
        release(),
        root_result(),
    ];
    let missing_failure = vec![allocation(), read_back(), release(), root_result()];
    let missing_release = vec![allocation(), failed_create(), read_back(), root_result()];
    let double_release = vec![
        allocation(),
        failed_create(),
        read_back(),
        release(),
        release(),
        root_result(),
    ];
    let wrong_payload = vec![
        allocation(),
        failed_create(),
        ObservedEvent::Read {
            task: 0,
            buffer: 1,
            value: 7,
        },
        release(),
        root_result(),
    ];
    for (name, mutant) in [
        ("a spawned child", spawned_child),
        ("a missing creation failure", missing_failure),
        ("a missing release", missing_release),
        ("a double release", double_release),
        ("a wrong restored payload", wrong_payload),
    ] {
        assert!(
            !discharges_creation_failure(&mutant),
            "{name} must be refused"
        );
    }
}
