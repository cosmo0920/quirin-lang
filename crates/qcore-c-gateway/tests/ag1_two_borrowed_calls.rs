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

//! Card **AG1-TWO-BORROWED-CALLS** — bounded multiple and nested
//! `Borrowed`-only, `None`-result, custody-neutral calls in scalar statements
//! and bare nested-call statements (rule 14a extended, `QCore.ResidualAccessReadings`).
//!
//! All C fixtures use Windows-types-safe spellings (`__SIZE_TYPE__`, `int`,
//! `unsigned long long`; no plain `long` at contract positions) so LP64 and
//! LLP64 targets agree.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_box_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_load(p: ptr<const, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_store(dst: ptr<mut, u8>, val: u64) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(dst);\n\
           ensures normal resource_borrowed(val);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_to_d64(val: u64) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(val);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_combine(a: u64, b: u64) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(a);\n\
           ensures normal resource_borrowed(b);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_pack_array(writer: ptr<mut, u8>, count: usize) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(writer);\n\
           ensures normal resource_borrowed(count);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_list_size(head: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(head);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_release_ret(p: ptr<mut, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_cb_invoke(ctx: ptr<mut, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(ctx);\n\
           ensures normal resource_callback_registry_invoked(ctx);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_retain(dst: ptr<mut, u8>, src: ptr<const, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(dst);\n\
           ensures normal resource_borrowed(src);\n\
           ensures normal resource_retained_by(src, dst);\n\
           ensures normal resource_return_none(); };";

// Windows-types-safe declarations: `__SIZE_TYPE__` for `usize`,
// `unsigned long long` for `u64` (never plain `long`).
const DECLARATIONS: &str = "\
struct x_list_head { int count; };\n\
struct x_list_wrap { struct x_list_head head; };\n\
struct x_box { char *p; char *q; unsigned long long val; unsigned long long *counts; struct x_list_wrap *list; };\n\
struct x_box *x_box_new(void);\n\
char *x_dup(const char *s);\n\
void x_free(void *p);\n\
__SIZE_TYPE__ x_len(const char *s);\n\
unsigned long long x_load(const unsigned long long *p);\n\
void x_store(unsigned long long *dst, unsigned long long val);\n\
unsigned long long x_to_d64(unsigned long long val);\n\
unsigned long long x_combine(unsigned long long a, unsigned long long b);\n\
void x_pack_array(void *writer, __SIZE_TYPE__ count);\n\
__SIZE_TYPE__ x_list_size(const struct x_list_head *head);\n\
unsigned long long x_release_ret(void *p);\n\
unsigned long long x_cb_invoke(void *ctx);\n\
unsigned long long x_retain(void *dst, const void *src);\n\
__SIZE_TYPE__ y_uncontracted(const char *s);\n\
unsigned long long y_uncontracted_load(const unsigned long long *p);\n\
void y_uncontracted_store(unsigned long long *dst, unsigned long long val);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ag1_two_borrowed_calls.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent AG1-TWO-BORROWED-CALLS test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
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
        UnrestrictedLegacyResult::Safe(_) => "Safe",
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let diagnostics = summary(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| format!("{:?}", diagnostic.kind))
        .collect();
    verdict_lock::record_running_case(&source, status, diagnostics);
    result
}

fn summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection summary: {other:?}"),
    }
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .unwrap_or_else(|err| panic!("{label}: Safe certificate failed recheck: {err:?}"));
        }
        other => panic!("{label}: expected Safe, got {other:?}"),
    }
}

fn expect_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "{label}: expected Unknown (fail-closed), got {result:?}"
    );
}

fn expect_not_safe_with_diagnostic(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: must NOT be Safe, got {result:?}"
    );
    let diags = &summary(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics;
    assert!(
        !diags.is_empty(),
        "{label}: expected non-empty diagnostics for UAF/null-base"
    );
}

#[test]
fn positive_multiple_and_nested_borrowed_calls_are_safe() {
    expect_safe(
        "two sibling borrowed calls in scalar decl (`len = strlen(a->p) + strlen(b->q) + 2`)",
        "__SIZE_TYPE__ w(struct x_box *a, struct x_box *b) { \
         __SIZE_TYPE__ len = x_len(a->p) + x_len(b->q) + 2; \
         return len; }",
    );
    expect_safe(
        "three sibling borrowed calls in scalar member store",
        "void w(struct x_box *a, struct x_box *b, struct x_box *r) { \
         r->val = x_len(a->p) + x_len(b->q) + x_load(&r->val); }",
    );
    expect_safe(
        "bare nested borrowed call (`store(&d->x, load(&s->x))`)",
        "void w(struct x_box *d, struct x_box *s) { \
         x_store(&d->val, x_load(&s->val)); }",
    );
    expect_safe(
        "nested borrowed call in scalar decl (`to_d64(load(&s->val))`)",
        "unsigned long long w(struct x_box *s) { \
         unsigned long long d = x_to_d64(x_load(&s->val)); \
         return d; }",
    );
    expect_safe(
        "nested borrowed call inside address subscript (`g(&s->counts[g(&s->val)])`)",
        "void w(struct x_box *s) { \
         s->val = x_load(&s->counts[x_load(&s->val)]); }",
    );
    expect_safe(
        "multi-nested and sibling borrowed calls with outer indirect read",
        "unsigned long long w(struct x_box *a, struct x_box *b, struct x_box *s) { \
         unsigned long long z = x_combine(a->val + x_load(&b->val), x_to_d64(x_load(&s->val))) + x_len(a->p); \
         return z; }",
    );
    expect_safe(
        "bare nested borrowed call with plain pointer first arg (`pack_array(writer, list_size(&c->list->head))`)",
        "void w(void *writer, struct x_box *c) { \
         x_pack_array(writer, x_list_size(&c->list->head)); }",
    );
}

#[test]
fn fail_closed_on_uncontracted_non_borrowed_or_effectful_calls() {
    expect_unknown(
        "uncontracted second sibling call",
        "__SIZE_TYPE__ w(struct x_box *a, struct x_box *b) { \
         __SIZE_TYPE__ len = x_len(a->p) + y_uncontracted(b->q); \
         return len; }",
    );
    expect_unknown(
        "uncontracted inner nested call in bare call",
        "void w(struct x_box *d, struct x_box *s) { \
         x_store(&d->val, y_uncontracted_load(&s->val)); }",
    );
    expect_unknown(
        "uncontracted inner nested call in scalar decl",
        "unsigned long long w(struct x_box *s) { \
         unsigned long long d = x_to_d64(y_uncontracted_load(&s->val)); \
         return d; }",
    );
    expect_unknown(
        "uncontracted outer nested call",
        "void w(struct x_box *d, struct x_box *s) { \
         y_uncontracted_store(&d->val, x_load(&s->val)); }",
    );
    expect_unknown(
        "releasing second sibling call",
        "unsigned long long w(struct x_box *a, struct x_box *b) { \
         unsigned long long n = x_len(a->p) + x_release_ret(b->q); \
         return n; }",
    );
    expect_unknown(
        "releasing inner nested call",
        "void w(struct x_box *d, struct x_box *s) { \
         x_store(&d->val, x_release_ret(s->p)); }",
    );
    expect_unknown(
        "owning-result second sibling call",
        "unsigned long long w(struct x_box *a, struct x_box *b) { \
         unsigned long long n = x_len(a->p) + (unsigned long long)x_dup(b->q); \
         return n; }",
    );
    expect_unknown(
        "callback-invoking second sibling call",
        "unsigned long long w(struct x_box *a, struct x_box *b) { \
         unsigned long long n = x_len(a->p) + x_cb_invoke(b->q); \
         return n; }",
    );
    expect_unknown(
        "retaining inner nested call",
        "void w(struct x_box *d, struct x_box *s) { \
         x_store(&d->val, x_retain(d->p, s->p)); }",
    );
    expect_unknown(
        "over-bound call count (17 > MAX_SCALAR_CALLS=16)",
        "__SIZE_TYPE__ w(struct x_box *a) { \
         __SIZE_TYPE__ n = x_len(a->p) + x_len(a->p) + x_len(a->p) + x_len(a->p) \
         + x_len(a->p) + x_len(a->p) + x_len(a->p) + x_len(a->p) \
         + x_len(a->p) + x_len(a->p) + x_len(a->p) + x_len(a->p) \
         + x_len(a->p) + x_len(a->p) + x_len(a->p) + x_len(a->p) \
         + x_len(a->p); \
         return n; }",
    );
}

#[test]
fn uaf_and_null_base_in_second_or_nested_call_are_caught() {
    expect_not_safe_with_diagnostic(
        "use-after-free in second sibling call's argument",
        "__SIZE_TYPE__ w(struct x_box *a, const char *s) { \
         char *p = x_dup(s); \
         if (!p) return 0; \
         x_free(p); \
         __SIZE_TYPE__ n = x_len(a->p) + x_len(p); \
         return n; }",
    );
    expect_not_safe_with_diagnostic(
        "use-after-free on dereferenced base in nested inner call",
        "void w(struct x_box *d) { \
         struct x_box *s = x_box_new(); \
         x_free(s); \
         x_store(&d->val, x_len(s->p)); }",
    );
    expect_not_safe_with_diagnostic(
        "use-after-free on dereferenced base in nested inner call inside scalar decl",
        "unsigned long long w(struct x_box *d) { \
         struct x_box *s = x_box_new(); \
         x_free(s); \
         unsigned long long n = x_to_d64(x_len(s->p)) + d->val; \
         return n; }",
    );
    expect_not_safe_with_diagnostic(
        "null base in second sibling call's argument",
        "__SIZE_TYPE__ w(struct x_box *a) { \
         struct x_box *b = 0; \
         __SIZE_TYPE__ n = x_len(a->p) + x_len(b->q); \
         return n; }",
    );
    expect_not_safe_with_diagnostic(
        "null base in nested inner call's argument",
        "void w(struct x_box *d) { \
         struct x_box *s = 0; \
         x_store(&d->val, x_len(s->p)); }",
    );
    expect_not_safe_with_diagnostic(
        "null base in nested outer call's argument",
        "void w(struct x_box *s) { \
         struct x_box *d = 0; \
         x_store(&d->counts[0], x_load(&s->val)); }",
    );
    expect_not_safe_with_diagnostic(
        "null base in outer argument mixing indirect read and nested call",
        "unsigned long long w(struct x_box *b, struct x_box *s) { \
         struct x_box *a = 0; \
         unsigned long long z = x_combine(a->val + x_load(&b->val), x_load(&s->val)); \
         return z; }",
    );
}

/// The known limit of the borrow-liveness check (contract specification, the
/// caller-side refusal of `resource_borrowed`): a possibly-null binding is
/// never refused, so without the null check a released `p` is not reported.
/// `BorrowLiveness.a_possibly_null_binding_is_never_refused` states it. The
/// shape is the same with one call, so it is no property of this card.
#[test]
fn a_possibly_null_released_actual_is_the_recorded_limit() {
    for call in ["x_len(p)", "x_len(a->p) + x_len(p)"] {
        expect_safe(
            "possibly-null released actual",
            &format!(
                "__SIZE_TYPE__ w(struct x_box *a, const char *s) {{ \
                 char *p = x_dup(s); x_free(p); \
                 __SIZE_TYPE__ n = {call}; return n; }}"
            ),
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/ag1_two_borrowed_calls.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ag1_two_borrowed_calls",
        "w",
        "ag1_two_borrowed_calls",
        &verdict_lock::canonical_contracts_sha256(&[("ag1_two_borrowed_calls.qv", CONTRACTS)]),
        &[
            (
                "positive_multiple_and_nested_borrowed_calls_are_safe",
                positive_multiple_and_nested_borrowed_calls_are_safe as fn(),
            ),
            (
                "fail_closed_on_uncontracted_non_borrowed_or_effectful_calls",
                fail_closed_on_uncontracted_non_borrowed_or_effectful_calls as fn(),
            ),
            (
                "uaf_and_null_base_in_second_or_nested_call_are_caught",
                uaf_and_null_base_in_second_or_nested_call_are_caught as fn(),
            ),
            (
                "a_possibly_null_released_actual_is_the_recorded_limit",
                a_possibly_null_released_actual_is_the_recorded_limit as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ag1_two_borrowed_calls.verdicts.lock"));
}
