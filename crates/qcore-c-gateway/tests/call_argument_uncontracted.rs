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

//! Card `W44-CALL-ARGUMENT-UNCONTRACTED`:
//! passing an indirect read (`s->count`, `arr[i]`, `s->ptr`, or `*p`) as an
//! actual argument to an uncontracted callee (no declared contract and no
//! validated local summary) must stay refused (`AnalysisStatus::Unknown`,
//! never `Safe`) both with and without tracked allocations in the caller,
//! while passing `s->count` or `arr[i]` at a declared `Borrowed` position of
//! a contracted callee certifies `AnalysisStatus::Safe` with certificate
//! recheck.
//!
//! - Negative fail-closed controls (without tracked allocation):
//!   1. `uncontracted_int(s->count)` stays `Unknown`.
//!   2. `uncontracted_int(arr[i])` stays `Unknown`.
//!   3. `uncontracted_ptr(s->ptr)` stays `Unknown`.
//!   4. `uncontracted_int(*p)` stays `Unknown`.
//!   5. Whole-call return `return uncontracted_int(s->count);` stays `Unknown`.
//! - Negative fail-closed controls (with tracked allocations in the caller):
//!   6. `uncontracted_int(s->count)` alongside live `q_box_alloc()`/`q_box_free()`
//!   stays `Unknown`.
//!   7. `uncontracted_int(arr[i])` alongside live `q_alloc()`/`q_free()`
//!   stays `Unknown`.
//!   8. `uncontracted_ptr(s->ptr)` alongside live `q_box_alloc()`/`q_box_free()`
//!   stays `Unknown`.
//!   9. `uncontracted_int(*p)` alongside live `q_alloc()`/`q_free()`
//!   stays `Unknown`.
//! - Positive controls:
//!   10. `r_use_int(s->count)` (both unbound formal and live tracked record)
//!   certifies `Safe` with certificate recheck.
//!   11. `r_use_int(arr[i])` (both without and with tracked allocation)
//!   certifies `Safe` with certificate recheck.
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

const GATE_REFUSAL: &str = "indirect memory access is outside the resource projection";

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct box {
    int count;
    char *ptr;
};
void *q_alloc(void);
void q_free(void *p);
struct box *q_box_alloc(void);
void q_box_free(struct box *s);
void r_use_int(int n);
int uncontracted_int(int n);
void uncontracted_ptr(const char *p);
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

extern fn q_box_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_box_free(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(s, nonnull);
    ensures normal resource_return_none();
};

extern fn r_use_int(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "call_argument_uncontracted.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent call-argument-uncontracted test: {reason}");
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
    fn has_uncontracted_or_gate_refusal(&self, callee: &str) -> bool {
        let named = format!("call to uncontracted function `{callee}`");
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description == &named || description == GATE_REFUSAL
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
// Negative fail-closed controls: without tracked allocations in the caller
// ---------------------------------------------------------------------------

#[test]
fn scalar_member_to_uncontracted_callee_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(struct box *s) {
    uncontracted_int(s->count);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing s->count to uncontracted callee must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for s->count: {run:?}"
    );
}

#[test]
fn subscript_to_uncontracted_callee_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(int *arr, int i) {
    uncontracted_int(arr[i]);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing arr[i] to uncontracted callee must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for arr[i]: {run:?}"
    );
}

#[test]
fn pointer_member_to_uncontracted_callee_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(struct box *s) {
    uncontracted_ptr(s->ptr);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing s->ptr to uncontracted callee must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_ptr"),
        "expected uncontracted or gate refusal for s->ptr: {run:?}"
    );
}

#[test]
fn deref_to_uncontracted_callee_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(int *p) {
    uncontracted_int(*p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing *p to uncontracted callee must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for *p: {run:?}"
    );
}

#[test]
fn whole_call_return_with_indirect_read_to_uncontracted_callee_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(struct box *s) {
    return uncontracted_int(s->count);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "returning uncontracted_int(s->count) must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for return uncontracted_int(s->count): {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: with tracked allocations in the caller
// ---------------------------------------------------------------------------

#[test]
fn scalar_member_to_uncontracted_callee_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    struct box *s = q_box_alloc();
    uncontracted_int(s->count);
    q_box_free(s);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing s->count to uncontracted callee with tracked alloc must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for s->count with tracked alloc: {run:?}"
    );
}

#[test]
fn subscript_to_uncontracted_callee_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(int *arr, int i) {
    void *q = q_alloc();
    uncontracted_int(arr[i]);
    q_free(q);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing arr[i] to uncontracted callee with tracked alloc must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for arr[i] with tracked alloc: {run:?}"
    );
}

#[test]
fn pointer_member_to_uncontracted_callee_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    struct box *s = q_box_alloc();
    uncontracted_ptr(s->ptr);
    q_box_free(s);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing s->ptr to uncontracted callee with tracked alloc must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_ptr"),
        "expected uncontracted or gate refusal for s->ptr with tracked alloc: {run:?}"
    );
}

#[test]
fn deref_to_uncontracted_callee_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(int *p) {
    void *q = q_alloc();
    uncontracted_int(*p);
    q_free(q);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "passing *p to uncontracted callee with tracked alloc must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_or_gate_refusal("uncontracted_int"),
        "expected uncontracted or gate refusal for *p with tracked alloc: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: contracted Borrowed callee certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn scalar_member_to_contracted_callee_certifies_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "unbound formal record",
            "\
void subject(struct box *s) {
    r_use_int(s->count);
}
",
        ),
        (
            "live tracked record",
            "\
void subject(void) {
    struct box *s = q_box_alloc();
    r_use_int(s->count);
    q_box_free(s);
}
",
        ),
    ];

    for (label, source) in cases {
        let run = run_subject(source);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "passing s->count to contracted callee ({label}) must certify Safe: {run:?}"
        );
    }
}

#[test]
fn subscript_to_contracted_callee_certifies_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "without tracked allocation",
            "\
void subject(int *arr, int i) {
    r_use_int(arr[i]);
}
",
        ),
        (
            "with tracked allocation",
            "\
void subject(int *arr, int i) {
    void *q = q_alloc();
    r_use_int(arr[i]);
    q_free(q);
}
",
        ),
    ];

    for (label, source) in cases {
        let run = run_subject(source);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "passing arr[i] to contracted callee ({label}) must certify Safe: {run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/call_argument_uncontracted.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_argument_uncontracted",
        "subject",
        "call_argument_uncontracted",
        &verdict_lock::canonical_contracts_sha256(&[(
            "call_argument_uncontracted.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "scalar_member_to_uncontracted_callee_without_tracked_alloc_stays_unknown",
                scalar_member_to_uncontracted_callee_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "subscript_to_uncontracted_callee_without_tracked_alloc_stays_unknown",
                subscript_to_uncontracted_callee_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "pointer_member_to_uncontracted_callee_without_tracked_alloc_stays_unknown",
                pointer_member_to_uncontracted_callee_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "deref_to_uncontracted_callee_without_tracked_alloc_stays_unknown",
                deref_to_uncontracted_callee_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "whole_call_return_with_indirect_read_to_uncontracted_callee_stays_unknown",
                whole_call_return_with_indirect_read_to_uncontracted_callee_stays_unknown as fn(),
            ),
            (
                "scalar_member_to_uncontracted_callee_with_tracked_alloc_stays_unknown",
                scalar_member_to_uncontracted_callee_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "subscript_to_uncontracted_callee_with_tracked_alloc_stays_unknown",
                subscript_to_uncontracted_callee_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "pointer_member_to_uncontracted_callee_with_tracked_alloc_stays_unknown",
                pointer_member_to_uncontracted_callee_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "deref_to_uncontracted_callee_with_tracked_alloc_stays_unknown",
                deref_to_uncontracted_callee_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "scalar_member_to_contracted_callee_certifies_safe",
                scalar_member_to_contracted_callee_certifies_safe as fn(),
            ),
            (
                "subscript_to_contracted_callee_certifies_safe",
                subscript_to_contracted_callee_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/call_argument_uncontracted.verdicts.lock"
    ));
}
