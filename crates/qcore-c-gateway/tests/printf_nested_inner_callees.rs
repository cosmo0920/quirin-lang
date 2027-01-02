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

//! Card `W44-PRINTF-NESTED-INNER-CALLEES`:
//! printf-family variadic calls (carrying `resource_variadic_data_tail()`)
//! with nested inner callees in variadic data arguments must obey the
//! fail-closed conformance boundary:
//!
//! 1. Negative fail-closed controls (`Unknown`, never `Safe`):
//!    - Uncontracted inner callee passed as a whole variadic data argument
//!      (`r_printf("%s\n", uncontracted_err2str(code))`,
//!      `r_fprintf(fp, "%d\n", uncontracted_count(p))`,
//!      mixed contracted + uncontracted sibling calls).
//!    - Uncontracted inner callee inside a larger arithmetic, comparison, or
//!      cast expression (`r_printf("%d\n", uncontracted_count(p) + 1)`,
//!      `r_fprintf(fp, "%d\n", !(uncontracted_count(p) == 0))`,
//!      `r_snprintf(buf, n, "%d", (int)(uncontracted_count(p) > 0))`).
//!    - Indirect inner callee in a variadic data argument (`r_printf("%d\n", cb(code))`).
//!    - Outer variadic callee without `resource_variadic_data_tail()`
//!      (`r_variadic_no_tail("%s\n", r_err2str(code))`).
//!    - Unordered conflicting custody footprints across variadic siblings
//!      (`r_printf("%d %d\n", r_rec_release_code(p), r_rec_count(p))`).
//! 2. Positive controls (`Safe` with certificate recheck):
//!    - Contracted `resource_return_none()` inner callee with all-`Borrowed`
//!      parameters passed as a whole variadic data argument (single and
//!      sibling calls).
//!    - Contracted `resource_return_none()` inner callee with all-`Borrowed`
//!      parameters inside a larger scalar arithmetic/comparison expression
//!      (admitted via CG05-NESTED-CALL-EFFECTS).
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
typedef int (*code_cb_t)(int);
struct stream;
struct rec {
    int code;
};
struct rec *r_rec_new(void);
void r_rec_free(struct rec *p);
int r_printf(const char *fmt, ...);
int r_fprintf(struct stream *fp, const char *fmt, ...);
int r_snprintf(char *buf, size_t n, const char *fmt, ...);
int r_variadic_no_tail(const char *fmt, ...);
const char *r_err2str(int code);
int r_rec_count(struct rec *p);
int r_rec_release_code(struct rec *p);
const char *uncontracted_err2str(int code);
int uncontracted_count(struct rec *p);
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

extern fn r_printf(fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_data_tail();
    ensures normal resource_return_none();
};

extern fn r_fprintf(fp: ptr<mut, u8>, fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fp);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_data_tail();
    ensures normal resource_return_none();
};

extern fn r_snprintf(buf: ptr<mut, u8>, n: usize, fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(n);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_data_tail();
    ensures normal resource_return_none();
};

extern fn r_variadic_no_tail(fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fmt);
    ensures normal resource_return_none();
};

extern fn r_err2str(code: i32) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(code);
    ensures normal resource_return_none();
};

extern fn r_rec_count(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_rec_release_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "printf_nested_inner_callees.qv".to_owned(),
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
// 1. Negative fail-closed controls: uncontracted inner callee as whole arg
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_whole_variadic_arg_inner_callee_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Uncontracted inner callee returning const char * (mirrors rd_kafka_err2str).
        "int subject(int code) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_printf(\"%s\\n\", uncontracted_err2str(code)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Uncontracted inner callee taking live resource pointer (mirrors rd_kafka_msgq_len).
        "int subject(struct stream *fp) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_fprintf(fp, \"%d\\n\", uncontracted_count(p)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Mixed sibling variadic arguments: one contracted, one uncontracted.
        "int subject(char *buf, size_t n, int code) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_snprintf(buf, n, \"%s %d\", r_err2str(code), uncontracted_count(p)); \
           r_rec_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "uncontracted inner callee as whole variadic argument must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: uncontracted inner callee inside expression
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_expr_wrapped_variadic_arg_inner_callee_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Arithmetic wrapper around uncontracted inner call.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_printf(\"%d\\n\", uncontracted_count(p) + 1); \
           r_rec_free(p); \
           return 0; \
         }",
        // Comparison and logical negation wrapper (mirrors `!(rd_kafka_msgq_len(..) == 0)`).
        "int subject(struct stream *fp) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_fprintf(fp, \"%d\\n\", !(uncontracted_count(p) == 0)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Cast + comparison wrapper in snprintf variadic tail.
        "int subject(char *buf, size_t n) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_snprintf(buf, n, \"%d\", (int)(uncontracted_count(p) > 0)); \
           r_rec_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "uncontracted inner callee inside larger variadic expression must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: indirect inner, missing tail, order conflict
// ---------------------------------------------------------------------------

#[test]
fn indirect_inner_missing_tail_and_conflicting_siblings_stay_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Indirect inner callee in a variadic data argument.
        "int subject(code_cb_t cb, int code) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_printf(\"%d\\n\", cb(code)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Outer variadic callee without `resource_variadic_data_tail()`.
        "int subject(int code) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_variadic_no_tail(\"%s\\n\", r_err2str(code)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Outer variadic callee without tail, inner call inside arithmetic expression.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_variadic_no_tail(\"%d\\n\", r_rec_count(p) + 1); \
           r_rec_free(p); \
           return 0; \
         }",
        // Unordered release + borrow of `p` across sibling variadic arguments.
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_printf(\"%d %d\\n\", r_rec_release_code(p), r_rec_count(p)); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "indirect inner callee, missing variadic tail, or conflicting siblings must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive controls: contracted neutral inner callees certify Safe
// ---------------------------------------------------------------------------

#[test]
fn contracted_neutral_inner_callees_in_printf_family_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Whole variadic argument: contracted `resource_return_none()` + borrowed scalar.
        "int subject(int code) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_printf(\"%s\\n\", r_err2str(code)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Whole variadic argument: contracted `resource_return_none()` borrowing live `p`.
        "int subject(struct stream *fp) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_fprintf(fp, \"%d\\n\", r_rec_count(p)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Two sibling contracted neutral inner calls in snprintf variadic tail.
        "int subject(char *buf, size_t n, int code) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_snprintf(buf, n, \"%s %d\", r_err2str(code), r_rec_count(p)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Inner contracted neutral call inside arithmetic expression (CG05).
        "int subject(void) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_printf(\"%d\\n\", r_rec_count(p) + 1); \
           r_rec_free(p); \
           return 0; \
         }",
        // Inner contracted neutral call inside comparison + logical negation (CG05).
        "int subject(struct stream *fp) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_fprintf(fp, \"%d\\n\", !(r_rec_count(p) == 0)); \
           r_rec_free(p); \
           return 0; \
         }",
        // Inner contracted neutral call inside arithmetic expression in snprintf (CG05).
        "int subject(char *buf, size_t n) { \
           struct rec *p = r_rec_new(); \
           if (p == 0) return -1; \
           r_snprintf(buf, n, \"%d\", r_rec_count(p) * 2); \
           r_rec_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "contracted neutral inner callee in printf-family call must certify Safe: {source}\ndiagnostics={:?}",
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
/// `locks/printf_nested_inner_callees.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "printf_nested_inner_callees",
        "subject",
        "printf_nested_inner_callees",
        &verdict_lock::canonical_contracts_sha256(&[(
            "printf_nested_inner_callees.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_whole_variadic_arg_inner_callee_stays_unknown",
                uncontracted_whole_variadic_arg_inner_callee_stays_unknown as fn(),
            ),
            (
                "uncontracted_expr_wrapped_variadic_arg_inner_callee_stays_unknown",
                uncontracted_expr_wrapped_variadic_arg_inner_callee_stays_unknown as fn(),
            ),
            (
                "indirect_inner_missing_tail_and_conflicting_siblings_stay_unknown",
                indirect_inner_missing_tail_and_conflicting_siblings_stay_unknown as fn(),
            ),
            (
                "contracted_neutral_inner_callees_in_printf_family_certify_safe",
                contracted_neutral_inner_callees_in_printf_family_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/printf_nested_inner_callees.verdicts.lock"
    ));
}
