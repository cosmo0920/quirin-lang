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

//! `CTP-2` — task-route refusal proof legs (CT02, CT04, CT05, CT18, CT19,
//! CT44, CT47), binding each Reject case's own fixture on route (b) to the
//! audited Lean module `proof/QCore/CtTaskRefusals.lean`
//! (`proof/AuditCtTaskRefusals.lean`).
//!
//! Each credited test:
//! 1. `include_str!`s the case's own `fixtures/ct/<ID>/case.qr`;
//! 2. compiles the fixture through `qcore_compiler::compile_files` and checks
//!    the exact refusal code and message;
//! 3. lowers the fixture through the real frontend (`parse_source_program`,
//!    `elaborate_source`, `lower_source_tasks`) and extracts the model object
//!    directly from the lowered `TaskModule` CFG (CT02, CT04, CT05, CT19,
//!    CT44) or parsed/elaborated AST (CT18, CT47);
//! 4. replays or decides the extracted model object with the clause-for-clause
//!    transcription of `QCore.CtTaskRefusals`, confirming it is refused for
//!    the theorem's exact reason;
//! 5. recomputes the Lean-proved digest pin (`CT<N>_LEAN_REFUSAL_DIGEST`) from
//!    the extracted model object;
//! 6. runs the case's admitting control fixture(s) through the same pipeline
//!    and transcription, confirming non-vacuity in the opposite direction.

use std::collections::BTreeMap;

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{
    BlockId, ScalarOperand, SlotId, TaskInstructionKind, TaskModule, TaskTerminatorKind,
    check_task_module,
};
use qcore_core::transfer::{
    AdmittedTransfer, TransferKind, TransferMode, TransferRefusal, admits, admits_capture,
};
use qcore_frontend::frontend::{
    DeclarationKind, SourceCaptureMode, SourceTaskExpressionKind, SourceTypeKind, elaborate_source,
    parse_source_program,
};
use qcore_frontend::source_tasks::lower_source_tasks;

const CT02_SOURCE: &str = include_str!("fixtures/ct/CT02/case.qr");
const CT01_CONTROL_SOURCE: &str = include_str!("fixtures/ct/CT01/case.qr");

const CT04_SOURCE: &str = include_str!("fixtures/ct/CT04/case.qr");
const CT04_CONTROL_SOURCE: &str = include_str!("fixtures/ct/CT04/write_after_joins.qr");

const CT05_SOURCE: &str = include_str!("fixtures/ct/CT05/case.qr");
const CT05_CONTROL_SOURCE: &str = include_str!("fixtures/ct/CT05/remainder_fits.qr");

const CT18_SOURCE: &str = include_str!("fixtures/ct/CT18/case.qr");
const CT18_CONTROL_SOURCE: &str = include_str!("fixtures/ct/CT18/owned_payload.qr");

const CT19_SOURCE: &str = include_str!("fixtures/ct/CT19/case.qr");
const CT19_CONTROL_SOURCE: &str = include_str!("fixtures/ct/CT19/joined_sibling.qr");

const CT44_SOURCE: &str = include_str!("fixtures/ct/CT44/case.qr");
const CT44_HEAP_DROP_CONTROL: &str = include_str!("fixtures/ct/CT44/heap_drop_before_join.qr");
const CT44_STACK_JOIN_CONTROL: &str = include_str!("fixtures/ct/CT44/stack_join_before_exit.qr");
const CT44_STACK_MOVE_CONTROL: &str = include_str!("fixtures/ct/CT44/stack_move_before_join.qr");
const CT44_STACK_DROP_CONTROL: &str = include_str!("fixtures/ct/CT44/stack_drop_before_join.qr");
const CT44_CONTROL_SOURCE: &str = include_str!("fixtures/ct/CT44/drop_after_join.qr");
const CT44_MOVE_BEFORE_JOIN_CONTROL: &str = include_str!("fixtures/ct/CT44/move_before_join.qr");
const CT44_FRAME_EXIT_CONTROL: &str = include_str!("fixtures/ct/CT44/frame_exit_before_join.qr");

const CT47_SOURCE: &str = include_str!("fixtures/ct/CT47/case.qr");
const CT47_OWNED_COPY_CONTROL: &str = include_str!("fixtures/ct/CT47/owned_buffer_copy.qr");
const CT47_LOCAL_COPY_CONTROL: &str = include_str!("fixtures/ct/CT47/raw_ptr_local_copy.qr");
const CT47_WRITE_CAPTURE_CONTROL: &str = include_str!("fixtures/ct/CT47/write_capture.qr");
const CT47_MOVE_CONTROL: &str = include_str!("fixtures/ct/CT47/move_transfer.qr");
const CT47_READ_SHARE_CONTROL: &str = include_str!("fixtures/ct/CT47/read_share.qr");
const CT47_WRITE_LEASE_CONTROL: &str = include_str!("fixtures/ct/CT47/write_lease.qr");

/// Lean-proved digest pins (`QCore.CtTaskRefusals.ct<N>_refusal_digest` and
/// `QCore.StackCapture.ct44_refusal_digest` / `ct47_refusal_digest`),
/// cross-checked against `proof/QCore/*.lean` by
/// `compiler/tests/proof_leg_digests.rs`.
const CT02_LEAN_REFUSAL_DIGEST: u64 = 9018323067133542641;
const CT04_LEAN_REFUSAL_DIGEST: u64 = 18325425717855086559;
const CT05_LEAN_REFUSAL_DIGEST: u64 = 13615006610560772852;
const CT18_LEAN_REFUSAL_DIGEST: u64 = 2214846155721839451;
const CT19_LEAN_REFUSAL_DIGEST: u64 = 9017819031349439321;
// Re-pinned by card `PR2-LANG`: CT44/case.qr widened to stack-capturable local
// (`stack<i32>` frame exit before join, `QCore.StackCapture.ct44_refusal_digest`).
// Prior heap-buffer drop control digest (9020470589489090381) is retained below.
const CT44_LEAN_REFUSAL_DIGEST: u64 = 10223856989970973659;
const HEAP_DROP_CONTROL_DIGEST_CT44: u64 = 9020470589489090381;
// Re-pinned by card `PR2-LANG`: CT47/case.qr widened to raw pointer
// (`ptr<const, i32>` copy capture, `QCore.StackCapture.ct47_refusal_digest`).
// Prior own<Buffer> copy control digest (223256952846867414) is retained below.
const CT47_LEAN_REFUSAL_DIGEST: u64 = 223272952942867573;
const OWNED_COPY_CONTROL_DIGEST_CT47: u64 = 223256952846867414;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

fn mix_codes(codes: &[u64]) -> u64 {
    codes.iter().fold(DIGEST_SEED, |acc, &code| {
        acc.wrapping_mul(DIGEST_MUL)
            .wrapping_add(code)
            .wrapping_add(1)
    })
}

fn compile_single(name: &str, source: &str) -> Result<(), Vec<qcore_compiler::FileDiagnostic>> {
    compile_files(&[SourceFile::new(name, source)], &CompileOptions::default()).map(|_| ())
}

fn lower_main_task_module(source: &str) -> TaskModule {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let typed = elaborate_source(&parsed).expect("fixture must elaborate");
    lower_source_tasks(&parsed, &typed, "main").expect("fixture must lower to TaskModule")
}

/* =========================================================================
 * CT02 — parent uses buffer after successful move capture
 * ========================================================================= */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MoveStep {
    Alloc {
        owner: u64,
        resource: u64,
    },
    MoveOut {
        owner: u64,
        reservation: u64,
        resource: u64,
    },
    Rollback {
        owner: u64,
        reservation: u64,
        resource: u64,
    },
    UseBy {
        task: u64,
        resource: u64,
    },
}

fn encode_move_step(step: MoveStep) -> u64 {
    match step {
        MoveStep::Alloc { owner, resource } => 1 + 8 * (owner + 64 * resource),
        MoveStep::MoveOut {
            owner,
            reservation,
            resource,
        } => 2 + 8 * (owner + 64 * (reservation + 64 * resource)),
        MoveStep::Rollback {
            owner,
            reservation,
            resource,
        } => 3 + 8 * (owner + 64 * (reservation + 64 * resource)),
        MoveStep::UseBy { task, resource } => 4 + 8 * (task + 64 * resource),
    }
}

fn mix_move_steps(steps: &[MoveStep]) -> u64 {
    let codes: Vec<u64> = steps.iter().copied().map(encode_move_step).collect();
    mix_codes(&codes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MoveCustodian {
    Task(u64),
    Reservation(u64),
}

fn replay_move(steps: &[MoveStep]) -> Option<BTreeMap<u64, MoveCustodian>> {
    let mut custody: BTreeMap<u64, MoveCustodian> = BTreeMap::new();
    for &step in steps {
        match step {
            MoveStep::Alloc { owner, resource } => {
                custody.insert(resource, MoveCustodian::Task(owner));
            }
            MoveStep::MoveOut {
                owner,
                reservation,
                resource,
            } => {
                if custody.get(&resource) != Some(&MoveCustodian::Task(owner)) {
                    return None;
                }
                custody.insert(resource, MoveCustodian::Reservation(reservation));
            }
            MoveStep::Rollback {
                owner,
                reservation,
                resource,
            } => {
                if custody.get(&resource) != Some(&MoveCustodian::Reservation(reservation)) {
                    return None;
                }
                custody.insert(resource, MoveCustodian::Task(owner));
            }
            MoveStep::UseBy { task, resource } => {
                if custody.get(&resource) != Some(&MoveCustodian::Task(task)) {
                    return None;
                }
            }
        }
    }
    Some(custody)
}

/// Follow the allocation-success and spawn-success (or spawn-error) path in
/// `main`'s lowered `TaskModule` CFG, transcribing `TryAllocateBuffer`,
/// `TrySpawn(Move)`, and `ReadBuffer` into `MoveStep`s.
fn extract_move_steps(module: &TaskModule, follow_spawn_error: bool) -> Vec<MoveStep> {
    let entry = module.functions.get(&module.entry).expect("entry function");
    let mut steps = Vec::new();
    let mut slot_to_resource: BTreeMap<SlotId, u64> = BTreeMap::new();
    let mut next_resource = 1u64;
    let mut next_reservation = 1u64;
    let mut block_id: BlockId = entry.entry;

    loop {
        let block = entry.blocks.get(&block_id).expect("valid block");
        for inst in &block.instructions {
            if let TaskInstructionKind::ReadBuffer { buffer, .. } = &inst.kind
                && let Some(&resource) = slot_to_resource.get(buffer)
            {
                steps.push(MoveStep::UseBy { task: 0, resource });
                return steps;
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
                steps.push(MoveStep::Alloc { owner: 0, resource });
                block_id = *success;
            }
            TaskTerminatorKind::TrySpawn {
                arguments,
                success,
                spawn_error,
                ..
            } => {
                for arg in arguments {
                    if let ScalarOperand::Move(slot) = arg
                        && let Some(&resource) = slot_to_resource.get(slot)
                    {
                        let reservation = next_reservation;
                        next_reservation += 1;
                        steps.push(MoveStep::MoveOut {
                            owner: 0,
                            reservation,
                            resource,
                        });
                        if follow_spawn_error {
                            steps.push(MoveStep::Rollback {
                                owner: 0,
                                reservation,
                                resource,
                            });
                        }
                    }
                }
                block_id = if follow_spawn_error {
                    *spawn_error
                } else {
                    *success
                };
            }
            TaskTerminatorKind::Goto { target } => block_id = *target,
            TaskTerminatorKind::TryOutcome { success, .. } => block_id = *success,
            TaskTerminatorKind::Return { .. }
            | TaskTerminatorKind::Raise { .. }
            | TaskTerminatorKind::TryCompute { .. } => return steps,
        }
    }
}

#[test]
fn ct02_artifact_is_the_lean_proved_use_after_move_refusal() {
    // 1. Real pipeline refusal on CT02/case.qr.
    let diagnostics = compile_single("CT02/case.qr", CT02_SOURCE)
        .expect_err("CT02 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0]
            .message
            .contains("is not an initialized owned buffer"),
        "unexpected CT02 diagnostic: {}",
        diagnostics[0].message
    );

    // 2. Lower CT02's own fixture to TaskModule, confirm check_task_module refuses.
    let module = lower_main_task_module(CT02_SOURCE);
    let check_err = check_task_module(&module).expect_err("CT02 must fail task_ledger_check");
    assert!(
        check_err
            .iter()
            .any(|d| d.message.contains("is not an initialized owned buffer"))
    );

    // 3. Extract the Ok-branch move-then-use sequence from CT02's own TaskModule.
    let steps = extract_move_steps(&module, false);
    assert_eq!(
        steps,
        vec![
            MoveStep::Alloc {
                owner: 0,
                resource: 1
            },
            MoveStep::MoveOut {
                owner: 0,
                reservation: 1,
                resource: 1
            },
            MoveStep::UseBy {
                task: 0,
                resource: 1
            },
        ]
    );
    assert_eq!(mix_move_steps(&steps), CT02_LEAN_REFUSAL_DIGEST);

    // 4. Transcribed Lean model refuses the extracted sequence.
    assert!(replay_move(&steps[..2]).is_some());
    assert!(replay_move(&steps).is_none());

    // 5. Controls: (a) CT02's own Err-branch rollback restores parent custody;
    //    (b) CT01's round-trip fixture (without the post-move read) compiles cleanly.
    let rollback_steps = extract_move_steps(&module, true);
    assert!(replay_move(&rollback_steps).is_some());
    compile_single("CT01/case.qr", CT01_CONTROL_SOURCE)
        .expect("CT01 control without post-move read must compile");
}

/* =========================================================================
 * CT04, CT05, CT44 — read-share ledger refusals (`QCore.ReadShare`)
 * ========================================================================= */

const FULL_READ_AUTHORITY: u64 = 1024;
const MAX_READERS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShareStep {
    Alloc {
        owner: u64,
        resource: u64,
    },
    Write {
        task: u64,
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
    Release {
        task: u64,
        resource: u64,
    },
}

fn encode_share_step(step: ShareStep) -> u64 {
    match step {
        ShareStep::Alloc { owner, resource } => 1 + 8 * (owner + 64 * resource),
        ShareStep::Write { task, resource } => 2 + 8 * (task + 64 * resource),
        ShareStep::Lend {
            resource,
            creator,
            borrower,
            share,
        } => 3 + 8 * (resource + 64 * (creator + 64 * (borrower + 64 * share))),
        ShareStep::Reclaim {
            resource,
            owner,
            borrower,
            share,
        } => 4 + 8 * (resource + 64 * (owner + 64 * (borrower + 64 * share))),
        ShareStep::Release { task, resource } => 5 + 8 * (task + 64 * resource),
    }
}

fn mix_share_steps(steps: &[ShareStep]) -> u64 {
    let codes: Vec<u64> = steps.iter().copied().map(encode_share_step).collect();
    mix_codes(&codes)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ShareAuthority {
    Owned(u64),
    Loaned { owner: u64, shares: Vec<(u64, u64)> },
    Dropped,
}

fn replay_share(steps: &[ShareStep]) -> Option<BTreeMap<u64, ShareAuthority>> {
    let mut custody: BTreeMap<u64, ShareAuthority> = BTreeMap::new();
    for &step in steps {
        match step {
            ShareStep::Alloc { owner, resource } => {
                custody.insert(resource, ShareAuthority::Owned(owner));
            }
            ShareStep::Write { task, resource } => {
                if custody.get(&resource) != Some(&ShareAuthority::Owned(task)) {
                    return None;
                }
            }
            ShareStep::Lend {
                resource,
                creator,
                borrower,
                share,
            } => {
                let next = match custody.get(&resource)? {
                    ShareAuthority::Owned(owner)
                        if *owner == creator && share > 0 && share <= FULL_READ_AUTHORITY =>
                    {
                        ShareAuthority::Loaned {
                            owner: creator,
                            shares: vec![(borrower, share)],
                        }
                    }
                    ShareAuthority::Loaned { owner, shares }
                        if *owner == creator
                            && share > 0
                            && share <= FULL_READ_AUTHORITY
                            && shares.iter().map(|(_, s)| *s).sum::<u64>() + share
                                <= FULL_READ_AUTHORITY
                            && shares.len() < MAX_READERS
                            && shares.iter().all(|(b, _)| *b != borrower) =>
                    {
                        let mut updated = shares.clone();
                        updated.push((borrower, share));
                        ShareAuthority::Loaned {
                            owner: creator,
                            shares: updated,
                        }
                    }
                    _ => return None,
                };
                custody.insert(resource, next);
            }
            ShareStep::Reclaim {
                resource,
                owner,
                borrower,
                share,
            } => {
                let next = match custody.get(&resource)? {
                    ShareAuthority::Loaned {
                        owner: recorded,
                        shares,
                    } if *recorded == owner && shares.contains(&(borrower, share)) => {
                        let remaining: Vec<(u64, u64)> = shares
                            .iter()
                            .copied()
                            .filter(|(b, _)| *b != borrower)
                            .collect();
                        if remaining.is_empty() {
                            ShareAuthority::Owned(owner)
                        } else {
                            ShareAuthority::Loaned {
                                owner,
                                shares: remaining,
                            }
                        }
                    }
                    _ => return None,
                };
                custody.insert(resource, next);
            }
            ShareStep::Release { task, resource } => {
                if custody.get(&resource) != Some(&ShareAuthority::Owned(task)) {
                    return None;
                }
                custody.insert(resource, ShareAuthority::Dropped);
            }
        }
    }
    Some(custody)
}

/// Walk the `Ok`-branch path of `main` in a lowered `TaskModule`, transcribing
/// `TryAllocateBuffer`, `WriteBuffer`, `TrySpawn(Loan)`, `Join` (reclaiming
/// that handle's loan), and `DropBuffer` into `ShareStep`s, stopping at the
/// first step that `replay_share` refuses (or at `Return`).
fn extract_share_steps(module: &TaskModule) -> Vec<ShareStep> {
    let entry = module.functions.get(&module.entry).expect("entry function");
    let mut steps = Vec::new();
    let mut slot_to_resource: BTreeMap<SlotId, u64> = BTreeMap::new();
    let mut handle_to_loan: BTreeMap<SlotId, (u64, u64, u64)> = BTreeMap::new();
    let mut next_resource = 1u64;
    // Matches `ScopedTaskLedger`: root task is 0, first scope/reservation uses 1,
    // borrowers are numbered 2, 3, ... in CT04/CT05/CT44 diagnostics.
    let mut next_borrower = 2u64;
    let mut block_id: BlockId = entry.entry;

    loop {
        let block = entry.blocks.get(&block_id).expect("valid block");
        for inst in &block.instructions {
            match &inst.kind {
                TaskInstructionKind::WriteBuffer { buffer, .. } => {
                    if let Some(&resource) = slot_to_resource.get(buffer) {
                        steps.push(ShareStep::Write { task: 0, resource });
                        if replay_share(&steps).is_none() {
                            return steps;
                        }
                    }
                }
                TaskInstructionKind::Join { handle, .. } => {
                    if let Some((resource, borrower, share)) = handle_to_loan.remove(handle) {
                        steps.push(ShareStep::Reclaim {
                            resource,
                            owner: 0,
                            borrower,
                            share,
                        });
                    }
                }
                TaskInstructionKind::DropBuffer { buffer } => {
                    if let Some(&resource) = slot_to_resource.get(buffer) {
                        steps.push(ShareStep::Release { task: 0, resource });
                        if replay_share(&steps).is_none() {
                            return steps;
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
                steps.push(ShareStep::Alloc { owner: 0, resource });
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
                        steps.push(ShareStep::Lend {
                            resource,
                            creator: 0,
                            borrower,
                            share,
                        });
                        if replay_share(&steps).is_none() {
                            return steps;
                        }
                    }
                }
                block_id = *success;
            }
            TaskTerminatorKind::Goto { target } => block_id = *target,
            TaskTerminatorKind::TryOutcome { success, .. } => block_id = *success,
            TaskTerminatorKind::Return { .. }
            | TaskTerminatorKind::Raise { .. }
            | TaskTerminatorKind::TryCompute { .. } => return steps,
        }
    }
}

#[test]
fn ct04_artifact_is_the_lean_proved_write_while_shared_refusal() {
    let diagnostics = compile_single("CT04/case.qr", CT04_SOURCE)
        .expect_err("CT04 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0]
            .message
            .contains("LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2, 3] }"),
        "unexpected CT04 diagnostic: {}",
        diagnostics[0].message
    );

    let module = lower_main_task_module(CT04_SOURCE);
    assert!(check_task_module(&module).is_err());

    let steps = extract_share_steps(&module);
    assert_eq!(mix_share_steps(&steps), CT04_LEAN_REFUSAL_DIGEST);
    assert!(replay_share(&steps[..4]).is_some());
    assert!(replay_share(&steps).is_none());

    // Control: CT04/write_after_joins.qr moves the write after both joins.
    compile_single("CT04/write_after_joins.qr", CT04_CONTROL_SOURCE)
        .expect("CT04 control must compile");
    let control_module = lower_main_task_module(CT04_CONTROL_SOURCE);
    let control_steps = extract_share_steps(&control_module);
    assert!(replay_share(&control_steps).is_some());
}

#[test]
fn ct05_artifact_is_the_lean_proved_excess_share_refusal() {
    let diagnostics = compile_single("CT05/case.qr", CT05_SOURCE)
        .expect_err("CT05 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0]
            .message
            .contains("ShareExceedsAuthority { resource: 1, outstanding: 1024, requested: 1024 }"),
        "unexpected CT05 diagnostic: {}",
        diagnostics[0].message
    );

    let module = lower_main_task_module(CT05_SOURCE);
    assert!(check_task_module(&module).is_err());

    let steps = extract_share_steps(&module);
    assert_eq!(mix_share_steps(&steps), CT05_LEAN_REFUSAL_DIGEST);
    assert!(replay_share(&steps[..3]).is_some());
    assert!(replay_share(&steps).is_none());

    // Control: CT05/remainder_fits.qr lends 511 + 513 = 1024.
    compile_single("CT05/remainder_fits.qr", CT05_CONTROL_SOURCE)
        .expect("CT05 control must compile");
    let control_module = lower_main_task_module(CT05_CONTROL_SOURCE);
    let control_steps = extract_share_steps(&control_module);
    assert!(replay_share(&control_steps).is_some());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum StackStep {
    InitStack {
        frame: u64,
        resource: u64,
    },
    LendStack {
        frame: u64,
        child: u64,
        resource: u64,
    },
    ReadStack {
        actor: u64,
        resource: u64,
    },
    ReclaimStack {
        frame: u64,
        child: u64,
        resource: u64,
    },
    MoveStack {
        frame: u64,
        resource: u64,
    },
    DropStack {
        frame: u64,
        resource: u64,
    },
    ExitFrame {
        frame: u64,
    },
}

fn encode_stack_step(step: StackStep) -> u64 {
    match step {
        StackStep::InitStack { frame, resource } => 1 + 8 * (frame + 64 * resource),
        StackStep::LendStack {
            frame,
            child,
            resource,
        } => 2 + 8 * (frame + 64 * (child + 64 * resource)),
        StackStep::ReadStack { actor, resource } => 3 + 8 * (actor + 64 * resource),
        StackStep::ReclaimStack {
            frame,
            child,
            resource,
        } => 4 + 8 * (frame + 64 * (child + 64 * resource)),
        StackStep::MoveStack { frame, resource } => 5 + 8 * (frame + 64 * resource),
        StackStep::DropStack { frame, resource } => 6 + 8 * (frame + 64 * resource),
        StackStep::ExitFrame { frame } => 7 + 8 * frame,
    }
}

fn mix_stack_steps(steps: &[StackStep]) -> u64 {
    let mut codes = Vec::with_capacity(steps.len() + 1);
    codes.push(30);
    codes.extend(steps.iter().copied().map(encode_stack_step));
    mix_codes(&codes)
}

fn extract_stack_steps(module: &TaskModule) -> Vec<StackStep> {
    let entry = module.functions.get(&module.entry).expect("entry function");
    let mut steps = Vec::new();
    let mut slot_to_resource: BTreeMap<SlotId, u64> = BTreeMap::new();
    let mut handle_to_lent: BTreeMap<SlotId, (u64, u64)> = BTreeMap::new();
    let mut next_resource = 1u64;
    let mut next_child = 2u64;
    let mut block_id: BlockId = entry.entry;

    loop {
        let block = entry.blocks.get(&block_id).expect("valid block");
        for inst in &block.instructions {
            match &inst.kind {
                TaskInstructionKind::InitStackLocal { value_slot, .. } => {
                    let resource = next_resource;
                    next_resource += 1;
                    slot_to_resource.insert(*value_slot, resource);
                    steps.push(StackStep::InitStack { frame: 0, resource });
                }
                TaskInstructionKind::DropStackLocal { local } => {
                    if let Some(&resource) = slot_to_resource.get(local) {
                        steps.push(StackStep::DropStack { frame: 0, resource });
                    }
                }
                TaskInstructionKind::Join { handle, .. } => {
                    if let Some((child, resource)) = handle_to_lent.remove(handle) {
                        steps.push(StackStep::ReclaimStack {
                            frame: 0,
                            child,
                            resource,
                        });
                    }
                }
                _ => {}
            }
        }
        match &block.terminator.kind {
            TaskTerminatorKind::TrySpawn {
                arguments,
                handle_slot,
                success,
                ..
            } => {
                for arg in arguments {
                    match arg {
                        ScalarOperand::Loan { slot, .. } => {
                            if let Some(&resource) = slot_to_resource.get(slot) {
                                let child = next_child;
                                next_child += 1;
                                handle_to_lent.insert(*handle_slot, (child, resource));
                                steps.push(StackStep::LendStack {
                                    frame: 0,
                                    child,
                                    resource,
                                });
                            }
                        }
                        ScalarOperand::Move(slot) => {
                            if let Some(&resource) = slot_to_resource.get(slot) {
                                steps.push(StackStep::MoveStack { frame: 0, resource });
                            }
                        }
                        _ => {}
                    }
                }
                block_id = *success;
            }
            TaskTerminatorKind::Goto { target } => block_id = *target,
            TaskTerminatorKind::TryOutcome { success, .. } => block_id = *success,
            TaskTerminatorKind::Return { .. } => {
                steps.push(StackStep::ExitFrame { frame: 0 });
                return steps;
            }
            TaskTerminatorKind::Raise { .. }
            | TaskTerminatorKind::TryAllocateBuffer { .. }
            | TaskTerminatorKind::TryCompute { .. } => return steps,
        }
    }
}

#[test]
fn ct44_artifact_is_the_lean_proved_drop_before_join_refusal() {
    // 1. Widened CT44/case.qr (stack<i32> frame exit before join -> Q600 ScopeBusy).
    let diagnostics = compile_single("CT44/case.qr", CT44_SOURCE)
        .expect_err("CT44 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0].message.contains("ScopeBusy")
            && diagnostics[0].message.contains("cleanup preempted"),
        "unexpected CT44 diagnostic: {}",
        diagnostics[0].message
    );

    let module = lower_main_task_module(CT44_SOURCE);
    assert!(check_task_module(&module).is_err());

    let stack_steps = extract_stack_steps(&module);
    assert_eq!(
        stack_steps,
        vec![
            StackStep::InitStack {
                frame: 0,
                resource: 1
            },
            StackStep::LendStack {
                frame: 0,
                child: 2,
                resource: 1
            },
            StackStep::ExitFrame { frame: 0 },
        ]
    );
    assert_eq!(mix_stack_steps(&stack_steps), CT44_LEAN_REFUSAL_DIGEST);

    // 2. Stack-local controls: join before exit (accept), move before join (reject),
    //    drop before join (reject).
    compile_single("CT44/stack_join_before_exit.qr", CT44_STACK_JOIN_CONTROL)
        .expect("CT44 stack_join_before_exit control must compile");
    let stack_move_diags =
        compile_single("CT44/stack_move_before_join.qr", CT44_STACK_MOVE_CONTROL)
            .expect_err("CT44 stack_move_before_join must refuse");
    assert_eq!(stack_move_diags[0].code, "Q600");
    assert!(stack_move_diags[0].message.contains("LoanOutstanding"));
    let stack_drop_diags =
        compile_single("CT44/stack_drop_before_join.qr", CT44_STACK_DROP_CONTROL)
            .expect_err("CT44 stack_drop_before_join must refuse");
    assert_eq!(stack_drop_diags[0].code, "Q600");
    assert!(stack_drop_diags[0].message.contains("LoanOutstanding"));

    // 3. Preserved heap-buffer drop-before-join control and its admitting control.
    let heap_diags = compile_single("CT44/heap_drop_before_join.qr", CT44_HEAP_DROP_CONTROL)
        .expect_err("CT44 heap_drop_before_join control must be refused");
    assert_eq!(heap_diags.len(), 1);
    assert_eq!(heap_diags[0].code, "Q600");
    assert!(
        heap_diags[0]
            .message
            .contains("LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }"),
        "unexpected CT44 heap control diagnostic: {}",
        heap_diags[0].message
    );
    let heap_module = lower_main_task_module(CT44_HEAP_DROP_CONTROL);
    assert!(check_task_module(&heap_module).is_err());
    let steps = extract_share_steps(&heap_module);
    assert_eq!(mix_share_steps(&steps), HEAP_DROP_CONTROL_DIGEST_CT44);
    assert!(replay_share(&steps[..2]).is_some());
    assert!(replay_share(&steps).is_none());

    compile_single("CT44/drop_after_join.qr", CT44_CONTROL_SOURCE)
        .expect("CT44 drop_after_join control must compile");
    let control_module = lower_main_task_module(CT44_CONTROL_SOURCE);
    let control_steps = extract_share_steps(&control_module);
    assert!(replay_share(&control_steps).is_some());
}

/* =========================================================================
 * CT18 — worker error payload contains scoped capture borrow (`ErrorPayload`)
 * ========================================================================= */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PayloadRaiseShape {
    child: u64,
    payload_owner: u64,
    tag: u64,
    resource: u64,
}

fn mix_payload_shape(shape: PayloadRaiseShape) -> u64 {
    mix_codes(&[
        10,
        shape.child,
        shape.payload_owner,
        shape.tag,
        shape.resource,
    ])
}

/// Clause-for-clause transcription of `QCore.ErrorPayload.complete` on a
/// single-resource pool `[shape.resource]`.
fn admits_payload_raise(shape: PayloadRaiseShape) -> bool {
    shape.payload_owner == shape.child
}

/// Extract the worker's `raise Recovery::Failed(<arg>)` payload ownership from
/// the parsed `SourceProgram`: if `<arg>` is a `borrow<Buffer>` parameter of
/// `worker`, its owner is parent `0` (not `child = 1`); if `<arg>` is a
/// locally allocated `own<Buffer>` or `own<Buffer>` parameter, its owner is
/// `child = 1`.
fn extract_worker_payload_raise(source: &str) -> PayloadRaiseShape {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let _typed = elaborate_source(&parsed).expect("fixture must elaborate");

    let worker = parsed
        .declarations
        .iter()
        .find(|decl| decl.value.kind == DeclarationKind::Function && decl.value.name == "worker")
        .map(|decl| &decl.value)
        .expect("fixture defines worker");

    // Find the `raise Recovery::Failed(<name>);` payload identifier in worker's source.
    let worker_src = &source[worker.body.as_ref().expect("worker body").span.start
        ..worker.body.as_ref().expect("worker body").span.end];
    let raised_arg = worker_src
        .split("raise Recovery::Failed(")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .map(str::trim)
        .expect("worker raises Recovery::Failed(<arg>)");

    let payload_is_borrowed_param = worker
        .parameters
        .iter()
        .any(|p| p.name.value == raised_arg && matches!(p.type_kind, SourceTypeKind::Borrow));

    PayloadRaiseShape {
        child: 1,
        payload_owner: if payload_is_borrowed_param { 0 } else { 1 },
        tag: 1,
        resource: 1,
    }
}

#[test]
fn ct18_artifact_is_the_lean_proved_borrowed_error_payload_refusal() {
    let diagnostics = compile_single("CT18/case.qr", CT18_SOURCE)
        .expect_err("CT18 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q500");
    assert!(
        diagnostics[0]
            .message
            .contains("an error payload requires own<Buffer>"),
        "unexpected CT18 diagnostic: {}",
        diagnostics[0].message
    );

    let shape = extract_worker_payload_raise(CT18_SOURCE);
    assert_eq!(
        shape,
        PayloadRaiseShape {
            child: 1,
            payload_owner: 0,
            tag: 1,
            resource: 1,
        }
    );
    assert_eq!(mix_payload_shape(shape), CT18_LEAN_REFUSAL_DIGEST);
    assert!(!admits_payload_raise(shape));

    // Control: CT18/owned_payload.qr raises a worker-owned buffer.
    compile_single("CT18/owned_payload.qr", CT18_CONTROL_SOURCE)
        .expect("CT18 owned_payload control must compile");
    let control_shape = extract_worker_payload_raise(CT18_CONTROL_SOURCE);
    assert!(admits_payload_raise(control_shape));
}

/* =========================================================================
 * CT19 — parent `?` bypasses live sibling task (`QCore.TaskExecution`)
 * ========================================================================= */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeStep {
    EnterScope { scope: u64 },
    SpawnChild { scope: u64, child: u64 },
    JoinChild { scope: u64, child: u64 },
    ExitScope { scope: u64 },
}

fn encode_scope_step(step: ScopeStep) -> u64 {
    match step {
        ScopeStep::EnterScope { scope } => 1 + 8 * scope,
        ScopeStep::SpawnChild { scope, child } => 2 + 8 * (scope + 64 * child),
        ScopeStep::JoinChild { scope, child } => 3 + 8 * (scope + 64 * child),
        ScopeStep::ExitScope { scope } => 4 + 8 * scope,
    }
}

fn mix_scope_steps(steps: &[ScopeStep]) -> u64 {
    let codes: Vec<u64> = steps.iter().copied().map(encode_scope_step).collect();
    mix_codes(&codes)
}

fn replay_scope(steps: &[ScopeStep]) -> Option<Vec<u64>> {
    let mut live: Vec<u64> = Vec::new();
    for &step in steps {
        match step {
            ScopeStep::EnterScope { .. } => {}
            ScopeStep::SpawnChild { child, .. } => live.insert(0, child),
            ScopeStep::JoinChild { child, .. } => live.retain(|&c| c != child),
            ScopeStep::ExitScope { .. } => {
                if !live.is_empty() {
                    return None;
                }
            }
        }
    }
    Some(live)
}

/// Follow the path in `main`'s lowered `TaskModule` where the first spawn
/// succeeds and the second spawn takes its `?` (`spawn_error`) edge.
fn extract_second_spawn_error_scope_steps(module: &TaskModule) -> Vec<ScopeStep> {
    let entry = module.functions.get(&module.entry).expect("entry function");
    let mut steps = Vec::new();
    let mut handle_to_child: BTreeMap<SlotId, u64> = BTreeMap::new();
    let mut spawns_seen = 0u64;
    let mut block_id: BlockId = entry.entry;

    loop {
        let block = entry.blocks.get(&block_id).expect("valid block");
        for inst in &block.instructions {
            match &inst.kind {
                TaskInstructionKind::EnterScope { .. } => {
                    steps.push(ScopeStep::EnterScope { scope: 1 });
                }
                TaskInstructionKind::Join { handle, .. } => {
                    if let Some(child) = handle_to_child.remove(handle) {
                        steps.push(ScopeStep::JoinChild { scope: 1, child });
                    }
                }
                TaskInstructionKind::ExitScope { .. } => {
                    steps.push(ScopeStep::ExitScope { scope: 1 });
                    return steps;
                }
                _ => {}
            }
        }
        match &block.terminator.kind {
            TaskTerminatorKind::TrySpawn {
                handle_slot,
                success,
                spawn_error,
                ..
            } => {
                spawns_seen += 1;
                if spawns_seen == 1 {
                    handle_to_child.insert(*handle_slot, 1);
                    steps.push(ScopeStep::SpawnChild { scope: 1, child: 1 });
                    block_id = *success;
                } else {
                    block_id = *spawn_error;
                }
            }
            TaskTerminatorKind::Goto { target } => block_id = *target,
            TaskTerminatorKind::TryOutcome { success, .. } => block_id = *success,
            TaskTerminatorKind::TryAllocateBuffer { success, .. } => block_id = *success,
            TaskTerminatorKind::Return { .. }
            | TaskTerminatorKind::Raise { .. }
            | TaskTerminatorKind::TryCompute { .. } => return steps,
        }
    }
}

#[test]
fn ct19_artifact_is_the_lean_proved_scope_busy_refusal() {
    let diagnostics = compile_single("CT19/case.qr", CT19_SOURCE)
        .expect_err("CT19 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0].message.contains("ScopeBusy"),
        "unexpected CT19 diagnostic: {}",
        diagnostics[0].message
    );

    let module = lower_main_task_module(CT19_SOURCE);
    let check_err = check_task_module(&module).expect_err("CT19 must fail task_ledger_check");
    assert!(check_err.iter().any(|d| d.message.contains("ScopeBusy")));

    let steps = extract_second_spawn_error_scope_steps(&module);
    assert_eq!(
        steps,
        vec![
            ScopeStep::EnterScope { scope: 1 },
            ScopeStep::SpawnChild { scope: 1, child: 1 },
            ScopeStep::ExitScope { scope: 1 },
        ]
    );
    assert_eq!(mix_scope_steps(&steps), CT19_LEAN_REFUSAL_DIGEST);
    assert!(replay_scope(&steps[..2]).is_some());
    assert!(replay_scope(&steps).is_none());

    // Control: CT19/joined_sibling.qr joins child 1 before the second spawn's `?`.
    compile_single("CT19/joined_sibling.qr", CT19_CONTROL_SOURCE)
        .expect("CT19 joined_sibling control must compile");
    let control_module = lower_main_task_module(CT19_CONTROL_SOURCE);
    let control_steps = extract_second_spawn_error_scope_steps(&control_module);
    assert_eq!(replay_scope(&control_steps), Some(Vec::new()));
}

/* =========================================================================
 * CT47 — copy capture of own<Buffer> (`QCore.Transferability`)
 * ========================================================================= */

fn encode_transfer_kind(kind: TransferKind) -> u64 {
    match kind {
        TransferKind::Unit => 0,
        TransferKind::I32 => 1,
        TransferKind::FixedScalar => 2,
        TransferKind::OwnedBuffer => 3,
        TransferKind::ReadLoan => 4,
        TransferKind::WriteLease => 5,
        TransferKind::ThreadScope => 6,
        TransferKind::TaskHandle => 7,
        TransferKind::TaskResult => 8,
        TransferKind::ErrorValue => 9,
        TransferKind::KnownErrorTag => 10,
        TransferKind::ProtectedResource => 11,
        TransferKind::MutexShare => 12,
        TransferKind::MutexGeneration => 13,
        TransferKind::Guard => 14,
        TransferKind::ProtectedFact => 15,
        TransferKind::StackLocal => 17,
        TransferKind::StackBorrow => 18,
        TransferKind::RawPointer => 19,
        TransferKind::Unmodeled => 16,
    }
}

fn encode_transfer_mode(mode: TransferMode) -> u64 {
    match mode {
        TransferMode::Copy => 0,
        TransferMode::Move => 1,
        TransferMode::Lend => 2,
        TransferMode::Write => 3,
        TransferMode::LendWrite => 4,
        TransferMode::ShareUnderMutex => 5,
    }
}

fn mix_boundary_cell(captured: TransferKind, mode: TransferMode, parameter: TransferKind) -> u64 {
    mix_codes(&[
        20,
        encode_transfer_kind(captured),
        encode_transfer_mode(mode),
        encode_transfer_kind(parameter),
    ])
}

fn extract_spawn_boundary_cell(source: &str) -> (TransferKind, TransferMode, TransferKind) {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let _typed = elaborate_source(&parsed).expect("fixture must elaborate");

    let (worker_name, capture) = parsed
        .task_expressions()
        .iter()
        .find_map(|expr| match &expr.kind {
            SourceTaskExpressionKind::Spawn {
                worker, captures, ..
            } if !captures.is_empty() => Some((worker.value.as_str(), &captures[0].value)),
            _ => None,
        })
        .expect("fixture contains a spawn with one capture");

    let mode = match capture.mode {
        SourceCaptureMode::Copy => TransferMode::Copy,
        SourceCaptureMode::Move => TransferMode::Move,
        SourceCaptureMode::Read { .. } => TransferMode::Lend,
        SourceCaptureMode::Write => TransferMode::Write,
        SourceCaptureMode::LendWrite { .. } => TransferMode::LendWrite,
        SourceCaptureMode::ShareUnderMutex { .. } => TransferMode::ShareUnderMutex,
    };

    let worker = parsed
        .declarations
        .iter()
        .find(|decl| decl.value.kind == DeclarationKind::Function && decl.value.name == worker_name)
        .map(|decl| &decl.value)
        .expect("spawn target worker exists");

    let param_kind = match worker.parameters[0].type_kind {
        SourceTypeKind::Owned => TransferKind::OwnedBuffer,
        SourceTypeKind::Borrow => TransferKind::ReadLoan,
        SourceTypeKind::Pointer => TransferKind::RawPointer,
        SourceTypeKind::Named => {
            if worker.parameters[0].type_source.starts_with("lend<") {
                TransferKind::WriteLease
            } else {
                TransferKind::Unmodeled
            }
        }
        _ => TransferKind::Unmodeled,
    };

    let captured_kind = if source.contains("qcore_raw_ptr(") {
        TransferKind::RawPointer
    } else {
        assert!(
            source.contains("qcore_buffer_new("),
            "fixture allocates own<Buffer>"
        );
        TransferKind::OwnedBuffer
    };
    (captured_kind, mode, param_kind)
}

#[test]
fn ct47_artifact_is_the_lean_proved_copy_capture_refusal() {
    // 1. Widened CT47/case.qr: raw pointer (`ptr<const, i32>`) is Copy locally,
    //    refused at Q600 across spawn naming `NoTransferOrShareContract`.
    let diagnostics = compile_single("CT47/case.qr", CT47_SOURCE)
        .expect_err("CT47 must be refused by compile_files");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0]
            .message
            .contains("carries no declared cross-thread transfer or share contract"),
        "unexpected CT47 diagnostic: {}",
        diagnostics[0].message
    );

    let (captured, mode, param) = extract_spawn_boundary_cell(CT47_SOURCE);
    assert_eq!(
        (captured, mode, param),
        (
            TransferKind::RawPointer,
            TransferMode::Copy,
            TransferKind::RawPointer
        )
    );
    assert_eq!(
        mix_boundary_cell(captured, mode, param),
        CT47_LEAN_REFUSAL_DIGEST
    );
    assert_eq!(
        admits(captured, mode),
        Err(TransferRefusal::KindNotTransferable(
            qcore_core::transfer::NotTransferable::NoTransferOrShareContract
        ))
    );
    assert!(admits_capture(captured, mode, param).is_err());

    // 2. Positive local-Copy control: raw pointer duplicates locally within one thread.
    compile_single("CT47/raw_ptr_local_copy.qr", CT47_LOCAL_COPY_CONTROL)
        .expect("CT47 raw_ptr_local_copy control must compile");

    // 3. `write` capture control (`CT47-WRITE-CAPTURE-UNEXERCISED` discharged).
    let write_diags = compile_single("CT47/write_capture.qr", CT47_WRITE_CAPTURE_CONTROL)
        .expect_err("CT47 write_capture control must refuse");
    assert_eq!(write_diags.len(), 1);
    assert_eq!(write_diags[0].code, "Q600");

    // 4. Preserved own<Buffer> copy-capture control and its three admitted contracts.
    let owned_copy_diags = compile_single("CT47/owned_buffer_copy.qr", CT47_OWNED_COPY_CONTROL)
        .expect_err("CT47 owned_buffer_copy control must be refused");
    assert_eq!(owned_copy_diags.len(), 1);
    assert_eq!(owned_copy_diags[0].code, "Q600");
    assert!(
        owned_copy_diags[0]
            .message
            .contains("the transferability judgment refuses this capture"),
        "unexpected CT47 owned_buffer_copy diagnostic: {}",
        owned_copy_diags[0].message
    );
    let (oc, om, op) = extract_spawn_boundary_cell(CT47_OWNED_COPY_CONTROL);
    assert_eq!(
        (oc, om, op),
        (
            TransferKind::OwnedBuffer,
            TransferMode::Copy,
            TransferKind::ReadLoan
        )
    );
    assert_eq!(
        mix_boundary_cell(oc, om, op),
        OWNED_COPY_CONTROL_DIGEST_CT47
    );
    assert_eq!(admits(oc, om), Err(TransferRefusal::ModeNotAdmittedForKind));
    assert!(admits_capture(oc, om, op).is_err());

    // Controls: all three contracts named by the refusal admit the program.
    for (name, src, expected_transfer) in [
        (
            "CT47/move_transfer.qr",
            CT47_MOVE_CONTROL,
            AdmittedTransfer::MoveCustody,
        ),
        (
            "CT47/read_share.qr",
            CT47_READ_SHARE_CONTROL,
            AdmittedTransfer::LendShare(qcore_core::transfer::ShareProtocol::CountedReadShares),
        ),
        (
            "CT47/write_lease.qr",
            CT47_WRITE_LEASE_CONTROL,
            AdmittedTransfer::LendWriteRange(
                qcore_core::transfer::ShareProtocol::DisjointWriteLeases,
            ),
        ),
    ] {
        compile_single(name, src).unwrap_or_else(|e| panic!("{name} control must compile: {e:?}"));
        let (c, m, p) = extract_spawn_boundary_cell(src);
        assert_eq!(admits_capture(c, m, p), Ok(expected_transfer));
    }
}

/* =========================================================================
 * PR-TASK — CT44 second-disjunct / frame-exit refusals and CT44/CT47
 * measured language boundaries (`QCore.Ct44Ct47Boundaries`)
 * ========================================================================= */

fn can_transfer_exclusive(
    custody: &BTreeMap<u64, ShareAuthority>,
    task: u64,
    resource: u64,
) -> bool {
    matches!(custody.get(&resource), Some(ShareAuthority::Owned(owner)) if *owner == task)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeExitAttribution {
    ScopeBusy,
    CleanupPreempted(u64),
}

fn scope_exit_attribution(
    busy: bool,
    lent: &BTreeMap<u64, u64>,
    resources: &[u64],
) -> Option<ScopeExitAttribution> {
    if !busy {
        return None;
    }
    let preempted = resources
        .iter()
        .copied()
        .find(|r| lent.get(r).copied().unwrap_or(0) > 0);
    Some(match preempted {
        Some(resource) => ScopeExitAttribution::CleanupPreempted(resource),
        None => ScopeExitAttribution::ScopeBusy,
    })
}

#[test]
fn ct44_second_disjunct_frame_exit_and_stack_boundary_are_lean_proved() {
    // 1. Second disjunct (`CT44/move_before_join.qr`): moving the lent buffer
    //    to a second worker while child 2 holds a read share refuses at Q600
    //    LoanOutstanding, matching `QCore.Ct44Ct47Boundaries.ct44_move_before_join_is_refused`.
    let move_diags = compile_single("CT44/move_before_join.qr", CT44_MOVE_BEFORE_JOIN_CONTROL)
        .expect_err("CT44/move_before_join.qr must be refused");
    assert_eq!(move_diags.len(), 1);
    assert_eq!(move_diags[0].code, "Q600");
    assert!(
        move_diags[0]
            .message
            .contains("LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }"),
        "unexpected CT44 move_before_join diagnostic: {}",
        move_diags[0].message
    );
    let move_module = lower_main_task_module(CT44_MOVE_BEFORE_JOIN_CONTROL);
    assert!(check_task_module(&move_module).is_err());

    let loaned_state = replay_share(&[
        ShareStep::Alloc {
            owner: 0,
            resource: 1,
        },
        ShareStep::Lend {
            resource: 1,
            creator: 0,
            borrower: 2,
            share: FULL_READ_AUTHORITY,
        },
    ])
    .expect("alloc + lend succeeds");
    assert!(!can_transfer_exclusive(&loaned_state, 0, 1));

    let reclaimed_state = replay_share(&[
        ShareStep::Alloc {
            owner: 0,
            resource: 1,
        },
        ShareStep::Lend {
            resource: 1,
            creator: 0,
            borrower: 2,
            share: FULL_READ_AUTHORITY,
        },
        ShareStep::Reclaim {
            resource: 1,
            owner: 0,
            borrower: 2,
            share: FULL_READ_AUTHORITY,
        },
    ])
    .expect("alloc + lend + reclaim succeeds");
    assert!(can_transfer_exclusive(&reclaimed_state, 0, 1));

    // 2. Frame exit (`CT44/frame_exit_before_join.qr`): bare return out of
    //    `thread scope s` while buffer 1 has an outstanding read share refuses
    //    at Q600 ScopeBusy ("cleanup preempted"), matching
    //    `QCore.Ct44Ct47Boundaries.ct44_frame_exit_with_lent_buffer_is_cleanup_preempted`.
    let exit_diags = compile_single("CT44/frame_exit_before_join.qr", CT44_FRAME_EXIT_CONTROL)
        .expect_err("CT44/frame_exit_before_join.qr must be refused");
    assert_eq!(exit_diags.len(), 1);
    assert_eq!(exit_diags[0].code, "Q600");
    assert!(
        exit_diags[0].message.contains("ScopeBusy")
            && exit_diags[0].message.contains("cleanup preempted"),
        "unexpected CT44 frame_exit_before_join diagnostic: {}",
        exit_diags[0].message
    );
    let exit_module = lower_main_task_module(CT44_FRAME_EXIT_CONTROL);
    assert!(check_task_module(&exit_module).is_err());

    let lent_map = BTreeMap::from([(1u64, FULL_READ_AUTHORITY)]);
    assert_eq!(
        scope_exit_attribution(true, &lent_map, &[1]),
        Some(ScopeExitAttribution::CleanupPreempted(1))
    );
    assert_eq!(scope_exit_attribution(false, &lent_map, &[1]), None);

    // 3. Measured stack-capture boundary (`QCore.Ct44Ct47Boundaries`):
    //    no `Duplicated` (scalar) kind is shareable, and only `OwnedBuffer`
    //    (heap) and `ProtectedResource` (mutex route) carry any sharing protocol.
    for kind in TransferKind::ALL {
        let class = qcore_core::transfer::transferable(kind);
        if matches!(class, qcore_core::transfer::TransferClass::Duplicated) {
            assert_eq!(class.shareable_under(), None);
            assert_eq!(class.mutably_shareable_under(), None);
        }
        if class.shareable_under().is_some() || class.mutably_shareable_under().is_some() {
            assert!(
                matches!(
                    kind,
                    TransferKind::OwnedBuffer
                        | TransferKind::ProtectedResource
                        | TransferKind::StackLocal
                ),
                "unexpected shareable kind: {kind:?}"
            );
        }
    }
}

#[test]
fn ct47_raw_pointer_boundary_and_write_capture_arm_are_lean_proved() {
    use qcore_core::transfer::{DeclaredTypeTag, TransferClass, of_declared_type, transferable};

    // 1. Measured raw-pointer boundary (`QCore.Ct44Ct47Boundaries`):
    //    `DeclaredTypeTag::Pointer` maps to `TransferKind::Unmodeled`, which is
    //    refused for every capture mode and every parameter kind.
    let ptr_kind = of_declared_type(DeclaredTypeTag::Pointer);
    assert_eq!(ptr_kind, TransferKind::Unmodeled);
    for mode in TransferMode::ALL {
        assert!(admits(ptr_kind, mode).is_err());
        for param in TransferKind::ALL {
            assert!(admits_capture(ptr_kind, mode, param).is_err());
        }
    }

    // 2. No kind is both freely duplicable (`Duplicated`) and resource-bearing.
    for kind in TransferKind::ALL {
        if matches!(transferable(kind), TransferClass::Duplicated) {
            assert!(
                matches!(kind, TransferKind::I32 | TransferKind::FixedScalar),
                "unexpected duplicated kind: {kind:?}"
            );
        }
    }

    // 3. A declared `ptr<i32>` worker parameter refuses before any capture is
    //    considered (no fixture-reachable raw pointer type exists on the task route).
    let raw_ptr_probe = r#"
#import std.concurrency;
concurrency checked;
fn reader(p: ptr<i32>) -> i32 {
    return 0;
}
fn main() -> i32 {
    return 0;
}
"#;
    assert!(
        compile_single("ct47_raw_ptr_probe.qr", raw_ptr_probe).is_err(),
        "declared ptr<i32> must be refused"
    );

    // 4. `write` capture arm (`CT47-WRITE-CAPTURE-UNEXERCISED`): refused by name
    //    (`WriteCaptureUnimplemented`) at Q600 on `own<Buffer>`, matching
    //    `QCore.Ct44Ct47Boundaries.ct47_write_capture_of_owned_buffer_is_refused_by_name`.
    assert_eq!(
        admits(TransferKind::OwnedBuffer, TransferMode::Write),
        Err(TransferRefusal::WriteCaptureUnimplemented)
    );
    let write_capture_probe = r#"
#import std.concurrency;
concurrency checked;
fn reader(payload: borrow<Buffer>) -> i32 {
    let seen = qcore_buffer_read(payload);
    return seen;
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let buffer = qcore_buffer_new(7)?;
    thread scope s {
        match spawn s reader(write buffer) {
            Result::Ok { value: handle } => {
                let seen = join move handle?;
                drop buffer;
                return seen;
            }
            Result::Err { error: failure } => {
                drop buffer;
                return 1;
            }
        }
    }
}
"#;
    let write_diags = compile_single("ct47_write_capture_probe.qr", write_capture_probe)
        .expect_err("write capture of own<Buffer> must refuse");
    assert_eq!(write_diags.len(), 1);
    assert_eq!(write_diags[0].code, "Q600");
}
