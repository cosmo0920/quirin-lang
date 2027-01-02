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

//! Card `W44-CONDITION-CALL-UNCONTRACTED`:
//! a controlling expression (`if`, `while`, `for`, `do-while`, short-circuit
//! `&&`/`||`, or ternary `?:`) calling an uncontracted function (a callee with
//! no declared contract and no validated local summary) must stay refused
//! (`AnalysisStatus::Unknown`, never `Safe`), while a controlling expression
//! calling a contracted borrowed callee or a validated local summary certifies
//! `AnalysisStatus::Safe` with certificate recheck.
//!
//! - Negative fail-closed controls:
//!   1. Uncontracted callee in `if` condition stays `Unknown` with named
//!      refusal ``call to uncontracted function `uncontracted_check` in branch condition``.
//!   2. Uncontracted callee in `while` condition stays `Unknown` with named
//!      refusal ``call to uncontracted function `uncontracted_check` in loop condition``.
//!   3. Uncontracted callee in `for` condition stays `Unknown` with named
//!      refusal ``call to uncontracted function `uncontracted_check` in for-loop condition``.
//!   4. Uncontracted callee in `do-while` condition stays `Unknown` with named
//!      refusal ``call to uncontracted function `uncontracted_check` in do-while condition``.
//!   5. Uncontracted callee on RHS of short-circuit `&&` in `if` condition
//!      stays `Unknown` with named refusal.
//!   6. Uncontracted callee on RHS of short-circuit `||` in `if` condition
//!      stays `Unknown` with named refusal.
//!   7. Uncontracted callee in ternary `?:` arm in `if` condition stays
//!      `Unknown` with named refusal.
//!   8. Unvalidated local helper (whose own body is `Unknown`) called in `if`
//!      condition stays `Unknown` with named refusal.
//! - Positive controls:
//!   9. Contracted borrowed callee `r_borrow_code(p)` in `if`, `while`, `for`,
//!   `do-while`, and `&&`/`||` conditions certifies `Safe` with certificate
//!   recheck.
//!   10. Validated local helper (`static int clean_helper(void *p)`) called in
//!   `if` condition certifies `Safe` with certificate recheck.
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
int r_borrow_code(void *p);
int uncontracted_check(void *p);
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
        "condition_call_uncontracted.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent condition-call-uncontracted test: {reason}");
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
    fn has_unsupported(&self, expected: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { description } if description == expected
            )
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
// Negative fail-closed controls: uncontracted callee in controlling expression
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_call_in_if_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    if (uncontracted_check(p)) {
        return 1;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in if condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `uncontracted_check` in branch condition"
        ),
        "expected named branch-condition uncontracted refusal: {run:?}"
    );
}

#[test]
fn uncontracted_call_in_while_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    while (uncontracted_check(p)) {
        break;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in while condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported("call to uncontracted function `uncontracted_check` in loop condition"),
        "expected named loop-condition uncontracted refusal: {run:?}"
    );
}

#[test]
fn uncontracted_call_in_for_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    for (; uncontracted_check(p); ) {
        break;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in for condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `uncontracted_check` in for-loop condition"
        ),
        "expected named for-loop-condition uncontracted refusal: {run:?}"
    );
}

#[test]
fn uncontracted_call_in_do_while_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    do {
        r_borrow_code(p);
    } while (uncontracted_check(p));
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in do-while condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `uncontracted_check` in do-while condition"
        ),
        "expected named do-while-condition uncontracted refusal: {run:?}"
    );
}

#[test]
fn uncontracted_call_in_short_circuit_and_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    if (r_borrow_code(p) && uncontracted_check(p)) {
        return 1;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in && condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `uncontracted_check` in branch condition"
        ),
        "expected named branch-condition uncontracted refusal for &&: {run:?}"
    );
}

#[test]
fn uncontracted_call_in_short_circuit_or_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    if (r_borrow_code(p) || uncontracted_check(p)) {
        return 1;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in || condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `uncontracted_check` in branch condition"
        ),
        "expected named branch-condition uncontracted refusal for ||: {run:?}"
    );
}

#[test]
fn uncontracted_call_in_ternary_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p, int flag) {
    if (flag ? r_borrow_code(p) : uncontracted_check(p)) {
        return 1;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee in ternary condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `uncontracted_check` in branch condition"
        ),
        "expected named branch-condition uncontracted refusal for ?:: {run:?}"
    );
}

#[test]
fn unvalidated_local_helper_in_if_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static int unvalidated_helper(void *p) {
    uncontracted_check(p);
    return 0;
}

int subject(void *p) {
    if (unvalidated_helper(p)) {
        return 1;
    }
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "unvalidated local helper in if condition must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unsupported(
            "call to uncontracted function `unvalidated_helper` in branch condition"
        ),
        "expected named branch-condition refusal for unvalidated local helper: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: contracted borrowed callee or validated summary certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn contracted_borrowed_callee_in_conditions_certifies_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "if",
            "\
int subject(void *p) {
    if (r_borrow_code(p)) {
        return 1;
    }
    return 0;
}
",
        ),
        (
            "while",
            "\
int subject(void *p) {
    while (r_borrow_code(p)) {
        break;
    }
    return 0;
}
",
        ),
        (
            "for",
            "\
int subject(void *p) {
    for (; r_borrow_code(p); ) {
        break;
    }
    return 0;
}
",
        ),
        (
            "do-while",
            "\
int subject(void *p) {
    do {
        r_borrow_code(p);
    } while (r_borrow_code(p));
    return 0;
}
",
        ),
        (
            "short-circuit &&",
            "\
int subject(void *p) {
    if (r_borrow_code(p) && r_borrow_code(p)) {
        return 1;
    }
    return 0;
}
",
        ),
        (
            "short-circuit ||",
            "\
int subject(void *p) {
    if (r_borrow_code(p) || r_borrow_code(p)) {
        return 1;
    }
    return 0;
}
",
        ),
    ];

    for (label, source) in cases {
        let run = run_subject(source);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "contracted borrowed callee in {label} condition must certify Safe: {run:?}"
        );
    }
}

#[test]
fn validated_local_helper_in_if_condition_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static int clean_helper(void *p) {
    r_borrow_code(p);
    return 0;
}

int subject(void) {
    void *q = q_alloc();
    int hit = 0;
    if (clean_helper(q)) {
        hit = 1;
    }
    q_free(q);
    return hit;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "validated local helper in if condition must certify Safe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/condition_call_uncontracted.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_call_uncontracted",
        "subject",
        "condition_call_uncontracted",
        &verdict_lock::canonical_contracts_sha256(&[(
            "condition_call_uncontracted.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_call_in_if_condition_stays_unknown",
                uncontracted_call_in_if_condition_stays_unknown as fn(),
            ),
            (
                "uncontracted_call_in_while_condition_stays_unknown",
                uncontracted_call_in_while_condition_stays_unknown as fn(),
            ),
            (
                "uncontracted_call_in_for_condition_stays_unknown",
                uncontracted_call_in_for_condition_stays_unknown as fn(),
            ),
            (
                "uncontracted_call_in_do_while_condition_stays_unknown",
                uncontracted_call_in_do_while_condition_stays_unknown as fn(),
            ),
            (
                "uncontracted_call_in_short_circuit_and_stays_unknown",
                uncontracted_call_in_short_circuit_and_stays_unknown as fn(),
            ),
            (
                "uncontracted_call_in_short_circuit_or_stays_unknown",
                uncontracted_call_in_short_circuit_or_stays_unknown as fn(),
            ),
            (
                "uncontracted_call_in_ternary_condition_stays_unknown",
                uncontracted_call_in_ternary_condition_stays_unknown as fn(),
            ),
            (
                "unvalidated_local_helper_in_if_condition_stays_unknown",
                unvalidated_local_helper_in_if_condition_stays_unknown as fn(),
            ),
            (
                "contracted_borrowed_callee_in_conditions_certifies_safe",
                contracted_borrowed_callee_in_conditions_certifies_safe as fn(),
            ),
            (
                "validated_local_helper_in_if_condition_certifies_safe",
                validated_local_helper_in_if_condition_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_call_uncontracted.verdicts.lock"
    ));
}
