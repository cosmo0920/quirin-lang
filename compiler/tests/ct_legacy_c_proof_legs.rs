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

//! CTP-5 + PR-BOUNDARY — Legacy-C gateway proof legs (`CT40`, `CT43`, `CT45`).
//!
//! Route (b) binding: binds each legacy-C twin's published gateway verdict,
//! complete per-function status map (joined under §L21.2's four-value lattice
//! `Safe < Pending < Unknown < Unsafe`), and ordered diagnostic inventory from
//! `analyze_unrestricted_c11` to `proof/QCore/CtLegacyCProofLegs.lean`
//! (`proof/AuditCtLegacyCProofLegs.lean`) and
//! `proof/QCore/CtLegacyCRefusalCompleteness.lean`
//! (`proof/AuditCtLegacyCRefusalCompleteness.lean`).
//!
//! **Trust boundary (constraint 28):** faithful C token/type extraction,
//! Lean-model-to-Rust correspondence, and the fact that a supplied access
//! contract (`destructor_contract.qv`) is a declared premise remain standing
//! review premises. No whole-program C proof is claimed or required by these
//! cases' expected outcomes.

use std::collections::BTreeMap;

use qcore_c_gateway::clang_command;
use qcore_compiler::contract_loader::load_resource_contract_sources;
use qcore_compiler::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, validate_unrestricted_c11,
};

const CT40_SOURCE: &str = include_str!("fixtures/ct/CT40/case.c");
const CT40_CONTRACTS: &str = include_str!("fixtures/ct/CT40/contracts.qv");
const CT40_NO_PUBLICATION: &str = include_str!("fixtures/ct/CT40/no_publication.c");
const CT40_PLAIN_POINTER: &str = include_str!("fixtures/ct/CT40/plain_pointer.c");
const CT40_NO_RELEASE: &str = include_str!("fixtures/ct/CT40/no_release.c");

const CT43_SOURCE: &str = include_str!("fixtures/ct/CT43/case.c");
const CT43_CONTRACTS: &str = include_str!("fixtures/ct/CT43/contracts.qv");
const CT43_DIRECT_CALL: &str = include_str!("fixtures/ct/CT43/direct_call.c");
const CT43_OWNED_LOCAL: &str = include_str!("fixtures/ct/CT43/owned_local.c");

const CT45_SOURCE: &str = include_str!("fixtures/ct/CT45/case.c");
const CT45_CONTRACTS: &str = include_str!("fixtures/ct/CT45/contracts.qv");
const CT45_DESTRUCTOR_CONTRACT: &str = include_str!("fixtures/ct/CT45/destructor_contract.qv");
const CT45_KNOWN_DESTRUCTOR: &str = include_str!("fixtures/ct/CT45/known_destructor.c");

/// `QCore.CtLegacyCProofLegs.ct40_verdict_digest`.
const CT40_LEAN_VERDICT_DIGEST: u64 = 17638150617029616420;
/// `QCore.CtLegacyCProofLegs.ct43_verdict_digest`.
const CT43_LEAN_VERDICT_DIGEST: u64 = 9077267280136374620;
/// `QCore.CtLegacyCProofLegs.ct45_verdict_digest`.
const CT45_LEAN_VERDICT_DIGEST: u64 = 17638149617023616411;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn clang_available(case_id: &str) -> bool {
    match clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "{case_id}: explicit QCORE_CLANG is invalid: {reason}"
            );
            eprintln!("warning: {case_id}: skipped — no usable Clang: {reason}");
            false
        }
    }
}

fn load_contracts(entries: &[(&str, &str)]) -> ResourceContracts {
    let sources: BTreeMap<String, String> = entries
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    load_resource_contract_sources(&sources).expect("fixture contracts load")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum UnitVerdict {
    Safe,
    Pending,
    Unknown,
    Unsafe,
}

fn status_to_unit_verdict(status: &AnalysisStatus) -> UnitVerdict {
    match status {
        AnalysisStatus::Safe => UnitVerdict::Safe,
        AnalysisStatus::Pending => UnitVerdict::Pending,
        AnalysisStatus::Unknown => UnitVerdict::Unknown,
        AnalysisStatus::Unsafe => UnitVerdict::Unsafe,
    }
}

fn result_to_unit_verdict(result: &UnrestrictedLegacyResult) -> UnitVerdict {
    match result {
        UnrestrictedLegacyResult::Safe(_) => UnitVerdict::Safe,
        UnrestrictedLegacyResult::Unknown { .. } => UnitVerdict::Unknown,
        UnrestrictedLegacyResult::Unsafe(_) => UnitVerdict::Unsafe,
    }
}

/// Clause-for-clause transcription of `QCore.CtLegacyCRefusalCompleteness.joinAll`
/// over the §L21.2 lattice `Safe < Pending < Unknown < Unsafe`.
fn join_all(statuses: impl IntoIterator<Item = UnitVerdict>) -> UnitVerdict {
    statuses.into_iter().fold(UnitVerdict::Safe, std::cmp::max)
}

fn assert_unit_join_matches(result: &UnrestrictedLegacyResult, expected: UnitVerdict) {
    let summary = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary published")
        }
    };
    let joined = join_all(
        summary
            .functions
            .values()
            .map(|f| status_to_unit_verdict(&f.status)),
    );
    assert_eq!(result_to_unit_verdict(result), expected);
    assert_eq!(
        joined, expected,
        "unit verdict must equal the §L21.2 join over all per-function statuses"
    );
}

fn verdict_code(result: &UnrestrictedLegacyResult) -> u64 {
    match result {
        UnrestrictedLegacyResult::Safe(_) => 0,
        UnrestrictedLegacyResult::Unsafe(_) => 1,
        UnrestrictedLegacyResult::Unknown { .. } => 2,
    }
}

fn status_code(status: &AnalysisStatus) -> u64 {
    match status {
        AnalysisStatus::Safe => 0,
        AnalysisStatus::Unsafe => 1,
        AnalysisStatus::Unknown | AnalysisStatus::Pending => 2,
    }
}

fn count_diagnostic_classes(result: &UnrestrictedLegacyResult) -> (u64, u64, u64) {
    let summary = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary published")
        }
    };
    let mut unsupported = 0u64;
    let mut unknown_alias = 0u64;
    let mut safety_violations = 0u64;
    for func in summary.functions.values() {
        for diag in &func.diagnostics {
            match &diag.kind {
                LegacyDiagnosticKind::Unsupported { .. } => unsupported += 1,
                LegacyDiagnosticKind::UnknownAlias { .. } => unknown_alias += 1,
                LegacyDiagnosticKind::Leak { .. }
                | LegacyDiagnosticKind::DoubleRelease { .. }
                | LegacyDiagnosticKind::ReleaseAfterEscape { .. }
                | LegacyDiagnosticKind::CustodyConflict { .. }
                | LegacyDiagnosticKind::InvalidRelease { .. }
                | LegacyDiagnosticKind::UseAfterRelease { .. }
                | LegacyDiagnosticKind::KindMismatchedRelease { .. }
                | LegacyDiagnosticKind::UseAfterClose { .. } => safety_violations += 1,
                LegacyDiagnosticKind::CountedUser { .. }
                | LegacyDiagnosticKind::SummaryConflict { .. } => {}
            }
        }
    }
    (unsupported, unknown_alias, safety_violations)
}

/// CT40 proof leg (gateway refusal rule, never a whole-program proof): binds
/// `fixtures/ct/CT40/case.c`'s published gateway verdict and diagnostic
/// inventory to `QCore.CtLegacyCProofLegs.ct40_publication_is_refused` and
/// `ct40_verdict_digest`.
#[test]
fn ct40_artifact_is_the_lean_proved_publication_gateway_refusal() {
    if !clang_available("CT40") {
        return;
    }
    validate_unrestricted_c11(&C11TranslationUnit {
        source: CT40_SOURCE,
        ..Default::default()
    })
    .expect("CT40 case.c is valid C11");

    let contracts = load_contracts(&[("contracts.qv", CT40_CONTRACTS)]);
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT40_SOURCE,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT40 gateway analysis completes");

    let UnrestrictedLegacyResult::Unknown { partial, .. } = &result else {
        panic!("CT40 must be Unknown, got {result:?}");
    };
    let summary = partial.as_ref().expect("CT40 partial summary");
    let subject = summary.functions.get("subject").expect("subject function");
    let has_publication_diag = subject.diagnostics.iter().any(|d| {
        matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("publication of a tracked resource into the static-storage object `g_published`")
        )
    });
    assert!(has_publication_diag);

    let (unsupported, unknown_alias, safety_violations) = count_diagnostic_classes(&result);
    let model = vec![
        verdict_code(&result),
        status_code(&subject.status),
        unsupported,
        unknown_alias,
        safety_violations,
        u64::from(has_publication_diag),
    ];
    assert_eq!(
        mix_nats(&model),
        CT40_LEAN_VERDICT_DIGEST,
        "CT40 gateway verdict and diagnostic inventory must match the Lean-proved digest"
    );
    assert_eq!(summary.functions.len(), 1);
    assert_unit_join_matches(&result, UnitVerdict::Unknown);

    // Control 1 (no_publication.c): removing the publication checks Safe.
    let no_pub = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT40_NO_PUBLICATION,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT40::no_publication completes");
    assert_unit_join_matches(&no_pub, UnitVerdict::Safe);

    // Control 2 (plain_pointer.c): removing `_Atomic` changes nothing — binds
    // `QCore.CtLegacyCRefusalCompleteness.ct40_qualifier_invariance`.
    let plain_ptr = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT40_PLAIN_POINTER,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT40::plain_pointer completes");
    assert_unit_join_matches(&plain_ptr, UnitVerdict::Unknown);
    assert_eq!(
        count_diagnostic_classes(&plain_ptr),
        (unsupported, unknown_alias, safety_violations),
        "CT40::plain_pointer must have identical diagnostic classes to case.c"
    );

    // Control 3 (no_release.c): publishing without releasing is still Unknown (never Safe or Unsafe).
    let no_rel = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT40_NO_RELEASE,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT40::no_release completes");
    assert_unit_join_matches(&no_rel, UnitVerdict::Unknown);
}

/// CT43 proof leg (gateway refusal rule, never a whole-program proof): binds
/// `fixtures/ct/CT43/case.c`'s published gateway verdict and diagnostic
/// inventory to `QCore.CtLegacyCProofLegs.ct43_uncontracted_registration_is_indeterminate`
/// and `ct43_verdict_digest`.
#[test]
fn ct43_artifact_is_the_lean_proved_uncontracted_callback_gateway_refusal() {
    if !clang_available("CT43") {
        return;
    }
    validate_unrestricted_c11(&C11TranslationUnit {
        source: CT43_SOURCE,
        ..Default::default()
    })
    .expect("CT43 case.c is valid C11");

    let contracts = load_contracts(&[("contracts.qv", CT43_CONTRACTS)]);
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT43_SOURCE,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT43 gateway analysis completes");

    let UnrestrictedLegacyResult::Unknown { partial, .. } = &result else {
        panic!("CT43 must be Unknown, got {result:?}");
    };
    let summary = partial.as_ref().expect("CT43 partial summary");
    let on_complete = summary.functions.get("on_complete").expect("on_complete");
    let subject = summary.functions.get("subject").expect("subject");
    assert!(subject.diagnostics.iter().any(|d| {
        matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("call to uncontracted function `q_register`")
        )
    }));

    let (unsupported, unknown_alias, safety_violations) = count_diagnostic_classes(&result);
    let model = vec![
        verdict_code(&result),
        status_code(&on_complete.status),
        status_code(&subject.status),
        unsupported,
        unknown_alias,
        safety_violations,
    ];
    assert_eq!(
        mix_nats(&model),
        CT43_LEAN_VERDICT_DIGEST,
        "CT43 gateway verdict and diagnostic inventory must match the Lean-proved digest"
    );
    // Binds `QCore.CtLegacyCRefusalCompleteness.ct43_unit_joins_to_unknown` and
    // `ct43_safe_sibling_never_rescues_unit`: `on_complete` is Safe, `subject`
    // is Unknown, and the §L21.2 unit join is Unknown.
    assert_eq!(summary.functions.len(), 2);
    assert_eq!(
        status_to_unit_verdict(&on_complete.status),
        UnitVerdict::Safe
    );
    assert_eq!(
        status_to_unit_verdict(&subject.status),
        UnitVerdict::Unknown
    );
    assert_unit_join_matches(&result, UnitVerdict::Unknown);

    // Control 1 (direct_call.c): direct call instead of registration checks Safe.
    let direct = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT43_DIRECT_CALL,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT43::direct_call completes");
    assert_unit_join_matches(&direct, UnitVerdict::Safe);

    // Control 2 (owned_local.c): registering an owned local still joins to Unknown
    // (`ct43_owned_local_control_never_certifies`).
    let owned_local = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT43_OWNED_LOCAL,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT43::owned_local completes");
    assert_unit_join_matches(&owned_local, UnitVerdict::Unknown);
}

/// CT45 proof leg (gateway refusal rule, never a whole-program proof): binds
/// `fixtures/ct/CT45/case.c`'s published gateway verdict and diagnostic
/// inventory (and contract-varying control over the same bytes) to
/// `QCore.CtLegacyCProofLegs.ct45_uncontracted_destructor_is_indeterminate`
/// and `ct45_verdict_digest`.
#[test]
fn ct45_artifact_is_the_lean_proved_uncontracted_destructor_gateway_refusal() {
    if !clang_available("CT45") {
        return;
    }
    validate_unrestricted_c11(&C11TranslationUnit {
        source: CT45_SOURCE,
        ..Default::default()
    })
    .expect("CT45 case.c is valid C11");

    let contracts = load_contracts(&[("contracts.qv", CT45_CONTRACTS)]);
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT45_SOURCE,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT45 gateway analysis completes");

    let UnrestrictedLegacyResult::Unknown { partial, .. } = &result else {
        panic!("CT45 must be Unknown, got {result:?}");
    };
    let summary = partial.as_ref().expect("CT45 partial summary");
    let subject = summary.functions.get("subject").expect("subject");
    assert!(subject.diagnostics.iter().any(|d| {
        matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("call to uncontracted function `q_destroy`")
        )
    }));

    // Contract-varying control over the exact same case.c bytes: supplying a
    // declared access contract premise admits the unit as Safe.
    let with_destructor_contract = load_contracts(&[
        ("contracts.qv", CT45_CONTRACTS),
        ("destructor_contract.qv", CT45_DESTRUCTOR_CONTRACT),
    ]);
    let contracted = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT45_SOURCE,
            ..Default::default()
        },
        "subject",
        &with_destructor_contract,
    )
    .expect("CT45 contracted control completes");
    let contracted_safe = matches!(contracted, UnrestrictedLegacyResult::Safe(_));
    assert!(contracted_safe);

    let (unsupported, unknown_alias, safety_violations) = count_diagnostic_classes(&result);
    let model = vec![
        verdict_code(&result),
        status_code(&subject.status),
        unsupported,
        unknown_alias,
        safety_violations,
        u64::from(contracted_safe),
    ];
    assert_eq!(
        mix_nats(&model),
        CT45_LEAN_VERDICT_DIGEST,
        "CT45 gateway verdict and diagnostic inventory must match the Lean-proved digest"
    );
    // Binds `QCore.CtLegacyCRefusalCompleteness.ct45_contract_required_or_unknown`:
    // without `destructor_contract.qv` the unit joins to Unknown; with it over
    // the exact same `case.c` bytes the unit joins to Safe.
    assert_eq!(summary.functions.len(), 1);
    assert_unit_join_matches(&result, UnitVerdict::Unknown);
    assert_unit_join_matches(&contracted, UnitVerdict::Safe);

    // Control 2 (known_destructor.c): calling a contracted destructor with the
    // same file-scope registry and parameter checks Safe.
    let known = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: CT45_KNOWN_DESTRUCTOR,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .expect("CT45::known_destructor completes");
    assert_unit_join_matches(&known, UnitVerdict::Safe);
}
