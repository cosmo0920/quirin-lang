// SPDX-License-Identifier: Apache-2.0
//
// End-to-end integration tests for inline `quant variant { ... };` contracts
// (§C04.13.2a) loaded through `qcore-contract` and analyzed through
// `qcore-c-gateway` on the C fixtures in `tests/fixtures/quant_variant_delayed/`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = include_str!("fixtures/quant_variant_delayed/contracts.qv");

fn load_contracts() -> ResourceContracts {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "quant_variant_delayed/contracts.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("inline quant variant fixture contracts load");
    // §C04.13.2a item 6: quant variant declarations live in their own table,
    // never in the plain `functions` map.
    assert!(contracts.quant_variant_contract("qv_take").is_some());
    assert!(contracts.quant_variant_contract("qv_alloc_out").is_some());
    assert!(contracts.quant_variant_contract("qv_read_val").is_some());
    assert!(contracts.contract("qv_take").is_none());
    assert!(contracts.contract("qv_alloc_out").is_none());
    assert!(contracts.contract("qv_read_val").is_none());
    contracts
}

fn analyze_fixture(c_source: &str, fn_name: &str) -> LegacyFunctionSummary {
    let contracts = load_contracts();
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: c_source,
            ..Default::default()
        },
        fn_name,
        &contracts,
    )
    .expect("fixture compiles");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("unexpected Unknown without partial summary for `{fn_name}`")
        }
    };
    let summary = program
        .functions
        .get(fn_name)
        .cloned()
        .unwrap_or_else(|| panic!("function `{fn_name}` not found in analysis result"));
    verdict_lock::record_running_case(
        c_source,
        &format!("{:?}", summary.status),
        summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    summary
}

#[test]
fn positive_delayed_logging_is_safe() {
    let src = include_str!("fixtures/quant_variant_delayed/positive_delayed_logging.c");
    let s = analyze_fixture(src, "subject_delayed_logging");
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn positive_delayed_disjoint_cleanup_is_safe() {
    let src = include_str!("fixtures/quant_variant_delayed/positive_delayed_disjoint_cleanup.c");
    let s = analyze_fixture(src, "subject_delayed_disjoint_cleanup");
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn positive_delayed_out_slot_is_safe() {
    let src = include_str!("fixtures/quant_variant_delayed/positive_delayed_out_slot.c");
    let s = analyze_fixture(src, "subject_delayed_out_slot");
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn negative_alias_touch_while_sealed_is_refused() {
    let src = include_str!("fixtures/quant_variant_delayed/negative_alias_touch_while_sealed.c");
    let s = analyze_fixture(src, "subject_alias_touch_while_sealed");
    assert_ne!(
        s.status,
        AnalysisStatus::Safe,
        "must fail closed on alias touch while sealed: {:?}",
        s.diagnostics
    );
}

#[test]
fn negative_rc_overwrite_while_sealed_is_refused() {
    let src = include_str!("fixtures/quant_variant_delayed/negative_rc_overwrite_while_sealed.c");
    let s = analyze_fixture(src, "subject_rc_overwrite_while_sealed");
    assert_ne!(
        s.status,
        AnalysisStatus::Safe,
        "must fail closed on rc overwrite while sealed: {:?}",
        s.diagnostics
    );
}

#[test]
fn negative_early_return_while_sealed_is_refused() {
    let src = include_str!("fixtures/quant_variant_delayed/negative_early_return_while_sealed.c");
    let s = analyze_fixture(src, "subject_early_return_while_sealed");
    assert_ne!(
        s.status,
        AnalysisStatus::Safe,
        "must fail closed on early return while sealed: {:?}",
        s.diagnostics
    );
}

#[test]
fn negative_opaque_call_while_sealed_is_refused() {
    let src = include_str!("fixtures/quant_variant_delayed/negative_opaque_call_while_sealed.c");
    let s = analyze_fixture(src, "subject_opaque_call_while_sealed");
    assert_ne!(
        s.status,
        AnalysisStatus::Safe,
        "must fail closed on opaque call while sealed: {:?}",
        s.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/quant_variant_delayed_e2e.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("quant_variant_delayed_e2e.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "quant_variant_delayed_e2e",
        "test",
        "quant_variant_delayed_e2e",
        &contracts_sha,
        &[
            (
                "positive_delayed_logging_is_safe",
                positive_delayed_logging_is_safe as fn(),
            ),
            (
                "positive_delayed_disjoint_cleanup_is_safe",
                positive_delayed_disjoint_cleanup_is_safe as fn(),
            ),
            (
                "positive_delayed_out_slot_is_safe",
                positive_delayed_out_slot_is_safe as fn(),
            ),
            (
                "negative_alias_touch_while_sealed_is_refused",
                negative_alias_touch_while_sealed_is_refused as fn(),
            ),
            (
                "negative_rc_overwrite_while_sealed_is_refused",
                negative_rc_overwrite_while_sealed_is_refused as fn(),
            ),
            (
                "negative_early_return_while_sealed_is_refused",
                negative_early_return_while_sealed_is_refused as fn(),
            ),
            (
                "negative_opaque_call_while_sealed_is_refused",
                negative_opaque_call_while_sealed_is_refused as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!(
        "locks/quant_variant_delayed_e2e.verdicts.lock"
    ));
}
