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

//! CTP-5 — Epoch route proof legs (`CT35`, `CT36`, `CT38`, `CT39`).
//!
//! Route (b) binding: binds each case's own fixture through the real compiler
//! pipeline (`compile_files` and, for reject cases, `lower_source_epoch` +
//! `check_flat_epoch`) to the Lean theorems in `proof/QCore/CtEpochProofLegs.lean`
//! (audited by `proof/AuditCtEpochProofLegs.lean`) over `QCore.EpochAccounting`.
//!
//! For accept cases (`CT35`, `CT36`), every figure on the published
//! `EpochBoundCertificate` and all four `FlatEpochBoundV1` premises are folded
//! wholesale and checked against the Lean-proved digest. For reject cases
//! (`CT38`, `CT39`), the real pipeline's refusal diagnostic code and the
//! lowered epoch's declared quantities are bound to the Lean refusal theorems
//! and digests, paired with non-vacuity controls.

use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::epoch_accounting::{
    EpochAssumption, EpochBoundCertificate, EpochDiagnostic, check_flat_epoch,
    epoch_wall_clock_bound,
};
use qcore_core::resource_flow::Quantity;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_epoch::lower_source_epoch;

const CT35_SOURCE: &str = include_str!("fixtures/ct/CT35/case.qr");
const CT35_TWO_CELLS_CONTROL: &str = include_str!("fixtures/ct/CT35/two_cells.qr");
const CT35_REPEATED_ENTRY_CONTROL: &str = include_str!("fixtures/ct/CT35/repeated_entry.qr");

const CT36_SOURCE: &str = include_str!("fixtures/ct/CT36/case.qr");
const CT36_SUMMED_CONTROL: &str = include_str!("fixtures/ct/CT36/summed_allocation.qr");
const CT36_MAXIMIZED_CONTROL: &str = include_str!("fixtures/ct/CT36/maximized_allocation.qr");

const CT38_SOURCE: &str = include_str!("fixtures/ct/CT38/case.qr");
const CT38_CONTROL: &str = include_str!("fixtures/ct/CT38/split_within_total.qr");

const CT39_SOURCE: &str = include_str!("fixtures/ct/CT39/case.qr");
const CT39_CONTROL: &str = include_str!("fixtures/ct/CT39/work_bound_only.qr");

/// `QCore.CtEpochProofLegs.ct35_cert_digest`.
const CT35_LEAN_CERT_DIGEST: u64 = 13223280224764068708;
/// `QCore.CtEpochProofLegs.ct36_cert_digest`.
const CT36_LEAN_CERT_DIGEST: u64 = 9665270271716356014;
/// `QCore.CtEpochProofLegs.ct38_refusal_digest`.
const CT38_LEAN_REFUSAL_DIGEST: u64 = 11862442871576823146;
/// `QCore.CtEpochProofLegs.ct39_refusal_digest`.
const CT39_LEAN_REFUSAL_DIGEST: u64 = 3131034886892928688;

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

fn cert_figures(cert: &EpochBoundCertificate) -> Vec<u64> {
    let has = |a: EpochAssumption| u64::from(cert.assumptions.contains(&a));
    vec![
        cert.task_count,
        axis_amount(&cert.shared_entry_union, "memory"),
        axis_amount(&cert.shared_entry_union, "effort"),
        axis_amount(&cert.concurrent_private_peak, "memory"),
        axis_amount(&cert.concurrent_private_peak, "effort"),
        axis_amount(&cert.runtime_overhead, "memory"),
        axis_amount(&cert.runtime_overhead, "effort"),
        axis_amount(&cert.epoch_peak, "memory"),
        axis_amount(&cert.epoch_peak, "effort"),
        axis_amount(&cert.completed_residency, "memory"),
        axis_amount(&cert.completed_residency, "effort"),
        axis_amount(&cert.exit_residency, "memory"),
        axis_amount(&cert.exit_residency, "effort"),
        axis_amount(&cert.work_total, "memory"),
        axis_amount(&cert.work_total, "effort"),
        axis_amount(&cert.granted_credits, "memory"),
        axis_amount(&cert.granted_credits, "effort"),
        axis_amount(&cert.allocation, "memory"),
        axis_amount(&cert.allocation, "effort"),
        has(EpochAssumption::DeclaredRuntimeOverhead),
        has(EpochAssumption::DeclaredTaskFootprints),
        has(EpochAssumption::DisjointSharedStorageCells),
        has(EpochAssumption::NoScheduleModel),
    ]
}

fn compile_epoch_cert(label: &str, source: &str) -> EpochBoundCertificate {
    let module = compile_files(
        &[SourceFile::new("case.qr", source)],
        &CompileOptions::default(),
    )
    .unwrap_or_else(|diags| panic!("{label}: expected admitted epoch, got {diags:?}"));
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::FlatEpochBoundV1,
        "{label}: expected FlatEpochBoundV1 profile"
    );
    assert!(
        module.c_source.is_none() && module.reference_observation.is_none(),
        "{label}: flat-epoch route is check-only"
    );
    module
        .checked
        .as_checked_epoch_bound()
        .unwrap_or_else(|| panic!("{label}: missing CheckedEpochBound artifact"))
        .certificate
        .clone()
}

/// CT35 proof leg: binds `fixtures/ct/CT35/case.qr`'s published certificate
/// figures and four `FlatEpochBoundV1` premises wholesale to
/// `QCore.CtEpochProofLegs.ct35_cert_digest`, `ct35_shared_cell_counted_once`,
/// and `ct35_residency_bounded`.
#[test]
fn ct35_artifact_is_the_lean_proved_shared_union_epoch_shape() {
    let cert = compile_epoch_cert("CT35", CT35_SOURCE);
    let figures = cert_figures(&cert);
    assert_eq!(
        mix_nats(&figures),
        CT35_LEAN_CERT_DIGEST,
        "CT35 published certificate figures and premises must match the Lean-proved digest"
    );
    assert_eq!(axis_amount(&cert.shared_entry_union, "memory"), 4096);
    assert_eq!(axis_amount(&cert.epoch_peak, "memory"), 6912);

    // Control 1 (two_cells.qr): two distinct cells yield 8192 and a different digest.
    let two_cells = compile_epoch_cert("CT35::two_cells", CT35_TWO_CELLS_CONTROL);
    assert_eq!(axis_amount(&two_cells.shared_entry_union, "memory"), 8192);
    assert_eq!(axis_amount(&two_cells.epoch_peak, "memory"), 11008);
    assert_ne!(mix_nats(&cert_figures(&two_cells)), CT35_LEAN_CERT_DIGEST);

    // Control 2 (repeated_entry.qr): duplicate cell in one task refuses at Q630.
    let err = compile_files(
        &[SourceFile::new(
            "repeated_entry.qr",
            CT35_REPEATED_ENTRY_CONTROL,
        )],
        &CompileOptions::default(),
    )
    .expect_err("CT35::repeated_entry must be refused");
    assert_eq!(
        err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q630"]
    );
}

/// CT36 proof leg: binds `fixtures/ct/CT36/case.qr`'s published certificate
/// figures and four `FlatEpochBoundV1` premises wholesale to
/// `QCore.CtEpochProofLegs.ct36_cert_digest`, `ct36_peaks_summed_not_maximized`,
/// and `ct36_residency_bounded`.
#[test]
fn ct36_artifact_is_the_lean_proved_summed_peaks_epoch_shape() {
    let cert = compile_epoch_cert("CT36", CT36_SOURCE);
    let figures = cert_figures(&cert);
    assert_eq!(
        mix_nats(&figures),
        CT36_LEAN_CERT_DIGEST,
        "CT36 published certificate figures and premises must match the Lean-proved digest"
    );
    assert_eq!(axis_amount(&cert.concurrent_private_peak, "memory"), 8192);
    assert_eq!(axis_amount(&cert.epoch_peak, "memory"), 8960);

    // Control 1 (summed_allocation.qr): allocation == 8192 with 0 overhead admits.
    let summed = compile_epoch_cert("CT36::summed_allocation", CT36_SUMMED_CONTROL);
    assert_eq!(axis_amount(&summed.epoch_peak, "memory"), 8192);
    assert_ne!(mix_nats(&cert_figures(&summed)), CT36_LEAN_CERT_DIGEST);

    // Control 2 (maximized_allocation.qr): allocation 8191 < 8192 refuses at [Q637, Q638].
    let err = compile_files(
        &[SourceFile::new(
            "maximized_allocation.qr",
            CT36_MAXIMIZED_CONTROL,
        )],
        &CompileOptions::default(),
    )
    .expect_err("CT36::maximized_allocation must be refused");
    assert_eq!(
        err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q637", "Q638"]
    );
}

/// CT38 proof leg (Reject): binds `fixtures/ct/CT38/case.qr`'s lowered epoch
/// and `Q637` (`CreditsExceedAllocation`) refusal to
/// `QCore.CtEpochProofLegs.ct38_credits_exceed_allocation` and
/// `ct38_refusal_digest`.
#[test]
fn ct38_artifact_is_the_lean_proved_credits_exceed_allocation_refusal() {
    let err = compile_files(
        &[SourceFile::new("case.qr", CT38_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT38 must be refused at Q637");
    assert_eq!(
        err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q637"]
    );

    // Lower the case's own bytes to derive the exact granted/allocation figures.
    let parsed = parse_source_program(CT38_SOURCE).expect("CT38 parses");
    let typed = elaborate_source(&parsed).expect("CT38 elaborates");
    let lowered = lower_source_epoch(&parsed, &typed, "main").expect("CT38 lowers");
    let core_err =
        check_flat_epoch(&lowered.program).expect_err("CT38 core epoch check must refuse");
    assert!(
        matches!(
            core_err.as_slice(),
            [EpochDiagnostic::CreditsExceedAllocation {
                axis,
                granted: 12288,
                allocation: 8192,
            }] if axis == "memory"
        ),
        "CT38 core diagnostic must be CreditsExceedAllocation(memory, 12288, 8192), got {core_err:?}"
    );

    let granted_mem: u64 = lowered
        .program
        .tasks
        .iter()
        .map(|t| axis_amount(&t.credit, "memory"))
        .sum();
    let granted_eff: u64 = lowered
        .program
        .tasks
        .iter()
        .map(|t| axis_amount(&t.credit, "effort"))
        .sum();
    let refusal_figures = vec![
        lowered.program.declared_task_count,
        granted_mem,
        granted_eff,
        axis_amount(&lowered.program.allocation, "memory"),
        axis_amount(&lowered.program.allocation, "effort"),
        637,
    ];
    assert_eq!(
        mix_nats(&refusal_figures),
        CT38_LEAN_REFUSAL_DIGEST,
        "CT38 refusal figures must match the Lean-proved digest"
    );

    // Control (split_within_total.qr): 4096 + 4096 == 8192 is admitted.
    let control = compile_epoch_cert("CT38::split_within_total", CT38_CONTROL);
    assert_eq!(axis_amount(&control.granted_credits, "memory"), 8192);
    assert_eq!(axis_amount(&control.allocation, "memory"), 8192);
}

/// CT39 proof leg (Reject): binds `fixtures/ct/CT39/case.qr`'s well-accounted
/// epoch and `Q639` (`WallClockUnavailable`) refusal to
/// `QCore.CtEpochProofLegs.ct39_no_wall_clock_bound_from_work` and
/// `ct39_refusal_digest`.
#[test]
fn ct39_artifact_is_the_lean_proved_wall_clock_unavailable_refusal() {
    let err = compile_files(
        &[SourceFile::new("case.qr", CT39_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT39 must be refused at Q639");
    assert_eq!(
        err.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["Q639"]
    );

    // Lower CT39's own bytes: the epoch itself checks cleanly, and only
    // `epoch_wall_clock_bound` refuses with WallClockUnavailable.
    let parsed = parse_source_program(CT39_SOURCE).expect("CT39 parses");
    let typed = elaborate_source(&parsed).expect("CT39 elaborates");
    let lowered = lower_source_epoch(&parsed, &typed, "main").expect("CT39 lowers");
    assert!(
        lowered.latency_claim.is_some(),
        "CT39 carries an explicit wall-clock latency claim"
    );
    let cert = check_flat_epoch(&lowered.program)
        .expect("CT39's underlying epoch is well-accounted before the latency claim");
    assert_eq!(
        epoch_wall_clock_bound(&cert),
        Err(EpochDiagnostic::WallClockUnavailable)
    );

    let mut refusal_figures = cert_figures(&cert);
    refusal_figures.push(639);
    assert_eq!(
        mix_nats(&refusal_figures),
        CT39_LEAN_REFUSAL_DIGEST,
        "CT39 certificate + Q639 refusal must match the Lean-proved digest"
    );

    // Control (work_bound_only.qr): removing the latency claim admits the same
    // certificate with NoScheduleModel and work_total.effort == 800.
    let control = compile_epoch_cert("CT39::work_bound_only", CT39_CONTROL);
    assert_eq!(cert_figures(&control), cert_figures(&cert));
    assert_eq!(axis_amount(&control.work_total, "effort"), 800);
}
