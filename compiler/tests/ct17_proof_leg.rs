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

//! CTP-1 — CT17 proof leg ("Worker error payload contains owned result — Join
//! transfers it exactly once"), bound over `QCore.TaskTraceFailures` and
//! `QCore.Ct17ErrorPayloadTransfer`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{
    TaskExecutionScript, execute_task_module_with_worker_allocations,
};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, admitted_linearizations, relate,
};
use std::collections::BTreeMap;

const CT17_SOURCE: &str = include_str!("fixtures/ct/CT17/case.qr");

/// `QCore.Ct17ErrorPayloadTransfer.ct17_trace_digest`, proved by the Lean kernel.
const CT17_LEAN_TRACE_DIGEST: u64 = 4568957135432331187;

const PAYLOAD_BUFFER: u64 = 1;
const WORKER_LOCAL_BUFFER: u64 = 4_294_967_297;
const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT17's trace carries no negative payload")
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
            panic!("fixed-width outcomes are outside CT17's trace")
        }
        ObservedOutcome::Record(_) => {
            panic!("record outcomes are outside CT17's trace")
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
            panic!("typed payload events are outside CT17's trace")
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
        buffer: PAYLOAD_BUFFER,
        payload: 42,
    }
}

fn spawn_worker() -> ObservedEvent {
    ObservedEvent::Spawned {
        child: 1,
        worker: 1,
    }
}

fn worker_alloc() -> ObservedEvent {
    ObservedEvent::Allocated {
        task: 1,
        buffer: WORKER_LOCAL_BUFFER,
        payload: 7,
    }
}

fn worker_alloc_failed() -> ObservedEvent {
    ObservedEvent::AllocationFailed { task: 1 }
}

fn worker_drop() -> ObservedEvent {
    ObservedEvent::Dropped {
        task: 1,
        buffer: WORKER_LOCAL_BUFFER,
    }
}

fn worker_error_payload() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::ErrorWithBuffer {
            tag: "Recovery::Failed".into(),
            buffer: PAYLOAD_BUFFER,
        },
    }
}

fn join_worker() -> ObservedEvent {
    ObservedEvent::Joined { child: 1 }
}

fn parent_read() -> ObservedEvent {
    ObservedEvent::Read {
        task: 0,
        buffer: PAYLOAD_BUFFER,
        value: 42,
    }
}

fn parent_drop() -> ObservedEvent {
    ObservedEvent::Dropped {
        task: 0,
        buffer: PAYLOAD_BUFFER,
    }
}

fn root_result() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::I32(42),
    }
}

fn reference_run() -> Vec<ObservedEvent> {
    vec![
        parent_alloc(),
        spawn_worker(),
        worker_alloc(),
        worker_alloc_failed(),
        worker_drop(),
        worker_error_payload(),
        join_worker(),
        parent_read(),
        parent_drop(),
        root_result(),
    ]
}

fn parent_order() -> Vec<ObservedEvent> {
    vec![
        parent_alloc(),
        spawn_worker(),
        join_worker(),
        parent_read(),
        parent_drop(),
        root_result(),
    ]
}

fn worker_order() -> Vec<ObservedEvent> {
    vec![
        worker_alloc(),
        worker_alloc_failed(),
        worker_drop(),
        worker_error_payload(),
    ]
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

/// Transcribes `QCore.Ct17ErrorPayloadTransfer.dischargesErrorPayloadTransfer`.
fn discharges_error_payload_transfer(trace: &[ObservedEvent]) -> bool {
    let payload_allocs = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Allocated { buffer, .. } if *buffer == PAYLOAD_BUFFER))
        .count();
    let payload_drops = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Dropped { buffer, .. } if *buffer == PAYLOAD_BUFFER))
        .count();
    let worker_allocs = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Allocated { buffer, .. } if *buffer == WORKER_LOCAL_BUFFER))
        .count();
    let worker_drops = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Dropped { buffer, .. } if *buffer == WORKER_LOCAL_BUFFER))
        .count();
    let completions = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Completed { task: 1, .. }))
        .count();
    let joins = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Joined { child: 1 }))
        .count();
    trace.len() == 10
        && projection(trace, 0) == parent_order()
        && projection(trace, 1) == worker_order()
        && payload_allocs == 1
        && payload_drops == 1
        && worker_allocs == 1
        && worker_drops == 1
        && completions == 1
        && joins == 1
}

fn ct17_events(
    script: &TaskExecutionScript,
    worker_allocations: &BTreeMap<u64, Vec<bool>>,
) -> Vec<ObservedEvent> {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT17_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT17 is a mapped, accepted task module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT17 lowers to a checked task module");
    let observation =
        execute_task_module_with_worker_allocations(checked, script, worker_allocations).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    order.events().to_vec()
}

#[test]
fn ct17_artifact_is_the_lean_proved_error_payload_transfer_shape() {
    let script = TaskExecutionScript {
        spawn_outcomes: vec![true],
        allocation_outcomes: vec![true],
        join_outcomes: vec![],
    };
    let worker_allocations = BTreeMap::from([(1u64, vec![true, false])]);
    let events = ct17_events(&script, &worker_allocations);
    assert_eq!(events, reference_run());
    assert_eq!(mix_trace(&events), CT17_LEAN_TRACE_DIGEST);
    assert!(discharges_error_payload_transfer(&events));
    let order = AdmittedCausalOrder::declare(events.clone()).unwrap();
    assert!(relate(&order, &events).is_ok());
    let admitted = admitted_linearizations(&order, 10_000).unwrap();
    assert_eq!(admitted, vec![reference_run()]);
}

#[test]
fn the_procedure_refuses_the_lean_named_mutations_and_success_arm() {
    // Control: the default (success) run drops the payload inside the worker
    // and never raises `Recovery::Failed`, so it must not satisfy the procedure.
    let default_events = ct17_events(&TaskExecutionScript::default(), &BTreeMap::new());
    assert!(!discharges_error_payload_transfer(&default_events));

    let undelivered_payload = vec![
        parent_alloc(),
        spawn_worker(),
        worker_alloc(),
        worker_alloc_failed(),
        worker_drop(),
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::Error("Recovery::Failed".into()),
        },
        join_worker(),
        parent_read(),
        parent_drop(),
        root_result(),
    ];
    let unreleased_payload = vec![
        parent_alloc(),
        spawn_worker(),
        worker_alloc(),
        worker_alloc_failed(),
        worker_drop(),
        worker_error_payload(),
        join_worker(),
        parent_read(),
        root_result(),
    ];
    let leaked_worker_local = vec![
        parent_alloc(),
        spawn_worker(),
        worker_alloc(),
        worker_alloc_failed(),
        worker_error_payload(),
        join_worker(),
        parent_read(),
        parent_drop(),
        root_result(),
    ];
    let wrong_payload_generation = vec![
        parent_alloc(),
        spawn_worker(),
        worker_alloc(),
        worker_alloc_failed(),
        worker_drop(),
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::ErrorWithBuffer {
                tag: "Recovery::Failed".into(),
                buffer: 2,
            },
        },
        join_worker(),
        parent_read(),
        parent_drop(),
        root_result(),
    ];
    let parent_drop_before_join = vec![
        parent_alloc(),
        spawn_worker(),
        worker_alloc(),
        worker_alloc_failed(),
        worker_drop(),
        worker_error_payload(),
        parent_drop(),
        join_worker(),
        parent_read(),
        root_result(),
    ];
    for (name, mutant) in [
        ("an undelivered payload", undelivered_payload),
        ("an unreleased payload", unreleased_payload),
        ("a leaked worker local", leaked_worker_local),
        ("a wrong payload generation", wrong_payload_generation),
        ("a parent drop before join", parent_drop_before_join),
    ] {
        assert!(
            !discharges_error_payload_transfer(&mutant),
            "{name} must be refused"
        );
    }
}
