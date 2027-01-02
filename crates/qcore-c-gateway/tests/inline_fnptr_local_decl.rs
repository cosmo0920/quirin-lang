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

//! Card **CG22-INLINE-FNPTR-LOCAL-DECLARATION** — a local declared with an
//! inline function-pointer declarator (`void (*f)(void *) = 0;`,
//! `int (*cb)(int);`, `void (*f)(void *) = helper;`) is not misclassified as a
//! call to its leading C type keyword (`void`/`int`/etc.) and lowers cleanly as
//! custody-neutral `NoOp` when its initializer carries no tracked identity,
//! while unguarded calls, unmodeled call initializers, stores into tracked
//! records, and resource leaks remain fail-closed (non-`Safe`).
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`), one
//! function definition per `source` string, so every contract position reads
//! identically on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn s_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn s_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
struct S { int a; void (*cb)(void *); };\n\
struct S *s_alloc(__SIZE_TYPE__ n);\n\
void s_free(struct S *p);\n\
void helper(void *p);\n\
typedef void (*cb_t)(void *);\n\
cb_t ext_get_cb(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "inline_fnptr_local_decl.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG22 inline fnptr local decl test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            let recheck = check_legacy_safety_certificate(&certificate);
            assert!(
                recheck.is_ok(),
                "certificate recheck failed for `{label}`: {recheck:?}\n{body}"
            );
        }
        other => panic!("expected Safe for `{label}`, got {other:?}\n{body}"),
    }
}

fn assert_non_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe for `{label}`, got Safe\n{body}"
    );
}

#[test]
fn null_initialized_inline_fnptr_local_is_safe() {
    assert_safe(
        "void (*f)(void *) = 0; alongside alloc and free",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = 0;\n\
             (void)f;\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn cast_null_initialized_inline_fnptr_local_is_safe() {
    assert_safe(
        "void (*f)(void *) = (void *)0;",
        "void w(void) {\n\
             void (*f)(void *) = (void *)0;\n\
             (void)f;\n\
         }",
    );
}

#[test]
fn uninitialized_inline_fnptr_local_is_safe() {
    assert_safe(
        "int (*cb)(int);",
        "void w(void) {\n\
             int (*cb)(int);\n\
             (void)cb;\n\
         }",
    );
}

#[test]
fn declared_function_initialized_inline_fnptr_local_is_safe() {
    assert_safe(
        "void (*f)(void *) = helper; alongside alloc and free",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = helper;\n\
             (void)f;\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn address_of_declared_function_initialized_inline_fnptr_local_is_safe() {
    assert_safe(
        "void (*f)(void *) = &helper; alongside alloc and free",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = &helper;\n\
             (void)f;\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn fp_formal_initialized_inline_fnptr_local_is_safe() {
    assert_safe(
        "void (*f)(void *) = fp; alongside alloc and free",
        "void w(void (*fp)(void *)) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = fp;\n\
             (void)f;\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn calling_null_inline_fnptr_local_refuses_fail_closed() {
    assert_non_safe(
        "unguarded indirect call through null inline fnptr local",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = 0;\n\
             f(s);\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn calling_uncontracted_inline_fnptr_local_refuses_fail_closed() {
    assert_non_safe(
        "calling uncontracted helper through inline fnptr local",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = helper;\n\
             f(s);\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn call_initialized_inline_fnptr_local_refuses_fail_closed() {
    assert_non_safe(
        "inline fnptr local initialized from uncontracted call",
        "void w(void) {\n\
             void (*f)(void *) = ext_get_cb();\n\
             (void)f;\n\
         }",
    );
}

#[test]
fn storing_inline_fnptr_local_into_tracked_record_refuses_fail_closed() {
    assert_non_safe(
        "storing inline fnptr local into tracked record",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             if (!s) { return; }\n\
             void (*f)(void *) = 0;\n\
             s->cb = f;\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn leaking_allocation_alongside_inline_fnptr_local_refuses_fail_closed() {
    assert_non_safe(
        "leaking owned allocation alongside void (*f)(void *) = 0;",
        "void w(void) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             void (*f)(void *) = 0;\n\
             (void)f;\n\
             (void)s;\n\
         }",
    );
}

#[test]
fn shadowing_formal_with_inline_fnptr_local_refuses_fail_closed() {
    assert_non_safe(
        "inline fnptr local shadowing formal parameter",
        "void w(struct S *s) {\n\
             {\n\
                 void (*s)(void *) = 0;\n\
                 (void)s;\n\
             }\n\
             (void)s;\n\
         }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/inline_fnptr_local_decl.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "inline_fnptr_local_decl",
        "w",
        "inline_fnptr_local_decl",
        &verdict_lock::canonical_contracts_sha256(&[("inline_fnptr_local_decl.qcore", CONTRACTS)]),
        &[
            (
                "null_initialized_inline_fnptr_local_is_safe",
                null_initialized_inline_fnptr_local_is_safe as fn(),
            ),
            (
                "cast_null_initialized_inline_fnptr_local_is_safe",
                cast_null_initialized_inline_fnptr_local_is_safe as fn(),
            ),
            (
                "uninitialized_inline_fnptr_local_is_safe",
                uninitialized_inline_fnptr_local_is_safe as fn(),
            ),
            (
                "declared_function_initialized_inline_fnptr_local_is_safe",
                declared_function_initialized_inline_fnptr_local_is_safe as fn(),
            ),
            (
                "address_of_declared_function_initialized_inline_fnptr_local_is_safe",
                address_of_declared_function_initialized_inline_fnptr_local_is_safe as fn(),
            ),
            (
                "fp_formal_initialized_inline_fnptr_local_is_safe",
                fp_formal_initialized_inline_fnptr_local_is_safe as fn(),
            ),
            (
                "calling_null_inline_fnptr_local_refuses_fail_closed",
                calling_null_inline_fnptr_local_refuses_fail_closed as fn(),
            ),
            (
                "calling_uncontracted_inline_fnptr_local_refuses_fail_closed",
                calling_uncontracted_inline_fnptr_local_refuses_fail_closed as fn(),
            ),
            (
                "call_initialized_inline_fnptr_local_refuses_fail_closed",
                call_initialized_inline_fnptr_local_refuses_fail_closed as fn(),
            ),
            (
                "storing_inline_fnptr_local_into_tracked_record_refuses_fail_closed",
                storing_inline_fnptr_local_into_tracked_record_refuses_fail_closed as fn(),
            ),
            (
                "leaking_allocation_alongside_inline_fnptr_local_refuses_fail_closed",
                leaking_allocation_alongside_inline_fnptr_local_refuses_fail_closed as fn(),
            ),
            (
                "shadowing_formal_with_inline_fnptr_local_refuses_fail_closed",
                shadowing_formal_with_inline_fnptr_local_refuses_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/inline_fnptr_local_decl.verdicts.lock"));
}
