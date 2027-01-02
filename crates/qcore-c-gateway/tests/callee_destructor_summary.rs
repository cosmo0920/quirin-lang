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

//! Card `W44-CALLEE-DESTRUCTOR-SUMMARY`:
//! no `releases-its-formal` (`Released`) destructor summary is admitted for a
//! local destructor whose body is not fully modeled or does not release its
//! formal on every reachable exit. Every such destructor publishes no summary,
//! so its caller stays `Unknown` (never `Safe`) with an uncontracted-call
//! refusal. Conversely, a fully modeled clean local `static` destructor that
//! releases its formal `p` via `q_free(p)` (unconditionally or under a null
//! guard) publishes a validated `Released` summary and certifies its caller
//! `Safe` with certificate recheck.
//!
//! - Negative fail-closed controls:
//!   1. Local destructor with an uncontracted call (`opaque_ext(p)`) before
//!      `q_free(p)` publishes no summary; caller `subject` stays `Unknown`.
//!   2. Local destructor with inline `__asm__` before `q_free(p)` publishes no
//!      summary; caller `subject` stays `Unknown`.
//!   3. Local destructor with conditional skip of `q_free(p)` (`if (flag != 0)`)
//!      publishes no summary; caller `subject` stays `Unknown`.
//!   4. Local destructor with an uncontracted call after `q_free(p)` publishes
//!      no summary; caller `subject` stays `Unknown`.
//! - Positive controls:
//!   5. Fully modeled clean local `static` destructor releasing `p` via
//!   `q_free(p)` publishes `Released { nullable: false }` and certifies
//!   caller `subject` `Safe` with certificate recheck.
//!   6. Fully modeled clean null-guarded local `static` destructor
//!   (`if (p != (void *)0) { q_free(p); }`) publishes
//!   `Released { nullable: true }` and certifies caller `subject` `Safe`
//!   with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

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
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "callee_destructor_summary.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent callee-destructor-summary test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    subject_status: AnalysisStatus,
    subject_diagnostics: Vec<LegacyDiagnosticKind>,
    destructor_status: Option<AnalysisStatus>,
    destructor_call_contracts: Vec<(Vec<ResourceParameterMode>, ResourceReturnMode)>,
}

impl SubjectRun {
    fn has_uncontracted_refusal(&self, callee: &str) -> bool {
        let expected = format!("call to uncontracted function `{callee}`");
        self.subject_diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == &expected)
        })
    }
}

fn run_subject(source: &str, destructor_name: &str) -> SubjectRun {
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
    let destructor_status = summary
        .functions
        .get(destructor_name)
        .map(|func| func.status);
    let destructor_call_contracts = subject
        .cfg
        .nodes
        .iter()
        .filter_map(|node| match &node.instruction {
            LegacyInstruction::ContractCall {
                function, contract, ..
            } if function == destructor_name => {
                Some((contract.parameters.clone(), contract.result))
            }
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
        destructor_status,
        destructor_call_contracts,
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: unmodeled or inconsistent local destructors
// publish NO `Released` summary and keep their caller non-Safe (`Unknown`)
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_call_before_free_publishes_no_destructor_summary() {
    if !clang_available() {
        return;
    }
    let source = "\
static void local_destroy(void *p) {
    opaque_ext(p);
    q_free(p);
}

void subject(void) {
    void *p = q_alloc();
    local_destroy(p);
}
";
    let run = run_subject(source, "local_destroy");
    assert_eq!(
        run.destructor_status,
        Some(AnalysisStatus::Unknown),
        "destructor with uncontracted call before q_free must be Unknown: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of unmodeled destructor must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("local_destroy"),
        "caller must record uncontracted-call refusal for local_destroy: {run:?}"
    );
    assert!(
        run.destructor_call_contracts.is_empty(),
        "unmodeled destructor must publish no summary contract: {run:?}"
    );
}

#[test]
fn inline_asm_before_free_publishes_no_destructor_summary() {
    if !clang_available() {
        return;
    }
    let source = "\
static void local_destroy(void *p) {
    __asm__ volatile(\"\");
    q_free(p);
}

void subject(void) {
    void *p = q_alloc();
    local_destroy(p);
}
";
    let run = run_subject(source, "local_destroy");
    assert_eq!(
        run.destructor_status,
        Some(AnalysisStatus::Unknown),
        "destructor with inline __asm__ before q_free must be Unknown: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of inline-asm destructor must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("local_destroy"),
        "caller must record uncontracted-call refusal for local_destroy: {run:?}"
    );
    assert!(
        run.destructor_call_contracts.is_empty(),
        "inline-asm destructor must publish no summary contract: {run:?}"
    );
}

#[test]
fn conditional_skip_of_free_publishes_no_destructor_summary() {
    if !clang_available() {
        return;
    }
    let source = "\
static void local_destroy(void *p, int flag) {
    if (flag != 0) {
        q_free(p);
    }
}

void subject(int flag) {
    void *p = q_alloc();
    local_destroy(p, flag);
}
";
    let run = run_subject(source, "local_destroy");
    assert_ne!(
        run.destructor_status,
        Some(AnalysisStatus::Safe),
        "conditional-skip destructor must not certify Safe without a summary: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of conditional-skip destructor must stay Unknown (never Safe): {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("local_destroy"),
        "caller must record uncontracted-call refusal for local_destroy: {run:?}"
    );
    assert!(
        run.destructor_call_contracts.is_empty(),
        "conditional-skip destructor must publish no summary contract: {run:?}"
    );
}

#[test]
fn uncontracted_call_after_free_publishes_no_destructor_summary() {
    if !clang_available() {
        return;
    }
    let source = "\
static void local_destroy(void *p) {
    q_free(p);
    opaque_ext((void *)0);
}

void subject(void) {
    void *p = q_alloc();
    local_destroy(p);
}
";
    let run = run_subject(source, "local_destroy");
    assert_eq!(
        run.destructor_status,
        Some(AnalysisStatus::Unknown),
        "destructor with uncontracted call after q_free must be Unknown: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Unknown,
        "caller of destructor with trailing uncontracted call must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_refusal("local_destroy"),
        "caller must record uncontracted-call refusal for local_destroy: {run:?}"
    );
    assert!(
        run.destructor_call_contracts.is_empty(),
        "destructor with trailing uncontracted call must publish no summary contract: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: fully modeled clean local static destructors publish
// a validated `Released` summary and certify their caller Safe
// ---------------------------------------------------------------------------

#[test]
fn clean_static_destructor_certifies_caller_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static void local_destroy(void *p) {
    q_free(p);
}

void subject(void) {
    void *p = q_alloc();
    local_destroy(p);
}
";
    let run = run_subject(source, "local_destroy");
    assert_eq!(
        run.destructor_status,
        Some(AnalysisStatus::Safe),
        "clean local static destructor must validate Safe: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Safe,
        "caller of clean local static destructor must certify Safe: {run:?}"
    );
    assert!(
        run.subject_diagnostics.is_empty(),
        "Safe caller must have zero diagnostics: {run:?}"
    );
    assert_eq!(
        run.destructor_call_contracts,
        vec![(
            vec![ResourceParameterMode::Released { nullable: false }],
            ResourceReturnMode::None,
        )],
        "clean local static destructor must publish Released(nonnull)/None: {run:?}"
    );
}

#[test]
fn clean_null_guarded_static_destructor_certifies_caller_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static void local_destroy(void *p) {
    if (p != (void *)0) {
        q_free(p);
    }
}

void subject(void) {
    void *p = q_alloc();
    local_destroy(p);
}
";
    let run = run_subject(source, "local_destroy");
    assert_eq!(
        run.destructor_status,
        Some(AnalysisStatus::Safe),
        "clean null-guarded local static destructor must validate Safe: {run:?}"
    );
    assert_eq!(
        run.subject_status,
        AnalysisStatus::Safe,
        "caller of clean null-guarded local static destructor must certify Safe: {run:?}"
    );
    assert!(
        run.subject_diagnostics.is_empty(),
        "Safe caller must have zero diagnostics: {run:?}"
    );
    assert_eq!(
        run.destructor_call_contracts,
        vec![(
            vec![ResourceParameterMode::Released { nullable: true }],
            ResourceReturnMode::None,
        )],
        "clean null-guarded static destructor must publish Released(nullable)/None: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/callee_destructor_summary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callee_destructor_summary",
        "subject",
        "callee_destructor_summary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callee_destructor_summary.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_call_before_free_publishes_no_destructor_summary",
                uncontracted_call_before_free_publishes_no_destructor_summary as fn(),
            ),
            (
                "inline_asm_before_free_publishes_no_destructor_summary",
                inline_asm_before_free_publishes_no_destructor_summary as fn(),
            ),
            (
                "conditional_skip_of_free_publishes_no_destructor_summary",
                conditional_skip_of_free_publishes_no_destructor_summary as fn(),
            ),
            (
                "uncontracted_call_after_free_publishes_no_destructor_summary",
                uncontracted_call_after_free_publishes_no_destructor_summary as fn(),
            ),
            (
                "clean_static_destructor_certifies_caller_safe",
                clean_static_destructor_certifies_caller_safe as fn(),
            ),
            (
                "clean_null_guarded_static_destructor_certifies_caller_safe",
                clean_null_guarded_static_destructor_certifies_caller_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callee_destructor_summary.verdicts.lock"
    ));
}
