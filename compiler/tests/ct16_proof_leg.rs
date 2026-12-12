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

//! CTP-1 — CT16 proof leg ("Worker typed error after partial local
//! acquisition"), bound over `QCore.TaskTraceFailures` and
//! `QCore.Ct16WorkerErrorCleanup`.
//!
//! Scope: covers worker-local buffer cleanup on partial acquisition failure
//! (`allocation_outcomes: [true, false]`) and typed error propagation across
//! join. Loans and owned error payloads remain outside CT16's semantic profile.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{
    TaskExecutionScript, execute_task_module_with_worker_allocations,
};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, admitted_linearizations, relate,
};
use std::collections::BTreeMap;

const CT16_SOURCE: &str = include_str!("fixtures/ct/CT16/case.qr");

/// `QCore.Ct16WorkerErrorCleanup.ct16_trace_digest`, proved by the Lean kernel.
const CT16_LEAN_TRACE_DIGEST: u64 = 438119212658426400;

const LOCAL_BUFFER: u64 = 4_294_967_297;
const TRACE_SEED: u64 = 1469598103934665603;
const TRACE_MUL: u64 = 1000003;

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT16's trace carries no negative payload")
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
            panic!("fixed-width outcomes are outside CT16's trace")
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

fn spawn_worker() -> ObservedEvent {
    ObservedEvent::Spawned {
        child: 1,
        worker: 1,
    }
}

fn local_alloc() -> ObservedEvent {
    ObservedEvent::Allocated {
        task: 1,
        buffer: LOCAL_BUFFER,
        payload: 7,
    }
}

fn local_alloc_failed() -> ObservedEvent {
    ObservedEvent::AllocationFailed { task: 1 }
}

fn local_drop() -> ObservedEvent {
    ObservedEvent::Dropped {
        task: 1,
        buffer: LOCAL_BUFFER,
    }
}

fn worker_error() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::Error("AllocError".into()),
    }
}

fn join_worker() -> ObservedEvent {
    ObservedEvent::Joined { child: 1 }
}

fn root_error() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::Error("AllocError".into()),
    }
}

fn reference_run() -> Vec<ObservedEvent> {
    vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_failed(),
        local_drop(),
        worker_error(),
        join_worker(),
        root_error(),
    ]
}

fn parent_order() -> Vec<ObservedEvent> {
    vec![spawn_worker(), join_worker(), root_error()]
}

fn worker_order() -> Vec<ObservedEvent> {
    vec![
        local_alloc(),
        local_alloc_failed(),
        local_drop(),
        worker_error(),
    ]
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

/// Transcribes `QCore.Ct16WorkerErrorCleanup.dischargesWorkerErrorCleanup`.
fn discharges_worker_error_cleanup(trace: &[ObservedEvent]) -> bool {
    let allocations = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Allocated { buffer, .. } if *buffer == LOCAL_BUFFER))
        .count();
    let releases = trace
        .iter()
        .filter(|event| matches!(event, ObservedEvent::Dropped { buffer, .. } if *buffer == LOCAL_BUFFER))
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
        && projection(trace, 1) == worker_order()
        && allocations == 1
        && releases == 1
        && completions == 1
        && joins == 1
}

fn ct16_events(
    script: &TaskExecutionScript,
    worker_allocations: &BTreeMap<u64, Vec<bool>>,
) -> Vec<ObservedEvent> {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT16_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT16 is a mapped, accepted task module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT16 lowers to a checked task module");
    let observation =
        execute_task_module_with_worker_allocations(checked, script, worker_allocations).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    order.events().to_vec()
}

#[test]
fn ct16_artifact_is_the_lean_proved_worker_error_cleanup_shape() {
    let script = TaskExecutionScript {
        spawn_outcomes: vec![true],
        allocation_outcomes: Vec::new(),
        join_outcomes: vec![],
    };
    let worker_allocations = BTreeMap::from([(1u64, vec![true, false])]);
    let events = ct16_events(&script, &worker_allocations);
    assert_eq!(events, reference_run());
    assert_eq!(mix_trace(&events), CT16_LEAN_TRACE_DIGEST);
    assert!(discharges_worker_error_cleanup(&events));
    let order = AdmittedCausalOrder::declare(events.clone()).unwrap();
    assert!(relate(&order, &events).is_ok());
    let admitted = admitted_linearizations(&order, 10_000).unwrap();
    assert_eq!(admitted, vec![reference_run()]);
}

#[test]
fn the_procedure_refuses_the_lean_named_mutations_and_full_alloc_arm() {
    // Control: the full-allocation arm raises `WorkerError::Failed` after two
    // buffers rather than partial-acquisition `AllocError`, so it must not
    // satisfy the partial-acquisition procedure.
    let default_events = ct16_events(&TaskExecutionScript::default(), &BTreeMap::new());
    assert!(!discharges_worker_error_cleanup(&default_events));

    let leaked_local = vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_failed(),
        worker_error(),
        join_worker(),
        root_error(),
    ];
    let drop_after_error = vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_failed(),
        worker_error(),
        local_drop(),
        join_worker(),
        root_error(),
    ];
    let wrong_propagated_tag = vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_failed(),
        local_drop(),
        worker_error(),
        join_worker(),
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::Error("SpawnError".into()),
        },
    ];
    let missing_join = vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_failed(),
        local_drop(),
        worker_error(),
        root_error(),
    ];
    let parent_releases_local = vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_failed(),
        worker_error(),
        join_worker(),
        ObservedEvent::Dropped {
            task: 0,
            buffer: LOCAL_BUFFER,
        },
        root_error(),
    ];
    for (name, mutant) in [
        ("a leaked local buffer", leaked_local),
        ("a drop after worker error", drop_after_error),
        ("a wrong propagated error tag", wrong_propagated_tag),
        ("a missing join", missing_join),
        ("a parent releasing worker local", parent_releases_local),
    ] {
        assert!(
            !discharges_worker_error_cleanup(&mutant),
            "{name} must be refused"
        );
    }
}

/* =========================================================================
 * PR-TASK — remaining three executed scenarios on CT16/case.qr
 * (`QCore.Ct16AllScenarios`)
 * ========================================================================= */

const LOCAL_BUFFER_2: u64 = 4_294_967_298;

fn local_alloc_2() -> ObservedEvent {
    ObservedEvent::Allocated {
        task: 1,
        buffer: LOCAL_BUFFER_2,
        payload: 9,
    }
}

fn local_drop_2() -> ObservedEvent {
    ObservedEvent::Dropped {
        task: 1,
        buffer: LOCAL_BUFFER_2,
    }
}

fn worker_typed_error() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 1,
        outcome: ObservedOutcome::Error("WorkerError::Failed".into()),
    }
}

fn root_typed_error() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::Error("WorkerError::Failed".into()),
    }
}

fn creation_failed() -> ObservedEvent {
    ObservedEvent::CreationFailed { worker: 1 }
}

fn root_spawn_error() -> ObservedEvent {
    ObservedEvent::Completed {
        task: 0,
        outcome: ObservedOutcome::Error("SpawnError".into()),
    }
}

fn typed_error_run() -> Vec<ObservedEvent> {
    vec![
        spawn_worker(),
        local_alloc(),
        local_alloc_2(),
        local_drop_2(),
        local_drop(),
        worker_typed_error(),
        join_worker(),
        root_typed_error(),
    ]
}

fn typed_error_parent_order() -> Vec<ObservedEvent> {
    vec![spawn_worker(), join_worker(), root_typed_error()]
}

fn typed_error_worker_order() -> Vec<ObservedEvent> {
    vec![
        local_alloc(),
        local_alloc_2(),
        local_drop_2(),
        local_drop(),
        worker_typed_error(),
    ]
}

/// Transcribes `QCore.Ct16AllScenarios.dischargesTypedErrorCleanup`.
fn discharges_typed_error_cleanup(trace: &[ObservedEvent]) -> bool {
    let a1 = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Allocated { buffer, .. } if *buffer == LOCAL_BUFFER))
        .count();
    let r1 = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Dropped { buffer, .. } if *buffer == LOCAL_BUFFER))
        .count();
    let a2 = trace
        .iter()
        .filter(
            |e| matches!(e, ObservedEvent::Allocated { buffer, .. } if *buffer == LOCAL_BUFFER_2),
        )
        .count();
    let r2 = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Dropped { buffer, .. } if *buffer == LOCAL_BUFFER_2))
        .count();
    let completions = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Completed { task: 1, .. }))
        .count();
    let joins = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Joined { child: 1 }))
        .count();
    trace.len() == 8
        && projection(trace, 0) == typed_error_parent_order()
        && projection(trace, 1) == typed_error_worker_order()
        && a1 == 1
        && r1 == 1
        && a2 == 1
        && r2 == 1
        && completions == 1
        && joins == 1
}

fn first_alloc_fail_run() -> Vec<ObservedEvent> {
    vec![
        spawn_worker(),
        local_alloc_failed(),
        worker_error(),
        join_worker(),
        root_error(),
    ]
}

/// Transcribes `QCore.Ct16AllScenarios.dischargesFirstAllocFailure`.
fn discharges_first_alloc_failure(trace: &[ObservedEvent]) -> bool {
    let a1 = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Allocated { buffer, .. } if *buffer == LOCAL_BUFFER))
        .count();
    let r1 = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Dropped { buffer, .. } if *buffer == LOCAL_BUFFER))
        .count();
    let completions = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Completed { task: 1, .. }))
        .count();
    let joins = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Joined { child: 1 }))
        .count();
    trace.len() == 5
        && projection(trace, 0) == parent_order()
        && projection(trace, 1) == vec![local_alloc_failed(), worker_error()]
        && a1 == 0
        && r1 == 0
        && completions == 1
        && joins == 1
}

fn creation_fail_run() -> Vec<ObservedEvent> {
    vec![creation_failed(), root_spawn_error()]
}

/// Transcribes `QCore.Ct16AllScenarios.dischargesCreationFailure`.
fn discharges_creation_failure(trace: &[ObservedEvent]) -> bool {
    let completions = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Completed { task: 1, .. }))
        .count();
    let joins = trace
        .iter()
        .filter(|e| matches!(e, ObservedEvent::Joined { child: 1 }))
        .count();
    trace.len() == 2
        && projection(trace, 0) == creation_fail_run()
        && projection(trace, 1).is_empty()
        && completions == 0
        && joins == 0
}

#[test]
fn ct16_artifact_remaining_three_scenarios_are_lean_proved() {
    // Scenario 1: `worker_typed_error` (`{1: [true, true]}` -> WorkerError::Failed).
    let spawn_ok = TaskExecutionScript {
        spawn_outcomes: vec![true],
        allocation_outcomes: Vec::new(),
        join_outcomes: vec![],
    };
    let typed_events = ct16_events(&spawn_ok, &BTreeMap::from([(1u64, vec![true, true])]));
    assert_eq!(typed_events, typed_error_run());
    assert!(discharges_typed_error_cleanup(&typed_events));
    let typed_order = AdmittedCausalOrder::declare(typed_events.clone()).unwrap();
    assert!(relate(&typed_order, &typed_events).is_ok());
    assert_eq!(
        admitted_linearizations(&typed_order, 10_000).unwrap(),
        vec![typed_error_run()]
    );
    // Refusal mutants matching `QCore.Ct16AllScenarios`.
    assert!(!discharges_typed_error_cleanup(&[
        spawn_worker(),
        local_alloc(),
        local_alloc_2(),
        local_drop(),
        worker_typed_error(),
        join_worker(),
        root_typed_error(),
    ]));
    assert!(!discharges_typed_error_cleanup(&[
        spawn_worker(),
        local_alloc(),
        local_alloc_2(),
        local_drop_2(),
        worker_typed_error(),
        join_worker(),
        root_typed_error(),
    ]));
    assert!(!discharges_typed_error_cleanup(&[
        spawn_worker(),
        local_alloc(),
        local_alloc_2(),
        local_drop_2(),
        local_drop(),
        worker_typed_error(),
        join_worker(),
        root_error(),
    ]));

    // Scenario 2: `worker_first_allocation_failure` (`{1: [false]}` -> AllocError).
    let first_fail_events = ct16_events(&spawn_ok, &BTreeMap::from([(1u64, vec![false])]));
    assert_eq!(first_fail_events, first_alloc_fail_run());
    assert!(discharges_first_alloc_failure(&first_fail_events));
    let first_fail_order = AdmittedCausalOrder::declare(first_fail_events.clone()).unwrap();
    assert!(relate(&first_fail_order, &first_fail_events).is_ok());
    assert_eq!(
        admitted_linearizations(&first_fail_order, 10_000).unwrap(),
        vec![first_alloc_fail_run()]
    );
    assert!(!discharges_first_alloc_failure(&[
        spawn_worker(),
        local_alloc_failed(),
        worker_error(),
        root_error(),
    ]));

    // Scenario 4: `creation_failure` (`spawn_outcomes: [false]` -> SpawnError).
    let spawn_fail = TaskExecutionScript {
        spawn_outcomes: vec![false],
        allocation_outcomes: Vec::new(),
        join_outcomes: vec![],
    };
    let creation_fail_events = ct16_events(&spawn_fail, &BTreeMap::new());
    assert_eq!(creation_fail_events, creation_fail_run());
    assert!(discharges_creation_failure(&creation_fail_events));
    let creation_fail_order = AdmittedCausalOrder::declare(creation_fail_events.clone()).unwrap();
    assert!(relate(&creation_fail_order, &creation_fail_events).is_ok());
    assert_eq!(
        admitted_linearizations(&creation_fail_order, 10_000).unwrap(),
        vec![creation_fail_run()]
    );
    assert!(!discharges_creation_failure(&[
        creation_failed(),
        join_worker(),
        root_spawn_error(),
    ]));
}
