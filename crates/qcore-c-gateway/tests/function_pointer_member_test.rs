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

//! Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: end-to-end integration tests
//! through real Clang verifying truth and NULL tests of function-pointer
//! struct members in conditions and all fail-closed negative controls.
//!
//! Fixture declarations use `__SIZE_TYPE__` and no plain `long` so they read
//! identically on LP64 Linux and LLP64 Windows.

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
__SIZE_TYPE__ d_len(const char *s); \
typedef int (*init_fn)(void *); \
struct ops { \
    int n; \
    int (*cb)(int); \
    init_fn init; \
    volatile int (*vcb)(int); \
    _Atomic int (*acb)(int); \
    volatile init_fn vinit; \
    _Atomic init_fn ainit; \
}; \
struct holder { struct ops *ops; }; \
int helper_fn(int x); \
int take_fn(int (*f)(int));";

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
            eprintln!("skipping Clang-dependent function-pointer-member-test: {reason}");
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
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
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
    let summary = program(&result);
    assert_eq!(summary.functions.len(), 1);
    let func = summary.functions.values().next().unwrap();
    assert_eq!(
        func.status,
        match status {
            "Safe" => AnalysisStatus::Safe,
            "Unsafe" => AnalysisStatus::Unsafe,
            _ => AnalysisStatus::Unknown,
        }
    );
    let mut keys = func
        .diagnostics
        .iter()
        .map(|d| key(&d.kind))
        .collect::<Vec<_>>();
    keys.sort();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn expect(label: &str, body: &str, want_status: &str, want_keys: &[&str]) {
    let (status, keys) = outcome(body);
    let mut want = want_keys
        .iter()
        .map(|s| (*s).to_owned())
        .collect::<Vec<_>>();
    want.sort();
    assert_eq!((status, keys), (want_status, want), "{label}\nbody: {body}");
}

#[test]
fn admits_function_pointer_member_truth_and_null_tests_in_conditions() {
    if !clang_available() {
        return;
    }
    expect(
        "s->cb != NULL",
        "int w(struct ops *s) { if (s->cb != (void *)0) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "s->cb == 0",
        "int w(struct ops *s) { if (s->cb == 0) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "0 != s->cb",
        "int w(struct ops *s) { if (0 != s->cb) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "if (s->cb)",
        "int w(struct ops *s) { if (s->cb) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "if (!s->cb)",
        "int w(struct ops *s) { if (!s->cb) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "typedef function-pointer member s->init",
        "int w(struct ops *s) { if (s->init != (void *)0) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "short-circuit guard p && p->init on nullable allocation",
        "int w(void) { struct ops *p = k_alloc(sizeof(*p)); int r = 0; if (p && p->init) r = 1; k_free(p); return r; }",
        "Safe",
        &[],
    );
    expect(
        "short-circuit guard !p || !p->cb on nullable allocation",
        "int w(void) { struct ops *p = k_alloc(sizeof(*p)); int r = 0; if (!p || !p->cb) r = 1; k_free(p); return r; }",
        "Safe",
        &[],
    );
    expect(
        "loop condition while (s->cb != 0)",
        "int w(struct ops *s) { int i = 0; while (s->cb != 0 && i < 2) i++; return i; }",
        "Safe",
        &[],
    );
    expect(
        "value struct dot access s.cb != 0",
        "int w(struct ops s) { if (s.cb != 0) return 1; return 0; }",
        "Safe",
        &[],
    );
    expect(
        "chained record pointer h->ops->cb != 0",
        "int w(struct holder *h) { if (h->ops->cb != 0) return 1; return 0; }",
        "Safe",
        &[],
    );
}

#[test]
fn preserves_base_dereference_obligations() {
    if !clang_available() {
        return;
    }
    // Unchecked dereference of a possibly-null allocation MUST fail closed.
    expect(
        "unchecked nullable allocation dereferenced in s->cb",
        "int w(void) { struct ops *s = k_alloc(sizeof(*s)); int r = 0; if (s->cb != 0) r = 1; k_free(s); return r; }",
        "Unknown",
        &["unknown_alias:s"],
    );
    // Disjunction `s || s->cb` evaluates `s->cb` when `s` is NULL -> fail closed.
    expect(
        "disjunction s || s->cb evaluates s->cb when s is NULL",
        "int w(void) { struct ops *s = k_alloc(sizeof(*s)); int r = 0; if (s || s->cb) r = 1; k_free(s); return r; }",
        "Unknown",
        &["unknown_alias:s"],
    );
    // Dereferencing a released base MUST report use-after-release.
    expect(
        "released base dereferenced in s->cb",
        "int w(void) { struct ops *s = k_alloc(sizeof(*s)); if (!s) return 0; k_free(s); if (s->cb != 0) return 1; return 0; }",
        "Unsafe",
        &["unknown_alias:s", "use_after_release"],
    );
    // A leak beside an admitted function-pointer truth test MUST still be reported.
    expect(
        "leak beside admitted s->cb != 0",
        "int w(struct ops *s) { void *p = k_alloc(4); if (s->cb != 0) return 1; k_free(p); return 0; }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn refuses_calls_value_uses_and_qualified_function_pointer_members() {
    if !clang_available() {
        return;
    }
    // Calling through the function-pointer member stays refused (rule 11p open call).
    let (status, _) =
        outcome("int w(struct ops *s) { if (s->cb != 0) return s->cb(1); return 0; }");
    assert_eq!(
        status, "Unknown",
        "indirect call s->cb(1) must stay refused"
    );

    let (status, _) = outcome("int w(struct ops *s) { if (s->cb(1)) return 1; return 0; }");
    assert_eq!(
        status, "Unknown",
        "condition call s->cb(1) must stay refused"
    );

    // Copying from s->cb stays refused (only truth/NULL test is admitted).
    let (status, _) = outcome("int w(struct ops *s) { int (*f)(int) = s->cb; return f != 0; }");
    assert_eq!(status, "Unknown", "copying s->cb must stay refused");

    // Returning s->init stays refused.
    let (status, _) = outcome("init_fn w(struct ops *s) { return s->init; }");
    assert_eq!(status, "Unknown", "returning s->init must stay refused");

    // Passing s->cb as an argument stays refused.
    let (status, _) = outcome("int w(struct ops *s) { return take_fn(s->cb); }");
    assert_eq!(status, "Unknown", "passing s->cb must stay refused");

    // Non-NULL comparison stays refused.
    let (status, _) =
        outcome("int w(struct ops *s, struct ops *t) { if (s->cb == t->cb) return 1; return 0; }");
    assert_eq!(status, "Unknown", "s->cb == t->cb must stay refused");

    let (status, _) =
        outcome("int w(struct ops *s) { if (s->cb == helper_fn) return 1; return 0; }");
    assert_eq!(status, "Unknown", "s->cb == helper_fn must stay refused");

    // volatile and _Atomic function-pointer members stay refused.
    for (label, member) in [
        ("volatile direct fp", "vcb"),
        ("_Atomic direct fp", "acb"),
        ("volatile typedef fp", "vinit"),
        ("_Atomic typedef fp", "ainit"),
    ] {
        let (status, _) = outcome(&format!(
            "int w(struct ops *s) {{ if (s->{member} != 0) return 1; return 0; }}"
        ));
        assert_eq!(status, "Unknown", "{label} must stay refused");
    }
}

/// Every case above, replayed and pinned by
/// `locks/function_pointer_member_test.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        (
            "descriptor_generic.qv",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        ),
        (
            "derived_result_generic.qv",
            include_str!("fixtures/contracts/derived_result_generic.qv"),
        ),
    ]);
    let session = verdict_lock::replay_suite(
        "function_pointer_member_test",
        "w",
        "descriptor_generic+derived_result_generic",
        &contracts_sha,
        &[
            (
                "admits_function_pointer_member_truth_and_null_tests_in_conditions",
                admits_function_pointer_member_truth_and_null_tests_in_conditions as fn(),
            ),
            (
                "preserves_base_dereference_obligations",
                preserves_base_dereference_obligations as fn(),
            ),
            (
                "refuses_calls_value_uses_and_qualified_function_pointer_members",
                refuses_calls_value_uses_and_qualified_function_pointer_members as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/function_pointer_member_test.verdicts.lock"
    ));
}
