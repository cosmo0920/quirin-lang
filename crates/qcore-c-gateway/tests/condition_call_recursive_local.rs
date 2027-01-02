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

//! Card `W44-CONDITION-CALL-RECURSIVE-LOCAL`:
//! a controlling expression (`if` / `while`) calling a locally defined callee
//! in the enclosing function's own recursive component (direct self-recursion
//! or mutual recursion, with or without tracked pointer resources) must remain
//! refused fail-closed (`Unknown`, never `Safe`), whereas an acyclic locally
//! defined static helper that validates and publishes a resource-free summary
//! is admitted in branch and loop conditions and allows its caller to certify
//! `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Direct self-recursion in an `if` condition stays `Unknown` with the
//!      branch-condition refusal and no desugared self-call.
//!   2. Direct self-recursion in a `while` condition stays `Unknown` with the
//!      loop-condition refusal and no desugared self-call.
//!   3. Mutual recursion (`mut_a` calling `mut_b` in an `if` condition while
//!      `mut_b` calls `mut_a`) stays `Unknown` with the branch-condition
//!      refusal and no desugared call to `mut_b`.
//!   4. Recursive local helper passing a tracked pointer actual (`rec_ptr(p, n - 1)`)
//!      in an `if` condition stays `Unknown` (and its caller `subject` stays
//!      `Unknown`, never `Safe`).
//! - Positive controls:
//!   5. Acyclic local static helper (`clean_helper(p)`) in an `if` condition
//!   publishes its validated `Borrowed`/`None` summary and allows `subject`
//!   to certify `Safe` with certificate recheck.
//!   6. Acyclic local static helper (`clean_helper(p)`) in a `while` condition
//!   publishes its validated `Borrowed`/`None` summary and allows `subject`
//!   to certify `Safe` with certificate recheck.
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

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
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

const BRANCH_REFUSAL: &str = "unmodeled call, aggregate or indirect access in branch condition";
const LOOP_REFUSAL: &str = "unmodeled call, aggregate or indirect access in loop condition";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "condition_call_recursive_local.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent condition-call-recursive-local test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct FunctionReport {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
    contract_calls: usize,
}

impl FunctionReport {
    fn has_unsupported(&self, expected: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == expected)
        })
    }
}

fn analyze_function(source: &str, entry: &str, inspected_fn: &str, callee: &str) -> FunctionReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &resource_contracts(),
        &format!("entry: {entry}"),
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
    let func = summary
        .functions
        .get(inspected_fn)
        .unwrap_or_else(|| panic!("`{inspected_fn}` projected: {outcome:?}"));
    let contract_calls = func
        .cfg
        .nodes
        .iter()
        .filter(|node| {
            matches!(
                &node.instruction,
                LegacyInstruction::ContractCall { function, .. } if function == callee
            )
        })
        .count();
    FunctionReport {
        status: func.status,
        diagnostics: func
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
        contract_calls,
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: same-component recursive callees stay refused
// ---------------------------------------------------------------------------

#[test]
fn direct_self_recursion_in_if_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static int self_rec_if(void *p, int n) {
    if (n <= 0) {
        return 0;
    }
    if (self_rec_if(p, n - 1)) {
        return 1;
    }
    return 0;
}
";
    let report = analyze_function(source, "self_rec_if", "self_rec_if", "self_rec_if");
    assert_eq!(
        report.status,
        AnalysisStatus::Unknown,
        "direct self-recursion in `if` condition must stay Unknown (never Safe): {report:?}"
    );
    assert!(
        report.has_unsupported(BRANCH_REFUSAL),
        "direct self-recursion in `if` condition must report branch refusal: {report:?}"
    );
    assert_eq!(
        report.contract_calls, 0,
        "recursive self-call in `if` condition must not be desugared into a ContractCall: {report:?}"
    );
}

#[test]
fn direct_self_recursion_in_while_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static int self_rec_while(void *p, int n) {
    if (n <= 0) {
        return 0;
    }
    while (self_rec_while(p, n - 1)) {
        return 1;
    }
    return 0;
}
";
    let report = analyze_function(source, "self_rec_while", "self_rec_while", "self_rec_while");
    assert_eq!(
        report.status,
        AnalysisStatus::Unknown,
        "direct self-recursion in `while` condition must stay Unknown (never Safe): {report:?}"
    );
    assert!(
        report.has_unsupported(LOOP_REFUSAL),
        "direct self-recursion in `while` condition must report loop refusal: {report:?}"
    );
    assert_eq!(
        report.contract_calls, 0,
        "recursive self-call in `while` condition must not be desugared into a ContractCall: {report:?}"
    );
}

#[test]
fn mutual_recursion_in_if_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static int mut_b(void *p, int n);

static int mut_a(void *p, int n) {
    if (n <= 0) {
        return 0;
    }
    if (mut_b(p, n - 1)) {
        return 1;
    }
    return 0;
}

static int mut_b(void *p, int n) {
    if (n <= 0) {
        return 0;
    }
    return mut_a(p, n - 1);
}
";
    let report = analyze_function(source, "mut_a", "mut_a", "mut_b");
    assert_eq!(
        report.status,
        AnalysisStatus::Unknown,
        "mutually recursive callee in `if` condition must stay Unknown (never Safe): {report:?}"
    );
    assert!(
        report.has_unsupported(BRANCH_REFUSAL),
        "mutually recursive callee in `if` condition must report branch refusal: {report:?}"
    );
    assert_eq!(
        report.contract_calls, 0,
        "mutually recursive callee in `if` condition must not be desugared into a ContractCall: {report:?}"
    );
}

#[test]
fn recursive_helper_with_tracked_pointer_actual_in_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static int rec_ptr(void *p, int n) {
    if (n <= 0) {
        int rc = r_borrow_code(p);
        return rc;
    }
    if (rec_ptr(p, n - 1)) {
        return 1;
    }
    return 0;
}

int subject(int n) {
    void *p = q_alloc();
    int r = rec_ptr(p, n);
    q_free(p);
    return r;
}
";
    let helper = analyze_function(source, "subject", "rec_ptr", "rec_ptr");
    assert_eq!(
        helper.status,
        AnalysisStatus::Unknown,
        "recursive helper with tracked pointer actual in `if` condition must stay Unknown: {helper:?}"
    );
    assert!(
        helper.has_unsupported(BRANCH_REFUSAL),
        "recursive helper with tracked pointer actual must report branch refusal: {helper:?}"
    );
    assert_eq!(
        helper.contract_calls, 0,
        "recursive call with tracked pointer actual must not desugar into a ContractCall: {helper:?}"
    );

    let caller = analyze_function(source, "subject", "subject", "rec_ptr");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller of refused recursive helper must stay Unknown (never Safe): {caller:?}"
    );
    assert_eq!(
        caller.contract_calls, 0,
        "refused recursive helper must publish no summary to its caller: {caller:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: acyclic local validated static helpers certify Safe
// ---------------------------------------------------------------------------

#[test]
fn acyclic_local_static_helper_in_if_condition_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static int clean_helper(void *p) {
    int rc = r_borrow_code(p);
    return rc;
}

int subject(void) {
    void *p = q_alloc();
    int out = 0;
    if (clean_helper(p)) {
        out = 1;
    }
    q_free(p);
    return out;
}
";
    let helper = analyze_function(source, "subject", "clean_helper", "r_borrow_code");
    assert_eq!(
        helper.status,
        AnalysisStatus::Safe,
        "acyclic local static helper must validate Safe: {helper:?}"
    );

    let caller = analyze_function(source, "subject", "subject", "clean_helper");
    assert_eq!(
        caller.status,
        AnalysisStatus::Safe,
        "caller invoking acyclic local static helper in `if` condition must certify Safe: {caller:?}"
    );
    assert_eq!(
        caller.contract_calls, 1,
        "acyclic local static helper in `if` condition must desugar to one ContractCall: {caller:?}"
    );
}

#[test]
fn acyclic_local_static_helper_in_while_condition_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static int clean_helper(void *p) {
    int rc = r_borrow_code(p);
    return rc;
}

void subject(void) {
    void *p = q_alloc();
    while (clean_helper(p)) {
    }
    q_free(p);
}
";
    let helper = analyze_function(source, "subject", "clean_helper", "r_borrow_code");
    assert_eq!(
        helper.status,
        AnalysisStatus::Safe,
        "acyclic local static helper must validate Safe: {helper:?}"
    );

    let caller = analyze_function(source, "subject", "subject", "clean_helper");
    assert_eq!(
        caller.status,
        AnalysisStatus::Safe,
        "caller invoking acyclic local static helper in `while` condition must certify Safe: {caller:?}"
    );
    assert_eq!(
        caller.contract_calls, 1,
        "acyclic local static helper in `while` condition must desugar to one ContractCall: {caller:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/condition_call_recursive_local.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_call_recursive_local",
        "per-case",
        "condition_call_recursive_local",
        &verdict_lock::canonical_contracts_sha256(&[(
            "condition_call_recursive_local.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "direct_self_recursion_in_if_condition_stays_unknown",
                direct_self_recursion_in_if_condition_stays_unknown as fn(),
            ),
            (
                "direct_self_recursion_in_while_condition_stays_unknown",
                direct_self_recursion_in_while_condition_stays_unknown as fn(),
            ),
            (
                "mutual_recursion_in_if_condition_stays_unknown",
                mutual_recursion_in_if_condition_stays_unknown as fn(),
            ),
            (
                "recursive_helper_with_tracked_pointer_actual_in_condition_stays_unknown",
                recursive_helper_with_tracked_pointer_actual_in_condition_stays_unknown as fn(),
            ),
            (
                "acyclic_local_static_helper_in_if_condition_certifies_safe",
                acyclic_local_static_helper_in_if_condition_certifies_safe as fn(),
            ),
            (
                "acyclic_local_static_helper_in_while_condition_certifies_safe",
                acyclic_local_static_helper_in_while_condition_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_call_recursive_local.verdicts.lock"
    ));
}
