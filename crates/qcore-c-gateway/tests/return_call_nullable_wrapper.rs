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

//! Card `RETURN-CALL-NULLABLE-WRAPPER`:
//! an allocator wrapper that may return `NULL` — directly on an error path or
//! by forwarding a nullable allocator callee — must fail closed (`Unknown`,
//! never `Safe`) when checked against `resource_return_owned(nonnull)` (or
//! contract-free when another refusal prevents summary validation), while the
//! same clean wrapper certifies `Safe` against `resource_return_owned(nullable)`.
//!
//! - Negative fail-closed controls:
//!   1. Wrapper forwarding `q_alloc_nullable(n)` under
//!      `resource_return_owned(nonnull)` stays `Unknown`.
//!   2. Wrapper returning `(void *)0` on an error branch and `q_alloc_nonnull(n)`
//!      on the normal path under `resource_return_owned(nonnull)` stays `Unknown`
//!      with `SummaryConflict`.
//!   3. Wrapper initializing a local to `(void *)0`, conditionally assigning
//!      `q_alloc_nonnull(n)`, and returning the local under
//!      `resource_return_owned(nonnull)` stays `Unknown`.
//!   4. Wrapper returning `(void *)0` on an error branch and forwarding
//!      `q_alloc_nullable(n)` on the normal path under
//!      `resource_return_owned(nonnull)` stays `Unknown`.
//!   5. Uncontracted wrapper with a prior uncontracted-callee refusal that
//!      forwards `q_alloc_nullable(n)` (the §5.3.1 corpus shape) stays `Unknown`
//!      and accuses the nullable return on `__qcore_returned_value`.
//! - Positive controls:
//!   6. Same wrappers (1–4) checked against `resource_return_owned(nullable)`
//!   certify `Safe` with zero diagnostics and passing certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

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
void *q_alloc_nonnull(size_t n);
void *q_alloc_nullable(size_t n);
int z_uncontracted_check(int ok);
";

const BASE_CALLEE_CONTRACTS: &str = "\
module contract;

extern fn q_alloc_nonnull(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_alloc_nullable(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

fn load_contracts(extra_subject_contract: &str) -> ResourceContracts {
    let text = format!("{BASE_CALLEE_CONTRACTS}\n{extra_subject_contract}\n");
    let files = BTreeMap::from([("return_call_nullable_wrapper.qv".to_owned(), text)]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent return-call-nullable-wrapper test: {reason}");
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
    fn has_summary_conflict(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::SummaryConflict { .. }))
    }

    fn has_nullable_return_refusal(&self, place: &str) -> bool {
        self.diagnostics.iter().any(|kind| match kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                description.contains(place)
                    && (description.contains("possibly-null resource")
                        || description.contains("nullable resource"))
            }
            _ => false,
        })
    }
}

fn run_subject(source: &str, subject_contract: &str) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &load_contracts(subject_contract),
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

const SUBJECT_1ARG_NONNULL: &str = "\
extern fn subject(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};
";

const SUBJECT_1ARG_NULLABLE: &str = "\
extern fn subject(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

const SUBJECT_2ARG_NONNULL: &str = "\
extern fn subject(ok: i32, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ok);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};
";

const SUBJECT_2ARG_NULLABLE: &str = "\
extern fn subject(ok: i32, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ok);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

const FORWARD_NULLABLE_BODY: &str = "\
void *subject(size_t n) {
    return q_alloc_nullable(n);
}
";

const DIRECT_NULL_ON_ERROR_BODY: &str = "\
void *subject(int ok, size_t n) {
    if (!ok) {
        return (void *)0;
    }
    return q_alloc_nonnull(n);
}
";

const LOCAL_NULL_ON_ERROR_BODY: &str = "\
void *subject(int ok, size_t n) {
    void *p = (void *)0;
    if (ok) {
        p = q_alloc_nonnull(n);
    }
    return p;
}
";

const NULL_ON_ERROR_AND_NULLABLE_CALLEE_BODY: &str = "\
void *subject(int ok, size_t n) {
    if (!ok) {
        return (void *)0;
    }
    return q_alloc_nullable(n);
}
";

// ---------------------------------------------------------------------------
// Negative fail-closed controls: wrappers returning NULL (directly or via a
// nullable callee) must stay Unknown against resource_return_owned(nonnull)
// ---------------------------------------------------------------------------

#[test]
fn forward_nullable_allocator_under_nonnull_contract_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(FORWARD_NULLABLE_BODY, SUBJECT_1ARG_NONNULL);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "wrapper forwarding a nullable allocator must stay Unknown under nonnull: {run:?}"
    );
    assert!(
        run.has_nullable_return_refusal("__qcore_returned_value") || run.has_summary_conflict(),
        "expected nullable-return refusal or SummaryConflict under nonnull: {run:?}"
    );
}

#[test]
fn direct_null_on_error_path_under_nonnull_contract_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(DIRECT_NULL_ON_ERROR_BODY, SUBJECT_2ARG_NONNULL);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "wrapper returning NULL on an error path must stay Unknown under nonnull: {run:?}"
    );
    assert!(
        run.has_summary_conflict(),
        "wrapper returning NULL on error must record SummaryConflict against nonnull: {run:?}"
    );
}

#[test]
fn local_initialized_null_on_error_path_under_nonnull_contract_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(LOCAL_NULL_ON_ERROR_BODY, SUBJECT_2ARG_NONNULL);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "wrapper returning a possibly-null local must stay Unknown under nonnull: {run:?}"
    );
    assert!(
        run.has_nullable_return_refusal("p") || run.has_summary_conflict(),
        "expected nullable-return refusal on `p` or SummaryConflict under nonnull: {run:?}"
    );
}

#[test]
fn null_on_error_and_nullable_callee_under_nonnull_contract_stays_unknown() {
    if !clang_available() {
        return;
    }
    let run = run_subject(NULL_ON_ERROR_AND_NULLABLE_CALLEE_BODY, SUBJECT_2ARG_NONNULL);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "wrapper returning NULL on error and forwarding nullable callee must stay Unknown under nonnull: {run:?}"
    );
    assert!(
        run.has_nullable_return_refusal("__qcore_returned_value") || run.has_summary_conflict(),
        "expected nullable-return refusal or SummaryConflict under nonnull: {run:?}"
    );
}

#[test]
fn uncontracted_nullable_wrapper_with_prior_refusal_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void *subject(int ok, size_t n) {
    if (z_uncontracted_check(ok) == 0) {
        return (void *)0;
    }
    return q_alloc_nullable(n);
}
";
    let run = run_subject(source, "");
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted nullable wrapper with prior refusal must stay Unknown: {run:?}"
    );
    assert!(
        run.has_nullable_return_refusal("__qcore_returned_value"),
        "expected nullable-return refusal on `__qcore_returned_value`: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: the same clean wrappers certify Safe against
// resource_return_owned(nullable)
// ---------------------------------------------------------------------------

#[test]
fn forward_nullable_allocator_under_nullable_contract_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(FORWARD_NULLABLE_BODY, SUBJECT_1ARG_NULLABLE);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "wrapper forwarding a nullable allocator must certify Safe under nullable: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe nullable wrapper must carry zero diagnostics: {run:?}"
    );
}

#[test]
fn direct_null_on_error_path_under_nullable_contract_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(DIRECT_NULL_ON_ERROR_BODY, SUBJECT_2ARG_NULLABLE);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "wrapper returning NULL on error path must certify Safe under nullable: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe nullable wrapper must carry zero diagnostics: {run:?}"
    );
}

#[test]
fn local_initialized_null_on_error_path_under_nullable_contract_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(LOCAL_NULL_ON_ERROR_BODY, SUBJECT_2ARG_NULLABLE);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "wrapper returning possibly-null local must certify Safe under nullable: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe nullable wrapper must carry zero diagnostics: {run:?}"
    );
}

#[test]
fn null_on_error_and_nullable_callee_under_nullable_contract_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        NULL_ON_ERROR_AND_NULLABLE_CALLEE_BODY,
        SUBJECT_2ARG_NULLABLE,
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "wrapper returning NULL on error and forwarding nullable callee must certify Safe under nullable: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe nullable wrapper must carry zero diagnostics: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_call_nullable_wrapper.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_call_nullable_wrapper",
        "subject",
        "return_call_nullable_wrapper",
        &verdict_lock::canonical_contracts_sha256(&[(
            "return_call_nullable_wrapper.qv",
            BASE_CALLEE_CONTRACTS,
        )]),
        &[
            (
                "forward_nullable_allocator_under_nonnull_contract_stays_unknown",
                forward_nullable_allocator_under_nonnull_contract_stays_unknown as fn(),
            ),
            (
                "direct_null_on_error_path_under_nonnull_contract_stays_unknown",
                direct_null_on_error_path_under_nonnull_contract_stays_unknown as fn(),
            ),
            (
                "local_initialized_null_on_error_path_under_nonnull_contract_stays_unknown",
                local_initialized_null_on_error_path_under_nonnull_contract_stays_unknown as fn(),
            ),
            (
                "null_on_error_and_nullable_callee_under_nonnull_contract_stays_unknown",
                null_on_error_and_nullable_callee_under_nonnull_contract_stays_unknown as fn(),
            ),
            (
                "uncontracted_nullable_wrapper_with_prior_refusal_stays_unknown",
                uncontracted_nullable_wrapper_with_prior_refusal_stays_unknown as fn(),
            ),
            (
                "forward_nullable_allocator_under_nullable_contract_certifies_safe",
                forward_nullable_allocator_under_nullable_contract_certifies_safe as fn(),
            ),
            (
                "direct_null_on_error_path_under_nullable_contract_certifies_safe",
                direct_null_on_error_path_under_nullable_contract_certifies_safe as fn(),
            ),
            (
                "local_initialized_null_on_error_path_under_nullable_contract_certifies_safe",
                local_initialized_null_on_error_path_under_nullable_contract_certifies_safe
                    as fn(),
            ),
            (
                "null_on_error_and_nullable_callee_under_nullable_contract_certifies_safe",
                null_on_error_and_nullable_callee_under_nullable_contract_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_call_nullable_wrapper.verdicts.lock"
    ));
}
