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

//! Card `W44-CALLEE-NO-CORPUS-BODY`:
//! A callee with no definition body in the calling translation unit or any
//! pinned corpus unit (an `extern` prototype-only declaration) can never
//! receive a derived custody summary and can be decided **only** by an
//! explicit `.qv` resource contract.
//!
//! - Negative fail-closed controls (prototype-only uncontracted external
//!   callees, no `.qv` contract, no definition body):
//!   1. Statement position without tracked allocation (`void`, scalar, and
//!      pointer returns) stays `AnalysisStatus::Unknown`.
//!   2. Statement position with tracked allocation (`q_alloc`/`q_free`) stays
//!      `AnalysisStatus::Unknown`.
//!   3. Condition position without tracked allocation (scalar and pointer
//!      returns) stays `AnalysisStatus::Unknown`.
//!   4. Condition position with tracked allocation stays
//!      `AnalysisStatus::Unknown`.
//!   5. Return position without tracked allocation (scalar and pointer
//!      returns) stays `AnalysisStatus::Unknown`.
//!   6. Return position with tracked allocation stays
//!      `AnalysisStatus::Unknown`.
//! - Positive controls (same bodyless `extern` prototypes with explicit `.qv`
//!   resource contracts):
//!   7. Statement position (`void`, scalar, and owned-pointer returns, with
//!   and without tracked allocation) certifies `AnalysisStatus::Safe` with
//!   certificate recheck.
//!   8. Condition position (with and without tracked allocation) certifies
//!   `AnalysisStatus::Safe` with certificate recheck.
//!   9. Return position (scalar `None` return and pointer `Owned` return, with
//!   and without tracked allocation) certifies `AnalysisStatus::Safe` with
//!   certificate recheck.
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
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
extern void ext_no_body_void(void *p);
extern int ext_no_body_scalar(void *p);
extern void *ext_no_body_ptr(void *p);
extern void *ext_no_body_alloc(void);
";

const BASE_CONTRACTS_TEXT: &str = "\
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

const DECLARED_EXT_CONTRACTS_TEXT: &str = "\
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

extern fn ext_no_body_void(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn ext_no_body_scalar(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn ext_no_body_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};
";

fn load_contracts(text: &str) -> ResourceContracts {
    let files = BTreeMap::from([("callee_no_corpus_body.qv".to_owned(), text.to_owned())]);
    load_resource_contract_sources(&files).expect("synthetic .qv resource contracts load")
}

fn base_contracts() -> ResourceContracts {
    load_contracts(BASE_CONTRACTS_TEXT)
}

fn declared_contracts() -> ResourceContracts {
    load_contracts(DECLARED_EXT_CONTRACTS_TEXT)
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent callee-no-corpus-body test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn has_uncontracted_call(&self, callee: &str) -> bool {
        let named = format!("call to uncontracted function `{callee}`");
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description == &named || description.starts_with(&named)
            )
        })
    }

    fn has_unsupported_refusal(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Unsupported { .. }))
    }
}

fn run_subject(source: &str, contracts: &ResourceContracts) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        contracts,
        "contracts: the case's own set",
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
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        status: subject.status,
        diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: statement position
// ---------------------------------------------------------------------------

#[test]
fn bodyless_uncontracted_statement_calls_without_tracked_alloc_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (callee, source) in [
        (
            "ext_no_body_void",
            "void subject(void *p) {\n    ext_no_body_void(p);\n}",
        ),
        (
            "ext_no_body_scalar",
            "int subject(void *p) {\n    int r = ext_no_body_scalar(p);\n    return r;\n}",
        ),
        (
            "ext_no_body_ptr",
            "void subject(void *p) {\n    void *q = ext_no_body_ptr(p);\n    (void)q;\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "statement call to bodyless uncontracted `{callee}` must stay Unknown: {run:?}"
        );
        assert!(
            run.has_uncontracted_call(callee),
            "expected uncontracted-call refusal for `{callee}`: {run:?}"
        );
    }
}

#[test]
fn bodyless_uncontracted_statement_calls_with_tracked_alloc_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (callee, source) in [
        (
            "ext_no_body_void",
            "void subject(void) {\n    void *p = q_alloc();\n    ext_no_body_void(p);\n    q_free(p);\n}",
        ),
        (
            "ext_no_body_scalar",
            "int subject(void) {\n    void *p = q_alloc();\n    int r = ext_no_body_scalar(p);\n    q_free(p);\n    return r;\n}",
        ),
        (
            "ext_no_body_ptr",
            "void subject(void) {\n    void *p = q_alloc();\n    void *q = ext_no_body_ptr(p);\n    (void)q;\n    q_free(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "statement call to bodyless uncontracted `{callee}` with tracked alloc must stay Unknown: {run:?}"
        );
        assert!(
            run.has_uncontracted_call(callee),
            "expected uncontracted-call refusal for `{callee}`: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: condition position
// ---------------------------------------------------------------------------

#[test]
fn bodyless_uncontracted_condition_calls_without_tracked_alloc_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "scalar condition",
            "int subject(void *p) {\n    if (ext_no_body_scalar(p)) {\n        return 1;\n    }\n    return 0;\n}",
        ),
        (
            "pointer condition",
            "int subject(void *p) {\n    if (ext_no_body_ptr(p) != (void *)0) {\n        return 1;\n    }\n    return 0;\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} calling bodyless uncontracted callee must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "expected unsupported refusal for {label}: {run:?}"
        );
    }
}

#[test]
fn bodyless_uncontracted_condition_calls_with_tracked_alloc_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    let source = "\
int subject(void) {
    void *p = q_alloc();
    if (ext_no_body_scalar(p)) {
        q_free(p);
        return 1;
    }
    q_free(p);
    return 0;
}
";
    let run = run_subject(source, &contracts);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "condition call to bodyless uncontracted callee with tracked alloc must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported_refusal(),
        "expected unsupported refusal for condition call with tracked alloc: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: return position
// ---------------------------------------------------------------------------

#[test]
fn bodyless_uncontracted_return_calls_without_tracked_alloc_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "scalar return",
            "int subject(void *p) {\n    return ext_no_body_scalar(p);\n}",
        ),
        (
            "pointer return",
            "void *subject(void *p) {\n    return ext_no_body_ptr(p);\n}",
        ),
        (
            "alloc pointer return",
            "void *subject(void) {\n    return ext_no_body_alloc();\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} calling bodyless uncontracted callee must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "expected unsupported refusal for {label}: {run:?}"
        );
    }
}

#[test]
fn bodyless_uncontracted_return_calls_with_tracked_alloc_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    let source = "\
void *subject(void) {
    void *p = q_alloc();
    q_free(p);
    return ext_no_body_alloc();
}
";
    let run = run_subject(source, &contracts);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "return call to bodyless uncontracted callee with tracked alloc must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported_refusal(),
        "expected unsupported refusal for return call with tracked alloc: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls: explicit `.qv` contracts for the same bodyless callees
// ---------------------------------------------------------------------------

#[test]
fn bodyless_declared_qv_statement_calls_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = declared_contracts();
    for (label, source) in [
        (
            "void and scalar without tracked alloc",
            "int subject(void *p) {\n    ext_no_body_void(p);\n    int r = ext_no_body_scalar(p);\n    return r;\n}",
        ),
        (
            "void and scalar with tracked alloc",
            "int subject(void) {\n    void *p = q_alloc();\n    ext_no_body_void(p);\n    int r = ext_no_body_scalar(p);\n    q_free(p);\n    return r;\n}",
        ),
        (
            "owned alloc pointer statement",
            "void subject(void) {\n    void *p = ext_no_body_alloc();\n    ext_no_body_void(p);\n    q_free(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "{label} with explicit .qv contract must certify Safe: {run:?}"
        );
        assert!(
            run.diagnostics.is_empty(),
            "{label} must have no diagnostics: {run:?}"
        );
    }
}

#[test]
fn bodyless_declared_qv_condition_calls_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = declared_contracts();
    for (label, source) in [
        (
            "condition without tracked alloc",
            "int subject(void *p) {\n    if (ext_no_body_scalar(p)) {\n        return 1;\n    }\n    return 0;\n}",
        ),
        (
            "condition with tracked alloc",
            "int subject(void) {\n    void *p = q_alloc();\n    if (ext_no_body_scalar(p)) {\n        q_free(p);\n        return 1;\n    }\n    q_free(p);\n    return 0;\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "{label} with explicit .qv contract must certify Safe: {run:?}"
        );
        assert!(
            run.diagnostics.is_empty(),
            "{label} must have no diagnostics: {run:?}"
        );
    }
}

#[test]
fn bodyless_declared_qv_return_calls_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = declared_contracts();
    for (label, source) in [
        (
            "scalar return without tracked alloc",
            "int subject(void *p) {\n    return ext_no_body_scalar(p);\n}",
        ),
        (
            "owned pointer return without prior alloc",
            "void *subject(void) {\n    return ext_no_body_alloc();\n}",
        ),
        (
            "owned pointer return after tracked alloc release",
            "void *subject(void) {\n    void *p = q_alloc();\n    q_free(p);\n    return ext_no_body_alloc();\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "{label} with explicit .qv contract must certify Safe: {run:?}"
        );
        assert!(
            run.diagnostics.is_empty(),
            "{label} must have no diagnostics: {run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/callee_no_corpus_body.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callee_no_corpus_body",
        "subject",
        "callee_no_corpus_body",
        &verdict_lock::canonical_contracts_sha256(&[
            ("callee_no_corpus_body.qv", BASE_CONTRACTS_TEXT),
            (
                "callee_no_corpus_body.declared_ext_contracts_text.qv",
                DECLARED_EXT_CONTRACTS_TEXT,
            ),
        ]),
        &[
            (
                "bodyless_uncontracted_statement_calls_without_tracked_alloc_stay_unknown",
                bodyless_uncontracted_statement_calls_without_tracked_alloc_stay_unknown as fn(),
            ),
            (
                "bodyless_uncontracted_statement_calls_with_tracked_alloc_stay_unknown",
                bodyless_uncontracted_statement_calls_with_tracked_alloc_stay_unknown as fn(),
            ),
            (
                "bodyless_uncontracted_condition_calls_without_tracked_alloc_stay_unknown",
                bodyless_uncontracted_condition_calls_without_tracked_alloc_stay_unknown as fn(),
            ),
            (
                "bodyless_uncontracted_condition_calls_with_tracked_alloc_stay_unknown",
                bodyless_uncontracted_condition_calls_with_tracked_alloc_stay_unknown as fn(),
            ),
            (
                "bodyless_uncontracted_return_calls_without_tracked_alloc_stay_unknown",
                bodyless_uncontracted_return_calls_without_tracked_alloc_stay_unknown as fn(),
            ),
            (
                "bodyless_uncontracted_return_calls_with_tracked_alloc_stay_unknown",
                bodyless_uncontracted_return_calls_with_tracked_alloc_stay_unknown as fn(),
            ),
            (
                "bodyless_declared_qv_statement_calls_certify_safe",
                bodyless_declared_qv_statement_calls_certify_safe as fn(),
            ),
            (
                "bodyless_declared_qv_condition_calls_certify_safe",
                bodyless_declared_qv_condition_calls_certify_safe as fn(),
            ),
            (
                "bodyless_declared_qv_return_calls_certify_safe",
                bodyless_declared_qv_return_calls_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/callee_no_corpus_body.verdicts.lock"));
}
