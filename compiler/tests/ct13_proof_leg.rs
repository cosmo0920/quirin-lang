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

//! CTP-1 — CT13 proof leg ("Second create fails after first succeeds — First
//! task must still be joined"), bound over `QCore.TaskTraceFailures` and
//! `QCore.Ct13SecondCreateFailure`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, admitted_linearizations, relate,
};

const CT13_SOURCE: &str = include_str!("fixtures/ct/CT13/case.qr");

/// `QCore.Ct13SecondCreateFailure.ct13_trace_digest`, proved by the Lean kernel.
const CT13_LEAN_TRACE_DIGEST: u64 = 2143685617637265337;

const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT13's trace carries no negative payload")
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
            panic!("fixed-width outcomes are outside CT13's trace")
        }
        ObservedOutcome::Record(_) => {
            panic!("record outcomes are outside CT13's trace")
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
            panic!("typed payload events are outside CT13's trace")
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

fn spawn_first() -> ObservedEvent {
    ObservedEvent::Spawned {
        child: 1,
        worker: 0,
    }
}

fn failed_second() -> ObservedEvent {
    ObservedEvent::CreationFailed { worker: 0 }
}

fn child_one_result() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::I32(42),
    }
}

fn join_first() -> ObservedEvent {
    ObservedEvent::Joined { child: 1 }
}

fn root_result() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::I32(42),
    }
}

fn reference_run() -> Vec<ObservedEvent> {
    vec![
        spawn_first(),
        failed_second(),
        child_one_result(),
        join_first(),
        root_result(),
    ]
}

fn parent_order() -> Vec<ObservedEvent> {
    vec![spawn_first(), failed_second(), join_first(), root_result()]
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

/// Transcribes `QCore.Ct13SecondCreateFailure.dischargesSecondCreateFailure`.
fn discharges_second_create_failure(trace: &[ObservedEvent]) -> bool {
    let creations_one = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Spawned { child: 1, .. }))
        .count();
    let any_spawns = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Spawned { .. }))
        .count();
    let failures = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::CreationFailed { .. }))
        .count();
    let completions_one = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Completed { task: 1, .. }))
        .count();
    let joins_one = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Joined { child: 1 }))
        .count();
    trace.len() == 5
        && projection(trace, 0) == parent_order()
        && projection(trace, 1) == vec![child_one_result()]
        && creations_one == 1
        && any_spawns == 1
        && failures == 1
        && completions_one == 1
        && joins_one == 1
}

fn ct13_events(script: &TaskExecutionScript) -> Vec<ObservedEvent> {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT13_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT13 is a mapped, accepted task module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT13 lowers to a checked task module");
    let observation = execute_task_module(checked, script).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    order.events().to_vec()
}

#[test]
fn ct13_artifact_is_the_lean_proved_second_create_failure_shape() {
    let script = TaskExecutionScript {
        spawn_outcomes: vec![true, false],
        allocation_outcomes: Vec::new(),
        join_outcomes: vec![],
    };
    let events = ct13_events(&script);
    assert_eq!(events, reference_run());
    assert_eq!(mix_trace(&events), CT13_LEAN_TRACE_DIGEST);
    assert!(discharges_second_create_failure(&events));
    let order = AdmittedCausalOrder::declare(events.clone()).unwrap();
    assert!(relate(&order, &events).is_ok());
    let admitted = admitted_linearizations(&order, 10_000).unwrap();
    assert_eq!(admitted.len(), 2);
    for rendering in &admitted {
        assert!(discharges_second_create_failure(rendering));
    }
}

#[test]
fn the_procedure_refuses_the_lean_named_mutations_and_default_arm() {
    let default_events = ct13_events(&TaskExecutionScript::default());
    assert!(!discharges_second_create_failure(&default_events));

    let unjoined_first = vec![
        spawn_first(),
        failed_second(),
        child_one_result(),
        root_result(),
    ];
    let missing_failure = vec![
        spawn_first(),
        child_one_result(),
        join_first(),
        root_result(),
    ];
    let second_spawned = vec![
        spawn_first(),
        ObservedEvent::Spawned {
            child: 2,
            worker: 0,
        },
        child_one_result(),
        join_first(),
        root_result(),
    ];
    let wrong_child_result = vec![
        spawn_first(),
        failed_second(),
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::I32(7),
        },
        join_first(),
        root_result(),
    ];
    let double_join = vec![
        spawn_first(),
        failed_second(),
        child_one_result(),
        join_first(),
        join_first(),
        root_result(),
    ];
    for (name, mutant) in [
        ("an unjoined first child", unjoined_first),
        ("a missing creation failure", missing_failure),
        ("a second spawned child", second_spawned),
        ("a wrong child result", wrong_child_result),
        ("a double join", double_join),
    ] {
        assert!(
            !discharges_second_create_failure(&mutant),
            "{name} must be refused"
        );
    }
}
