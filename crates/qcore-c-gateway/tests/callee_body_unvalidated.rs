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

//! Card `W44-CALLEE-BODY-DOES-NOT-VALIDATE`:
//! a local helper whose own body does not validate (`Unknown` due to an
//! uncontracted call or inline assembly, or `Unsafe` due to a resource leak or
//! double release) must yield NO summary to its callers, so every caller
//! invoking it stays `Unknown` (never `Safe`), while a clean validated local
//! helper publishes its `Borrowed` summary and its caller certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Local helper with an uncontracted call (`opaque_ext(p)`) validates
//!      `Unknown` and publishes no summary; caller `subject(void *p)` stays
//!      `Unknown` (never `Safe`) with an uncontracted-call refusal.
//!   2. Local helper with inline `__asm__` validates `Unknown` and publishes
//!      no summary; caller `subject(void *p)` stays `Unknown` (never `Safe`).
//!   3. Local helper with a resource leak (`q_alloc()` without release)
//!      validates `Unsafe` and publishes no summary; caller `subject(void *p)`
//!      stays `Unknown` (never `Safe`).
//!   4. Local helper with a double release (`q_free(q); q_free(q);`) validates
//!      `Unsafe` and publishes no summary; caller `subject(void *p)` stays
//!      `Unknown` (never `Safe`).
//! - Positive control:
//!   5. Clean local helper (`static void clean_helper(void *p) { r_borrow_code(p); }`)
//!   publishes a `Borrowed` summary and its caller `subject(void *p)`
//!   certifies `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyInstruction, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
void opaque_ext(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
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

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "callee_body_unvalidated.qcore".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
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
            eprintln!("skipping Clang-dependent callee-body-unvalidated test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    subject_status: AnalysisStatus,
    subject_diagnostics: Vec<LegacyDiagnosticKind>,
    helper_status: Option<AnalysisStatus>,
    helper_call_contracts: Vec<(Vec<ResourceParameterMode>, ResourceReturnMode)>,
}

impl SubjectRun {
    fn has_uncontracted_refusal(&self, callee: &str) -> bool {
        let expected = format!("call to uncontracted function `{callee}`");
        self.subject_diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == &expected)
        })
    }
}

fn run_subject(source: &str, helper_name: &str) -> SubjectRun {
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
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    let helper_status = summary.functions.get(helper_name).map(|func| func.status);
    let helper_call_contracts = subject
        .cfg
        .nodes
        .iter()
        .filter_map(|node| match &node.instruction {
            LegacyInstruction::ContractCall {
                function, contract, ..
            } if function == helper_name => Some((contract.parameters.clone(), contract.result)),
            _ => None,
        })
        .collect();
    SubjectRun {
        subject_status: subject.status,
        subject_diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
        helper_status,
        helper_call_contracts,
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: unvalidated local helpers publish NO summary
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_call_helper_publishes_no_summary_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void helper(void *p) {
    opaque_ext(p);
}

void subject(void *p) {
    helper(p);
}
";
    let run = run_subject(source, "helper");
    assert_eq!(
        run.helper_status,
        Some(AnalysisStatus::Unknown),
        "helper with uncontracted call must be Unknown: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of Unknown helper must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.helper_call_contracts.is_empty(),
        "Unknown helper must not publish a summary to its caller: {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("helper"),
        "caller must report uncontracted call to `helper`: {run:?}"
    );
}

#[test]
fn inline_asm_helper_publishes_no_summary_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void helper(void *p) {
    r_borrow_code(p);
    __asm__ volatile(\"\");
}

void subject(void *p) {
    helper(p);
}
";
    let run = run_subject(source, "helper");
    assert_eq!(
        run.helper_status,
        Some(AnalysisStatus::Unknown),
        "helper with inline __asm__ must be Unknown: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of inline-asm helper must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.helper_call_contracts.is_empty(),
        "inline-asm helper must not publish a summary to its caller: {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("helper"),
        "caller must report uncontracted call to `helper`: {run:?}"
    );
}

#[test]
fn leaking_helper_publishes_no_summary_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void helper(void *p) {
    void *q = q_alloc();
    r_borrow_code(q);
    r_borrow_code(p);
}

void subject(void *p) {
    helper(p);
}
";
    let run = run_subject(source, "helper");
    assert_eq!(
        run.helper_status,
        Some(AnalysisStatus::Unsafe),
        "helper with a resource leak must be Unsafe: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of leaking Unsafe helper must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.helper_call_contracts.is_empty(),
        "leaking helper must not publish a summary to its caller: {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("helper"),
        "caller must report uncontracted call to `helper`: {run:?}"
    );
}

#[test]
fn double_release_helper_publishes_no_summary_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void helper(void *p) {
    void *q = q_alloc();
    q_free(q);
    q_free(q);
    r_borrow_code(p);
}

void subject(void *p) {
    helper(p);
}
";
    let run = run_subject(source, "helper");
    assert_eq!(
        run.helper_status,
        Some(AnalysisStatus::Unsafe),
        "helper with a double release must be Unsafe: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of double-releasing Unsafe helper must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.helper_call_contracts.is_empty(),
        "double-releasing helper must not publish a summary to its caller: {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("helper"),
        "caller must report uncontracted call to `helper`: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive control: clean validated local helper publishes a Borrowed summary
// ---------------------------------------------------------------------------

#[test]
fn clean_helper_publishes_borrowed_summary_caller_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static void clean_helper(void *p) {
    r_borrow_code(p);
}

void subject(void *p) {
    clean_helper(p);
}
";
    let run = run_subject(source, "clean_helper");
    assert_eq!(
        run.helper_status,
        Some(AnalysisStatus::Safe),
        "clean local helper must validate Safe: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Safe,
        "caller of clean validated helper must certify Safe: {run:?}"
    );
    assert_eq!(
        run.helper_call_contracts,
        vec![(
            vec![ResourceParameterMode::Borrowed],
            ResourceReturnMode::None
        )],
        "clean local helper must publish a Borrowed/None summary: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/callee_body_unvalidated.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callee_body_unvalidated",
        "subject",
        "callee_body_unvalidated",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callee_body_unvalidated.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_call_helper_publishes_no_summary_caller_stays_unknown",
                uncontracted_call_helper_publishes_no_summary_caller_stays_unknown as fn(),
            ),
            (
                "inline_asm_helper_publishes_no_summary_caller_stays_unknown",
                inline_asm_helper_publishes_no_summary_caller_stays_unknown as fn(),
            ),
            (
                "leaking_helper_publishes_no_summary_caller_stays_unknown",
                leaking_helper_publishes_no_summary_caller_stays_unknown as fn(),
            ),
            (
                "double_release_helper_publishes_no_summary_caller_stays_unknown",
                double_release_helper_publishes_no_summary_caller_stays_unknown as fn(),
            ),
            (
                "clean_helper_publishes_borrowed_summary_caller_certifies_safe",
                clean_helper_publishes_borrowed_summary_caller_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/callee_body_unvalidated.verdicts.lock"));
}
