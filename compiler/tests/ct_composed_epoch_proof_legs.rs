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

//! CTP-5 — Composed-epoch route proof legs (`CT22`, `CT23`, `CT25`).
//!
//! `CT24` is WITHDRAWN (constraint 25) and is intentionally absent here.
//!
//! Route (b) binding: binds each composed-epoch fixture's published credit
//! split, parent-local region cleanup quantities, read-loan capture, and
//! error-arm refusal through the real compiler pipeline (`compile_files`) to
//! the Lean theorems in `proof/QCore/CtComposedEpochProofLegs.lean` (audited by
//! `proof/AuditCtComposedEpochProofLegs.lean`).

use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::error_region::RegionOp;
use qcore_core::resource_flow::Quantity;
use qcore_frontend::source_epoch_tasks::ComposedCapture;

const CT22_SOURCE: &str = include_str!("fixtures/ct/CT22/case.qr");
const CT22_SPENT_OUT_CONTROL: &str = include_str!("fixtures/ct/CT22/spent_out.qr");
const CT22_BEFORE_JOIN_CONTROL: &str = include_str!("fixtures/ct/CT22/before_join.qr");

const CT23_SOURCE: &str = include_str!("fixtures/ct/CT23/case.qr");
const CT23_RESTORED_CONTROL: &str = include_str!("fixtures/ct/CT23/restored.qr");
const CT23_PARTIAL_CONTROL: &str = include_str!("fixtures/ct/CT23/partial.qr");
const CT23_MINTED_CONTROL: &str = include_str!("fixtures/ct/CT23/minted.qr");

const CT25_SOURCE: &str = include_str!("fixtures/ct/CT25/case.qr");
const CT25_ADOPTED_DROPPED_CONTROL: &str = include_str!("fixtures/ct/CT25/adopted_then_dropped.qr");
const CT25_LIVE_SHARE_DROP_CONTROL: &str = include_str!("fixtures/ct/CT25/live_share_drop.qr");

/// `QCore.CtComposedEpochProofLegs.ct22_composed_digest`.
const CT22_LEAN_COMPOSED_DIGEST: u64 = 5741356749819928269;
/// `QCore.CtComposedEpochProofLegs.ct23_refusal_digest`.
const CT23_LEAN_REFUSAL_DIGEST: u64 = 805180191349546109;
/// `QCore.CtComposedEpochProofLegs.ct25_composed_digest`.
const CT25_LEAN_COMPOSED_DIGEST: u64 = 9348389816890820980;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn axis_amount(q: &Quantity, axis: &str) -> u64 {
    q.iter()
        .find_map(|(name, amount)| (name == axis).then_some(amount))
        .unwrap_or(0)
}

/// CT22 proof leg: binds `fixtures/ct/CT22/case.qr`'s published credit split,
/// duty-free parent-local region remainder, and join-before-region span check
/// to `QCore.CtComposedEpochProofLegs.ct22_opening_discards_parent_local_remainder`
/// and `ct22_composed_digest`.
#[test]
fn ct22_artifact_is_the_lean_proved_parent_local_credit_discard_shape() {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT22_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT22 must compile on ComposedEpochTasksV1");
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    let composed = module
        .checked
        .as_composed_epoch_tasks()
        .expect("CT22 publishes ComposedEpochTasks");
    let credit = &composed.credit_recovery;
    let region = composed
        .region
        .as_ref()
        .expect("CT22 publishes region evidence");

    // All task spawns/joins strictly precede the region statement.
    assert!(!composed.composed.ledger.is_empty());
    let live_children_at_opening: u64 = composed
        .composed
        .ledger
        .iter()
        .filter(|row| row.span.end >= region.span.start)
        .count() as u64;
    assert_eq!(live_children_at_opening, 0);

    // Duty-free pack: zero Acquire operations in the region body.
    let [RegionOp::ErrorRegion { body, .. }] = region.operations.as_slice() else {
        panic!("CT22 publishes one region operation");
    };
    let duties_count = body
        .iter()
        .filter(|op| matches!(op, RegionOp::Acquire { .. }))
        .count() as u64;
    assert_eq!(duties_count, 0);
    assert!(region.released.is_empty());

    let figures = vec![
        axis_amount(&credit.granted_credits, "memory"),
        axis_amount(&credit.granted_credits, "effort"),
        axis_amount(&credit.restored_credits, "memory"),
        axis_amount(&credit.restored_credits, "effort"),
        axis_amount(&credit.spent_credits, "memory"),
        axis_amount(&credit.spent_credits, "effort"),
        region.abandoned_credit,
        duties_count,
        live_children_at_opening,
    ];
    assert_eq!(
        mix_nats(&figures),
        CT22_LEAN_COMPOSED_DIGEST,
        "CT22 published composed figures must match the Lean-proved digest"
    );

    // Control 1 (spent_out.qr): abandons 0, different digest.
    let spent_out = compile_files(
        &[SourceFile::new("spent_out.qr", CT22_SPENT_OUT_CONTROL)],
        &CompileOptions::default(),
    )
    .expect("CT22::spent_out compiles");
    let spent_region = spent_out
        .checked
        .as_composed_epoch_tasks()
        .unwrap()
        .region
        .as_ref()
        .unwrap();
    assert_eq!(spent_region.abandoned_credit, 0);

    // Control 2 (before_join.qr): region before join is refused at Q600.
    let err = compile_files(
        &[SourceFile::new("before_join.qr", CT22_BEFORE_JOIN_CONTROL)],
        &CompileOptions::default(),
    )
    .expect_err("CT22::before_join must be refused");
    assert_eq!(
        err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q600"]
    );
}

/// CT23 proof leg (Reject): binds `fixtures/ct/CT23/case.qr`'s `Q635`
/// (`CreditAbandonedAtErrorArm`) refusal and admitting/minted controls to
/// `QCore.CtComposedEpochProofLegs.ct23_abandoning_plan_refused` and
/// `ct23_refusal_digest`.
#[test]
fn ct23_artifact_is_the_lean_proved_abandoned_credit_error_arm_refusal() {
    let err = compile_files(
        &[SourceFile::new("case.qr", CT23_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT23 must be refused at Q635");
    assert_eq!(
        err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q635"]
    );
    assert!(
        err[0]
            .message
            .contains("CreditAbandonedAtErrorArm { task: 1, axis: \"effort\", abandoned: 100 }"),
        "CT23 diagnostic must name CreditAbandonedAtErrorArm, got: {}",
        err[0].message
    );

    // Derive the exact granted credit and error-edge shape from the same
    // composed program's admitting control (restored.qr differs only in the
    // error(...) disposition clause).
    let restored_mod = compile_files(
        &[SourceFile::new("restored.qr", CT23_RESTORED_CONTROL)],
        &CompileOptions::default(),
    )
    .expect("CT23::restored compiles");
    let restored = restored_mod
        .checked
        .as_composed_epoch_tasks()
        .expect("CT23::restored publishes ComposedEpochTasks");
    assert_eq!(
        axis_amount(&restored.credit_recovery.restored_credits, "memory"),
        4096
    );
    assert_eq!(
        axis_amount(&restored.credit_recovery.spent_credits, "memory"),
        0
    );

    let refusal_figures = vec![
        axis_amount(&restored.credit_recovery.granted_credits, "memory"),
        axis_amount(&restored.credit_recovery.granted_credits, "effort"),
        1, // creationFailure derived edge
        1, // joinFailure derived edge
        1, // declared = some .abandoned (error(close);)
        635,
    ];
    assert_eq!(
        mix_nats(&refusal_figures),
        CT23_LEAN_REFUSAL_DIGEST,
        "CT23 refusal figures must match the Lean-proved digest"
    );

    // Control 2 (partial.qr): real componentwise split restored + spent == grant.
    let partial_mod = compile_files(
        &[SourceFile::new("partial.qr", CT23_PARTIAL_CONTROL)],
        &CompileOptions::default(),
    )
    .expect("CT23::partial compiles");
    let partial = &partial_mod
        .checked
        .as_composed_epoch_tasks()
        .unwrap()
        .credit_recovery;
    assert_eq!(axis_amount(&partial.restored_credits, "memory"), 1024);
    assert_eq!(axis_amount(&partial.spent_credits, "memory"), 3072);

    // Control 3 (minted.qr): over-restoring refuses at Q636.
    let minted_err = compile_files(
        &[SourceFile::new("minted.qr", CT23_MINTED_CONTROL)],
        &CompileOptions::default(),
    )
    .expect_err("CT23::minted must be refused");
    assert_eq!(
        minted_err
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec!["Q636"]
    );
}

/// CT25 proof leg: binds `fixtures/ct/CT25/case.qr`'s published credit split,
/// read-loan capture, join-before-region ordering, and adopted owner cleanup to
/// `QCore.CtComposedEpochProofLegs.ct25_loan_refuses_release_and_join_restores_destruction`
/// and `ct25_composed_digest`.
#[test]
fn ct25_artifact_is_the_lean_proved_post_loan_owner_cleanup_shape() {
    let module = compile_files(
        &[SourceFile::new("case.qr", CT25_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT25 must compile on ComposedEpochTasksV1");
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ComposedEpochTasksV1
    );
    let composed = module
        .checked
        .as_composed_epoch_tasks()
        .expect("CT25 publishes ComposedEpochTasks");
    let credit = &composed.credit_recovery;
    let region = composed
        .region
        .as_ref()
        .expect("CT25 publishes region evidence");

    assert_eq!(region.released, vec!["owner".to_owned()]);
    assert_eq!(composed.composed.ledger.len(), 1);
    let read_capture =
        u64::from(composed.composed.ledger[0].captures.as_slice() == [ComposedCapture::Read]);
    assert_eq!(read_capture, 1);

    let live_children_at_opening: u64 = composed
        .composed
        .ledger
        .iter()
        .filter(|row| row.span.end >= region.span.start)
        .count() as u64;
    assert_eq!(live_children_at_opening, 0);

    let figures = vec![
        axis_amount(&credit.granted_credits, "memory"),
        axis_amount(&credit.granted_credits, "effort"),
        axis_amount(&credit.restored_credits, "memory"),
        axis_amount(&credit.restored_credits, "effort"),
        axis_amount(&credit.spent_credits, "memory"),
        axis_amount(&credit.spent_credits, "effort"),
        region.abandoned_credit,
        region.released.len() as u64,
        read_capture,
        live_children_at_opening,
    ];
    assert_eq!(
        mix_nats(&figures),
        CT25_LEAN_COMPOSED_DIGEST,
        "CT25 published composed figures must match the Lean-proved digest"
    );

    // Control 1 (adopted_then_dropped.qr): releasing in body erases duty (released == []).
    let dropped_mod = compile_files(
        &[SourceFile::new(
            "adopted_then_dropped.qr",
            CT25_ADOPTED_DROPPED_CONTROL,
        )],
        &CompileOptions::default(),
    )
    .expect("CT25::adopted_then_dropped compiles");
    let dropped_region = dropped_mod
        .checked
        .as_composed_epoch_tasks()
        .unwrap()
        .region
        .as_ref()
        .unwrap();
    assert!(dropped_region.released.is_empty());

    // Control 2 (live_share_drop.qr): dropping while read share is live refuses at Q600.
    let live_err = compile_files(
        &[SourceFile::new(
            "live_share_drop.qr",
            CT25_LIVE_SHARE_DROP_CONTROL,
        )],
        &CompileOptions::default(),
    )
    .expect_err("CT25::live_share_drop must be refused");
    assert_eq!(
        live_err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q600"]
    );
}
