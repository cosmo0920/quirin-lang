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

//! Card `W44-CALL-ARGUMENT-PROBE-REFUSED`:
//! statements whose call actuals are individually admitted by the typed
//! call-argument recogniser, but whose whole-statement probe classification
//! still refuses, must stay refused fail-closed (`Unknown`, never `Safe`):
//!
//! 1. Unmodeled destination or expression around the call (`arr[idx] = r_borrow_code(p->n)`,
//!    `u->out = r_borrow_code(p->n)`, `rc = r_borrow_code(p->n) + 1`,
//!    `u->ptr_out = r_alloc_with_len(p->n)`).
//! 2. Excess actuals with no declared variadic data tail (`r_variadic_no_tail(p->n, 1)`).
//! 3. Discarded owned result (`r_alloc_with_len(p->n);`).
//! 4. Refused nested call beside an admitted scalar actual (`r_borrow_two(p->n, uncontracted_helper(1))`).
//! 5. Another actual with an unmodeled memory read or side effect (`r_borrow_two(p->n, u->out)`,
//!    `r_borrow_two(p->n, arr[i++])`).
//! 6. Indirect callee with an admitted scalar actual (`ops->cb(p->n)`, `(*fp)(p->n)`).
//! 7. Unmodeled formal expression beside an admitted scalar actual (`r_borrow_ptr_and_len(&buf, p->n)`).
//!
//! Positive controls verify that the same admitted scalar actuals (`p->n`, `p->m`)
//! in a plain contracted call statement certify `Safe` and recheck their
//! certificates.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions loaded with `.qv` extension.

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
typedef int (*code_fn_t)(int);
struct rec {
    int n;
    int m;
};
union raw_sink {
    int out;
    void *ptr_out;
};
struct ops {
    code_fn_t cb;
};
struct rec *r_rec_new(void);
void r_rec_free(struct rec *p);
void *r_alloc_with_len(int n);
void q_free(void *p);
int r_borrow_code(int n);
void r_borrow_void(int n);
int r_borrow_two(int a, int b);
int r_borrow_ptr_and_len(void *buf, int n);
int r_variadic_no_tail(int n, ...);
int uncontracted_helper(int x);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn r_rec_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn r_rec_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn r_alloc_with_len(n: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn r_borrow_code(n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn r_borrow_void(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn r_borrow_two(a: i32, b: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};

extern fn r_borrow_ptr_and_len(buf: ptr<mut, u8>, n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn r_variadic_no_tail(n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "call_argument_probe_refused.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic .qv resource contracts load")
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
    diagnostics: Vec<LegacyDiagnosticKind>,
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

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: unmodeled destination or expression
// ---------------------------------------------------------------------------

#[test]
fn unmodeled_destination_or_expression_with_admitted_actual_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Volatile indexed destination `arr[idx] = r_borrow_code(p->n)` is refused.
        "int subject(volatile int *arr, int idx) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           arr[idx] = r_borrow_code(p->n); \
           r_rec_free(p); \
           return 0; \
         }",
        // Volatile union member destination `u->out = r_borrow_code(p->n)` is refused.
        "int subject(volatile union raw_sink *u) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           u->out = r_borrow_code(p->n); \
           r_rec_free(p); \
           return 0; \
         }",
        // Compound expression around the call with unmodeled volatile read.
        "int subject(volatile int *vp) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_code(p->n) + *vp; \
           r_rec_free(p); \
           return rc; \
         }",
        // Union pointer-member destination storing an Owned result.
        "int subject(union raw_sink *u) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           u->ptr_out = r_alloc_with_len(p->n); \
           r_rec_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "unmodeled destination/expression with admitted actual must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: excess actuals with no declared tail
// ---------------------------------------------------------------------------

#[test]
fn excess_actuals_without_variadic_tail_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void) { \
        struct rec *p = r_rec_new(); \
        if (p == 0) return -1; \
        int rc = r_variadic_no_tail(p->n, 1); \
        r_rec_free(p); \
        return rc; \
    }";
    let res = run_custody(source);
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "excess actuals without declared variadic tail must stay Unknown: diagnostics={:?}",
        res.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: discarded owned result
// ---------------------------------------------------------------------------

#[test]
fn discarded_owned_result_with_admitted_actual_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void) { \
        struct rec *p = r_rec_new(); \
        if (p == 0) return -1; \
        r_alloc_with_len(p->n); \
        r_rec_free(p); \
        return 0; \
    }";
    let res = run_custody(source);
    assert_eq!(
        res.status,
        AnalysisStatus::Unknown,
        "discarded owned result with admitted actual must stay Unknown: diagnostics={:?}",
        res.diagnostics
    );
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed controls: nested call / other unmodeled actual
// ---------------------------------------------------------------------------

#[test]
fn nested_call_or_other_unmodeled_actual_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Refused nested call in second argument beside admitted `p->n`.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_two(p->n, uncontracted_helper(1)); \
           r_rec_free(p); \
           return rc; \
         }",
        // Second actual reads a volatile union member (unmodeled memory access).
        "int subject(volatile union raw_sink *u) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_two(p->n, u->out); \
           r_rec_free(p); \
           return rc; \
         }",
        // Second actual carries a side-effecting post-increment in subscript.
        "int subject(int *arr, int i) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_two(p->n, arr[i++]); \
           r_rec_free(p); \
           return rc; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "nested call or unmodeled sibling actual must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Negative fail-closed controls: indirect callee & unmodeled formal expr
// ---------------------------------------------------------------------------

#[test]
fn indirect_callee_and_unmodeled_formal_expr_stay_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Indirect call through struct member `ops->cb(p->n)`.
        "int subject(struct ops *ops) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = ops->cb(p->n); \
           r_rec_free(p); \
           return rc; \
         }",
        // Indirect call through function pointer dereference `(*fp)(p->n)`.
        "int subject(code_fn_t fp) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = (*fp)(p->n); \
           r_rec_free(p); \
           return rc; \
         }",
        // Unmodeled tracked-pointer expression (`&p`) beside admitted `p->n`.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_ptr_and_len(&p, p->n); \
           r_rec_free(p); \
           return rc; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "indirect callee or unmodeled formal expression must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 6. Positive controls: same admitted actuals in plain contracted calls
// ---------------------------------------------------------------------------

#[test]
fn plain_contracted_calls_with_admitted_actuals_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Plain local destination receiving a non-owning contracted call.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_code(p->n); \
           r_rec_free(p); \
           return rc; \
         }",
        // Void contracted call with an admitted scalar actual.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_borrow_void(p->n); \
           r_rec_free(p); \
           return 0; \
         }",
        // Plain local destination receiving an owned result, then released.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           void *buf = r_alloc_with_len(p->n); \
           if (buf != 0) { q_free(buf); } \
           r_rec_free(p); \
           return 0; \
         }",
        // Two admitted scalar actuals in a plain contracted call.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           int rc = r_borrow_two(p->n, p->m); \
           r_rec_free(p); \
           return rc; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "plain contracted call with admitted actuals must certify Safe: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
        assert!(
            res.diagnostics.is_empty(),
            "Safe positive control should emit no diagnostics: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/call_argument_probe_refused.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_argument_probe_refused",
        "subject",
        "call_argument_probe_refused",
        &verdict_lock::canonical_contracts_sha256(&[(
            "call_argument_probe_refused.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "unmodeled_destination_or_expression_with_admitted_actual_stays_unknown",
                unmodeled_destination_or_expression_with_admitted_actual_stays_unknown as fn(),
            ),
            (
                "excess_actuals_without_variadic_tail_stays_unknown",
                excess_actuals_without_variadic_tail_stays_unknown as fn(),
            ),
            (
                "discarded_owned_result_with_admitted_actual_stays_unknown",
                discarded_owned_result_with_admitted_actual_stays_unknown as fn(),
            ),
            (
                "nested_call_or_other_unmodeled_actual_stays_unknown",
                nested_call_or_other_unmodeled_actual_stays_unknown as fn(),
            ),
            (
                "indirect_callee_and_unmodeled_formal_expr_stay_unknown",
                indirect_callee_and_unmodeled_formal_expr_stay_unknown as fn(),
            ),
            (
                "plain_contracted_calls_with_admitted_actuals_certify_safe",
                plain_contracted_calls_with_admitted_actuals_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/call_argument_probe_refused.verdicts.lock"
    ));
}
