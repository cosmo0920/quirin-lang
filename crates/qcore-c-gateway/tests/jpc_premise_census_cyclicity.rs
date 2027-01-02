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

//! Card `JPC-PREMISE-CENSUS-BLIND-TO-CYCLICITY`:
//! exercises acyclic vs cyclic joined-provenance derivation and downstream
//! `release_site` consumption (matching `QCore.JpcPremiseCensusCyclicity`,
//! `legacy_joined_provenance::classify_reachability`, and
//! `release_premise_census::PremiseVisit.cyclic`).
//!
//! - Positive controls:
//!   1. Acyclic CFG with conditional acquisition and guarded release certifies
//!      `Safe` with certificate recheck (acyclic arm -> `release_site` consumer).
//!   2. Cyclic CFG with off-cycle acquisition before a loop and guarded release
//!      certifies `Safe` with certificate recheck (cyclic arm -> `release_site`
//!      consumer).
//!   3. Cyclic CFG with off-cycle acquisition after a loop and guarded release
//!      certifies `Safe` with certificate recheck (cyclic arm -> `release_site`
//!      consumer).
//! - Negative fail-closed controls:
//!   4. Cyclic CFG with on-cycle acquisition inside a loop stays non-`Safe`
//!   (on-cycle site derives no binding, so `release_site` fails closed).
//!   5. Acyclic CFG with conditional acquisition and missing release stays
//!   non-`Safe` (acyclic arm does not suppress a real leak).
//!   6. Cyclic CFG with off-cycle acquisition and missing release stays
//!   non-`Safe` (cyclic arm does not suppress a real leak).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no system `#include`, `.qv` contract source
//! extension). Contracts are synthetic trusted test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "synthetic/jpc_premise_census_cyclicity.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JPC-PREMISE-CENSUS-BLIND-TO-CYCLICITY contracts must load cleanly")
}

fn analyze(name: &str, body: &str) -> (UnrestrictedLegacyResult, LegacyFunctionSummary) {
    let contracts = load_contracts();
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result =
        verdict_lock::analyze_recorded_c11(&unit, name, &contracts, &format!("entry: {name}"))
            .expect("C11 translation unit should parse and analyze");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for `{name}`")
        }
    };
    let summary = program
        .functions
        .get(name)
        .cloned()
        .unwrap_or_else(|| panic!("missing function summary for `{name}`"));
    (result, summary)
}

#[test]
fn acyclic_cfg_conditional_alloc_and_release_certifies_safe() {
    let (result, summary) = analyze(
        "acyclic_conditional_release",
        r#"
void acyclic_conditional_release(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "acyclic conditional alloc+release must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("acyclic conditional release certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe acyclic conditional release should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn cyclic_cfg_off_cycle_alloc_before_loop_certifies_safe() {
    let (result, summary) = analyze(
        "cyclic_off_cycle_before_loop",
        r#"
void cyclic_off_cycle_before_loop(int c, int n) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    while (n > 0) {
        n = n - 1;
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "cyclic CFG with off-cycle alloc before loop must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("cyclic off-cycle before loop certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe cyclic off-cycle before loop should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn cyclic_cfg_off_cycle_alloc_after_loop_certifies_safe() {
    let (result, summary) = analyze(
        "cyclic_off_cycle_after_loop",
        r#"
void cyclic_off_cycle_after_loop(int c, int n) {
    while (n > 0) {
        n = n - 1;
    }
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "cyclic CFG with off-cycle alloc after loop must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("cyclic off-cycle after loop certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe cyclic off-cycle after loop should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn cyclic_cfg_on_cycle_alloc_inside_loop_stays_non_safe() {
    let (result, summary) = analyze(
        "cyclic_on_cycle_alloc",
        r#"
void cyclic_on_cycle_alloc(int n, int c) {
    void *p = 0;
    while (n > 0) {
        if (c) {
            p = q_alloc();
        }
        n = n - 1;
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "cyclic CFG with on-cycle alloc must stay non-Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe for on-cycle alloc: {:?}",
        summary.diagnostics
    );
}

#[test]
fn acyclic_cfg_missing_release_stays_non_safe() {
    let (result, summary) = analyze(
        "acyclic_missing_release",
        r#"
void acyclic_missing_release(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "acyclic CFG with missing release must stay non-Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe for acyclic missing release: {:?}",
        summary.diagnostics
    );
}

#[test]
fn cyclic_cfg_off_cycle_alloc_missing_release_stays_non_safe() {
    let (result, summary) = analyze(
        "cyclic_off_cycle_missing_release",
        r#"
void cyclic_off_cycle_missing_release(int c, int n) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    while (n > 0) {
        n = n - 1;
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "cyclic CFG with off-cycle alloc and missing release must stay non-Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe for cyclic missing release: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/jpc_premise_census_cyclicity.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "jpc_premise_census_cyclicity",
        "per-case",
        "jpc_premise_census_cyclicity",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/jpc_premise_census_cyclicity.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "acyclic_cfg_conditional_alloc_and_release_certifies_safe",
                acyclic_cfg_conditional_alloc_and_release_certifies_safe as fn(),
            ),
            (
                "cyclic_cfg_off_cycle_alloc_before_loop_certifies_safe",
                cyclic_cfg_off_cycle_alloc_before_loop_certifies_safe as fn(),
            ),
            (
                "cyclic_cfg_off_cycle_alloc_after_loop_certifies_safe",
                cyclic_cfg_off_cycle_alloc_after_loop_certifies_safe as fn(),
            ),
            (
                "cyclic_cfg_on_cycle_alloc_inside_loop_stays_non_safe",
                cyclic_cfg_on_cycle_alloc_inside_loop_stays_non_safe as fn(),
            ),
            (
                "acyclic_cfg_missing_release_stays_non_safe",
                acyclic_cfg_missing_release_stays_non_safe as fn(),
            ),
            (
                "cyclic_cfg_off_cycle_alloc_missing_release_stays_non_safe",
                cyclic_cfg_off_cycle_alloc_missing_release_stays_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/jpc_premise_census_cyclicity.verdicts.lock"
    ));
}
