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

//! Card `W44-CONDITION-CALL-REFUSED-SHAPES`:
//! call-bearing controlling expressions of out-of-projection shapes must stay
//! refused fail-closed (`Unknown`, never `Safe`):
//!
//! 1. Indirect call through a struct member (`f->cb(p)`, `s.cb(p)`, including
//!    when the member identifier coincides with a contracted function name
//!    `f->r_borrow_code(p)`) or parenthesised dereference `(*fp)(p)`.
//! 2. GNU statement expression carrying a call inside a controlling expression
//!    (`if (({ int r = uncontracted_probe(p); r; }))` and
//!    `if (({ int r = r_borrow_code(p); r; }))`).
//! 3. Unsequenced increment or decrement beside a call in one condition leaf
//!    (`if (r_borrow_code(p) + i++)`, `if (r_borrow_code(p) == ++i)`).
//! 4. Call through a function-pointer formal (`if (fp(p))`), a formal shadowing
//!    a contracted function name (`int (*r_borrow_code)(void *)`), or an
//!    uncontracted/withdrawn callee (`if (uncontracted_probe(p))`).
//!
//! Positive controls verify that a plain direct contracted call in an `if`
//! condition (`if (r_borrow_code(p))`, `if (!r_borrow_code(p))`, and a
//! short-circuit `&&` guard) certifies `Safe` and rechecks its certificate.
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
typedef int (*cb_fn_t)(void *);
struct ops {
    cb_fn_t cb;
    cb_fn_t r_borrow_code;
};
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
int uncontracted_probe(void *p);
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
        "condition_call_refused_shapes.qv".to_owned(),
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
// 1. Negative fail-closed controls: indirect member call in `if` condition
// ---------------------------------------------------------------------------

#[test]
fn indirect_member_call_in_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Indirect call through pointer member `f->cb(p)`.
        "int subject(struct ops *f) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (f->cb(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // Member name coincides with a contracted function (`f->r_borrow_code(p)`).
        "int subject(struct ops *f) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (f->r_borrow_code(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // Indirect call through struct value member `s.cb(p)`.
        "int subject(struct ops s) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (s.cb(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "indirect member call in condition must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: GNU statement expression in `if` condition
// ---------------------------------------------------------------------------

#[test]
fn gnu_statement_expression_with_call_in_condition_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // GNU statement expression with uncontracted call in `if` condition.
        "int subject(void) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (({ int r = uncontracted_probe(p); r; })) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // GNU statement expression with contracted call in `if` condition still
        // refuses fail-closed (`Refusal::Braces`).
        "int subject(void) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (({ int r = r_borrow_code(p); r; })) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "GNU statement expression with call in condition must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: increment beside call in one condition leaf
// ---------------------------------------------------------------------------

#[test]
fn increment_beside_call_in_condition_leaf_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Post-increment beside a contracted call in the same condition leaf.
        "int subject(int i) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (r_borrow_code(p) + i++) { q_free(p); return i; } \
           q_free(p); \
           return i; \
         }",
        // Pre-increment compared against a contracted call in one leaf.
        "int subject(int i) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (r_borrow_code(p) == ++i) { q_free(p); return i; } \
           q_free(p); \
           return i; \
         }",
        // Post-decrement beside a contracted call in a right-hand `&&` leaf.
        "int subject(int flag, int i) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (flag && (r_borrow_code(p) + i--)) { q_free(p); return i; } \
           q_free(p); \
           return i; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "increment beside call in one condition leaf must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed controls: function pointer formal / shadowed / uncontracted
// ---------------------------------------------------------------------------

#[test]
fn fp_formal_and_shadowed_callee_in_condition_stay_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        // Direct call through a function-pointer formal in `if` condition.
        "int subject(int (*fp)(void *)) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (fp(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // Guarded function-pointer formal call with tracked pointer in condition.
        "int subject(int (*fp)(void *)) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (fp != 0 && fp(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // Function-pointer formal shadowing the contracted name `r_borrow_code`.
        "int subject(int (*r_borrow_code)(void *)) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (r_borrow_code(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // Uncontracted / withdrawn external callee in `if` condition.
        "int subject(void) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (uncontracted_probe(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "function-pointer formal / shadowed / uncontracted callee in condition must stay Unknown: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Positive controls: plain direct contracted call in `if` condition
// ---------------------------------------------------------------------------

#[test]
fn plain_direct_contracted_call_in_condition_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Plain direct contracted call in `if` condition.
        "int subject(void) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (r_borrow_code(p)) { q_free(p); return 1; } \
           q_free(p); \
           return 0; \
         }",
        // Negated direct contracted call in `if` condition.
        "int subject(void) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (!r_borrow_code(p)) { q_free(p); return 0; } \
           q_free(p); \
           return 1; \
         }",
        // Short-circuit `&&` with a clean direct contracted call in the second leaf.
        "int subject(int flag) { \
           void *p = q_alloc(); \
           if (p == 0) return -1; \
           if (flag && r_borrow_code(p) == 0) { q_free(p); return 0; } \
           q_free(p); \
           return 1; \
         }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "plain direct contracted call in `if` condition must certify Safe: {source}\ndiagnostics={:?}",
            res.diagnostics
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/condition_call_refused_shapes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_call_refused_shapes",
        "subject",
        "condition_call_refused_shapes",
        &verdict_lock::canonical_contracts_sha256(&[(
            "condition_call_refused_shapes.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "indirect_member_call_in_condition_stays_unknown",
                indirect_member_call_in_condition_stays_unknown as fn(),
            ),
            (
                "gnu_statement_expression_with_call_in_condition_stays_unknown",
                gnu_statement_expression_with_call_in_condition_stays_unknown as fn(),
            ),
            (
                "increment_beside_call_in_condition_leaf_stays_unknown",
                increment_beside_call_in_condition_leaf_stays_unknown as fn(),
            ),
            (
                "fp_formal_and_shadowed_callee_in_condition_stay_unknown",
                fp_formal_and_shadowed_callee_in_condition_stay_unknown as fn(),
            ),
            (
                "plain_direct_contracted_call_in_condition_certifies_safe",
                plain_direct_contracted_call_in_condition_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_call_refused_shapes.verdicts.lock"
    ));
}
