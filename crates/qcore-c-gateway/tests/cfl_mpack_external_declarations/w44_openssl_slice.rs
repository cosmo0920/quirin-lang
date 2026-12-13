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

//! Card FL-03 (`W44-CALLEE-NO-CORPUS-BODY`, OpenSSL slice): controls for the
//! two declarations the card adds to `quirin-provider-openssl`,
//! `SSL_CTX_check_private_key` (`openssl/ssl_ctx.qv`) and `X509_NAME_cmp`
//! (`openssl/x509_store.qv`), and for the withdrawn `RAND_priv_bytes`; report
//! `docs/reports/fl-03-w44-callee-no-corpus-body/README.md`.
//!
//! Each declaration is loaded from its production module and exercised on
//! the call shape of its measured site (accepting), on an owned buffer handed
//! only to a borrowed position (still one leak), and without the card's
//! sections (refused at the uncontracted call again). `RAND_priv_bytes` calls
//! an application `RAND_METHOD` installed through a global
//! (`crypto/rand/rand_lib.c:444-452` at 3.5.5), as `RAND_bytes` does, so it
//! stays undeclared and its caller stays refused with the card's modules.
//!
//! Windows (LLP64): size types are `__SIZE_TYPE__`; every contract position
//! is a pointer or `int`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::text::normalize_newlines;
use super::{Row, clang_available, summary_of};

const SECTION: &str = "// Card FL-03 (W44-CALLEE-NO-CORPUS-BODY)";

const LIBC_MEMORY: &str =
    include_str!("../../../../providers/quirin-provider-libc/contracts/libc/memory.qv");
const OPENSSL: [(&str, &str); 2] = [
    (
        "openssl/ssl_ctx.qv",
        include_str!("../../../../providers/quirin-provider-openssl/contracts/openssl/ssl_ctx.qv"),
    ),
    (
        "openssl/x509_store.qv",
        include_str!(
            "../../../../providers/quirin-provider-openssl/contracts/openssl/x509_store.qv"
        ),
    ),
];

/// The prototypes as the pinned OpenSSL 3.5.5 headers spell them
/// (`pinned/openssl-3.5.5.json`), with opaque structure tags.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct ssl_ctx_st;
struct X509_name_st;
void *malloc(size_t size);
void free(void *ptr);
int RAND_priv_bytes(unsigned char *buf, int num);
int SSL_CTX_check_private_key(const struct ssl_ctx_st *ctx);
int X509_NAME_cmp(const struct X509_name_st *a, const struct X509_name_st *b);
";

/// The production modules, or each cut before this card's section.
fn contracts(with_card: bool) -> ResourceContracts {
    let cut = |text: &str| -> String {
        let text = normalize_newlines(text);
        if with_card {
            return text;
        }
        match text.find(SECTION) {
            Some(start) => text[..start].to_owned(),
            None => text,
        }
    };
    let mut sources: BTreeMap<String, String> = OPENSSL
        .iter()
        .map(|(path, text)| ((*path).to_owned(), cut(text)))
        .collect();
    sources.insert("libc/memory.qv".to_owned(), normalize_newlines(LIBC_MEMORY));
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("production contract text rejected: {error}"))
}

fn row_in(contracts: &ResourceContracts, body: &str, entry: &str) -> Row {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let function = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"));
    Row {
        status: function.status,
        kinds: function
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

/// One body per measured call shape (entry `a`), written as the audited
/// callers at Fluent Bit 046accf6 write it.
const ACCEPTING: [(&str, &str); 2] = [
    (
        "SSL_CTX_check_private_key (src/tls/openssl.c:1117, rdkafka_ssl.c:1707)",
        "int a(const struct ssl_ctx_st *ctx, int check) { if (check && SSL_CTX_check_private_key(ctx) != 1) { return -1; } return 0; }",
    ),
    (
        "X509_NAME_cmp (rdkafka_ssl.c:1133)",
        "int a(const struct X509_name_st *dn, const struct X509_name_st *issuer_dn) { if (0 == X509_NAME_cmp(dn, issuer_dn)) { return 1; } return 0; }",
    ),
];

#[test]
fn fl03_every_declared_call_shape_is_safe() {
    if !clang_available() {
        return;
    }
    let production = contracts(true);
    for (name, body) in ACCEPTING {
        let row = row_in(&production, body, "a");
        assert!(row.safe(), "{name}: expected Safe, got {row:?}");
    }
}

#[test]
fn fl03_without_the_card_every_call_shape_is_refused_at_an_uncontracted_call() {
    if !clang_available() {
        return;
    }
    let bare = contracts(false);
    for (name, body) in ACCEPTING {
        let row = row_in(&bare, body, "a");
        assert!(!row.safe(), "{name}: must not be Safe without the card");
        assert!(
            row.mentions("uncontracted"),
            "{name}: expected an uncontracted call, got {row:?}"
        );
    }
}

#[test]
fn fl03_a_borrowed_position_releases_nothing() {
    if !clang_available() {
        return;
    }
    // An owned allocation handed only to a borrowing callee still leaks.
    let bodies = [
        "int l(void) { struct ssl_ctx_st *c; c = malloc(64); if (!c) { return -1; } return SSL_CTX_check_private_key(c); }",
        "int l(const struct X509_name_st *y) { struct X509_name_st *x; x = malloc(64); if (!x) { return -1; } return X509_NAME_cmp(x, y); }",
    ];
    let production = contracts(true);
    for body in bodies {
        let row = row_in(&production, body, "l");
        assert_eq!(row.status, AnalysisStatus::Unsafe, "{body}: {row:?}");
        assert_eq!(row.leaks(), 1, "{body}: {row:?}");
    }
}

#[test]
fn fl03_rand_priv_bytes_stays_uncontracted() {
    if !clang_available() {
        return;
    }
    // `rd_rand_bytes_by_ossl`'s call shape (librdkafka rdrand.c:81).
    let body = "int a(unsigned char *buf, int num) { int res; while ((res = RAND_priv_bytes(buf, num)) != 1) { return -1; } return 0; }";
    let row = row_in(&contracts(true), body, "a");
    assert!(!row.safe(), "RAND_priv_bytes must stay undeclared: {row:?}");
    assert!(
        row.mentions("uncontracted"),
        "expected the uncontracted RAND_priv_bytes, got {row:?}"
    );
}
