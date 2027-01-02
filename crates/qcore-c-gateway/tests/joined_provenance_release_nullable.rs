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

//! Card JOINED-PROVENANCE-RELEASE-NULLABLE:
//! `legacy_joined_provenance::release_site` refuses to settle a conditional
//! shallow release whenever the target site is in `state.nullable_sites`
//! (`SitePremise::NullableSite`) or the released pointer binding may still be
//! null (`pointer.may_be_null`), even when the release contract itself allows
//! null (`ResourceParameterMode::Released { nullable: true }`).
//!
//! - Negative fail-closed controls:
//!   1. Nullable allocation joined with an external/borrowed pointer and
//!      passed to a non-nullable release (`if (p) q_free_nonnull(p)`) stays
//!      non-`Safe` and never settles the nullable site to `Released`.
//!   2. Nullable allocation joined with an external/borrowed pointer and
//!      passed to a nullable release (`if (p) q_free_nullable(p)`) still stays
//!      fail-closed (non-`Safe`, never settles `SitePremise::NullableSite`).
//!   3. Nullable allocation joined with `NULL` and passed to a non-nullable
//!      release without a null guard stays non-`Safe`.
//!   4. Missing null check before a non-nullable release of a nullable
//!      allocation fails closed (non-`Safe`).
//!   5. Unguarded conditional release of a non-null allocation joined with
//!      `NULL` fails closed (non-`Safe`).
//! - Positive controls:
//!   6. Guarded conditional release of a non-null allocation with a proper
//!   null check (`if (p) q_free_nonnull(p)`) certifies `Safe` with
//!   certificate recheck.
//!   7. Guarded release of a nullable allocation with a proper null check
//!   certifies `Safe` with certificate recheck.
//!   8. Guarded conditional release of a nullable allocation joined with
//!   `NULL` and guarded by `if (p)` certifies `Safe` with certificate
//!   recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no system `#include`, no pinned line
//! numbers). Contracts are synthetic trusted test assumptions, not library
//! facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts, SiteDisposition,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc_nonnull(void);
void *q_alloc_nullable(void);
void q_free_nonnull(void *p);
void q_free_nullable(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc_nonnull() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_alloc_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_free_nullable(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "synthetic/joined_provenance_release_nullable.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JOINED-PROVENANCE-RELEASE-NULLABLE contracts must load cleanly")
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
fn nullable_alloc_joined_with_external_passed_to_nonnull_release_stays_non_safe() {
    let (result, summary) = analyze(
        "joined_external_nullable_nonnull_free",
        r#"
extern void *external;
void joined_external_nullable_nonnull_free(int c) {
    void *p = external;
    if (c) {
        p = q_alloc_nullable();
    }
    if (p) {
        q_free_nonnull(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "nullable allocation joined with external pointer must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "nullable site reaching release_site must not settle as Released: {:?}",
        summary.exits
    );
}

#[test]
fn nullable_alloc_joined_with_external_passed_to_nullable_release_stays_non_safe() {
    let (result, summary) = analyze(
        "joined_external_nullable_nullable_free",
        r#"
extern void *external;
void joined_external_nullable_nullable_free(int c) {
    void *p = external;
    if (c) {
        p = q_alloc_nullable();
    }
    if (p) {
        q_free_nullable(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "nullable allocation joined with external pointer must stay non-Safe even under a nullable release contract: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "nullable site reaching release_site must remain fail-closed even for nullable release contracts: {:?}",
        summary.exits
    );
}

#[test]
fn nullable_alloc_joined_with_null_unguarded_nonnull_release_stays_non_safe() {
    let (result, summary) = analyze(
        "joined_null_unguarded_nonnull_free",
        r#"
void joined_null_unguarded_nonnull_free(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc_nullable();
    }
    q_free_nonnull(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "unguarded conditional release of nullable allocation joined with NULL must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn missing_null_check_before_nonnull_release_of_nullable_alloc_fails_closed() {
    let (result, summary) = analyze(
        "missing_null_check_nonnull_free",
        r#"
void missing_null_check_nonnull_free(void) {
    void *p = q_alloc_nullable();
    q_free_nonnull(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "missing null check before non-nullable release must fail closed: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unguarded_conditional_nonnull_alloc_joined_with_null_fails_closed() {
    let (result, summary) = analyze(
        "unguarded_conditional_nonnull_alloc",
        r#"
void unguarded_conditional_nonnull_alloc(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc_nonnull();
    }
    q_free_nonnull(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "unguarded conditional release of non-null allocation joined with NULL must fail closed: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn guarded_conditional_nonnull_alloc_with_null_check_certifies_safe() {
    let (result, summary) = analyze(
        "guarded_conditional_nonnull_alloc",
        r#"
void guarded_conditional_nonnull_alloc(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc_nonnull();
    }
    if (p) {
        q_free_nonnull(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "guarded conditional non-null alloc/free must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("guarded conditional non-null alloc/free certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe guarded conditional non-null alloc/free should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn guarded_nullable_alloc_with_null_check_certifies_safe() {
    let (result, summary) = analyze(
        "guarded_nullable_alloc",
        r#"
void guarded_nullable_alloc(void) {
    void *p = q_alloc_nullable();
    if (p) {
        q_free_nonnull(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "guarded nullable alloc/free must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("guarded nullable alloc/free certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe guarded nullable alloc/free should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn guarded_conditional_nullable_alloc_with_null_check_certifies_safe() {
    let (result, summary) = analyze(
        "guarded_conditional_nullable_alloc",
        r#"
void guarded_conditional_nullable_alloc(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc_nullable();
    }
    if (p) {
        q_free_nonnull(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "guarded conditional nullable alloc/free must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("guarded conditional nullable alloc/free certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe guarded conditional nullable alloc/free should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/joined_provenance_release_nullable.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "joined_provenance_release_nullable",
        "per-case",
        "joined_provenance_release_nullable",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/joined_provenance_release_nullable.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "nullable_alloc_joined_with_external_passed_to_nonnull_release_stays_non_safe",
                nullable_alloc_joined_with_external_passed_to_nonnull_release_stays_non_safe
                    as fn(),
            ),
            (
                "nullable_alloc_joined_with_external_passed_to_nullable_release_stays_non_safe",
                nullable_alloc_joined_with_external_passed_to_nullable_release_stays_non_safe
                    as fn(),
            ),
            (
                "nullable_alloc_joined_with_null_unguarded_nonnull_release_stays_non_safe",
                nullable_alloc_joined_with_null_unguarded_nonnull_release_stays_non_safe as fn(),
            ),
            (
                "missing_null_check_before_nonnull_release_of_nullable_alloc_fails_closed",
                missing_null_check_before_nonnull_release_of_nullable_alloc_fails_closed as fn(),
            ),
            (
                "unguarded_conditional_nonnull_alloc_joined_with_null_fails_closed",
                unguarded_conditional_nonnull_alloc_joined_with_null_fails_closed as fn(),
            ),
            (
                "guarded_conditional_nonnull_alloc_with_null_check_certifies_safe",
                guarded_conditional_nonnull_alloc_with_null_check_certifies_safe as fn(),
            ),
            (
                "guarded_nullable_alloc_with_null_check_certifies_safe",
                guarded_nullable_alloc_with_null_check_certifies_safe as fn(),
            ),
            (
                "guarded_conditional_nullable_alloc_with_null_check_certifies_safe",
                guarded_conditional_nullable_alloc_with_null_check_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/joined_provenance_release_nullable.verdicts.lock"
    ));
}
