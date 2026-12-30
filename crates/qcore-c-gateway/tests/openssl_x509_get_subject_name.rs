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

//! Card **OPENSSL-X509-GET-SUBJECT-NAME**: verifies the production OpenSSL
//! contract for `X509_get_subject_name` (`openssl/x509_store.qv`,
//! `resource_return_borrowed_from(a, nullable)`) composed with
//! `X509_NAME_oneline` (`openssl/x509.qv`, non-null `buf` arm).
//!
//! Mirrors librdkafka's `rd_kafka_transport_ssl_cert_verify_cb`
//! (`rdkafka_ssl.c:432`, `:434`) and exercises:
//! - Positive (custody + null): null-checked `X509_get_subject_name(cert)`
//!   passed to `X509_NAME_oneline` with a local array buffer, and direct
//!   subject+issuer lines -> `Safe`.
//! - Negative (custody): freeing the borrowed `X509_NAME *` -> `Unsafe`
//!   (`InvalidRelease`); releasing the parent `X509 *` before passing the
//!   borrowed `X509_NAME *` to `X509_NAME_oneline` -> `Unsafe`
//!   (`UseAfterRelease`); freeing `X509_NAME_oneline`'s aliased result or
//!   passing an unchecked nullable `char *` as `buf` -> not `Safe`.
//! - Negative (null dereference): dereferencing `X509_get_subject_name(cert)`
//!   without a null check -> not `Safe` under `analyze_null_c11`, whereas the
//!   null-checked dereference is `Safe`.
//!
//! All synthetic C declarations use only LLP64-invariant types (`int`, `char`,
//! plain struct pointers, `sizeof`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::null_deref::analyze_null_c11;
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_contract::contract_loader::load_resource_contract_sources;

/// The production module that declares `X509_NAME_oneline`.
const X509: &str =
    include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/x509.qv");

/// The production module that declares `X509_get_subject_name` and
/// `X509_get_issuer_name`.
const X509_STORE: &str =
    include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/x509_store.qv");

/// Synthetic allocator/release helpers (test assumptions, not library models).
const HELPERS: &str = "module contract;
extern fn m_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};
extern fn m_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// LLP64-safe prelude: no `long`/`unsigned long` or hosted headers at contract
// positions; `X509_NAME` carries an `int` field so null-dereference checks
// exercise a real member access.
const PRELUDE: &str = "\
struct X509_name_st { int tag; };
typedef struct X509_name_st X509_NAME;
typedef struct x509_st X509;
X509_NAME *X509_get_subject_name(const X509 *a);
X509_NAME *X509_get_issuer_name(const X509 *a);
char *X509_NAME_oneline(const X509_NAME *a, char *buf, int size);
X509 *m_alloc(void);
void m_free(void *p);
";

fn contracts(include_x509_store: bool) -> ResourceContracts {
    let mut sources = BTreeMap::from([
        ("helpers.qv".to_owned(), HELPERS.to_owned()),
        ("openssl/x509.qv".to_owned(), X509.to_owned()),
    ]);
    if include_x509_store {
        sources.insert("openssl/x509_store.qv".to_owned(), X509_STORE.to_owned());
    }
    load_resource_contract_sources(&sources).expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("these fixtures project partially")
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn analyze(body: &str, include_x509_store: bool) -> Run {
    let source = format!("{PRELUDE}int t(const X509 *cert, char *pointer) {{\n{body}\n}}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "t",
        &contracts(include_x509_store),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = &summary_of(&outcome).functions["t"];
    verdict_lock::record_running_case(
        &format!("// x509_store: {include_x509_store}\n{source}"),
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    Run {
        status: result.status,
        diagnostics: result.diagnostics.iter().map(|d| d.kind.clone()).collect(),
    }
}

/// Positive cases: `X509_get_subject_name(cert)` null-checked and passed to
/// `X509_NAME_oneline` with a local array buffer, and direct `rdkafka_ssl.c`
/// `:432` / `:434` forms are `Safe`. Without `x509_store.qv`, the same bodies
/// are not `Safe` and name `X509_get_subject_name` as uncontracted / unmodeled.
#[test]
fn subject_name_null_checked_and_oneline_is_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "X509_NAME *subj = X509_get_subject_name(cert);\nif (!subj) return 1;\nchar subject[128];\nchar *line = X509_NAME_oneline(subj, subject, sizeof(subject));\nif (!line) return 1;\nreturn 0;",
        "char subject[128];\nX509_NAME_oneline(X509_get_subject_name(cert), subject, sizeof(subject));\nreturn 0;",
        "char subject[128];\nchar issuer[128];\nX509_NAME_oneline(X509_get_subject_name(cert), subject, sizeof(subject));\nX509_NAME_oneline(X509_get_issuer_name(cert), issuer, sizeof(issuer));\nreturn 0;",
    ] {
        let run = analyze(body, true);
        assert_eq!(run.status, AnalysisStatus::Safe, "{body}: {run:?}");

        let undeclared = analyze(body, false);
        assert_ne!(undeclared.status, AnalysisStatus::Safe, "{body}");
        assert!(
            undeclared.diagnostics.iter().any(|d| matches!(
                d,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("X509_get_subject_name")
            )),
            "{body}: {undeclared:?}"
        );
    }
}

/// Negative cases (borrowed custody): `X509_get_subject_name` returns an
/// internal pointer borrowed from `cert` which MUST NOT be freed; releasing
/// it is `Unsafe` (`InvalidRelease`). Releasing the parent `cert` before
/// using the borrowed `X509_NAME *` is `Unsafe` (`UseAfterRelease`).
/// Releasing `X509_NAME_oneline`'s aliased result is also refused (not `Safe`).
#[test]
fn freeing_borrowed_subject_name_or_parent_before_use_is_not_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "X509_NAME *subj = X509_get_subject_name(cert);\nm_free(subj);\nreturn 0;",
        "X509_NAME *subj = X509_get_subject_name(cert);\nif (subj) {\n    m_free(subj);\n}\nreturn 0;",
    ] {
        let run = analyze(body, true);
        assert_ne!(run.status, AnalysisStatus::Safe, "{body}: {run:?}");
        assert!(
            run.diagnostics.iter().any(|d| matches!(
                d,
                LegacyDiagnosticKind::InvalidRelease { .. }
                    | LegacyDiagnosticKind::UnknownAlias { .. }
            )),
            "expected InvalidRelease or UnknownAlias for {body}: {run:?}"
        );
    }

    // Use-after-release of parent-borrowed subject name.
    let uaf_body = "\
X509 *owned = m_alloc();
if (!owned) return 1;
X509_NAME *subj = X509_get_subject_name(owned);
m_free(owned);
if (!subj) return 1;
char subject[128];
X509_NAME_oneline(subj, subject, sizeof(subject));
return 0;";
    let uaf_run = analyze(uaf_body, true);
    assert_ne!(uaf_run.status, AnalysisStatus::Safe, "{uaf_run:?}");
    assert!(
        uaf_run.diagnostics.iter().any(|d| match d {
            LegacyDiagnosticKind::UseAfterRelease { .. } => true,
            LegacyDiagnosticKind::Unsupported { description } => {
                description.contains("interior-borrow-ended")
            }
            _ => false,
        }),
        "expected UseAfterRelease or interior-borrow-ended: {uaf_run:?}"
    );

    // Releasing the aliased buffer returned by `X509_NAME_oneline`.
    let alias_free = "\
X509_NAME *subj = X509_get_subject_name(cert);
if (!subj) return 1;
char subject[128];
char *line = X509_NAME_oneline(subj, subject, sizeof(subject));
m_free(line);
return 0;";
    let alias_run = analyze(alias_free, true);
    assert_ne!(alias_run.status, AnalysisStatus::Safe, "{alias_run:?}");
}

/// Negative cases (unchecked nullable):
/// - Under `analyze_null_c11`, dereferencing `X509_get_subject_name(cert)`
///   without a null check is NOT `Safe`, whereas checking `if (!subj)` first
///   is `Safe`.
/// - Under `analyze_unrestricted_c11`, passing an unchecked nullable `char *`
///   formal as `buf` to `X509_NAME_oneline` withdraws the non-null arm and is
///   not `Safe`.
#[test]
fn unchecked_nullable_subject_name_or_buf_is_not_safe() {
    if !clang_available() {
        return;
    }

    let c = contracts(true);
    let safe_deref = format!(
        "{PRELUDE}int checked(const X509 *cert) {{\n\
         X509_NAME *subj = X509_get_subject_name(cert);\n\
         if (!subj) return 0;\n\
         return subj->tag;\n\
         }}\n"
    );
    let checked_row = analyze_null_c11(
        &C11TranslationUnit {
            source: &safe_deref,
            ..Default::default()
        },
        &["checked".to_owned()],
        &c,
        &BoundsContracts::default(),
    )
    .expect("checked fixture analyzes")
    .functions
    .remove(0);
    verdict_lock::record_running_case(&safe_deref, checked_row.verdict, vec![]);
    assert_eq!(checked_row.verdict, "Safe", "{checked_row:#?}");

    let unchecked_deref = format!(
        "{PRELUDE}int unchecked(const X509 *cert) {{\n\
         X509_NAME *subj = X509_get_subject_name(cert);\n\
         return subj->tag;\n\
         }}\n"
    );
    let unchecked_row = analyze_null_c11(
        &C11TranslationUnit {
            source: &unchecked_deref,
            ..Default::default()
        },
        &["unchecked".to_owned()],
        &c,
        &BoundsContracts::default(),
    )
    .expect("unchecked fixture analyzes")
    .functions
    .remove(0);
    verdict_lock::record_running_case(&unchecked_deref, unchecked_row.verdict, vec![]);
    assert_ne!(unchecked_row.verdict, "Safe", "{unchecked_row:#?}");

    // Unchecked nullable `buf` pointer formal passed to `X509_NAME_oneline`.
    let bad_buf = "\
X509_NAME *subj = X509_get_subject_name(cert);
if (!subj) return 1;
X509_NAME_oneline(subj, pointer, 16);
return 0;";
    let bad_buf_run = analyze(bad_buf, true);
    assert_ne!(bad_buf_run.status, AnalysisStatus::Safe, "{bad_buf_run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/openssl_x509_get_subject_name.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "openssl_x509_get_subject_name",
        "t",
        "openssl_x509_get_subject_name",
        &verdict_lock::canonical_contracts_sha256(&[
            ("helpers.qv", HELPERS),
            ("openssl/x509.qv", X509),
            ("openssl/x509_store.qv", X509_STORE),
        ]),
        &[
            (
                "subject_name_null_checked_and_oneline_is_safe",
                subject_name_null_checked_and_oneline_is_safe as fn(),
            ),
            (
                "freeing_borrowed_subject_name_or_parent_before_use_is_not_safe",
                freeing_borrowed_subject_name_or_parent_before_use_is_not_safe as fn(),
            ),
            (
                "unchecked_nullable_subject_name_or_buf_is_not_safe",
                unchecked_nullable_subject_name_or_buf_is_not_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/openssl_x509_get_subject_name.verdicts.lock"
    ));
}
