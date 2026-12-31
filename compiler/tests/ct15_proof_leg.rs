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

//! `CTP-6` + `CTP-7` — CT15 proof leg ("Backend join failure — No quiescence,
//! no environment reclamation"), bound to `QCore.Ct15JoinFailure`
//! (`proof/AuditCt15JoinFailure.lean`) and `QCore.TaskTraceJoinFailure`
//! (`proof/AuditTaskTraceJoinFailure.lean`).
//!
//! Card `CTP-7` adds a conservative non-returning join-failure transition to
//! `qcore-core` (`TaskExecutionScript::join_outcomes`, `TaskEvent::JoinFailed`,
//! `TaskOutcome::JoinAborted`) and extends the F02 trace relation
//! (`ObservedEvent::JoinFailed`, `TraceRelationViolation::JoinFailureNotTerminal`).
//! This leg binds `QCore.Ct15JoinFailure` directly to CT15's own artifact
//! (`compiler/tests/fixtures/ct/CT15/case.qr`):
//! 1. compiles `fixtures/ct/CT15/case.qr` through `compile_files` (checked
//!    `TaskModule` + emitted C);
//! 2. extracts CT15's lowered CFG step sequence (`[Spawn(1, 0), Join(1), Ret(0)]`)
//!    directly from `checked.as_scoped_tasks()` and verifies its digest equals
//!    `CT15_LEAN_JOIN_FAILURE_DIGEST` (cross-checked by `proof_leg_digests.rs`);
//! 3. executes CT15's checked `TaskModule` through the real reference executor
//!    `execute_task_module` under `join_outcomes: [false]`, verifying the
//!    fail-closed abort outcome (`TaskOutcome::JoinAborted { child: 1 }`),
//!    non-quiescence (`!tasks[1].joined`), exact event list & rendering
//!    (`QCORE_TASK_SPAWN 1 0\nQCORE_TASK_JOIN_FAILED 1\n`), F02
//!    `AdmittedCausalOrder::derive`, Lean-kernel-proved F02 trace digest
//!    (`CT15_REFERENCE_TRACE_DIGEST`), and `discharges_ct15_join_failure_trace`
//!    over every admitted linearization;
//! 4. verifies controls: successful-join script (`default` and `[true]`) binds
//!    to the opposite outcome (`TaskOutcome::I32(42)`, `joined = true`),
//!    mutants reclaiming or returning after join failure are refused, and
//!    unused join decisions are refused by `execute_task_module`;
//! 5. verifies the emitted C's `qcore_task_collect` action order on CT15's own
//!    `module.c_source` satisfies `discharges_join_collect_order` (join call
//!    before abort-on-failure guard, and guard strictly before both
//!    `record->result` read and `QCORE_TASK_FREE(record)`), and that reordered
//!    or missing-abort mutants are refused.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{
    BlockId, TaskEvent, TaskExecutionScript, TaskInstructionKind, TaskModule, TaskTerminatorKind,
    execute_task_module, render_task_observation,
};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, TraceRelationViolation,
    admitted_linearizations, parse_observed_trace, reference_trace, relate,
};

const CT15_SOURCE: &str = include_str!("fixtures/ct/CT15/case.qr");

/// `QCore.Ct15JoinFailure.ct15_join_failure_digest`, proved by the Lean kernel
/// on CT15's extracted lowered step sequence `[Spawn(1, 0), Join(1), Ret(0)]`.
const CT15_LEAN_JOIN_FAILURE_DIGEST: u64 = 9017819030837437776;

/// `QCore.Ct15JoinFailure.ct15_reference_trace_digest_pin`, proved by the Lean
/// kernel on CT15's 2-event F02 join-failure reference trace
/// `[Spawned { child: 1, worker: 0 }, JoinFailed { child: 1 }]`.
const CT15_REFERENCE_TRACE_DIGEST: u64 = 8876998356960765300;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinStep {
    Spawn { child: u64, worker: u64 },
    Join { child: u64 },
    Ret { task: u64 },
}

fn encode_step(step: JoinStep) -> u64 {
    match step {
        JoinStep::Spawn { child, worker } => 1 + 8 * (child + 64 * worker),
        JoinStep::Join { child } => 2 + 8 * child,
        JoinStep::Ret { task } => 3 + 8 * task,
    }
}

fn mix_steps(steps: &[JoinStep]) -> u64 {
    steps.iter().fold(DIGEST_SEED, |acc, &st| {
        acc.wrapping_mul(DIGEST_MUL)
            .wrapping_add(encode_step(st))
            .wrapping_add(1)
    })
}

fn natural(value: i32) -> u64 {
    u64::try_from(value).expect("CT15's trace carries no negative payload")
}

fn encode_outcome(outcome: &ObservedOutcome) -> u64 {
    match outcome {
        ObservedOutcome::Unit => 0,
        ObservedOutcome::I32(value) => 1 + 4 * natural(*value),
        ObservedOutcome::Buffer(buffer) => 2 + 4 * buffer,
        ObservedOutcome::Error(_)
        | ObservedOutcome::ErrorWithBuffer { .. }
        | ObservedOutcome::Fixed { .. }
        | ObservedOutcome::Record(_) => {
            panic!("unexpected outcome variant in CT15's trace: {outcome:?}")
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
            panic!("typed payload events are outside CT15's trace")
        }
    }
}

fn mix_trace(trace: &[ObservedEvent]) -> u64 {
    trace.iter().fold(DIGEST_SEED, |acc, event| {
        acc.wrapping_mul(DIGEST_MUL)
            .wrapping_add(encode_event(event))
            .wrapping_add(1)
    })
}

fn projection(trace: &[ObservedEvent], actor: u64) -> Vec<ObservedEvent> {
    trace
        .iter()
        .filter(|event| event.actor() == Some(actor))
        .cloned()
        .collect()
}

fn expected_join_failure_trace() -> Vec<ObservedEvent> {
    vec![
        ObservedEvent::Spawned {
            child: 1,
            worker: 0,
        },
        ObservedEvent::JoinFailed { child: 1 },
    ]
}

fn discharges_ct15_join_failure_trace(trace: &[ObservedEvent]) -> bool {
    trace.len() == 2
        && projection(trace, 0) == expected_join_failure_trace()
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Spawned { child: 1, .. }))
            .count()
            == 1
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::JoinFailed { .. }))
            .count()
            == 1
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Joined { child: 1 }))
            .count()
            == 0
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Dropped { .. }))
            .count()
            == 0
        && trace
            .iter()
            .filter(|e| matches!(e, ObservedEvent::Completed { .. }))
            .count()
            == 0
}

/// Extract the spawn/join/return step sequence from the checked `TaskModule`'s
/// entry function along the spawn-success / normal-outcome path.
fn extract_ct15_steps(module: &TaskModule) -> Vec<JoinStep> {
    let entry = module.functions.get(&module.entry).expect("entry function");
    let mut steps = Vec::new();
    let mut block_id: BlockId = entry.entry;
    let mut next_child = 1u64;
    let mut active_child: Option<u64> = None;

    loop {
        let block = entry.blocks.get(&block_id).expect("valid block");
        for inst in &block.instructions {
            if let TaskInstructionKind::Join { .. } = &inst.kind {
                let child = active_child.expect("join must follow spawn");
                steps.push(JoinStep::Join { child });
            }
        }
        match &block.terminator.kind {
            TaskTerminatorKind::TrySpawn {
                worker, success, ..
            } => {
                let child = next_child;
                next_child += 1;
                active_child = Some(child);
                steps.push(JoinStep::Spawn {
                    child,
                    worker: *worker as u64,
                });
                block_id = *success;
            }
            TaskTerminatorKind::Goto { target } => {
                block_id = *target;
            }
            TaskTerminatorKind::TryOutcome { success, .. } => {
                block_id = *success;
            }
            TaskTerminatorKind::Return { .. } => {
                steps.push(JoinStep::Ret { task: 0 });
                return steps;
            }
            other => panic!("unexpected terminator in CT15 entry CFG: {other:?}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CollectAction {
    JoinCall,
    AbortOnJoinFail,
    ReadResult,
    FreeEnv,
}

fn discharges_join_collect_order(actions: &[CollectAction]) -> bool {
    let j = actions.iter().position(|&a| a == CollectAction::JoinCall);
    let a = actions
        .iter()
        .position(|&a| a == CollectAction::AbortOnJoinFail);
    let r = actions.iter().position(|&a| a == CollectAction::ReadResult);
    let f = actions.iter().position(|&a| a == CollectAction::FreeEnv);
    matches!((j, a, r, f), (Some(j), Some(a), Some(r), Some(f)) if j < a && a < r && a < f)
}

/// Extract the ordered actions inside `qcore_task_collect` from emitted C.
fn extract_collect_actions(c_source: &str) -> Vec<CollectAction> {
    let start = c_source
        .find("static struct qcore_task_result qcore_task_collect(")
        .expect("emitted C must define qcore_task_collect");
    let body = &c_source[start..];
    let end = body
        .find("return result;\n}")
        .expect("qcore_task_collect must end with return result");
    let fn_text = &body[..end];

    let mut events: Vec<(usize, CollectAction)> = Vec::new();
    if let Some(pos) = fn_text.find("QCORE_TASK_JOIN(record->thread, &status)") {
        events.push((pos, CollectAction::JoinCall));
        let after_join = &fn_text[pos..];
        if let Some(abort_rel) = after_join.find("!= thrd_success) abort();") {
            events.push((pos + abort_rel, CollectAction::AbortOnJoinFail));
        }
    }
    if let Some(pos) = fn_text.find("record->result") {
        events.push((pos, CollectAction::ReadResult));
    }
    if let Some(pos) = fn_text.find("QCORE_TASK_FREE(record);") {
        events.push((pos, CollectAction::FreeEnv));
    }
    events.sort_by_key(|(pos, _)| *pos);
    events.into_iter().map(|(_, action)| action).collect()
}

#[test]
fn ct15_artifact_is_the_lean_proved_join_failure_non_reclamation_shape() {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT15_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT15 must compile as an accepted ScopedCopyTasksV1 module");
    let checked = module
        .checked
        .as_scoped_tasks()
        .expect("CT15 must lower to a checked task module");

    // 1. Extract lowered CFG steps directly from CT15's own artifact and check
    //    the Lean-kernel-proved CFG digest pin.
    let steps = extract_ct15_steps(checked.module());
    assert_eq!(
        steps,
        vec![
            JoinStep::Spawn {
                child: 1,
                worker: 0
            },
            JoinStep::Join { child: 1 },
            JoinStep::Ret { task: 0 },
        ]
    );
    assert_eq!(
        mix_steps(&steps),
        CT15_LEAN_JOIN_FAILURE_DIGEST,
        "CT15 lowered CFG steps must reproduce QCore.Ct15JoinFailure.ct15_join_failure_digest"
    );

    // 2. Join-failure arm through the real reference executor (`execute_task_module`):
    //    aborts fail-closed at Join with no quiescence, no child result or
    //    environment reclamation, and no root result published.
    let failed_obs = execute_task_module(
        checked,
        &TaskExecutionScript {
            join_outcomes: vec![false],
            ..Default::default()
        },
    )
    .expect("CT15 join-failure script must execute and abort fail-closed");
    assert_eq!(
        failed_obs.root_outcome,
        TaskOutcome::JoinAborted { child: 1 }
    );
    assert_eq!(failed_obs.tasks.len(), 2);
    assert!(!failed_obs.tasks[1].joined);
    assert_eq!(
        failed_obs.events,
        vec![
            TaskEvent::Spawn { task: 1, worker: 0 },
            TaskEvent::JoinFailed { task: 1 },
        ]
    );
    let rendered = render_task_observation(&failed_obs);
    assert_eq!(rendered, "QCORE_TASK_SPAWN 1 0\nQCORE_TASK_JOIN_FAILED 1\n");
    let parsed = parse_observed_trace(&rendered).expect("rendered join-failure trace must parse");
    let ref_trace = reference_trace(&failed_obs).expect("join-failure trace must encode into F02");
    assert_eq!(parsed, ref_trace);

    let order = AdmittedCausalOrder::derive(&failed_obs)
        .expect("CT15 join-failure observation must derive an F02 AdmittedCausalOrder");
    assert_eq!(order.events(), expected_join_failure_trace().as_slice());
    assert_eq!(
        mix_trace(order.events()),
        CT15_REFERENCE_TRACE_DIGEST,
        "CT15 F02 join-failure trace must reproduce QCore.Ct15JoinFailure.ct15_reference_trace_digest_pin"
    );
    let linearizations =
        admitted_linearizations(&order, 64).expect("bounded linearization search must complete");
    assert_eq!(linearizations, vec![expected_join_failure_trace()]);
    for trace in &linearizations {
        assert!(discharges_ct15_join_failure_trace(trace));
    }

    // 3. Controls:
    // (a) Successful-join script (default and explicit `[true]`) binds to the
    //     opposite outcome (`TaskOutcome::I32(42)`, `joined = true`).
    let reference = execute_task_module(checked, &TaskExecutionScript::default())
        .expect("CT15 successful-join reference control must run");
    assert_eq!(reference.root_outcome, TaskOutcome::I32(42));
    assert_eq!(reference.tasks.len(), 2);
    assert!(reference.tasks[1].joined);
    let explicit_ok = execute_task_module(
        checked,
        &TaskExecutionScript {
            join_outcomes: vec![true],
            ..Default::default()
        },
    )
    .expect("CT15 explicit successful-join control must run");
    assert_eq!(explicit_ok, reference);
    let ok_order = AdmittedCausalOrder::derive(&explicit_ok)
        .expect("CT15 successful-join control must derive an F02 order");
    assert!(!discharges_ct15_join_failure_trace(ok_order.events()));
    assert_eq!(
        relate(&order, ok_order.events()),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );

    // (b) Mutant that reclaims (drops buffer) after the failure, and post-join
    //     return mutant, are refused by F02 and by the discharge predicate.
    let reclaim_after_failure = vec![
        ObservedEvent::Spawned {
            child: 1,
            worker: 0,
        },
        ObservedEvent::JoinFailed { child: 1 },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
    ];
    assert!(!discharges_ct15_join_failure_trace(&reclaim_after_failure));
    assert_eq!(
        relate(&order, &reclaim_after_failure),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );
    let allocated_reclaim_after_failure = vec![
        ObservedEvent::Allocated {
            task: 0,
            buffer: 1,
            payload: 42,
        },
        ObservedEvent::Spawned {
            child: 1,
            worker: 0,
        },
        ObservedEvent::JoinFailed { child: 1 },
        ObservedEvent::Dropped { task: 0, buffer: 1 },
    ];
    assert_eq!(
        AdmittedCausalOrder::declare(allocated_reclaim_after_failure),
        Err(TraceRelationViolation::JoinFailureNotTerminal)
    );
    let post_join_return = vec![
        ObservedEvent::Spawned {
            child: 1,
            worker: 0,
        },
        ObservedEvent::JoinFailed { child: 1 },
        ObservedEvent::Completed {
            task: 0,
            outcome: ObservedOutcome::I32(42),
        },
    ];
    assert!(!discharges_ct15_join_failure_trace(&post_join_return));
    assert_eq!(
        AdmittedCausalOrder::declare(post_join_return),
        Err(TraceRelationViolation::JoinFailureNotTerminal)
    );

    // (c) Unused join decision controls are refused by `execute_task_module`.
    assert!(
        execute_task_module(
            checked,
            &TaskExecutionScript {
                join_outcomes: vec![false, true],
                ..Default::default()
            },
        )
        .is_err(),
        "unused join decision after abort must be refused"
    );
    assert!(
        execute_task_module(
            checked,
            &TaskExecutionScript {
                join_outcomes: vec![true, true],
                ..Default::default()
            },
        )
        .is_err(),
        "unused join decision after success must be refused"
    );

    // 4. Emitted C collect-order check on CT15's own emitted C (host-supported
    //    targets) plus non-vacuity mutants.
    if let Some(c_source) = module.c_source.as_deref() {
        let actions = extract_collect_actions(c_source);
        assert_eq!(
            actions,
            vec![
                CollectAction::JoinCall,
                CollectAction::AbortOnJoinFail,
                CollectAction::ReadResult,
                CollectAction::FreeEnv,
            ]
        );
        assert!(discharges_join_collect_order(&actions));
        assert!(
            c_source.contains("qcore_task_collect("),
            "CT15 emitted C must collect its child via qcore_task_collect"
        );
    }
    assert!(!discharges_join_collect_order(&[
        CollectAction::JoinCall,
        CollectAction::FreeEnv,
        CollectAction::AbortOnJoinFail,
        CollectAction::ReadResult,
    ]));
    assert!(!discharges_join_collect_order(&[
        CollectAction::JoinCall,
        CollectAction::ReadResult,
        CollectAction::AbortOnJoinFail,
        CollectAction::FreeEnv,
    ]));
    assert!(!discharges_join_collect_order(&[
        CollectAction::JoinCall,
        CollectAction::ReadResult,
        CollectAction::FreeEnv,
    ]));
}
