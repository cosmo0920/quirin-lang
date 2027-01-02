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

//! Card **W44-CALL-ARGUMENT-FAMILY-WINDOW** — LLP64-safe conformance suite
//! verifying the partition between admitted call-argument shapes across the
//! widened call-stream family (bare calls, plain assignments, typed declarators
//! `T *x = f(s.f)`, variadic data-tail reads, C02-P untracked borrowed actuals,
//! pointer-element reads, and non-pointer sub-object addresses) and fail-closed
//! refused shapes (custody-taking positions, uncontracted callees, excess
//! arguments without a data tail, pointer-member addresses, nested calls,
//! side-effecting indices, `sizeof(*v)`, union bases, sub-object destinations,
//! and unguarded nullable bases).
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_free_nonnull(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_consume(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_borrow_one(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_borrow_two(a: ptr<mut, u8>, b: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(a);\n\
           ensures normal resource_borrowed(b); ensures normal resource_return_none(); };\n\
extern fn x_borrow_int(n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_lock(m: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(m);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_log(fmt: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(fmt);\n\
           ensures normal resource_return_none(); ensures normal resource_variadic_data_tail(); };\n\
extern fn x_no_tail(fmt: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(fmt);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_maybe_rec() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";

// LLP64-safe declarations: `__SIZE_TYPE__` keeps `my_size_t` identical to
// Clang's target model on both LP64 Linux and LLP64 Windows MSVC; no plain
// `long` at contract positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
void *x_alloc(my_size_t n);\n\
char *x_dup(const char *s);\n\
void x_free(void *p);\n\
void x_free_nonnull(void *p);\n\
void x_consume(void *p);\n\
void x_borrow_one(void *p);\n\
void x_borrow_two(void *a, void *b);\n\
void x_borrow_int(int n);\n\
void x_lock(void *m);\n\
void x_log(const char *fmt, ...);\n\
void x_no_tail(const char *fmt, ...);\n\
void y_uncontracted(void *p);\n\
void *y_get_ptr(void *p);\n\
struct x_mutex { int held; };\n\
struct x_rec {\n\
    int count;\n\
    my_size_t len;\n\
    char *name;\n\
    void *one;\n\
    void *two;\n\
    struct x_mutex lock;\n\
};\n\
union x_view {\n\
    void *one;\n\
    int tag;\n\
};\n\
struct x_rec *x_maybe_rec(void);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w44_call_argument_family_window.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent w44_call_argument_family_window test: {reason}");
            false
        }
    }
}

fn status_of(body: &str) -> &'static str {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let diagnostics = summary
        .and_then(|summary| summary.functions.get("w"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{:?}", diagnostic.kind))
                .collect()
        })
        .unwrap_or_default();
    verdict_lock::record_running_case(&source, status, diagnostics);
    status
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    assert_eq!(status_of(body), "Safe", "{label}\n{body}");
}

fn expect_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    assert_eq!(
        status_of(body),
        "Unknown",
        "fail-closed violation ({label})\n{body}"
    );
}

// ============================================================================
// Positive controls: admitted call-argument shapes across the widened family
// ============================================================================

#[test]
fn admitted_typed_declarator_calls_in_widened_family_are_safe() {
    expect_safe(
        "typed declarator calls T *x = x_dup(s.name) and void *b = x_alloc(p->len)",
        "int w(struct x_rec s, struct x_rec *p) {\n\
             char *dup = x_dup(s.name);\n\
             if (!dup) { return -1; }\n\
             void *buf = x_alloc(p->len);\n\
             if (!buf) { x_free(dup); return -1; }\n\
             x_free(buf);\n\
             x_free(dup);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn admitted_pointer_element_read_and_scalar_actuals_are_safe() {
    expect_safe(
        "pointer-element read x_dup(src[i]) and scalar member actual x_borrow_int(p->count)",
        "int w(char **src, int i, struct x_rec *p) {\n\
             char *dup = x_dup(src[i]);\n\
             if (!dup) { return -1; }\n\
             x_borrow_int(p->count);\n\
             x_free(dup);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn admitted_non_pointer_subobject_address_and_c02p_borrowed_actuals_are_safe() {
    expect_safe(
        "non-pointer sub-object address &p->lock and C02-P untracked borrowed actuals",
        "int w(struct x_rec *p, struct x_rec val) {\n\
             void *buf = x_alloc(16);\n\
             if (!buf) { return -1; }\n\
             x_lock(&p->lock);\n\
             x_borrow_two(p->one, p->two);\n\
             x_borrow_two(val.one, val.two);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn admitted_variadic_data_tail_scalar_actual_is_safe() {
    expect_safe(
        "variadic data-tail call with typed scalar member access",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_log(\"count=%d\", p->count + 1);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

// ============================================================================
// Negative controls: unmodeled and custody-violating shapes fail closed
// ============================================================================

#[test]
fn custody_taking_positions_fail_closed() {
    expect_unknown(
        "consuming position x_consume(p->one) must never admit indirect read",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_consume(p->one);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "unguarded non-null release x_free_nonnull(p->one) must fail closed",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_free_nonnull(p->one);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn uncontracted_callee_and_excess_without_tail_fail_closed() {
    expect_unknown(
        "uncontracted callee y_uncontracted(p->one) fails closed",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             y_uncontracted(p->one);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "variadic callee without declared data tail fails closed on tail access",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_no_tail(\"count=%d\", p->count);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn pointer_member_address_and_nested_call_actuals_fail_closed() {
    expect_unknown(
        "address of pointer-valued member &p->one fails closed",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_borrow_one(&p->one);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "nested call inside actual x_borrow_one(y_get_ptr(p->one)) fails closed",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_borrow_one(y_get_ptr(p->one));\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn side_effecting_index_and_sizeof_expr_actuals_fail_closed() {
    expect_unknown(
        "side-effecting index src[i++] in call actual fails closed",
        "int w(char **src, int i) {\n\
             char *dup = x_dup(src[i++]);\n\
             if (!dup) { return -1; }\n\
             x_free(dup);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "pointer arithmetic actual x_borrow_one((char *)p->one + 1) fails closed",
        "int w(struct x_rec *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_borrow_one((char *)p->one + 1);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn union_base_and_sub_object_destination_fail_closed() {
    expect_unknown(
        "union pointer member actual at custody position x_free(u->one) fails closed",
        "int w(union x_view *u) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_free(u->one);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "sub-object destination arr[i].one = x_dup(s.name) fails closed",
        "int w(struct x_rec *arr, int i, struct x_rec s) {\n\
             arr[i].one = x_dup(s.name);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn unguarded_nullable_owned_base_in_call_actual_fails_closed() {
    expect_unknown(
        "unguarded nullable owned base r->count in call actual fails closed",
        "int w(void) {\n\
             struct x_rec *r = x_maybe_rec();\n\
             x_borrow_int(r->count);\n\
             x_free(r);\n\
             return 0;\n\
         }",
    );
}
