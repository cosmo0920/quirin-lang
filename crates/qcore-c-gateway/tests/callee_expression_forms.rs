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

//! Card `W45-CALLEE-EXPRESSION-FORMS`:
//! any call whose callee expression is NOT a plain identifier — parenthesised
//! dereference `(*fp)(p)`, open/effectful conditional callee
//! `(c ? r_borrow_code : fp)(p)` / `(c++ ? r_borrow_code : r_borrow_code)(p)`,
//! call-returned callee `get_fn()(p)`, cast callee `((int (*)(void *))fp)(p)`,
//! or array-subscript callee `fns[i](p)` — must stay refused fail-closed
//! (`Unknown`, never `Safe`) across statement, condition, and return positions,
//! while a direct plain-name call `r_borrow_code(p)` certifies `Safe`.
//!
//! Note on `CG22-INDIRECT-CALLS-AND-CALLBACKS` (rule 11p): when Clang reads a
//! unit, a conditional of two known designators with an effect-free condition
//! (e.g. `(c ? r_borrow_code : r_borrow_code)(p)`) resolves to a closed
//! candidate set `{r_borrow_code}` and is rewritten to its direct call before
//! `opaque_callee` runs. Conditional callees with an open arm (`fp`) or an
//! effectful condition (`c++`) remain open and stay refused fail-closed by
//! `opaque_callee` / `refuse_opaque_call` in every position.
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
typedef int (*borrow_fn_t)(void *);
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
borrow_fn_t get_fn(void);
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
        "callee_expression_forms.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct CustodyRun {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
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
// 1. Negative fail-closed controls: parenthesised dereference `(*fp)(p)`
// ---------------------------------------------------------------------------

#[test]
fn parenthesised_dereference_callee_stays_unknown_in_all_positions() {
    if !clang_available() {
        return;
    }
    for source in [
        // Statement position.
        "void subject(int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return; (*fp)(p); q_free(p); }",
        // Condition position.
        "void subject(int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return; if ((*fp)(p)) { q_free(p); return; } q_free(p); }",
        // Return position.
        "int subject(int (*fp)(void *), void *p) { return (*fp)(p); }",
        "int subject(int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return 0; q_free(p); return (*fp)(0); }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "parenthesised dereference callee `(*fp)(p)` must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: conditional callee
// ---------------------------------------------------------------------------

#[test]
fn conditional_callee_stays_unknown_in_all_positions() {
    if !clang_available() {
        return;
    }
    for source in [
        // Open conditional arm (`fp` formal): statement, condition, return.
        "void subject(int c, int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return; (c ? r_borrow_code : fp)(p); q_free(p); }",
        "void subject(int c, int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return; if ((c ? r_borrow_code : fp)(p)) { q_free(p); return; } q_free(p); }",
        "int subject(int c, int (*fp)(void *), void *p) { return (c ? r_borrow_code : fp)(p); }",
        // Effectful condition (`c++`): statement, condition, return.
        "void subject(int c) { void *p = q_alloc(); if (p == 0) return; (c++ ? r_borrow_code : r_borrow_code)(p); q_free(p); }",
        "void subject(int c) { void *p = q_alloc(); if (p == 0) return; if ((c++ ? r_borrow_code : r_borrow_code)(p)) { q_free(p); return; } q_free(p); }",
        "int subject(int c, void *p) { return (c++ ? r_borrow_code : r_borrow_code)(p); }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "conditional callee must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: call-returned callee `get_fn()(p)`
// ---------------------------------------------------------------------------

#[test]
fn call_returned_callee_stays_unknown_in_all_positions() {
    if !clang_available() {
        return;
    }
    for source in [
        // Statement position.
        "void subject(void) { void *p = q_alloc(); if (p == 0) return; get_fn()(p); q_free(p); }",
        // Condition position.
        "void subject(void) { void *p = q_alloc(); if (p == 0) return; if (get_fn()(p)) { q_free(p); return; } q_free(p); }",
        // Return position.
        "int subject(void *p) { return get_fn()(p); }",
        "int subject(void) { void *p = q_alloc(); if (p == 0) return 0; q_free(p); return get_fn()(0); }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "call-returned callee `get_fn()(p)` must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed controls: cast callee `((int (*)(void *))fp)(p)`
// ---------------------------------------------------------------------------

#[test]
fn cast_callee_stays_unknown_in_all_positions() {
    if !clang_available() {
        return;
    }
    for source in [
        // Statement position (casting formal `fp` or designator `r_borrow_code`).
        "void subject(int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return; ((int (*)(void *))fp)(p); q_free(p); }",
        "void subject(void) { void *p = q_alloc(); if (p == 0) return; ((int (*)(void *))r_borrow_code)(p); q_free(p); }",
        // Condition position.
        "void subject(int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return; if (((int (*)(void *))fp)(p)) { q_free(p); return; } q_free(p); }",
        // Return position.
        "int subject(int (*fp)(void *), void *p) { return ((int (*)(void *))fp)(p); }",
        "int subject(int (*fp)(void *)) { void *p = q_alloc(); if (p == 0) return 0; q_free(p); return ((int (*)(void *))fp)(0); }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "cast callee `((int (*)(void *))fp)(p)` must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Negative fail-closed controls: array-subscript callee `fns[i](p)`
// ---------------------------------------------------------------------------

#[test]
fn array_subscript_callee_stays_unknown_in_all_positions() {
    if !clang_available() {
        return;
    }
    for source in [
        // Statement position.
        "void subject(borrow_fn_t *fns, size_t i) { void *p = q_alloc(); if (p == 0) return; fns[i](p); q_free(p); }",
        // Condition position.
        "void subject(borrow_fn_t *fns, size_t i) { void *p = q_alloc(); if (p == 0) return; if (fns[i](p)) { q_free(p); return; } q_free(p); }",
        // Return position.
        "int subject(borrow_fn_t *fns, size_t i, void *p) { return fns[i](p); }",
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "array-subscript callee `fns[i](p)` must stay Unknown (never Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 6. Positive control: direct plain-name call `r_borrow_code(p)` certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn direct_plain_name_call_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run_custody` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        // Direct plain-name call in statement position.
        "void subject(void) { void *p = q_alloc(); if (p == 0) return; r_borrow_code(p); q_free(p); }",
        // Direct plain-name call in condition position.
        "void subject(void) { void *p = q_alloc(); if (p == 0) return; if (r_borrow_code(p)) { q_free(p); return; } q_free(p); }",
        // Direct plain-name call with scalar result returned after releasing `p`.
        "int subject(void) { void *p = q_alloc(); if (p == 0) return 0; int rc = r_borrow_code(p); q_free(p); return rc; }",
    ] {
        let res = run_custody(source);
        assert!(
            res.safe(),
            "direct plain-name call `r_borrow_code(p)` must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/callee_expression_forms.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callee_expression_forms",
        "subject",
        "callee_expression_forms",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callee_expression_forms.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "parenthesised_dereference_callee_stays_unknown_in_all_positions",
                parenthesised_dereference_callee_stays_unknown_in_all_positions as fn(),
            ),
            (
                "conditional_callee_stays_unknown_in_all_positions",
                conditional_callee_stays_unknown_in_all_positions as fn(),
            ),
            (
                "call_returned_callee_stays_unknown_in_all_positions",
                call_returned_callee_stays_unknown_in_all_positions as fn(),
            ),
            (
                "cast_callee_stays_unknown_in_all_positions",
                cast_callee_stays_unknown_in_all_positions as fn(),
            ),
            (
                "array_subscript_callee_stays_unknown_in_all_positions",
                array_subscript_callee_stays_unknown_in_all_positions as fn(),
            ),
            (
                "direct_plain_name_call_certifies_safe",
                direct_plain_name_call_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/callee_expression_forms.verdicts.lock"));
}
