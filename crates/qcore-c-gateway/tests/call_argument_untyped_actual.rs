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

//! Card **W44-CALL-ARGUMENT-UNTYPED-ACTUAL**: member-address call actuals
//! (`&ctx->lock`, `&ctx->count`, `&(outer->inner)->lock`) at `Borrowed` or
//! variadic-tail positions over single-definition, non-`union`, chain-readable
//! `struct`s with isolated bitfield, function-pointer, and non-colliding
//! inline-aggregate siblings.
//!
//! Strictly refuses fail-closed:
//! - freed `base` (`UseAfterRelease`),
//! - unchecked nullable `base` (`Unknown`),
//! - custody-taking parameter positions (`x_free(&ctx->lock)` -> `Unknown`),
//! - `union` member addresses,
//! - `volatile` / `_Atomic` member addresses,
//! - function-pointer and anonymous-union arm addresses,
//! - two-definition ambiguous records.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `unsigned int`; no plain `long`/`unsigned long`, no `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc_nullable() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn mtx_lock(m: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(m);\n\
           ensures normal resource_return_none(); };\n\
extern fn observe(p: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn log_tail(fmt: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(fmt);\n\
           ensures normal resource_variadic_borrowed_tail();\n\
           ensures normal resource_return_none(); };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_argument_untyped_actual.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent call_argument_untyped_actual test: {reason}");
            false
        }
    }
}

fn analyze(source: &str) -> UnrestrictedLegacyResult {
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn expect_safe(label: &str, source: &str) {
    if !clang_available() {
        return;
    }
    match analyze(source) {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        other => panic!("expected Safe ({label}), got {other:?}\n{source}"),
    }
}

fn expect_unknown(label: &str, source: &str) {
    if !clang_available() {
        return;
    }
    match analyze(source) {
        UnrestrictedLegacyResult::Unknown { .. } => {}
        other => panic!("expected Unknown ({label}), got {other:?}\n{source}"),
    }
}

fn expect_use_after_release(label: &str, source: &str) {
    if !clang_available() {
        return;
    }
    match analyze(source) {
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let has_uaf = summary.functions.values().any(|f| {
                f.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. }))
            });
            assert!(
                has_uaf,
                "expected UseAfterRelease diagnostic ({label}), got {summary:?}\n{source}"
            );
        }
        other => panic!("expected Unsafe(UseAfterRelease) ({label}), got {other:?}\n{source}"),
    }
}

// ============================================================================
// Positive tests: member addresses over single-definition non-`union` structs
// with bitfield, function-pointer, and non-colliding inline-aggregate siblings.
// ============================================================================

#[test]
fn mtx_lock_member_address_with_unreadable_siblings_is_safe() {
    // LLP64-safe types (`__SIZE_TYPE__`, `int`, `unsigned int`).
    const SOURCE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct my_mtx { int state; };\n\
struct ctx {\n\
    struct my_mtx lock;\n\
    int count;\n\
    unsigned int active : 1;\n\
    void (*on_event)(int, my_size_t);\n\
    union { int u_i; void *u_p; };\n\
    struct { int nested; } box;\n\
};\n\
int mtx_lock(void *m);\n\
int w(struct ctx *ctx) {\n\
    mtx_lock(&ctx->lock);\n\
    return 0;\n\
}\n";
    expect_safe(
        "mtx_lock(&ctx->lock) with bitfield, function-pointer, and inline-aggregate siblings",
        SOURCE,
    );
}

#[test]
fn observe_scalar_member_address_with_unreadable_siblings_is_safe() {
    // LLP64-safe types (`__SIZE_TYPE__`, `int`, `unsigned int`).
    const SOURCE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct ctx {\n\
    int count;\n\
    unsigned int dirty : 1;\n\
    int (*cb)(void *, my_size_t);\n\
    union { int tag_i; void *tag_p; };\n\
};\n\
int observe(const void *p);\n\
int w(struct ctx *ctx) {\n\
    observe(&ctx->count);\n\
    return 0;\n\
}\n";
    expect_safe(
        "observe(&ctx->count) with bitfield, function-pointer, and inline-aggregate siblings",
        SOURCE,
    );
}

#[test]
fn parenthesised_chain_member_address_with_unreadable_siblings_is_safe() {
    // LLP64-safe types (`__SIZE_TYPE__`, `int`, `unsigned int`).
    const SOURCE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
typedef union { int raw; } my_mtx_t;\n\
struct inner {\n\
    my_mtx_t lock;\n\
    unsigned int closed : 1;\n\
    void (*dtor)(void *);\n\
    union { int u_val; void *u_ptr; };\n\
};\n\
struct outer {\n\
    struct inner *inner;\n\
    unsigned int flag : 2;\n\
    int (*hook)(void *, my_size_t);\n\
    struct { int pad; } meta;\n\
};\n\
int mtx_lock(void *m);\n\
int w(struct outer *outer) {\n\
    mtx_lock(&(outer->inner)->lock);\n\
    return 0;\n\
}\n";
    expect_safe(
        "mtx_lock(&(outer->inner)->lock) with bitfield, function-pointer, and inline-aggregate siblings",
        SOURCE,
    );
}

#[test]
fn array_member_and_variadic_tail_member_address_with_unreadable_siblings_is_safe() {
    // LLP64-safe types (`int`, `unsigned int`).
    const SOURCE: &str = "\
struct my_mtx { int state; };\n\
struct ctx {\n\
    struct my_mtx lock;\n\
    int buf[4];\n\
    unsigned int flag : 1;\n\
    void (*cb)(int);\n\
    union { int a; void *b; };\n\
};\n\
int observe(const void *p);\n\
int log_tail(const char *fmt, ...);\n\
int w(struct ctx *ctx) {\n\
    observe(&ctx->buf);\n\
    log_tail(\"%p\", &ctx->lock);\n\
    return 0;\n\
}\n";
    expect_safe(
        "array member address and variadic-tail member address with unreadable siblings",
        SOURCE,
    );
}

// ============================================================================
// Negative fail-closed tests: freed base, unchecked nullable base, custody
// position, union member address, volatile/_Atomic member address, and
// anonymous-union arm address.
// ============================================================================

#[test]
fn freed_base_member_address_accuses_use_after_release() {
    const SOURCE: &str = "\
void *x_alloc_nullable(void);\n\
void x_free(void *p);\n\
int mtx_lock(void *m);\n\
struct my_mtx { int state; };\n\
struct ctx {\n\
    struct my_mtx lock;\n\
    unsigned int flag : 1;\n\
    void (*cb)(int);\n\
};\n\
int w(void) {\n\
    struct ctx *ctx = (struct ctx *)x_alloc_nullable();\n\
    if (!ctx) {\n\
        return 0;\n\
    }\n\
    x_free(ctx);\n\
    mtx_lock(&ctx->lock);\n\
    return 0;\n\
}\n";
    expect_use_after_release(
        "mtx_lock(&ctx->lock) after x_free(ctx) must accuse UseAfterRelease",
        SOURCE,
    );
}

#[test]
fn unchecked_nullable_base_member_address_is_unknown() {
    const SOURCE: &str = "\
void *x_alloc_nullable(void);\n\
void x_free(void *p);\n\
int mtx_lock(void *m);\n\
struct my_mtx { int state; };\n\
struct ctx {\n\
    struct my_mtx lock;\n\
    unsigned int flag : 1;\n\
};\n\
int w(void) {\n\
    struct ctx *ctx = (struct ctx *)x_alloc_nullable();\n\
    mtx_lock(&ctx->lock);\n\
    if (ctx) {\n\
        x_free(ctx);\n\
    }\n\
    return 0;\n\
}\n";
    expect_unknown(
        "mtx_lock(&ctx->lock) on unchecked nullable ctx must be Unknown",
        SOURCE,
    );
}

#[test]
fn custody_taking_callee_member_address_is_unknown() {
    const SOURCE: &str = "\
void x_free(void *p);\n\
struct my_mtx { int state; };\n\
struct ctx {\n\
    struct my_mtx lock;\n\
    unsigned int flag : 1;\n\
    void (*cb)(int);\n\
};\n\
int w(struct ctx *ctx) {\n\
    x_free(&ctx->lock);\n\
    return 0;\n\
}\n";
    expect_unknown(
        "x_free(&ctx->lock) at Released custody position must stay Unknown",
        SOURCE,
    );
}

#[test]
fn union_record_member_address_is_unknown() {
    const SOURCE: &str = "\
int observe(const void *p);\n\
union u_rec {\n\
    int count;\n\
    void *ptr;\n\
};\n\
int w(union u_rec *u) {\n\
    observe(&u->count);\n\
    return 0;\n\
}\n";
    expect_unknown("member address on union record must stay Unknown", SOURCE);
}

#[test]
fn volatile_member_address_is_unknown() {
    const SOURCE: &str = "\
int observe(const void *p);\n\
struct ctx {\n\
    volatile int vcount;\n\
    unsigned int flag : 1;\n\
};\n\
int w(struct ctx *ctx) {\n\
    observe(&ctx->vcount);\n\
    return 0;\n\
}\n";
    expect_unknown("volatile member address must stay Unknown", SOURCE);
}

#[test]
fn atomic_member_address_is_unknown() {
    const SOURCE: &str = "\
int observe(const void *p);\n\
struct ctx {\n\
    _Atomic int acount;\n\
    unsigned int flag : 1;\n\
};\n\
int w(struct ctx *ctx) {\n\
    observe(&ctx->acount);\n\
    return 0;\n\
}\n";
    expect_unknown("_Atomic member address must stay Unknown", SOURCE);
}

#[test]
fn anonymous_union_arm_member_address_is_unknown() {
    const SOURCE: &str = "\
int observe(const void *p);\n\
struct ctx {\n\
    int count;\n\
    union { int arm_i; void *arm_p; };\n\
};\n\
int w(struct ctx *ctx) {\n\
    observe(&ctx->arm_i);\n\
    return 0;\n\
}\n";
    expect_unknown("anonymous-union arm address must stay Unknown", SOURCE);
}

#[test]
fn function_pointer_member_address_is_unknown() {
    const SOURCE: &str = "\
int observe(const void *p);\n\
struct ctx {\n\
    int count;\n\
    unsigned int flag : 1;\n\
    void (*cb)(int);\n\
};\n\
int w(struct ctx *ctx) {\n\
    observe(&ctx->cb);\n\
    return 0;\n\
}\n";
    expect_unknown("function-pointer member address must stay Unknown", SOURCE);
}

/// Every case above, replayed and pinned by
/// `locks/call_argument_untyped_actual.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_argument_untyped_actual",
        "w",
        "call_argument_untyped_actual",
        &verdict_lock::canonical_contracts_sha256(&[(
            "call_argument_untyped_actual.qv",
            CONTRACTS,
        )]),
        &[
            (
                "mtx_lock_member_address_with_unreadable_siblings_is_safe",
                mtx_lock_member_address_with_unreadable_siblings_is_safe as fn(),
            ),
            (
                "observe_scalar_member_address_with_unreadable_siblings_is_safe",
                observe_scalar_member_address_with_unreadable_siblings_is_safe as fn(),
            ),
            (
                "parenthesised_chain_member_address_with_unreadable_siblings_is_safe",
                parenthesised_chain_member_address_with_unreadable_siblings_is_safe as fn(),
            ),
            (
                "array_member_and_variadic_tail_member_address_with_unreadable_siblings_is_safe",
                array_member_and_variadic_tail_member_address_with_unreadable_siblings_is_safe
                    as fn(),
            ),
            (
                "freed_base_member_address_accuses_use_after_release",
                freed_base_member_address_accuses_use_after_release as fn(),
            ),
            (
                "unchecked_nullable_base_member_address_is_unknown",
                unchecked_nullable_base_member_address_is_unknown as fn(),
            ),
            (
                "custody_taking_callee_member_address_is_unknown",
                custody_taking_callee_member_address_is_unknown as fn(),
            ),
            (
                "union_record_member_address_is_unknown",
                union_record_member_address_is_unknown as fn(),
            ),
            (
                "volatile_member_address_is_unknown",
                volatile_member_address_is_unknown as fn(),
            ),
            (
                "atomic_member_address_is_unknown",
                atomic_member_address_is_unknown as fn(),
            ),
            (
                "anonymous_union_arm_member_address_is_unknown",
                anonymous_union_arm_member_address_is_unknown as fn(),
            ),
            (
                "function_pointer_member_address_is_unknown",
                function_pointer_member_address_is_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/call_argument_untyped_actual.verdicts.lock"
    ));
}
