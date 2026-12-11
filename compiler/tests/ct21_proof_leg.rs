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

//! Card `CTP-4` — CT21 case-bound proof leg (route (b): sequential error-region
//! cleanup-pack linearity binding).
//!
//! Lean side: `proof/QCore/Ct21UndischargedPack.lean` (over `QCore.ErrorRegion`),
//! audited by `proof/AuditCt21UndischargedPack.lean`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::error_region::{QuantOpen, RegionCatchClause, RegionOp, analyze_error_regions};
use qcore_core::typed_errors::{Effect, EffectRow, ErrorDeclarations, ErrorLedger};
use qcore_frontend::frontend::{DeclarationKind, StatementKind, parse_source_program};
use qcore_frontend::source_region::{error_region_code, read_catch_headers};

const CT21_SOURCE: &str = include_str!("fixtures/ct/CT21/case.qr");
const CT21_DISCHARGED: &str = include_str!("fixtures/ct/CT21/discharged.qr");
const CT21_UNOPENED: &str = include_str!("fixtures/ct/CT21/unopened.qr");

/// `QCore.Ct21UndischargedPack.ct21_pack_digest`, cross-checked against Lean by
/// `compiler/tests/proof_leg_digests.rs`.
const CT21_LEAN_PACK_DIGEST: u64 = 12403944666365507155;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Debug, PartialEq, Eq)]
struct RegionModel {
    region_id: u64,
    baseline: Vec<u64>,
    acquisition_log: Vec<u64>,
    credit_remainder: u64,
    error_id: u64,
    quant_opened: bool,
    discharges: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CleanupCapability {
    Opened,
    Consumed,
}

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn mix_ct21(model: &RegionModel) -> u64 {
    mix_nats(&[
        model.region_id,
        mix_nats(&model.baseline),
        mix_nats(&model.acquisition_log),
        model.credit_remainder,
        model.error_id,
        model.discharges,
    ])
}

/// Transcribes `QCore.Ct21UndischargedPack.evalCatchHandler`.
fn eval_catch_handler(quant_opened: bool, discharges: u64) -> Option<CleanupCapability> {
    if !quant_opened {
        return None;
    }
    let mut cap = CleanupCapability::Opened;
    for _ in 0..discharges {
        match cap {
            CleanupCapability::Opened => cap = CleanupCapability::Consumed,
            CleanupCapability::Consumed => return None,
        }
    }
    Some(cap)
}

/// Transcribes `QCore.Ct21UndischargedPack.handlerAdmitted`.
fn handler_admitted(cap: Option<CleanupCapability>) -> bool {
    matches!(cap, Some(CleanupCapability::Consumed))
}

/// Transcribes `QCore.ErrorRegion.CatchWithoutOpen`.
fn catch_without_open(model: &RegionModel) -> bool {
    model.acquisition_log.is_empty() && model.credit_remainder == 0
}

/// Derive the error-region model and `RegionOp` IR directly from `parse_source_program`
/// and `read_catch_headers` on a fixture.
fn derive_region_model(source: &str) -> (RegionModel, Vec<RegionOp>, Vec<String>) {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let error_names: Vec<String> = parsed
        .declarations
        .iter()
        .filter(|d| d.value.kind == DeclarationKind::ErrorType)
        .map(|d| d.value.name.clone())
        .collect();
    let main = parsed
        .declarations
        .iter()
        .find(|d| d.value.kind == DeclarationKind::Function && d.value.name == "main")
        .expect("fixture must define main");
    let body = main.value.body.as_ref().expect("main must have a body");

    let region_stmt = body
        .statements
        .iter()
        .find(|stmt| matches!(stmt.value, StatementKind::ErrorRegion { .. }))
        .expect("main must contain an error region");
    let StatementKind::ErrorRegion {
        name,
        blocks,
        catch_bindings,
    } = &region_stmt.value
    else {
        unreachable!()
    };

    let headers = read_catch_headers(&parsed, blocks, catch_bindings, region_stmt.span)
        .expect("catch headers must parse");
    assert_eq!(headers.len(), 1, "expected one catch clause");
    let header = &headers[0];
    let region_body = &blocks[0];
    let handler_block = &blocks[1];

    // Read body statements from the parsed region block.
    let mut acquisition_log = Vec::new();
    let mut body_ops = Vec::new();
    for stmt in &region_body.statements {
        let text = &source[stmt.span.start..stmt.span.end];
        if text.contains("qcore_acquire(1, true, Failure)") {
            acquisition_log.push(1);
            body_ops.push(RegionOp::Acquire {
                resource: 1,
                destructor_noexcept: true,
            });
        } else if text.contains("qcore_check(false, Failure)") {
            body_ops.push(RegionOp::Raise("Failure".to_owned()));
        }
    }

    // Count `discharge` statements in the catch handler block.
    let mut handler_ops = Vec::new();
    for stmt in &handler_block.statements {
        let text = &source[stmt.span.start..stmt.span.end];
        if text.trim().starts_with("discharge ") {
            let binding = header
                .binding
                .clone()
                .expect("discharge requires an opened pack binding");
            handler_ops.push(RegionOp::Discharge(binding));
        }
    }
    let discharges = handler_ops.len() as u64;

    let quant_open = match (&header.opened_region, &header.binding) {
        (Some(opened), Some(binding)) => Some(QuantOpen {
            region: opened.clone(),
            binding: binding.clone(),
        }),
        _ => None,
    };
    let quant_opened = quant_open.is_some();

    let ops = vec![RegionOp::ErrorRegion {
        region: name.clone(),
        body: body_ops,
        catches: vec![RegionCatchClause {
            error: header.error.clone(),
            quant_open,
            handler: handler_ops,
        }],
    }];

    let region_id = if name == "R" { 0 } else { 1 };
    let error_id = if header.error == "Failure" { 0 } else { 1 };

    let model = RegionModel {
        region_id,
        baseline: Vec::new(),
        acquisition_log,
        credit_remainder: 0,
        error_id,
        quant_opened,
        discharges,
    };
    (model, ops, error_names)
}

#[test]
fn ct21_artifact_is_the_lean_proved_undischarged_pack_shape() {
    // 1. Derive the error-region model directly from CT21's own fixture.
    let (model, ops, error_names) = derive_region_model(CT21_SOURCE);
    assert_eq!(model.acquisition_log, [1]);
    assert!(model.quant_opened);
    assert_eq!(model.discharges, 0);

    // 2. Pin against the Lean-decided digest.
    let digest = mix_ct21(&model);
    assert_eq!(
        digest, CT21_LEAN_PACK_DIGEST,
        "CT21 derived region model must match QCore.Ct21UndischargedPack.ct21_pack_digest"
    );

    // 3. Transcribed Lean decisions: undischarged opening is refused; cannot catch unopened.
    assert!(!catch_without_open(&model));
    assert!(!handler_admitted(eval_catch_handler(
        model.quant_opened,
        model.discharges
    )));
    assert_eq!(
        eval_catch_handler(model.quant_opened, 2),
        None,
        "double discharge must refuse"
    );

    // 4. Real pipeline agreement (`analyze_error_regions` and `compile_files`).
    let declarations = ErrorDeclarations::new(error_names);
    let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("Failure".to_owned())]);
    let core_err = analyze_error_regions(&declarations, &allowed, ErrorLedger::default(), &ops)
        .expect_err("CT21 must be refused by analyze_error_regions");
    assert_eq!(error_region_code(&core_err), "Q305");

    let diagnostics = compile_files(
        &[SourceFile::new("CT21/case.qr", CT21_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT21 must be refused by compile_files");
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        ["Q305"]
    );
    assert!(
        diagnostics[0]
            .message
            .contains("cleanup pack is not discharged"),
        "unexpected diagnostic: {}",
        diagnostics[0].message
    );

    // 5. Attribution control (`discharged.qr`): 1 discharge -> admitted in Lean and Rust.
    let (discharged_model, discharged_ops, discharged_errors) =
        derive_region_model(CT21_DISCHARGED);
    assert!(discharged_model.quant_opened);
    assert_eq!(discharged_model.discharges, 1);
    assert!(handler_admitted(eval_catch_handler(
        discharged_model.quant_opened,
        discharged_model.discharges
    )));
    analyze_error_regions(
        &ErrorDeclarations::new(discharged_errors),
        &allowed,
        ErrorLedger::default(),
        &discharged_ops,
    )
    .expect("discharged.qr must be admitted by analyze_error_regions");
    let compiled_ctrl = compile_files(
        &[SourceFile::new("CT21/discharged.qr", CT21_DISCHARGED)],
        &CompileOptions::default(),
    )
    .expect("CT21 discharged.qr control must compile");
    let checked_seq = compiled_ctrl
        .checked
        .as_sequential()
        .expect("discharged.qr must check on sequential route");
    let ctrl_fn = checked_seq.functions.values().next().unwrap();
    assert_eq!(
        ctrl_fn.region_operations, discharged_ops,
        "derived RegionOp IR must match the compiler's own checked region_operations"
    );

    // 6. Boundary control (`unopened.qr`): not opened with live resource -> refused at Q306.
    let (unopened_model, unopened_ops, unopened_errors) = derive_region_model(CT21_UNOPENED);
    assert!(!unopened_model.quant_opened);
    assert!(!catch_without_open(&unopened_model));
    let unopened_core_err = analyze_error_regions(
        &ErrorDeclarations::new(unopened_errors),
        &allowed,
        ErrorLedger::default(),
        &unopened_ops,
    )
    .expect_err("unopened.qr must be refused by analyze_error_regions");
    assert_eq!(error_region_code(&unopened_core_err), "Q306");
    let unopened_diags = compile_files(
        &[SourceFile::new("CT21/unopened.qr", CT21_UNOPENED)],
        &CompileOptions::default(),
    )
    .expect_err("CT21 unopened.qr control must be refused");
    assert_eq!(
        unopened_diags
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        ["Q306"]
    );
}
