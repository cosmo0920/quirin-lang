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

//! Card **RETURN-FAMILY-RESOLVED-QUALIFIED-CAST**: end-to-end tests for
//! `legacy_return_family::cast_target` admitting pointer qualifiers (`const`,
//! `restrict`, nullability) after `*` in both family S (`(T * const)(x)`,
//! `(T * const)*q`) and family K (`return (T * const) f(x);`), while keeping
//! `volatile`, `_Atomic`, leaked owned returns, double frees, derived results
//! under casts, and second dereferences fail-closed or accused.
//!
//! All C fixtures use `__SIZE_TYPE__` and `int`/`char`/`void *` (never plain
//! `long` at any position) for LLP64 Windows compatibility.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
void *d_alloc(__SIZE_TYPE__ n); \
void d_free(void *p); \
char *d_chr(const char *s, int c); \
struct k_box { void *item; int n; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qcore".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        (
            "derived_result_generic.qcore".to_owned(),
            include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
        ),
    ]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent return-family test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS} {body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

#[test]
fn family_s_qualified_pointer_cast_admissions() {
    if !clang_available() {
        return;
    }
    expect(
        "family S: (const char * const)(p->item) != 0",
        "int w(const struct k_box *p) { return (const char * const)(p->item) != 0; }",
        "Safe",
        &[],
    );
    expect(
        "family S: (const char * restrict)(p->item) != 0",
        "int w(const struct k_box *p) { return (const char * restrict)(p->item) != 0; }",
        "Safe",
        &[],
    );
    expect(
        "family S: (const int * _Nonnull)*q != 0 on unbound formal",
        "int w(void **q) { return (const int * _Nonnull)*q != 0; }",
        "Safe",
        &[],
    );
    expect(
        "family S: (const int * const)(*q) != 0 on unbound formal",
        "int w(void **q) { return (const int * const)(*q) != 0; }",
        "Safe",
        &[],
    );
    expect(
        "family S: (const int * const)*q != 0 on unbound formal",
        "int w(void **q) { return (const int * const)*q != 0; }",
        "Safe",
        &[],
    );
    expect(
        "family S: *(const int * const)(p) on null untracked p is a base",
        "int w(void) { const int *p = 0; return *(const int * const)(p); }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "family S: tracked owned root in *(const int * const)(p) leaks",
        "int w(void) { int *p = k_alloc(4); if (!p) return 0; return *(const int * const)(p); }",
        "Unsafe",
        &["leak"],
    );
    expect(
        "family S: tracked released root in *(const int * const)(p) is UAR",
        "int w(void) { int *p = k_alloc(4); if (!p) return 0; k_free(p); \
         return *(const int * const)(p); }",
        "Unsafe",
        &["UseAfterRelease", "unknown_alias:p"],
    );
}

#[test]
fn family_k_qualified_pointer_cast_admissions_and_custody() {
    if !clang_available() {
        return;
    }
    expect(
        "family K: (char * const) k_alloc(1)",
        "void *w(void) { return (char * const) k_alloc(1); }",
        "Safe",
        &[],
    );
    expect(
        "family K: (char * restrict) k_alloc(1)",
        "void *w(void) { return (char * restrict) k_alloc(1); }",
        "Safe",
        &[],
    );
    expect(
        "family K: (char * _Nonnull) k_alloc(1)",
        "void *w(void) { return (char * _Nonnull) k_alloc(1); }",
        "Safe",
        &[],
    );
    expect(
        "family K: nested qualified pointer casts",
        "struct k_box *w(void) { return (struct k_box * const) (void * const) k_alloc(1); }",
        "Safe",
        &[],
    );
    expect(
        "family K: caller frees owned return under qualified pointer cast",
        "static struct k_box *make(void) { return (struct k_box * const) k_alloc(1); } \
         void w(void) { struct k_box *b = make(); k_free(b); }",
        "Safe",
        &[],
    );
    expect(
        "family K: caller drops owned return under qualified pointer cast (leak)",
        "static struct k_box *make(void) { return (struct k_box * const) k_alloc(1); } \
         void w(void) { struct k_box *b = make(); (void) b; }",
        "Unsafe",
        &["leak"],
    );
    expect(
        "family K: caller double-frees owned return under qualified pointer cast",
        "static struct k_box *make(void) { return (struct k_box * const) k_alloc(1); } \
         void w(void) { struct k_box *b = make(); if (!b) return; k_free(b); k_free(b); }",
        "Unsafe",
        &["DoubleRelease"],
    );
}

#[test]
fn fail_closed_negative_controls() {
    if !clang_available() {
        return;
    }
    const RETURN_REFUSAL: &str =
        "unsupported:unmodeled call, aggregate or indirect access in return expression";

    // Family S: volatile and _Atomic after `*` stay refused.
    expect(
        "family S: volatile pointer cast before (x) stays refused",
        "int w(const struct k_box *p) { return (const char * volatile)(p->item) != 0; }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    expect(
        "family S: _Atomic pointer cast before (x) stays refused",
        "int w(const struct k_box *p) { return (const char * _Atomic *)(p->item) != 0; }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    expect(
        "family S: volatile pointer cast before *q stays refused",
        "int w(void **q) { return (const int * volatile)*q != 0; }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    expect(
        "family S: _Atomic pointer cast before *q stays refused",
        "int w(void **q) { return (const int * _Atomic *)*q != 0; }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    // Family S: address-of after qualified pointer cast stays refused.
    expect(
        "family S: address-of after qualified pointer cast stays refused",
        "int w(const struct k_box *p) { return (const int * const) &p->n != 0; }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    // Family S: second dereference of may-bind root through qualified cast stays refused.
    expect(
        "family S: second dereference through qualified cast stays refused",
        "int w(void **q) { return *(const int * const)*q != 0; }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    // Family K: volatile and _Atomic after `*` stay refused.
    expect(
        "family K: volatile pointer cast of owned call stays refused",
        "void *w(void) { return (char * volatile) k_alloc(1); }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    expect(
        "family K: _Atomic pointer cast of owned call stays refused",
        "void *w(void) { return (char * _Atomic *) k_alloc(1); }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    // Family K: derived return under qualified pointer cast stays refused.
    expect(
        "family K: derived result under qualified pointer cast stays refused",
        "char *w(char *s) { return (char * const) d_chr(s, 'x'); }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
    // Family K: integer cast over qualified pointer cast of owned call stays refused.
    expect(
        "family K: integer cast over qualified pointer cast of owned call stays refused",
        "int w(void) { return (int)(char * const) k_alloc(1); }",
        "Unknown",
        &[RETURN_REFUSAL],
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_family_resolved_qualified_cast.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_family_resolved_qualified_cast",
        "w",
        "return_family_resolved_qualified_cast",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "descriptor_generic.qcore",
                include_str!("fixtures/contracts/descriptor_generic.qv"),
            ),
            (
                "derived_result_generic.qcore",
                include_str!("fixtures/contracts/derived_result_generic.qv"),
            ),
        ]),
        &[
            (
                "family_s_qualified_pointer_cast_admissions",
                family_s_qualified_pointer_cast_admissions as fn(),
            ),
            (
                "family_k_qualified_pointer_cast_admissions_and_custody",
                family_k_qualified_pointer_cast_admissions_and_custody as fn(),
            ),
            (
                "fail_closed_negative_controls",
                fail_closed_negative_controls as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_family_resolved_qualified_cast.verdicts.lock"
    ));
}
