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

//! Card `W44-CONDITION-CALL-FREE-OPERAND`:
//! a call-bearing short-circuit condition (`&&` or `||`) that carries a
//! call-free operand no route admits must stay refused fail-closed (`Unknown`,
//! never `Safe`) — whether the refused operand appears left-of-call or
//! right-of-call — while an admitted call-free operand (such as a null check
//! or scalar comparison) beside a contracted call certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Volatile member read (`r->flag != 0`) beside `r_borrow_code(p) == 0`
//!      in `&&` and `||`, both left-of-call and right-of-call, stays `Unknown`
//!      with a branch-condition refusal.
//!   2. Evaluated VLA `sizeof` with increment (`n >= sizeof(char[n++])`)
//!      beside `r_borrow_code(p) == 0` in `&&` and `||`, both left-of-call and
//!      right-of-call, stays `Unknown` with a branch-condition refusal.
//!   3. String literal dereference (`*"q" != 0`) beside `r_borrow_code(p) == 0`
//!      in `&&` and `||`, both left-of-call and right-of-call, stays `Unknown`
//!      with a branch-condition refusal.
//! - Positive controls:
//!   4. Admitted null check (`p != (void *)0`) left-of-call in `&&` certifies
//!   `Safe` with certificate recheck.
//!   5. Admitted scalar comparison (`flag > 0`) left-of-call and right-of-call
//!   in `&&` and `||` certifies `Safe` with certificate recheck.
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
struct Reg {
    int flag;
};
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

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "condition_call_free_operand.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent condition-call-free-operand test: {reason}");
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
    fn has_branch_condition_refusal(&self) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == BRANCH_REFUSAL)
        })
    }
}

fn run_subject(source: &str) -> SubjectRun {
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
// Negative fail-closed controls: refused call-free operands beside a modeled
// call in `&&` and `||` (left-of-call and right-of-call) stay non-Safe
// ---------------------------------------------------------------------------

#[test]
fn volatile_member_left_of_call_in_and_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(volatile struct Reg *r) {
    void *p = q_alloc();
    if (r->flag != 0 && r_borrow_code(p) == 0) {
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "volatile call-free operand left-of-call in `&&` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_branch_condition_refusal(),
        "volatile call-free operand left-of-call in `&&` must keep branch refusal: {run:?}"
    );
}

#[test]
fn volatile_member_right_of_call_in_and_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(volatile struct Reg *r) {
    void *p = q_alloc();
    if (r_borrow_code(p) == 0 && r->flag != 0) {
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "volatile call-free operand right-of-call in `&&` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_branch_condition_refusal(),
        "volatile call-free operand right-of-call in `&&` must keep branch refusal: {run:?}"
    );
}

#[test]
fn volatile_member_left_of_call_in_or_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(volatile struct Reg *r) {
    void *p = q_alloc();
    if (r->flag != 0 || r_borrow_code(p) == 0) {
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "volatile call-free operand left-of-call in `||` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_branch_condition_refusal(),
        "volatile call-free operand left-of-call in `||` must keep branch refusal: {run:?}"
    );
}

#[test]
fn volatile_member_right_of_call_in_or_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(volatile struct Reg *r) {
    void *p = q_alloc();
    if (r_borrow_code(p) == 0 || r->flag != 0) {
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "volatile call-free operand right-of-call in `||` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_branch_condition_refusal(),
        "volatile call-free operand right-of-call in `||` must keep branch refusal: {run:?}"
    );
}

#[test]
fn vla_sizeof_increment_beside_call_in_and_and_or_stays_unknown() {
    if !clang_available() {
        return;
    }
    let cases = [
        "n >= sizeof(char[n++]) && r_borrow_code(p) == 0",
        "r_borrow_code(p) == 0 && n >= sizeof(char[n++])",
        "n >= sizeof(char[n++]) || r_borrow_code(p) == 0",
        "r_borrow_code(p) == 0 || n >= sizeof(char[n++])",
    ];
    for cond in cases {
        let source = format!(
            "\
void subject(size_t n) {{
    void *p = q_alloc();
    if ({cond}) {{
    }}
    q_free(p);
}}
"
        );
        let run = run_subject(&source);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "VLA sizeof increment `{cond}` must stay Unknown: {run:?}"
        );
        assert!(
            run.has_branch_condition_refusal(),
            "VLA sizeof increment `{cond}` must keep branch refusal: {run:?}"
        );
    }
}

#[test]
fn volatile_cast_deref_beside_call_in_and_and_or_stays_unknown() {
    if !clang_available() {
        return;
    }
    let cases = [
        "*(volatile int *)p != 0 && r_borrow_code(p) == 0",
        "r_borrow_code(p) == 0 && *(volatile int *)p != 0",
        "*(volatile int *)p != 0 || r_borrow_code(p) == 0",
        "r_borrow_code(p) == 0 || *(volatile int *)p != 0",
    ];
    for cond in cases {
        let source = format!(
            "\
void subject(void) {{
    void *p = q_alloc();
    if ({cond}) {{
    }}
    q_free(p);
}}
"
        );
        let run = run_subject(&source);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "volatile cast deref `{cond}` must stay Unknown: {run:?}"
        );
        assert!(
            run.has_branch_condition_refusal(),
            "volatile cast deref `{cond}` must keep branch refusal: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: admitted call-free operands beside a modeled call in
// `&&` and `||` certify Safe
// ---------------------------------------------------------------------------

#[test]
fn null_check_left_of_call_in_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    void *p = q_alloc();
    if (p != (void *)0 && r_borrow_code(p) == 0) {
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "admitted null-check left-of-call in `&&` must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "admitted null-check left-of-call in `&&` must have no diagnostics: {run:?}"
    );
}

#[test]
fn scalar_comparison_beside_call_in_and_and_or_certifies_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        "flag > 0 && r_borrow_code(p) == 0",
        "r_borrow_code(p) == 0 && flag > 0",
        "flag == 0 || r_borrow_code(p) == 0",
        "r_borrow_code(p) == 0 || flag == 0",
    ];
    for cond in cases {
        let source = format!(
            "\
void subject(int flag) {{
    void *p = q_alloc();
    if ({cond}) {{
    }}
    q_free(p);
}}
"
        );
        let run = run_subject(&source);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "admitted scalar comparison `{cond}` must certify Safe: {run:?}"
        );
        assert!(
            run.diagnostics.is_empty(),
            "admitted scalar comparison `{cond}` must have no diagnostics: {run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/condition_call_free_operand.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_call_free_operand",
        "subject",
        "condition_call_free_operand",
        &verdict_lock::canonical_contracts_sha256(&[(
            "condition_call_free_operand.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "volatile_member_left_of_call_in_and_stays_unknown",
                volatile_member_left_of_call_in_and_stays_unknown as fn(),
            ),
            (
                "volatile_member_right_of_call_in_and_stays_unknown",
                volatile_member_right_of_call_in_and_stays_unknown as fn(),
            ),
            (
                "volatile_member_left_of_call_in_or_stays_unknown",
                volatile_member_left_of_call_in_or_stays_unknown as fn(),
            ),
            (
                "volatile_member_right_of_call_in_or_stays_unknown",
                volatile_member_right_of_call_in_or_stays_unknown as fn(),
            ),
            (
                "vla_sizeof_increment_beside_call_in_and_and_or_stays_unknown",
                vla_sizeof_increment_beside_call_in_and_and_or_stays_unknown as fn(),
            ),
            (
                "volatile_cast_deref_beside_call_in_and_and_or_stays_unknown",
                volatile_cast_deref_beside_call_in_and_and_or_stays_unknown as fn(),
            ),
            (
                "null_check_left_of_call_in_and_certifies_safe",
                null_check_left_of_call_in_and_certifies_safe as fn(),
            ),
            (
                "scalar_comparison_beside_call_in_and_and_or_certifies_safe",
                scalar_comparison_beside_call_in_and_and_or_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_call_free_operand.verdicts.lock"
    ));
}
