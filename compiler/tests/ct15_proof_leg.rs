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

//! `CTP-6` — CT15 proof leg ("Backend join failure — No quiescence, no
//! environment reclamation"), bound on route (b) to `QCore.Ct15JoinFailure`
//! (`proof/AuditCt15JoinFailure.lean`) with zero production changes.
//!
//! `TaskEvent` and `TaskExecutionScript` in `qcore-core` model only returning
//! reference runs (where join succeeds). This leg binds `QCore.Ct15JoinFailure`
//! directly to CT15's own artifact (`compiler/tests/fixtures/ct/CT15/case.qr`):
//! 1. compiles `fixtures/ct/CT15/case.qr` through `compile_files` (checked
//!    `TaskModule` + emitted C);
//! 2. extracts CT15's lowered CFG step sequence (`[Spawn(1, 0), Join(1), Ret(0)]`)
//!    directly from `checked.as_scoped_tasks()` and verifies its digest equals
//!    `CT15_LEAN_JOIN_FAILURE_DIGEST` (cross-checked by `proof_leg_digests.rs`);
//! 3. replays the extracted step sequence through the clause-for-clause
//!    transcription of `QCore.Ct15JoinFailure` under both `JoinOutcome::Failed`
//!    (aborts with `quiescent = false`, `env_reclaimed = false`,
//!    `result_published = false`; post-join `Ret`, `ReclaimEnv`, and
//!    `PublishResult` are all refused) and `JoinOutcome::Succeeded` (control:
//!    reaches quiescence, reclaims environment, publishes result, agreeing with
//!    `execute_task_module`);
//! 4. verifies invariant-violation mutants are refused;
//! 5. verifies the emitted C's `qcore_task_collect` action order on CT15's own
//!    `module.c_source` satisfies `discharges_join_collect_order` (join call
//!    before abort-on-failure guard, and guard strictly before both
//!    `record->result` read and `QCORE_TASK_FREE(record)`), and that reordered
//!    or missing-abort mutants are refused.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{
    BlockId, TaskExecutionScript, TaskInstructionKind, TaskModule, TaskTerminatorKind,
    execute_task_module,
};

const CT15_SOURCE: &str = include_str!("fixtures/ct/CT15/case.qr");

/// `QCore.Ct15JoinFailure.ct15_join_failure_digest`, proved by the Lean kernel
/// on CT15's extracted lowered step sequence `[Spawn(1, 0), Join(1), Ret(0)]`.
const CT15_LEAN_JOIN_FAILURE_DIGEST: u64 = 9017819030837437776;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinStep {
    Spawn { child: u64, worker: u64 },
    Join { child: u64 },
    Ret { task: u64 },
    ReclaimEnv { child: u64 },
    PublishResult { task: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinOutcome {
    Succeeded,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct EnvState {
    env_allocated: bool,
    child_spawned: bool,
    quiescent: bool,
    env_reclaimed: bool,
    result_published: bool,
    aborted: bool,
}

fn encode_step(step: JoinStep) -> u64 {
    match step {
        JoinStep::Spawn { child, worker } => 1 + 8 * (child + 64 * worker),
        JoinStep::Join { child } => 2 + 8 * child,
        JoinStep::Ret { task } => 3 + 8 * task,
        JoinStep::ReclaimEnv { child } => 4 + 8 * child,
        JoinStep::PublishResult { task } => 5 + 8 * task,
    }
}

fn mix_steps(steps: &[JoinStep]) -> u64 {
    steps.iter().fold(DIGEST_SEED, |acc, &st| {
        acc.wrapping_mul(DIGEST_MUL)
            .wrapping_add(encode_step(st))
            .wrapping_add(1)
    })
}

fn step(outcome: JoinOutcome, state: EnvState, action: JoinStep) -> Option<EnvState> {
    if state.aborted {
        return None;
    }
    match action {
        JoinStep::Spawn { .. } => {
            if !state.child_spawned {
                Some(EnvState {
                    env_allocated: true,
                    child_spawned: true,
                    ..state
                })
            } else {
                None
            }
        }
        JoinStep::Join { .. } => {
            if state.child_spawned && !state.quiescent {
                match outcome {
                    JoinOutcome::Succeeded => Some(EnvState {
                        quiescent: true,
                        env_reclaimed: true,
                        ..state
                    }),
                    JoinOutcome::Failed => Some(EnvState {
                        quiescent: false,
                        env_reclaimed: false,
                        result_published: false,
                        aborted: true,
                        ..state
                    }),
                }
            } else {
                None
            }
        }
        JoinStep::Ret { .. } => {
            if !state.child_spawned || state.quiescent {
                Some(EnvState {
                    result_published: true,
                    ..state
                })
            } else {
                None
            }
        }
        JoinStep::ReclaimEnv { .. } => {
            if state.env_allocated && state.quiescent && !state.env_reclaimed {
                Some(EnvState {
                    env_reclaimed: true,
                    ..state
                })
            } else {
                None
            }
        }
        JoinStep::PublishResult { .. } => {
            if state.quiescent && !state.result_published {
                Some(EnvState {
                    result_published: true,
                    ..state
                })
            } else {
                None
            }
        }
    }
}

fn replay(outcome: JoinOutcome, mut state: EnvState, steps: &[JoinStep]) -> Option<EnvState> {
    for &action in steps {
        state = step(outcome, state, action)?;
    }
    Some(state)
}

fn preserves_join_failure_invariant(state: EnvState) -> bool {
    !state.aborted || (!state.quiescent && !state.env_reclaimed && !state.result_published)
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
    //    the Lean-kernel-proved digest pin.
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

    // 2. Join-failure arm: aborts at Join with no quiescence, no reclamation,
    //    no publication; post-join Return, ReclaimEnv, and PublishResult refuse.
    let failed_prefix = replay(JoinOutcome::Failed, EnvState::default(), &steps[..2])
        .expect("spawn + failing join transitions to aborted state");
    assert!(failed_prefix.aborted);
    assert!(!failed_prefix.quiescent);
    assert!(!failed_prefix.env_reclaimed);
    assert!(!failed_prefix.result_published);
    assert!(preserves_join_failure_invariant(failed_prefix));

    assert_eq!(
        replay(JoinOutcome::Failed, EnvState::default(), &steps),
        None,
        "post-join return must be unreachable after join-failure abort"
    );
    assert_eq!(
        replay(
            JoinOutcome::Failed,
            EnvState::default(),
            &[
                JoinStep::Spawn {
                    child: 1,
                    worker: 0
                },
                JoinStep::Join { child: 1 },
                JoinStep::ReclaimEnv { child: 1 },
            ],
        ),
        None,
        "environment reclamation after join failure must be refused"
    );
    assert_eq!(
        replay(
            JoinOutcome::Failed,
            EnvState::default(),
            &[
                JoinStep::Spawn {
                    child: 1,
                    worker: 0
                },
                JoinStep::Join { child: 1 },
                JoinStep::PublishResult { task: 0 },
            ],
        ),
        None,
        "result publication after join failure must be refused"
    );

    // 3. Invariant non-vacuity controls (mutants).
    assert!(!preserves_join_failure_invariant(EnvState {
        env_reclaimed: true,
        ..failed_prefix
    }));
    assert!(!preserves_join_failure_invariant(EnvState {
        quiescent: true,
        ..failed_prefix
    }));
    assert!(!preserves_join_failure_invariant(EnvState {
        result_published: true,
        ..failed_prefix
    }));

    // 4. Successful-join control agrees with reference execution.
    let ok_state = replay(JoinOutcome::Succeeded, EnvState::default(), &steps)
        .expect("successful-join control must reach completion");
    assert!(!ok_state.aborted);
    assert!(ok_state.quiescent);
    assert!(ok_state.env_reclaimed);
    assert!(ok_state.result_published);
    assert!(preserves_join_failure_invariant(ok_state));

    let reference = execute_task_module(checked, &TaskExecutionScript::default())
        .expect("CT15 successful-join reference control must run");
    assert_eq!(reference.root_outcome, TaskOutcome::I32(42));
    assert_eq!(reference.tasks.len(), 2);
    assert!(reference.tasks[1].joined);

    // 5. Emitted C collect-order check on CT15's own emitted C (host-supported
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
