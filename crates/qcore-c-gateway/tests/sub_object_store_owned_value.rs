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

//! Card **W45-SUB-OBJECT-STORE-OWNED-VALUE** — a tracked identity stored into
//! a record keeps its refusal (`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`,
//! `crates/qcore-c-gateway/src/pointer_store.rs`).
//!
//! Storing an owned or tracked identity (owned call result, owned local
//! pointer, aliased owned pointer, derived pointer) into a local or tracked
//! record refuses fail-closed and hands on the identity without claiming a
//! false `Safe`, and releasing an identity after storing it into a
//! caller-visible record is never `Safe`. Custody-neutral values (`NULL`,
//! string literals, `None`-result all-borrowed calls) remain `Safe` with
//! rechecked certificates.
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
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_derive(p: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_interior(p, nullable); };\n\
extern fn x_label(s: ptr<const, u8>) -> ptr<const, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
char *x_derive(const char *p);\n\
const char *x_label(const char *s);\n\
__SIZE_TYPE__ x_len(const char *s);\n\
struct x_rec { int count; char *p; const char *label; struct x_rec *next; };\n\
struct x_rec *x_record(void);\n\
void x_record_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_owned_value.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store owned-value test: {reason}");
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

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for `{label}`, got {other:?}\n{body}"),
    }
}

// -- Negative fail-closed: owned / tracked values stored into records ---------

#[test]
fn storing_owned_call_result_into_local_struct_refuses() {
    assert_non_safe(
        "`s.p = x_alloc(8)` into a local struct",
        "void w(void) { struct x_rec s; s.p = x_alloc(8); }",
    );
}

#[test]
fn storing_owned_call_result_into_tracked_struct_refuses() {
    assert_non_safe(
        "`r->p = x_alloc(8)` into a tracked struct",
        "void w(void) { struct x_rec *r = x_record(); r->p = x_alloc(8); x_record_free(r); }",
    );
}

#[test]
fn storing_owned_local_pointer_into_local_struct_refuses() {
    assert_non_safe(
        "`s.p = p` with owned local pointer into local struct",
        "void w(void) { struct x_rec s; char *p = x_alloc(8); if (!p) { return; } s.p = p; }",
    );
}

#[test]
fn storing_owned_local_pointer_into_tracked_struct_refuses() {
    assert_non_safe(
        "`r->p = p` with owned local pointer into tracked struct",
        "void w(void) { struct x_rec *r = x_record(); char *p = x_alloc(8); \
         if (!p) { x_record_free(r); return; } r->p = p; x_record_free(r); }",
    );
}

#[test]
fn storing_owned_local_pointer_into_tracked_struct_parenthesised_refuses() {
    assert_non_safe(
        "`(r)->p = p` with owned local pointer into tracked struct",
        "void w(void) { struct x_rec *r = x_record(); char *p = x_alloc(8); \
         if (!p) { x_record_free(r); return; } (r)->p = p; x_record_free(r); }",
    );
}

#[test]
fn storing_aliased_owned_pointer_into_local_struct_refuses() {
    assert_non_safe(
        "`q = p; s.p = q` aliased owned pointer into local struct",
        "void w(void) { struct x_rec s; char *p = x_alloc(8); if (!p) { return; } \
         char *q = p; s.p = q; }",
    );
}

#[test]
fn storing_aliased_owned_pointer_into_caller_record_refuses() {
    assert_non_safe(
        "`q = p; r->p = q; x_free(p);` aliased owned pointer stored into caller record then freed",
        "void w(struct x_rec *r) { char *p = x_alloc(8); if (!p) { return; } \
         char *q = p; r->p = q; x_free(p); }",
    );
}

#[test]
fn storing_derived_pointer_into_local_struct_refuses() {
    assert_non_safe(
        "`d = x_derive(p); s.p = d` derived pointer into local struct",
        "void w(void) { struct x_rec s; char *p = x_alloc(8); if (!p) { return; } \
         char *d = x_derive(p); s.p = d; x_free(p); }",
    );
}

#[test]
fn storing_derived_pointer_into_tracked_struct_refuses() {
    assert_non_safe(
        "`d = x_derive(p); r->p = d` derived pointer into tracked struct",
        "void w(void) { struct x_rec *r = x_record(); char *p = x_alloc(8); \
         if (!p) { x_record_free(r); return; } char *d = x_derive(p); r->p = d; \
         x_free(p); x_record_free(r); }",
    );
}

#[test]
fn storing_derived_pointer_into_caller_record_refuses() {
    assert_non_safe(
        "`d = x_derive(p); r->p = d` derived pointer into caller record",
        "void w(struct x_rec *r) { char *p = x_alloc(8); if (!p) { return; } \
         char *d = x_derive(p); r->p = d; x_free(p); }",
    );
}

#[test]
fn releasing_after_storing_into_caller_visible_record_refuses() {
    assert_non_safe(
        "`r->p = p; x_free(p);` release after storing into caller-visible record",
        "void w(struct x_rec *r) { char *p = x_alloc(8); if (!p) { return; } \
         r->p = p; x_free(p); }",
    );
}

// -- Positive controls: custody-neutral stores remain Safe --------------------

#[test]
fn storing_null_into_pointer_member_is_safe() {
    assert_safe(
        "`r->p = NULL; r->next = 0;`",
        "void w(struct x_rec *r) { r->p = ((void *) 0); r->next = 0; }",
    );
}

#[test]
fn storing_string_literal_into_pointer_member_is_safe() {
    assert_safe(
        "`r->label = \"ok\";`",
        "void w(struct x_rec *r) { r->label = \"ok\"; }",
    );
}

#[test]
fn storing_static_none_call_result_into_pointer_member_is_safe() {
    assert_safe(
        "`r->label = x_label(s);`",
        "void w(struct x_rec *r, const char *s) { r->label = x_label(s); }",
    );
}

#[test]
fn storing_static_none_call_result_into_scalar_member_is_safe() {
    assert_safe(
        "`r->count = x_len(s);`",
        "void w(struct x_rec *r, const char *s) { r->count = x_len(s); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_owned_value.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_owned_value",
        "w",
        "sub_object_store_owned_value",
        &verdict_lock::canonical_contracts_sha256(&[(
            "sub_object_store_owned_value.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "storing_owned_call_result_into_local_struct_refuses",
                storing_owned_call_result_into_local_struct_refuses as fn(),
            ),
            (
                "storing_owned_call_result_into_tracked_struct_refuses",
                storing_owned_call_result_into_tracked_struct_refuses as fn(),
            ),
            (
                "storing_owned_local_pointer_into_local_struct_refuses",
                storing_owned_local_pointer_into_local_struct_refuses as fn(),
            ),
            (
                "storing_owned_local_pointer_into_tracked_struct_refuses",
                storing_owned_local_pointer_into_tracked_struct_refuses as fn(),
            ),
            (
                "storing_owned_local_pointer_into_tracked_struct_parenthesised_refuses",
                storing_owned_local_pointer_into_tracked_struct_parenthesised_refuses as fn(),
            ),
            (
                "storing_aliased_owned_pointer_into_local_struct_refuses",
                storing_aliased_owned_pointer_into_local_struct_refuses as fn(),
            ),
            (
                "storing_aliased_owned_pointer_into_caller_record_refuses",
                storing_aliased_owned_pointer_into_caller_record_refuses as fn(),
            ),
            (
                "storing_derived_pointer_into_local_struct_refuses",
                storing_derived_pointer_into_local_struct_refuses as fn(),
            ),
            (
                "storing_derived_pointer_into_tracked_struct_refuses",
                storing_derived_pointer_into_tracked_struct_refuses as fn(),
            ),
            (
                "storing_derived_pointer_into_caller_record_refuses",
                storing_derived_pointer_into_caller_record_refuses as fn(),
            ),
            (
                "releasing_after_storing_into_caller_visible_record_refuses",
                releasing_after_storing_into_caller_visible_record_refuses as fn(),
            ),
            (
                "storing_null_into_pointer_member_is_safe",
                storing_null_into_pointer_member_is_safe as fn(),
            ),
            (
                "storing_string_literal_into_pointer_member_is_safe",
                storing_string_literal_into_pointer_member_is_safe as fn(),
            ),
            (
                "storing_static_none_call_result_into_pointer_member_is_safe",
                storing_static_none_call_result_into_pointer_member_is_safe as fn(),
            ),
            (
                "storing_static_none_call_result_into_scalar_member_is_safe",
                storing_static_none_call_result_into_scalar_member_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/sub_object_store_owned_value.verdicts.lock"
    ));
}
