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

//! Card CG22-OPEN-INDIRECT-CALLS (gateway rules 11p, 10c, 12k):
//! calls through a function pointer whose candidate set the translation unit
//! does NOT close must stay refused fail-closed (`Unknown`, never `Safe`):
//!
//! (a) formal function-pointer parameter (`cb(p);`);
//! (b) struct-member function pointer (`ops->fn(p);`);
//! (c) parenthesised dereference (`(*cb)(p);`, `(*ops->fn)(p);`);
//! (d) open or uncontracted function-pointer table (`fns[i](p);`);
//! (e) local function pointer reassigned from an external/unclosed source or
//!     address-taken (`f = cb; f(p);`, `f = ops->fn; f(p);`, `f = external_get_cb();`).
//!
//! Positive controls confirm that direct calls to a contracted callee
//! (`r_borrow_code(p);`) and closed local function pointers resolving solely
//! to a contracted callee certify `Safe` with certificate recheck.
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

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef void (*cb_void_t)(void *);
typedef int (*cb_code_t)(void *);
struct ops {
    void (*fn)(void *);
    int (*code_fn)(void *);
};
void *r_alloc(void);
void r_free(void *p);
int r_borrow_code(void *p);
void r_borrow_void(void *p);
void uncontracted_cb(void *p);
cb_void_t external_get_cb(void);
void take_cb_addr(cb_void_t *slot);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn r_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn r_free(p: ptr<mut, u8>) -> unit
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

extern fn r_borrow_void(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "open_indirect_calls.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic contracts load")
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
struct Run {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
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
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// (a) Formal function-pointer call `cb(p);` (fail-closed: Unknown, never Safe)
// ---------------------------------------------------------------------------

#[test]
fn formal_function_pointer_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void (*cb)(void *)) { void *p = r_alloc(); cb(p); r_free(p); }",
        "void subject(void (*cb)(void *), void *p) { cb(p); }",
        "void subject(void (*cb)(void *)) { void *p = r_alloc(); if (cb) { cb(p); } r_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "formal function-pointer call must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (b) Struct-member function-pointer call `ops->fn(p);` (fail-closed: Unknown)
// ---------------------------------------------------------------------------

#[test]
fn member_function_pointer_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct ops *ops) { void *p = r_alloc(); ops->fn(p); r_free(p); }",
        "void subject(struct ops *ops, void *p) { ops->fn(p); }",
        "int subject(struct ops *ops) { void *p = r_alloc(); int rc = ops->code_fn(p); r_free(p); return rc; }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "member function-pointer call must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (c) Parenthesised dereference `(*cb)(p);` (fail-closed: Unknown, never Safe)
// ---------------------------------------------------------------------------

#[test]
fn parenthesised_dereference_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void (*cb)(void *)) { void *p = r_alloc(); (*cb)(p); r_free(p); }",
        "void subject(void (*cb)(void *), void *p) { (*cb)(p); }",
        "void subject(struct ops *ops) { void *p = r_alloc(); (*ops->fn)(p); r_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "parenthesised dereference call must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) Open or uncontracted function-pointer table `fns[i](p);` (Unknown)
// ---------------------------------------------------------------------------

#[test]
fn open_function_pointer_table_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(cb_void_t *fns, int i) { void *p = r_alloc(); fns[i](p); r_free(p); }",
        "static cb_void_t mut_fns[2] = { r_borrow_void, r_borrow_void }; \
         void subject(int i) { void *p = r_alloc(); mut_fns[i](p); r_free(p); }",
        "static void (*const open_fns[2])(void *) = { r_borrow_void, uncontracted_cb }; \
         void subject(int i) { void *p = r_alloc(); open_fns[i](p); r_free(p); }",
        "static void (*const sparse_fns[3])(void *) = { r_borrow_void }; \
         void subject(int i) { void *p = r_alloc(); sparse_fns[i](p); r_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "open function-pointer table call must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (e) Local function pointer reassigned from an external/unclosed source
// ---------------------------------------------------------------------------

#[test]
fn local_function_pointer_from_unclosed_source_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(cb_void_t cb, int c) { void *p = r_alloc(); cb_void_t f = r_borrow_void; \
         if (c) { f = cb; } f(p); r_free(p); }",
        "void subject(struct ops *ops, int c) { void *p = r_alloc(); cb_void_t f = r_borrow_void; \
         if (c) { f = ops->fn; } f(p); r_free(p); }",
        "void subject(void) { void *p = r_alloc(); cb_void_t f = external_get_cb(); f(p); r_free(p); }",
        "void subject(void) { void *p = r_alloc(); cb_void_t f = r_borrow_void; take_cb_addr(&f); f(p); r_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "unclosed local function-pointer call must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: direct contracted call and closed local function pointer
// ---------------------------------------------------------------------------

#[test]
fn direct_contracted_call_and_closed_local_fp_certify_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "int subject(void) { void *p = r_alloc(); int rc = r_borrow_code(p); r_free(p); return rc; }",
        "void subject(void) { void *p = r_alloc(); r_borrow_code(p); r_free(p); }",
        "void subject(void) { void *p = r_alloc(); cb_void_t f = r_borrow_void; f(p); r_free(p); }",
        "void subject(void) { void *p = r_alloc(); void (*f)(void *) = r_borrow_void; f(p); r_free(p); }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "direct contracted call or closed local function pointer must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/open_indirect_calls.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "open_indirect_calls",
        "subject",
        "open_indirect_calls",
        &verdict_lock::canonical_contracts_sha256(&[("open_indirect_calls.qcore", CONTRACTS_TEXT)]),
        &[
            (
                "formal_function_pointer_call_stays_unknown",
                formal_function_pointer_call_stays_unknown as fn(),
            ),
            (
                "member_function_pointer_call_stays_unknown",
                member_function_pointer_call_stays_unknown as fn(),
            ),
            (
                "parenthesised_dereference_call_stays_unknown",
                parenthesised_dereference_call_stays_unknown as fn(),
            ),
            (
                "open_function_pointer_table_call_stays_unknown",
                open_function_pointer_table_call_stays_unknown as fn(),
            ),
            (
                "local_function_pointer_from_unclosed_source_stays_unknown",
                local_function_pointer_from_unclosed_source_stays_unknown as fn(),
            ),
            (
                "direct_contracted_call_and_closed_local_fp_certify_safe",
                direct_contracted_call_and_closed_local_fp_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/open_indirect_calls.verdicts.lock"));
}
