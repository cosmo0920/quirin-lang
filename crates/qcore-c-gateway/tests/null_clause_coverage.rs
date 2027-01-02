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

//! Card NULL-CLAUSE-COVERAGE (gateway rules 14o–14p, 14v):
//! inferred null-deref clauses do not leave their translation unit, so calling
//! an external function with no declared null-deref / `nonnull` clause on a
//! possibly-NULL pointer (`ext_use(p)` where `p` is nullable) stays
//! fail-closed, while an in-unit helper or a declared `nonnull` contract
//! enforces NULL checks on callers.
//!
//! - Negative fail-closed controls:
//!   1. Passing a nullable `q_nullable_alloc()` pointer without a NULL check
//!      to an uncontracted external function `ext_use(p)` stays `Unknown` in
//!      custody (`analyze_unrestricted_c11`), and in the null-dereference
//!      property (`analyze_null_c11`) does not fabricate an in-unit clause or
//!      promote `p` to non-null (records `ext_use` in `external_calls` as
//!      `candidate`).
//!   2. Passing an unchecked nullable `q_nullable_alloc()` pointer to a
//!      declared `nonnull` releasing (`resource_released(p, nonnull)`) or
//!      owned-use (`resource_owned(p, nonnull)`) contract stays non-`Safe`
//!      (`Unknown`) in custody, and passing it to a declared
//!      `quant null-deref #p;` contract or an in-unit dereferencing helper
//!      stays non-`Safe` in `analyze_null_c11`.
//! - Positive controls:
//!   3. NULL-checking `if (!p) return;` before passing to a declared `nonnull`
//!   releasing or owned-use contract certifies `Safe` in custody with
//!   certificate recheck.
//!   4. NULL-checking `if (!p) return;` before passing to a declared
//!   `quant null-deref #p;` contract or an in-unit dereferencing helper
//!   proves the `call-precondition` check and certifies `Safe` in
//!   `analyze_null_c11`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::null_deref::{NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S {
    int a;
    int b;
};
void *q_nullable_alloc(void);
void q_free(void *p);
void q_nullable_free(void *p);
void q_use_nonnull(void *p);
void ext_use(void *p);
void ext_nonnull_use(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_nullable_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_nullable_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn q_use_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_return_none();
};
";

const BOUNDS_NONNULL_CLAUSE_TEXT: &str = "\
module contract;

extern fn ext_nonnull_use(p: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    quant null-deref #p;
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "null_clause_coverage.qcore".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
}

fn bounds_contracts(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "null_clause_coverage_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("synthetic bounds contracts load"),
        None => BoundsContracts::default(),
    }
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
struct CustodyRun {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
}

fn run_custody(source: &str) -> CustodyRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    CustodyRun {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn run_null(source: &str, functions: &[&str], bounds: Option<&str>) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let names = functions
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(
        &unit,
        &names,
        &resource_contracts(),
        &bounds_contracts(bounds),
    )
    .unwrap_or_else(|error| panic!("null fixture rejected by Clang: {error}\n{text}"))
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed control: uncontracted external call on nullable ptr
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_external_call_on_nullable_pointer_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *p = q_nullable_alloc(); ext_use(p); q_nullable_free(p); }",
        "void subject(void) { struct S *p = q_nullable_alloc(); ext_use(p); q_free(p); }",
        "void subject(void) { struct S *p = q_nullable_alloc(); if (!p) return; ext_use(p); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe() && res.unknown(),
            "uncontracted external call `ext_use(p)` must stay Unknown (fail-closed): {source}\n{res:?}"
        );
    }
}

#[test]
fn uncontracted_external_call_records_candidate_without_promoting_nullable() {
    if !clang_available() {
        return;
    }
    let report = run_null(
        "void subject(void) { struct S *p = q_nullable_alloc(); ext_use(p); }",
        &["subject"],
        None,
    );
    let row = &report.functions[0];
    assert!(
        row.checks.is_empty(),
        "no in-unit or declared clause exists for `ext_use`: {row:#?}"
    );
    let ext = report
        .external_calls
        .iter()
        .find(|call| call.callee == "ext_use" && call.position == 0)
        .unwrap_or_else(|| panic!("`ext_use` must be recorded in external_calls: {report:#?}"));
    assert_eq!(
        ext.outcome, "candidate",
        "unchecked nullable actual to uncontracted `ext_use` must record as candidate: {ext:#?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: unchecked nullable ptr to nonnull contract
// ---------------------------------------------------------------------------

#[test]
fn unchecked_nullable_pointer_to_declared_nonnull_contract_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Declared nonnull releasing contract (`resource_released(p, nonnull)`).
        "void subject(void) { struct S *p = q_nullable_alloc(); q_free(p); }",
        // Declared nonnull owned-use contract (`resource_owned(p, nonnull)`).
        "void subject(void) { struct S *p = q_nullable_alloc(); q_use_nonnull(p); q_nullable_free(p); }",
        "void subject(void) { struct S *p = q_nullable_alloc(); q_use_nonnull(p); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe() && res.unknown(),
            "unchecked nullable pointer to declared nonnull contract must stay Unknown (non-Safe): {source}\n{res:?}"
        );
    }
}

#[test]
fn unchecked_nullable_pointer_to_declared_clause_or_in_unit_helper_stays_non_safe() {
    if !clang_available() {
        return;
    }
    // Declared `quant null-deref #p;` contract on external callee.
    let declared_report = run_null(
        "void subject(void) { struct S *p = q_nullable_alloc(); ext_nonnull_use(p); }",
        &["subject"],
        Some(BOUNDS_NONNULL_CLAUSE_TEXT),
    );
    let declared_row = &declared_report.functions[0];
    assert_ne!(
        declared_row.verdict, "Safe",
        "unchecked nullable pointer to declared `quant null-deref #p;` must stay non-Safe: {declared_row:#?}"
    );
    assert!(
        declared_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome != "proved"),
        "expected undischarged call-precondition check: {declared_row:#?}"
    );

    // In-unit helper that dereferences its formal infers `quant null-deref #p`.
    let helper_report = run_null(
        "static void in_unit_use(struct S *p) { p->a = 1; }\n\
         void subject(void) { struct S *p = q_nullable_alloc(); in_unit_use(p); }",
        &["in_unit_use", "subject"],
        None,
    );
    assert_eq!(
        helper_report.functions[0].inferred_preconditions,
        vec!["#p".to_owned()],
        "in-unit helper must infer `#p`: {helper_report:#?}"
    );
    let caller_row = &helper_report.functions[1];
    assert_ne!(
        caller_row.verdict, "Safe",
        "unchecked nullable pointer to in-unit dereferencing helper must stay non-Safe: {caller_row:#?}"
    );
    assert!(
        caller_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome != "proved"),
        "expected undischarged inferred call-precondition check: {caller_row:#?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Positive controls: NULL-checking before declared nonnull / in-unit helper
// ---------------------------------------------------------------------------

#[test]
fn null_checked_pointer_to_declared_nonnull_contract_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run_custody` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(void) { struct S *p = q_nullable_alloc(); if (!p) return; q_free(p); }",
        "void subject(void) { struct S *p = q_nullable_alloc(); if (!p) return; q_use_nonnull(p); q_free(p); }",
        "void subject(void) { struct S *p = q_nullable_alloc(); if (p) { q_use_nonnull(p); q_free(p); } }",
    ] {
        let res = run_custody(source);
        assert!(
            res.safe(),
            "NULL-checked pointer passed to declared nonnull contract must certify Safe: {source}\n{res:?}"
        );
    }
}

#[test]
fn null_checked_pointer_to_declared_clause_and_in_unit_helper_certifies_safe() {
    if !clang_available() {
        return;
    }
    // Declared `quant null-deref #p;` contract.
    let declared_report = run_null(
        "void subject(void) { struct S *p = q_nullable_alloc(); if (!p) return; ext_nonnull_use(p); }",
        &["subject"],
        Some(BOUNDS_NONNULL_CLAUSE_TEXT),
    );
    let declared_row = &declared_report.functions[0];
    assert_eq!(
        declared_row.verdict, "Safe",
        "NULL-checked pointer to declared `quant null-deref #p;` must certify Safe: {declared_row:#?}"
    );
    assert!(
        declared_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "proved"),
        "expected proved call-precondition check: {declared_row:#?}"
    );

    // In-unit helper with inferred `quant null-deref #p`.
    let helper_report = run_null(
        "static void in_unit_use(struct S *p) { p->a = 1; }\n\
         void subject(void) { struct S *p = q_nullable_alloc(); if (!p) return; in_unit_use(p); }",
        &["in_unit_use", "subject"],
        None,
    );
    let caller_row = &helper_report.functions[1];
    assert_eq!(
        caller_row.verdict, "Safe",
        "NULL-checked pointer to in-unit dereferencing helper must certify Safe: {caller_row:#?}"
    );
    assert!(
        caller_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "proved"),
        "expected proved inferred call-precondition check: {caller_row:#?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_clause_coverage.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_clause_coverage",
        "subject",
        "null_clause_coverage",
        &verdict_lock::canonical_contracts_sha256(&[(
            "null_clause_coverage.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_external_call_on_nullable_pointer_stays_unknown",
                uncontracted_external_call_on_nullable_pointer_stays_unknown as fn(),
            ),
            (
                "uncontracted_external_call_records_candidate_without_promoting_nullable",
                uncontracted_external_call_records_candidate_without_promoting_nullable as fn(),
            ),
            (
                "unchecked_nullable_pointer_to_declared_nonnull_contract_stays_non_safe",
                unchecked_nullable_pointer_to_declared_nonnull_contract_stays_non_safe as fn(),
            ),
            (
                "unchecked_nullable_pointer_to_declared_clause_or_in_unit_helper_stays_non_safe",
                unchecked_nullable_pointer_to_declared_clause_or_in_unit_helper_stays_non_safe
                    as fn(),
            ),
            (
                "null_checked_pointer_to_declared_nonnull_contract_certifies_safe",
                null_checked_pointer_to_declared_nonnull_contract_certifies_safe as fn(),
            ),
            (
                "null_checked_pointer_to_declared_clause_and_in_unit_helper_certifies_safe",
                null_checked_pointer_to_declared_clause_and_in_unit_helper_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/null_clause_coverage.verdicts.lock"));
}
