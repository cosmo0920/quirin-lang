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

//! Card **W43-RETURN-COMPOUND-CALL** (gateway rule 10y): compound scalar
//! `return` expressions holding contracted `None`-result, `Borrowed`-only calls
//! alongside scalar-to-scalar casts and typed scalar reads (including
//! union/member scalar reads such as `return (int) d_len(s) - p->v.a;`), and
//! their fail-closed controls.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Windows LLP64 safe: `__SIZE_TYPE__` / `__PTRDIFF_TYPE__` / `long long` / `int`
// instead of plain `long` so contract positions match on both LP64 and LLP64.
const DECLARATIONS: &str = "\
int k_open(const char *path); \
int k_close(int fd); \
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
int ext(int); \
union val { int a; long long b; }; \
struct item { union val v; int (*cb)(int); }; \
struct box { int n; char *name; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qv".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        (
            "derived_result_generic.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent W43-RETURN-COMPOUND-CALL test: {reason}");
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

#[test]
fn scalar_casts_and_union_member_reads_beside_contracted_none_calls_are_safe() {
    if !clang_available() {
        return;
    }
    let admitted = [
        // Scalar cast around contracted None call alongside union/member scalar read.
        "int w(const char *s, struct item *p) { return (int) d_len(s) - p->v.a; }",
        "__PTRDIFF_TYPE__ w(const char *s, struct item *p) { return (__PTRDIFF_TYPE__) d_len(s) - p->v.a; }",
        // Scalar cast around contracted None call alongside struct member scalar read.
        "int w(const char *s, struct box *b) { return (int) d_len(s) - b->n; }",
        "int w(const char *s, struct box *b) { return d_len(s) - b->n; }",
        // Multiple cast-wrapped contracted None calls.
        "int w(const char *a, const char *b) { return (int) d_len(a) + (int) d_len(b); }",
        "int w(const char *a, const char *b, struct item *p) { return (int) d_len(a) + (int) d_len(b) - p->v.a; }",
    ];
    for body in admitted {
        let (status, keys) = outcome(body);
        assert_eq!(status, "Safe", "expected Safe for:\n{body}\nkeys: {keys:?}");
    }
}

#[test]
fn released_base_in_compound_scalar_return_is_accused_not_safe() {
    if !clang_available() {
        return;
    }
    let body = "int w(const char *s) { \
        struct item *p = k_alloc(sizeof *p); \
        if (!p) return 0; \
        k_free(p); \
        return (int) d_len(s) - p->v.a; \
    }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unsafe",
        "released base p->v.a must be accused, not Safe:\n{body}\nkeys: {keys:?}"
    );
}

#[test]
fn uncontracted_owned_pointer_cast_and_indirect_callees_stay_refused() {
    if !clang_available() {
        return;
    }
    let refused = [
        // Uncontracted callee in compound return.
        "int w(int x, struct item *p) { return (int) ext(x) - p->v.a; }",
        "int w(int x, const char *s) { return (int) ext(x) + (int) d_len(s); }",
        // Custody-returning (Owned) callee inside compound return.
        "int w(const char *s, struct item *p) { return (int) k_open(s) - p->v.a; }",
        "int w(const char *s) { return (int) k_open(s) + (int) d_len(s); }",
        "int w(struct item *p) { return (int)(__PTRDIFF_TYPE__) k_alloc(4) - p->v.a; }",
        // Pointer cast or pointer-result function (compound expression).
        "void *w(const char *s) { return (void *)(d_len(s) + 1); }",
        "void *w(const char *s, struct item *p) { return (void *)((__PTRDIFF_TYPE__) d_len(s) - p->v.a); }",
        "int w(const char *s, struct item *p) { return (int)((void *) d_len(s) != (void *) 0) - p->v.a; }",
        // Indirect callee through a function pointer member.
        "int w(struct item *p) { return (int) p->cb(1) - p->v.a; }",
        // Non-borrowed (releasing) callee alongside a member read.
        "int w(int fd, struct item *p) { return (int) k_close(fd) - p->v.a; }",
    ];
    for body in refused {
        let (status, keys) = outcome(body);
        assert_eq!(
            status, "Unknown",
            "expected Unknown (fail-closed) for:\n{body}\nkeys: {keys:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/return_compound_call.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_compound_call",
        "w",
        "return_compound_call",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "descriptor_generic.qv",
                include_str!("fixtures/contracts/descriptor_generic.qv"),
            ),
            (
                "derived_result_generic.qv",
                include_str!("fixtures/contracts/derived_result_generic.qv"),
            ),
        ]),
        &[
            (
                "scalar_casts_and_union_member_reads_beside_contracted_none_calls_are_safe",
                scalar_casts_and_union_member_reads_beside_contracted_none_calls_are_safe as fn(),
            ),
            (
                "released_base_in_compound_scalar_return_is_accused_not_safe",
                released_base_in_compound_scalar_return_is_accused_not_safe as fn(),
            ),
            (
                "uncontracted_owned_pointer_cast_and_indirect_callees_stay_refused",
                uncontracted_owned_pointer_cast_and_indirect_callees_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/return_compound_call.verdicts.lock"));
}
