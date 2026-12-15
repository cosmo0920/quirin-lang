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

//! Card **FQ-35** (`OPENSSL-NONNULL-ARGUMENT-PREMISE`; contract specification
//! C04.5, the non-null arm; gateway rule 57 amended): the production
//! declaration of `X509_NAME_oneline` (`openssl/x509.qv`) states the arm
//! where `buf` is not NULL, bounded by `requires
//! resource_literal_argument(buf, nonnull)`. Route G applies it only where
//! the actual is an array object of the caller (every reference to the name
//! in the body is an array `VarDecl`, read from the Clang AST) or `&name`;
//! every other call is renamed to an undeclared callee and refused.
//!
//! The callers mirror librdkafka's `rd_kafka_transport_ssl_cert_verify_cb`
//! (`rdkafka_ssl.c:432`, `:434`: `char subject[128];
//! X509_NAME_oneline(X509_get_subject_name(cert), subject,
//! sizeof(subject));`), with the name a formal so that no other callee
//! decides the row. `m_free` is a synthetic release (a test assumption, not a
//! library model).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// The production module that declares `X509_NAME_oneline`.
const X509: &str =
    include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/x509.qv");

/// The production module that declares `X509_get_issuer_name`.
const X509_STORE: &str =
    include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/x509_store.qv");

/// A synthetic release (a test assumption, not a library model).
const RELEASE: &str = "module contract;
extern fn m_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

const PRELUDE: &str = "\
typedef struct X509_name_st X509_NAME;
typedef struct x509_st X509;
X509_NAME *X509_get_issuer_name(const X509 *a);
char *X509_NAME_oneline(const X509_NAME *a, char *buf, int size);
void m_free(void *p);
struct holder { char text[16]; };
";

const OUTSIDE: &str = "call to `X509_NAME_oneline` outside its declared literal-argument premise";
const UNCONTRACTED: &str = "uncontracted function `X509_NAME_oneline`";

fn contracts(declared: bool) -> ResourceContracts {
    let mut sources = BTreeMap::from([("release.qcore".to_owned(), RELEASE.to_owned())]);
    if declared {
        sources.insert("openssl/x509.qv".to_owned(), X509.to_owned());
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

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    unsupported: Vec<String>,
}

impl Run {
    fn outside(&self) -> bool {
        self.unsupported.iter().any(|text| text == OUTSIDE)
    }

    fn uncontracted(&self) -> bool {
        self.unsupported
            .iter()
            .any(|text| text.contains(UNCONTRACTED))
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

/// `body` is `int t(const X509_NAME *name, char *pointer, const X509 *cert)`'s
/// body.
fn analyze(body: &str, declared: bool) -> Run {
    let source = format!(
        "{PRELUDE}int t(const X509_NAME *name, char *pointer, const X509 *cert) {{\n{body}\n}}\n"
    );
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "t",
        &contracts(declared),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = &summary_of(&outcome).functions["t"];
    let mut unsupported = Vec::new();
    let mut keys = Vec::new();
    for diagnostic in &result.diagnostics {
        match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                unsupported.push(description.clone());
                keys.push(format!("unsupported:{description}"));
            }
            other => keys.push(format!("{other:?}")),
        }
    }
    keys.sort();
    keys.dedup();
    let run = Run {
        status: result.status,
        unsupported,
    };
    verdict_lock::record_running_case(
        &format!("// declared: {declared}\n{source}"),
        match run.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            _ => "Unknown",
        },
        keys,
    );
    run
}

/// librdkafka's shape: a local array, and the address of a local object,
/// meet the non-null arm, so the call is the declared alias call and the
/// body decides. Without the declaration the same call is uncontracted.
#[test]
fn an_array_or_an_address_meets_the_nonnull_arm() {
    if !clang_available() {
        return;
    }
    for body in [
        "char subject[128];\nX509_NAME_oneline(name, subject, sizeof(subject));\nreturn 0;",
        "char subject[128];\nchar issuer[128];\nX509_NAME_oneline(name, subject, sizeof(subject));\nX509_NAME_oneline(name, issuer, sizeof(issuer));\nreturn 0;",
        "char subject[128];\nchar *line = X509_NAME_oneline(name, (subject), 128);\nif (!line) return 1;\nreturn 0;",
        "char c;\nX509_NAME_oneline(name, &c, 1);\nreturn 0;",
        // `rdkafka_ssl.c:434`, the issuer line (`X509_get_issuer_name` is a
        // declared borrowed result; the subject line's getter is not declared).
        "char issuer[128];\nX509_NAME_oneline(X509_get_issuer_name(cert), issuer, sizeof(issuer));\nreturn 0;",
    ] {
        let run = analyze(body, true);
        assert_eq!(run.status, AnalysisStatus::Safe, "{body}: {run:?}");
        let undeclared = analyze(body, false);
        assert_ne!(undeclared.status, AnalysisStatus::Safe, "{body}");
        assert!(undeclared.uncontracted(), "{body}: {undeclared:?}");
    }
}

/// Every other actual withdraws the declaration: a NULL (the allocating
/// arm), a pointer formal that may be NULL, a member array, an element
/// address, an offset and a name a pointer of the same body shadows.
#[test]
fn every_other_actual_withdraws_the_declaration() {
    if !clang_available() {
        return;
    }
    for body in [
        "X509_NAME_oneline(name, ((void *) 0), 0);\nreturn 0;",
        "X509_NAME_oneline(name, 0, 0);\nreturn 0;",
        "X509_NAME_oneline(name, pointer, 16);\nreturn 0;",
        "struct holder h;\nX509_NAME_oneline(name, h.text, 16);\nreturn 0;",
        "char subject[128];\nX509_NAME_oneline(name, &subject[0], 128);\nreturn 0;",
        "char subject[128];\nX509_NAME_oneline(name, subject + 1, 127);\nreturn 0;",
        "char subject[128];\nX509_NAME_oneline(name, subject, 128);\n{ char *subject = pointer; X509_NAME_oneline(name, subject, 16); }\nreturn 0;",
    ] {
        let run = analyze(body, true);
        assert_ne!(run.status, AnalysisStatus::Safe, "{body}: {run:?}");
        assert!(run.outside(), "{body}: {run:?}");
    }
}

/// The result is the caller's buffer, not an allocation: releasing it is
/// never admitted (C04.3.1 rule 2: an exact alias at a release refuses).
#[test]
fn the_result_is_an_alias_never_an_allocation() {
    if !clang_available() {
        return;
    }
    let body = "char subject[128];\nchar *line = X509_NAME_oneline(name, subject, 128);\nm_free(line);\nreturn 0;";
    let run = analyze(body, true);
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(!run.outside(), "{run:?}");
}

/// The suite's verdicts, against the lock.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("release.qcore", RELEASE),
        ("openssl/x509.qv", X509),
        ("openssl/x509_store.qv", X509_STORE),
    ]);
    let session = verdict_lock::replay_suite(
        "openssl_nonnull_argument_premise",
        "t",
        "release+openssl/x509+openssl/x509_store",
        &contracts_sha,
        &[
            (
                "an_array_or_an_address_meets_the_nonnull_arm",
                an_array_or_an_address_meets_the_nonnull_arm as fn(),
            ),
            (
                "every_other_actual_withdraws_the_declaration",
                every_other_actual_withdraws_the_declaration as fn(),
            ),
            (
                "the_result_is_an_alias_never_an_allocation",
                the_result_is_an_alias_never_an_allocation as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/openssl_nonnull_argument_premise.verdicts.lock"
    ));
}
