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

//! `CTP-8` — CT24 case-bound proof leg ("Cleanup destroys an owner before child
//! join", route b).
//!
//! Binds `compiler/tests/fixtures/ct/CT24/case.qr` (on `source.epoch.tasks.v1`)
//! to `proof/QCore/Ct24CleanupBeforeJoin.lean`
//! (`proof/AuditCt24CleanupBeforeJoin.lean`) over `QCore.ReadShare`,
//! `QCore.ErrorRegion`, and `QCore.CleanupTaskComposition`.
//!
//! Procedure:
//! 1. `include_str!`s CT24's own `fixtures/ct/CT24/case.qr` and its two
//!    admitting controls (`after_join.qr`, `independent_owner.qr`).
//! 2. Compiles `case.qr` through `qcore_compiler::compile_files` and verifies
//!    the exact single `Q600` refusal (`LoanOutstanding { resource: 1,
//!    outstanding: 1024, borrowers: [2] }`) attributed to `error region R`.
//! 3. Lowers `case.qr` through the real composed-epoch frontend
//!    (`parse_source_program`, `elaborate_source`, `read_composed_region`,
//!    `split_composed_epoch`, `lower_source_tasks`) to obtain the erased
//!    `TaskModule` and `ComposedRegion`, verifies `check_task_module` refuses
//!    it, and extracts the `CleanupStep` sequence from the `Ok`-arm CFG,
//!    confirming the synthesized `DropBuffer` lies inside `region.span` and
//!    precedes `Join`.
//! 4. Replays the extracted steps through the clause-for-clause transcription
//!    of `QCore.Ct24CleanupBeforeJoin.replay`, confirming the prefix reaches
//!    the loaned state (`Some`) and the `CleanupRelease` refuses (`None`), and
//!    recomputes `CT24_LEAN_REFUSAL_DIGEST` (cross-checked against Lean by
//!    `compiler/tests/proof_leg_digests.rs`).
//! 5. Runs both admitting controls (`after_join.qr`, `independent_owner.qr`)
//!    through the exact same pipeline and transcription, verifying both are
//!    admitted with `cleanup_trace = [1], abandoned_credit = 3` and neither
//!    matches `CT24_LEAN_REFUSAL_DIGEST`.
//!
//! Scope: `QCore.Ct24CleanupBeforeJoin` + `QCore.Ct24RefusalCompleteness`
//! together prove that CT24's refusal at `task_ledger_check` (`Q600
//! LoanOutstanding`) is invariant under the epoch split, that CT24 has no
//! admissible epoch-lowered or C-emitted counterpart under any epoch plan or
//! post-cleanup continuation (including its own later `join`), and that CT24's
//! own declared `plan epoch` is well-accounted and admitted on both attribution
//! controls. Faithful Rust-to-Lean correspondence remains evidence rule 28's
//! standing review premise.

use std::collections::BTreeMap;

use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::task_execution::{
    BlockId, ScalarOperand, SlotId, TaskInstructionKind, TaskModule, TaskSpan, TaskTerminatorKind,
    check_task_module,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::lexer::Span;
use qcore_frontend::source_epoch_tasks::{
    ComposedRegion, ComposedRegionPlacement, read_composed_region, split_composed_epoch,
};
use qcore_frontend::source_tasks::lower_source_tasks;

const CT24_SOURCE: &str = include_str!("fixtures/ct/CT24/case.qr");
const CT24_AFTER_JOIN_CONTROL: &str = include_str!("fixtures/ct/CT24/after_join.qr");
const CT24_INDEPENDENT_OWNER_CONTROL: &str = include_str!("fixtures/ct/CT24/independent_owner.qr");

/// `QCore.Ct24CleanupBeforeJoin.ct24_refusal_digest`, cross-checked against
/// `proof/QCore/Ct24CleanupBeforeJoin.lean` by
/// `compiler/tests/proof_leg_digests.rs`.
const CT24_LEAN_REFUSAL_DIGEST: u64 = 9020470589488188681;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

/// `QCore.ReadShare.FULL`.
const FULL: u64 = 1024;
/// `QCore.ReadShare.MAX_READERS`.
const MAX_READERS: usize = 2;

/* -------------------------------------------- clause-for-clause transcription
of `QCore.Ct24CleanupBeforeJoin` over `QCore.ReadShare` and `QCore.ErrorRegion`. */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CleanupStep {
    Alloc {
        owner: u64,
        resource: u64,
    },
    Lend {
        resource: u64,
        creator: u64,
        borrower: u64,
        share: u64,
    },
    Reclaim {
        resource: u64,
        owner: u64,
        borrower: u64,
        share: u64,
    },
    CleanupRelease {
        task: u64,
        resource: u64,
        remainder: u64,
    },
}

fn encode_step(step: CleanupStep) -> u64 {
    match step {
        CleanupStep::Alloc { owner, resource } => 1 + 8 * (owner + 64 * resource),
        CleanupStep::Lend {
            resource,
            creator,
            borrower,
            share,
        } => 2 + 8 * (resource + 64 * (creator + 64 * (borrower + 64 * share))),
        CleanupStep::Reclaim {
            resource,
            owner,
            borrower,
            share,
        } => 3 + 8 * (resource + 64 * (owner + 64 * (borrower + 64 * share))),
        CleanupStep::CleanupRelease {
            task,
            resource,
            remainder,
        } => 4 + 8 * (task + 64 * (resource + 64 * remainder)),
    }
}

fn mix_steps(steps: &[CleanupStep]) -> u64 {
    steps
        .iter()
        .copied()
        .map(encode_step)
        .fold(DIGEST_SEED, |acc, code| {
            acc.wrapping_mul(DIGEST_MUL)
                .wrapping_add(code)
                .wrapping_add(1)
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Authority {
    Owned(u64),
    Loaned { owner: u64, shares: Vec<(u64, u64)> },
    Dropped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DischargeResult {
    cleanup_trace: Vec<u64>,
    abandoned_credit: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ModelState {
    custody: BTreeMap<u64, Authority>,
    discharged: Option<DischargeResult>,
}

fn lent_total(shares: &[(u64, u64)]) -> u64 {
    shares.iter().map(|(_, s)| *s).sum()
}

fn share_of(shares: &[(u64, u64)], borrower: u64) -> u64 {
    shares
        .iter()
        .find_map(|&(b, s)| (b == borrower).then_some(s))
        .unwrap_or(0)
}

fn step_model(mut state: ModelState, step: CleanupStep) -> Option<ModelState> {
    match step {
        CleanupStep::Alloc { owner, resource } => {
            state.custody.insert(resource, Authority::Owned(owner));
            Some(state)
        }
        CleanupStep::Lend {
            resource,
            creator,
            borrower,
            share,
        } => {
            let next = match state.custody.get(&resource) {
                Some(&Authority::Owned(owner))
                    if owner == creator && share > 0 && share <= FULL =>
                {
                    Authority::Loaned {
                        owner: creator,
                        shares: vec![(borrower, share)],
                    }
                }
                Some(Authority::Loaned { owner, shares })
                    if *owner == creator
                        && share > 0
                        && share <= FULL
                        && lent_total(shares) + share <= FULL
                        && shares.len() < MAX_READERS
                        && share_of(shares, borrower) == 0 =>
                {
                    let mut updated = shares.clone();
                    updated.push((borrower, share));
                    Authority::Loaned {
                        owner: creator,
                        shares: updated,
                    }
                }
                _ => return None,
            };
            state.custody.insert(resource, next);
            Some(state)
        }
        CleanupStep::Reclaim {
            resource,
            owner,
            borrower,
            share,
        } => {
            let next = match state.custody.get(&resource) {
                Some(Authority::Loaned {
                    owner: recorded,
                    shares,
                }) if *recorded == owner && shares.contains(&(borrower, share)) => {
                    let remaining: Vec<(u64, u64)> = shares
                        .iter()
                        .copied()
                        .filter(|&(b, _)| b != borrower)
                        .collect();
                    if remaining.is_empty() {
                        Authority::Owned(owner)
                    } else {
                        Authority::Loaned {
                            owner,
                            shares: remaining,
                        }
                    }
                }
                _ => return None,
            };
            state.custody.insert(resource, next);
            Some(state)
        }
        CleanupStep::CleanupRelease {
            task,
            resource,
            remainder,
        } => {
            // `QCore.ReadShare.release` requires exclusive ownership.
            if state.custody.get(&resource) != Some(&Authority::Owned(task)) {
                return None;
            }
            state.custody.insert(resource, Authority::Dropped);
            // `QCore.ErrorRegion.discharge (.opened pack)` with `actions = [resource]`.
            state.discharged = Some(DischargeResult {
                cleanup_trace: vec![resource],
                abandoned_credit: remainder,
            });
            Some(state)
        }
    }
}

fn replay(steps: &[CleanupStep]) -> Option<ModelState> {
    let mut state = ModelState {
        custody: BTreeMap::new(),
        discharged: None,
    };
    for &step in steps {
        state = step_model(state, step)?;
    }
    Some(state)
}

/* ----------------------------------------------------- artifact extraction */

struct ComposedCleanupArtifact {
    region: ComposedRegion,
    task_module: TaskModule,
    steps: Vec<CleanupStep>,
    cleanup_drop_span: TaskSpan,
    cleanup_precedes_join: bool,
}

fn span_contains(outer: Span, inner: TaskSpan) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Lower a composed-epoch source program through the exact frontend stages that
/// `compile_composed_epoch_source` runs up to `lower_source_tasks`, then
/// extract the `CleanupStep` sequence from `main`'s `Ok`-arm CFG.
fn extract_composed_cleanup_artifact(source: &str) -> ComposedCleanupArtifact {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let _planned_typed = elaborate_source(&parsed).expect("fixture must elaborate");
    let region = read_composed_region(&parsed, "main")
        .expect("fixture must have a valid composed region")
        .expect("fixture must contain a composed error region");
    let remainder = region
        .remainder
        .expect("composed region must carry a decidable credit remainder");

    let split = split_composed_epoch(&parsed, "main", Some(&region.erasure))
        .expect("composed epoch must split into task source");
    let task_parsed =
        parse_source_program(&split.task_source).expect("erased task source must parse");
    let task_typed = elaborate_source(&task_parsed).expect("erased task source must elaborate");
    let task_module = lower_source_tasks(&task_parsed, &task_typed, "main")
        .expect("erased task source must lower to TaskModule");

    let entry = &task_module.functions[&task_module.entry];
    let mut block_id: BlockId = entry.entry;
    let mut visited = 0usize;
    let mut next_resource = 1u64;
    let mut next_borrower = 2u64;
    let mut slot_to_resource: BTreeMap<SlotId, u64> = BTreeMap::new();
    let mut handle_to_loan: BTreeMap<SlotId, (u64, u64, u64)> = BTreeMap::new();
    let mut steps = Vec::new();
    let mut cleanup_drop_span: Option<TaskSpan> = None;
    let mut saw_join_before_cleanup = false;

    loop {
        visited += 1;
        assert!(visited <= 128, "unexpected loop while walking main CFG");
        let block = entry.blocks.get(&block_id).expect("valid block");
        for inst in &block.instructions {
            match &inst.kind {
                TaskInstructionKind::Join { handle, .. } => {
                    if cleanup_drop_span.is_none() {
                        saw_join_before_cleanup = true;
                    }
                    if let Some((resource, borrower, share)) = handle_to_loan.remove(handle) {
                        steps.push(CleanupStep::Reclaim {
                            resource,
                            owner: 0,
                            borrower,
                            share,
                        });
                    }
                }
                TaskInstructionKind::DropBuffer { buffer } => {
                    if let Some(&resource) = slot_to_resource.get(buffer)
                        && span_contains(region.span, inst.span)
                    {
                        let drop_span = inst.span;
                        cleanup_drop_span = Some(drop_span);
                        steps.push(CleanupStep::CleanupRelease {
                            task: 0,
                            resource,
                            remainder,
                        });
                        if replay(&steps).is_none() {
                            return ComposedCleanupArtifact {
                                region,
                                task_module,
                                steps,
                                cleanup_drop_span: drop_span,
                                cleanup_precedes_join: !saw_join_before_cleanup,
                            };
                        }
                    }
                }
                _ => {}
            }
        }
        match &block.terminator.kind {
            TaskTerminatorKind::TryAllocateBuffer {
                value_slot,
                success,
                ..
            } => {
                let resource = next_resource;
                next_resource += 1;
                slot_to_resource.insert(*value_slot, resource);
                steps.push(CleanupStep::Alloc { owner: 0, resource });
                block_id = *success;
            }
            TaskTerminatorKind::TrySpawn {
                arguments,
                handle_slot,
                success,
                ..
            } => {
                for arg in arguments {
                    if let ScalarOperand::Loan { slot, share } = arg
                        && let Some(&resource) = slot_to_resource.get(slot)
                    {
                        let borrower = next_borrower;
                        next_borrower += 1;
                        let share = u64::from(*share);
                        handle_to_loan.insert(*handle_slot, (resource, borrower, share));
                        steps.push(CleanupStep::Lend {
                            resource,
                            creator: 0,
                            borrower,
                            share,
                        });
                    }
                }
                block_id = *success;
            }
            TaskTerminatorKind::Goto { target } => block_id = *target,
            TaskTerminatorKind::TryOutcome { success, .. } => block_id = *success,
            TaskTerminatorKind::Return { .. }
            | TaskTerminatorKind::Raise { .. }
            | TaskTerminatorKind::TryCompute { .. } => {
                return ComposedCleanupArtifact {
                    region,
                    task_module,
                    steps,
                    cleanup_drop_span: cleanup_drop_span
                        .expect("composed cleanup must synthesize a DropBuffer inside region.span"),
                    cleanup_precedes_join: !saw_join_before_cleanup,
                };
            }
        }
    }
}

/* ----------------------------------------------------------- CT24 proof leg */

/// CT24 proof leg (Reject): binds `fixtures/ct/CT24/case.qr`'s erased cleanup
/// release before child join and `Q600 LoanOutstanding` refusal to
/// `QCore.Ct24CleanupBeforeJoin.ct24_cleanup_before_join_is_refused`,
/// `QCore.Ct24CleanupBeforeJoin.ct24_cleanup_task_composition_refuses`, and
/// `ct24_refusal_digest`.
#[test]
fn ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal() {
    // 1. Real pipeline refusal on CT24's own artifact.
    let diagnostics = compile_files(
        &[SourceFile::new("CT24/case.qr", CT24_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT24 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1, "one refusal, not a cascade");
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0]
            .message
            .contains("LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }"),
        "unexpected CT24 diagnostic: {}",
        diagnostics[0].message
    );
    assert!(
        diagnostics[0]
            .location
            .line_source
            .contains("error region R"),
        "the refusal must be attributed to the cleanup region, got: {:?}",
        diagnostics[0].location
    );

    // 2. Extract the checked object from CT24's own fixture through the real
    //    composed-epoch frontend and task lowering.
    let artifact = extract_composed_cleanup_artifact(CT24_SOURCE);
    assert_eq!(
        artifact.region.placement,
        ComposedRegionPlacement::SpawnSuccessArm
    );
    assert_eq!(artifact.region.duties, vec![("owner".to_owned(), 1)]);
    assert_eq!(artifact.region.remainder, Some(3));
    assert_eq!(artifact.region.erasure.releases.len(), 1);
    assert!(span_contains(
        artifact.region.span,
        artifact.cleanup_drop_span
    ));
    assert!(
        artifact.cleanup_precedes_join,
        "CT24's synthesized cleanup drop must precede the join"
    );

    // 3. The unedited scoped-task ledger refuses the lowered TaskModule.
    let ledger_err = check_task_module(&artifact.task_module)
        .expect_err("the scoped-task ledger must refuse CT24's erased TaskModule");
    assert!(
        format!("{ledger_err:?}").contains("LoanOutstanding"),
        "ledger refusal must be LoanOutstanding, got: {ledger_err:?}"
    );

    // 4. Exact step sequence, Lean-proved digest pin, and total-or-reject
    //    agreement with `QCore.Ct24CleanupBeforeJoin.replay`.
    assert_eq!(
        artifact.steps,
        vec![
            CleanupStep::Alloc {
                owner: 0,
                resource: 1,
            },
            CleanupStep::Lend {
                resource: 1,
                creator: 0,
                borrower: 2,
                share: FULL,
            },
            CleanupStep::CleanupRelease {
                task: 0,
                resource: 1,
                remainder: 3,
            },
        ]
    );
    assert_eq!(
        mix_steps(&artifact.steps),
        CT24_LEAN_REFUSAL_DIGEST,
        "CT24 extracted refusal steps must match the Lean-proved digest"
    );
    let pre_cleanup = replay(&artifact.steps[..2])
        .expect("the prefix up to the spawn must reach the loaned state");
    assert_eq!(
        pre_cleanup.custody.get(&1),
        Some(&Authority::Loaned {
            owner: 0,
            shares: vec![(2, FULL)],
        })
    );
    assert!(
        replay(&artifact.steps).is_none(),
        "cleanup release while read share is outstanding must refuse in the model"
    );

    // 4b. Completeness (`QCore.Ct24RefusalCompleteness`): including CT24's
    //     later `join` (`Reclaim`) after the pre-join cleanup still refuses,
    //     matching `ct24_full_ok_arm_with_later_join_still_refuses` and
    //     `ct24_has_no_admissible_composed_counterpart`.
    let mut full_ok_arm_steps = artifact.steps.clone();
    full_ok_arm_steps.push(CleanupStep::Reclaim {
        resource: 1,
        owner: 0,
        borrower: 2,
        share: FULL,
    });
    assert!(
        replay(&full_ok_arm_steps).is_none(),
        "CT24's full Ok-arm sequence including the later join must still refuse"
    );

    // 5. Control 1 (`after_join.qr`): same loan, same cleanup, join moved
    //    before cleanup. Admitted by both the real pipeline and the Lean model;
    //    must not match CT24's refusal digest.
    let after_join_mod = compile_files(
        &[SourceFile::new(
            "CT24/after_join.qr",
            CT24_AFTER_JOIN_CONTROL,
        )],
        &CompileOptions::default(),
    )
    .expect("CT24/after_join.qr must compile");
    assert_eq!(
        after_join_mod.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    assert!(
        after_join_mod.c_source.is_some(),
        "admitted composed-epoch control must produce emitted C"
    );
    let after_join_composed = after_join_mod
        .checked
        .as_composed_epoch_tasks()
        .expect("composed evidence");
    let after_join_region = after_join_composed
        .region
        .as_ref()
        .expect("region evidence");
    assert_eq!(after_join_region.released, vec!["owner".to_owned()]);
    assert_eq!(after_join_region.abandoned_credit, 3);

    let after_join_artifact = extract_composed_cleanup_artifact(CT24_AFTER_JOIN_CONTROL);
    assert!(check_task_module(&after_join_artifact.task_module).is_ok());
    assert!(!after_join_artifact.cleanup_precedes_join);
    assert_ne!(
        mix_steps(&after_join_artifact.steps),
        CT24_LEAN_REFUSAL_DIGEST,
        "after_join control must not bind as CT24's violation"
    );
    let after_join_final = replay(&after_join_artifact.steps)
        .expect("after_join control must be admitted by the Lean model");
    assert_eq!(
        after_join_final.discharged,
        Some(DischargeResult {
            cleanup_trace: vec![1],
            abandoned_credit: 3,
        })
    );

    // 6. Control 2 (`independent_owner.qr`): cleanup before join of an owner
    //    not lent to the child. Admitted by both the real pipeline and the Lean
    //    model; must not match CT24's refusal digest.
    let independent_mod = compile_files(
        &[SourceFile::new(
            "CT24/independent_owner.qr",
            CT24_INDEPENDENT_OWNER_CONTROL,
        )],
        &CompileOptions::default(),
    )
    .expect("CT24/independent_owner.qr must compile");
    assert_eq!(
        independent_mod.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    assert!(
        independent_mod.c_source.is_some(),
        "admitted independent-owner control must produce emitted C"
    );
    let independent_composed = independent_mod
        .checked
        .as_composed_epoch_tasks()
        .expect("composed evidence");
    let independent_region = independent_composed
        .region
        .as_ref()
        .expect("region evidence");
    assert_eq!(independent_region.released, vec!["owner".to_owned()]);
    assert_eq!(independent_region.abandoned_credit, 3);

    // Both controls carry CT24's exact epoch plan parameters and produce the
    // exact same well-accounted FlatEpochBoundV1 certificate, binding
    // `ct24_epoch_plan_is_well_accounted`,
    // `ct24_after_join_admits_composed_with_same_epoch`, and
    // `ct24_independent_owner_admits_composed_with_same_epoch`.
    assert_eq!(
        after_join_composed.certificate, independent_composed.certificate,
        "both controls must share CT24's exact FlatEpochBoundV1 certificate"
    );
    assert!(
        CT24_SOURCE.contains("bound 65536 effort 1000;")
            && CT24_SOURCE.contains("overhead scope 512 thread 128;")
            && CT24_SOURCE.contains("peak 1024;")
            && CT24_SOURCE.contains("credit 4096 effort 100;"),
        "CT24 case.qr must declare the exact ct24Epoch plan proved well-accounted in Lean"
    );

    let independent_artifact = extract_composed_cleanup_artifact(CT24_INDEPENDENT_OWNER_CONTROL);
    assert!(check_task_module(&independent_artifact.task_module).is_ok());
    assert!(independent_artifact.cleanup_precedes_join);
    assert_ne!(
        mix_steps(&independent_artifact.steps),
        CT24_LEAN_REFUSAL_DIGEST,
        "independent_owner control must not bind as CT24's violation"
    );
    let independent_final = replay(&independent_artifact.steps)
        .expect("independent_owner control must be admitted by the Lean model");
    assert_eq!(
        independent_final.discharged,
        Some(DischargeResult {
            cleanup_trace: vec![1],
            abandoned_credit: 3,
        })
    );
}

/// Self-test matching `ct24_two_resource_independent_cleanup_preserves_loan`:
/// cleaning an independent resource (3) while resource (1) stays loaned to
/// child 2 succeeds and preserves resource 1's counted read share.
#[test]
fn ct24_two_resource_independent_cleanup_preserves_live_loan() {
    let steps = vec![
        CleanupStep::Alloc {
            owner: 0,
            resource: 1,
        },
        CleanupStep::Lend {
            resource: 1,
            creator: 0,
            borrower: 2,
            share: FULL,
        },
        CleanupStep::Alloc {
            owner: 0,
            resource: 3,
        },
        CleanupStep::CleanupRelease {
            task: 0,
            resource: 3,
            remainder: 3,
        },
    ];
    let final_state = replay(&steps).expect("independent cleanup must succeed");
    assert_eq!(
        final_state.custody.get(&1),
        Some(&Authority::Loaned {
            owner: 0,
            shares: vec![(2, FULL)],
        })
    );
    assert_eq!(
        final_state.discharged,
        Some(DischargeResult {
            cleanup_trace: vec![3],
            abandoned_credit: 3,
        })
    );
}
