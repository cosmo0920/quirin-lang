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

//! Card **CG11-FUNCTION-POINTER-PARAMETER-CLOSURE** — a function-pointer
//! parameter (`void (*g)(void)`, `int (*cb)(int, void *)`, or a variadic
//! callback `int (*log)(const char *, ...)`) does not poison or abort reading
//! the function's other cleanly declared formals in `FunctionTypes`,
//! `declarator_facts`, or `UntrackedBases::never_bound`, while the
//! function-pointer formal itself remains opaque/unadmitted and unsafe uses
//! refuse fail-closed.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) so every
//! contract position reads identically on LP64 Linux and LLP64 Windows.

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
struct S { int a; void (*cb)(void); };\n\
struct S *s_alloc(__SIZE_TYPE__ n);\n\
void s_free(struct S *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "function_pointer_parameter_closure.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent CG11 function-pointer parameter test: {reason}");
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
fn fp_param_after_struct_formal_allows_scalar_write() {
    assert_safe(
        "fp param after struct formal",
        "void w(struct S *s, void (*g)(void)) { s->a = 1; }",
    );
}

#[test]
fn fp_param_before_struct_formal_allows_scalar_write() {
    assert_safe(
        "fp param before struct formal",
        "void w(int (*cb)(int, void *), struct S *s) { s->a = 1; }",
    );
}

#[test]
fn variadic_fp_param_alongside_struct_formal_allows_scalar_write() {
    assert_safe(
        "variadic fp param alongside struct formal",
        "void w(struct S *s, int (*log)(const char *fmt, ...)) { s->a = 1; }",
    );
}

#[test]
fn reading_sibling_field_in_condition_and_return_alongside_fp_param() {
    assert_safe(
        "read sibling field in condition and return alongside fp param",
        "int w(struct S *s, void (*g)(void)) { if (s->a > 0) { return s->a; } return 0; }",
    );
}

#[test]
fn calling_fp_param_refuses_fail_closed() {
    assert_non_safe(
        "unguarded call to fp param",
        "void w(struct S *s, void (*g)(void)) { s->a = 1; g(); }",
    );
}

#[test]
fn freed_tracked_base_alongside_fp_param_refuses_fail_closed() {
    assert_non_safe(
        "freed tracked base alongside fp param",
        "void w(void (*g)(void)) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             if (!s) { return; }\n\
             s_free(s);\n\
             s->a = 1;\n\
         }",
    );
}

#[test]
fn unchecked_nullable_base_alongside_fp_param_refuses_fail_closed() {
    assert_non_safe(
        "unchecked nullable base alongside fp param",
        "void w(void (*g)(void)) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             s->a = 1;\n\
             s_free(s);\n\
         }",
    );
}

#[test]
fn storing_fp_param_into_tracked_record_refuses_fail_closed() {
    assert_non_safe(
        "storing fp param into tracked record",
        "void w(void (*g)(void)) {\n\
             struct S *s = s_alloc(sizeof(struct S));\n\
             if (!s) { return; }\n\
             s->cb = g;\n\
             s_free(s);\n\
         }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/function_pointer_parameter_closure.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "function_pointer_parameter_closure",
        "w",
        "function_pointer_parameter_closure",
        &verdict_lock::canonical_contracts_sha256(&[(
            "function_pointer_parameter_closure.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "fp_param_after_struct_formal_allows_scalar_write",
                fp_param_after_struct_formal_allows_scalar_write as fn(),
            ),
            (
                "fp_param_before_struct_formal_allows_scalar_write",
                fp_param_before_struct_formal_allows_scalar_write as fn(),
            ),
            (
                "variadic_fp_param_alongside_struct_formal_allows_scalar_write",
                variadic_fp_param_alongside_struct_formal_allows_scalar_write as fn(),
            ),
            (
                "reading_sibling_field_in_condition_and_return_alongside_fp_param",
                reading_sibling_field_in_condition_and_return_alongside_fp_param as fn(),
            ),
            (
                "calling_fp_param_refuses_fail_closed",
                calling_fp_param_refuses_fail_closed as fn(),
            ),
            (
                "freed_tracked_base_alongside_fp_param_refuses_fail_closed",
                freed_tracked_base_alongside_fp_param_refuses_fail_closed as fn(),
            ),
            (
                "unchecked_nullable_base_alongside_fp_param_refuses_fail_closed",
                unchecked_nullable_base_alongside_fp_param_refuses_fail_closed as fn(),
            ),
            (
                "storing_fp_param_into_tracked_record_refuses_fail_closed",
                storing_fp_param_into_tracked_record_refuses_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/function_pointer_parameter_closure.verdicts.lock"
    ));
}
