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

//! CTP-1 — CT20 proof leg ("In-scope handler joins siblings before rethrow —
//! Accept with all result obligations accounted"), bound over
//! `QCore.TaskTraceFailures` and `QCore.Ct20HandlerSiblingJoin`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, admitted_linearizations, relate,
};

const CT20_SOURCE: &str = include_str!("fixtures/ct/CT20/case.qr");

/// `QCore.Ct20HandlerSiblingJoin.ct20_trace_digest`, proved by the Lean kernel.
const CT20_LEAN_TRACE_DIGEST: u64 = 8210211219386417604;

const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT20's trace carries no negative payload")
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
            panic!("fixed-width outcomes are outside CT20's trace")
        }
        ObservedOutcome::Record(_) => {
            panic!("record outcomes are outside CT20's trace")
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
            panic!("typed payload events are outside CT20's trace")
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

fn parent_alloc() -> ObservedEvent {
    ObservedEvent::Allocated {
        task: 0,
        buffer: 1,
        payload: 42,
    }
}

fn spawn_first() -> ObservedEvent {
    ObservedEvent::Spawned {
        child: 1,
        worker: 0,
    }
}

fn failed_second() -> ObservedEvent {
    ObservedEvent::CreationFailed { worker: 1 }
}

fn child_one_return() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::Buffer(1),
    }
}

fn join_first() -> ObservedEvent {
    ObservedEvent::Joined { child: 1 }
}

fn parent_drop() -> ObservedEvent {
    ObservedEvent::Dropped { task: 0, buffer: 1 }
}

fn root_rethrow() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::Error("SpawnError".into()),
    }
}

fn reference_run() -> Vec<ObservedEvent> {
    vec![
        parent_alloc(),
        spawn_first(),
        failed_second(),
        child_one_return(),
        join_first(),
        parent_drop(),
        root_rethrow(),
    ]
}

fn parent_order() -> Vec<ObservedEvent> {
    vec![
        parent_alloc(),
        spawn_first(),
        failed_second(),
        join_first(),
        parent_drop(),
        root_rethrow(),
    ]
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

/// Transcribes `QCore.Ct20HandlerSiblingJoin.dischargesHandlerSiblingJoin`.
fn discharges_handler_sibling_join(trace: &[ObservedEvent]) -> bool {
    let allocations = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Allocated { buffer: 1, .. }))
        .count();
    let releases = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Dropped { buffer: 1, .. }))
        .count();
    let creations = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Spawned { child: 1, .. }))
        .count();
    let failures = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::CreationFailed { .. }))
        .count();
    let completions = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Completed { task: 1, .. }))
        .count();
    let joins = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Joined { child: 1 }))
        .count();
    trace.len() == 7
        && projection(trace, 0) == parent_order()
        && projection(trace, 1) == vec![child_one_return()]
        && allocations == 1
        && releases == 1
        && creations == 1
        && failures == 1
        && completions == 1
        && joins == 1
}

fn ct20_events(script: &TaskExecutionScript) -> Vec<ObservedEvent> {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT20_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT20 is a mapped, accepted task module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT20 lowers to a checked task module");
    let observation = execute_task_module(checked, script).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    order.events().to_vec()
}

#[test]
fn ct20_artifact_is_the_lean_proved_handler_sibling_join_shape() {
    let script = TaskExecutionScript {
        spawn_outcomes: vec![true, false],
        allocation_outcomes: Vec::new(),
        join_outcomes: vec![],
    };
    let events = ct20_events(&script);
    assert_eq!(events, reference_run());
    assert_eq!(mix_trace(&events), CT20_LEAN_TRACE_DIGEST);
    assert!(discharges_handler_sibling_join(&events));
    let order = AdmittedCausalOrder::declare(events.clone()).unwrap();
    assert!(relate(&order, &events).is_ok());
    let admitted = admitted_linearizations(&order, 10_000).unwrap();
    assert_eq!(admitted.len(), 2);
    for rendering in &admitted {
        assert!(discharges_handler_sibling_join(rendering));
    }
}

#[test]
fn the_procedure_refuses_the_lean_named_mutations_and_default_arm() {
    let default_events = ct20_events(&TaskExecutionScript::default());
    assert!(!discharges_handler_sibling_join(&default_events));

    let unjoined_sibling = vec![
        parent_alloc(),
        spawn_first(),
        failed_second(),
        child_one_return(),
        parent_drop(),
        root_rethrow(),
    ];
    let undropped_buffer = vec![
        parent_alloc(),
        spawn_first(),
        failed_second(),
        child_one_return(),
        join_first(),
        root_rethrow(),
    ];
    let missing_failure = vec![
        parent_alloc(),
        spawn_first(),
        child_one_return(),
        join_first(),
        parent_drop(),
        root_rethrow(),
    ];
    let wrong_rethrown_error = vec![
        parent_alloc(),
        spawn_first(),
        failed_second(),
        child_one_return(),
        join_first(),
        parent_drop(),
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::Error("AllocError".into()),
        },
    ];
    let wrong_returned_generation = vec![
        parent_alloc(),
        spawn_first(),
        failed_second(),
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::Buffer(2),
        },
        join_first(),
        parent_drop(),
        root_rethrow(),
    ];
    for (name, mutant) in [
        ("an unjoined sibling", unjoined_sibling),
        ("an undropped returned buffer", undropped_buffer),
        ("a missing creation failure", missing_failure),
        ("a wrong rethrown error", wrong_rethrown_error),
        ("a wrong returned generation", wrong_returned_generation),
    ] {
        assert!(
            !discharges_handler_sibling_join(&mutant),
            "{name} must be refused"
        );
    }
}
