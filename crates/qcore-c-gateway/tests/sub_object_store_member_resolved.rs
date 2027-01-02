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

//! Card **W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED** — per-member resolution for
//! sub-object stores into structs with unreadable sibling members (function
//! pointers, bitfields, inline aggregates) and `enum` / defining-typedef
//! `enum` scalar members.
//!
//! All synthetic fixtures use LLP64-safe types at contract positions
//! (`__SIZE_TYPE__`, no plain `long`, no enumeration types at contract
//! positions, no hosted headers).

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
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_rec_new(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` at contract positions; enum types
// appear only in struct fields (never at a contracted callee's parameter or
// result position).
const DECLARATIONS: &str = "\
char *x_dup(const char *s); void x_free(void *p); \
void *x_rec_new(__SIZE_TYPE__ n); void x_rec_free(void *r); \
enum my_kind { K_A = 1, K_B = 2 }; \
typedef enum { E_OK = 0, E_FAIL = 1 } my_err_t; \
typedef enum { T_X = 10, T_Y = 20 } my_tag_t; \
typedef my_err_t my_err_alias_t; \
struct rec_with_cb { \
    int err; \
    char *name; \
    void (*cb)(int code, void *opaque); \
    int (*cbs[2])(void); \
    enum my_kind kind; \
    my_err_t err_code; \
    my_err_alias_t err_alias; \
    volatile int vol_err; \
    _Atomic int atom_err; \
}; \
struct rec_with_bitfield { \
    int err; \
    char *name; \
    unsigned flags : 3; \
    my_tag_t tag; \
}; \
struct rec_with_inline_union { \
    int err; \
    char *name; \
    union { int u_err; void *u_ptr; }; \
}; \
union rec_union { \
    int err; \
    char *name; \
};";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_member_resolved.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store member resolved test: {reason}");
            false
        }
    }
}

fn status_of(body: &str) -> (&'static str, String) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            ("Safe", String::new())
        }
        UnrestrictedLegacyResult::Unsafe(d) => ("Unsafe", format!("{d:?}")),
        UnrestrictedLegacyResult::Unknown { .. } => ("Unknown", format!("{result:?}")),
    }
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, detail) = status_of(body);
    assert_eq!(status, "Safe", "{label}: {detail}\n{body}");
}

fn expect_not_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, _detail) = status_of(body);
    assert_ne!(status, "Safe", "fail-closed violation ({label})\n{body}");
}

// -- Positive admissions: unreadable siblings do not block clean members -----

#[test]
fn struct_with_function_pointer_siblings_admits_scalar_and_pointer_stores() {
    expect_safe(
        "scalar store `r->err = 1;` beside callback & callback-array siblings",
        "void w(struct rec_with_cb *r) { r->err = 1; }",
    );
    expect_safe(
        "parenthesised scalar store `(r)->err = 1;`",
        "void w(struct rec_with_cb *r) { (r)->err = 1; }",
    );
    expect_safe(
        "string literal pointer store `r->name = \"ok\";`",
        "void w(struct rec_with_cb *r) { r->name = \"ok\"; }",
    );
    expect_safe(
        "null pointer store `r->name = 0;`",
        "void w(struct rec_with_cb *r) { r->name = 0; }",
    );
    expect_safe(
        "live tracked base `r->err = 1;` then release",
        "void w(void) { struct rec_with_cb *r = x_rec_new(1); r->err = 1; x_rec_free(r); }",
    );
}

#[test]
fn struct_with_bitfield_and_inline_union_siblings_admits_clean_members() {
    expect_safe(
        "scalar + literal store beside bitfield sibling",
        "void w(struct rec_with_bitfield *r) { r->err = 1; r->name = \"ok\"; }",
    );
    expect_safe(
        "local object store beside bitfield sibling",
        "void w(void) { struct rec_with_bitfield s; s.err = 1; s.name = 0; }",
    );
    expect_safe(
        "scalar + literal store beside anonymous inline union sibling",
        "void w(struct rec_with_inline_union *r) { r->err = 1; r->name = \"ok\"; }",
    );
}

#[test]
fn enum_and_defining_enum_typedef_field_stores_are_admitted() {
    expect_safe(
        "tagged `enum my_kind` field store `r->kind = K_A;`",
        "void w(struct rec_with_cb *r) { r->kind = K_A; }",
    );
    expect_safe(
        "defining-typedef `enum` field store `r->err_code = E_FAIL;`",
        "void w(struct rec_with_cb *r) { r->err_code = E_FAIL; }",
    );
    expect_safe(
        "chained alias to defining-typedef `enum` field store `r->err_alias = E_OK;`",
        "void w(struct rec_with_cb *r) { r->err_alias = E_OK; }",
    );
    expect_safe(
        "defining-typedef `enum` field beside bitfield sibling `r->tag = T_X;`",
        "void w(struct rec_with_bitfield *r) { r->tag = T_X; }",
    );
}

// -- Fail-closed negative controls: MUST NEVER be Safe -----------------------

#[test]
fn unreadable_members_and_unions_refuse() {
    expect_not_safe(
        "storing into function-pointer member of local struct `s.cb = 0;`",
        "void w(void) { struct rec_with_cb s; s.cb = 0; }",
    );
    expect_not_safe(
        "storing into function-pointer array member `s.cbs[0] = 0;`",
        "void w(void) { struct rec_with_cb s; s.cbs[0] = 0; }",
    );
    expect_not_safe(
        "storing into anonymous inline union arm `r->u_err = 1;` of tracked base",
        "void w(void) { struct rec_with_inline_union *r = x_rec_new(1); r->u_err = 1; x_rec_free(r); }",
    );
    expect_not_safe(
        "storing into anonymous inline union pointer arm `r->u_ptr = 0;` of tracked base",
        "void w(void) { struct rec_with_inline_union *r = x_rec_new(1); r->u_ptr = 0; x_rec_free(r); }",
    );
    expect_not_safe(
        "storing into union record pointer member `u->name = \"a\";` of tracked base",
        "void w(void) { union rec_union *u = x_rec_new(1); u->name = \"a\"; x_rec_free(u); }",
    );
    expect_not_safe(
        "storing into local union record `u.name = \"a\";`",
        "void w(void) { union rec_union u; u.name = \"a\"; }",
    );
    expect_not_safe(
        "storing into volatile member `r->vol_err = 1;` of tracked base",
        "void w(void) { struct rec_with_cb *r = x_rec_new(1); r->vol_err = 1; x_rec_free(r); }",
    );
    expect_not_safe(
        "storing into _Atomic member `r->atom_err = 1;` of tracked base",
        "void w(void) { struct rec_with_cb *r = x_rec_new(1); r->atom_err = 1; x_rec_free(r); }",
    );
}

#[test]
fn owned_formal_and_freed_base_controls_refuse() {
    expect_not_safe(
        "storing owned value into local struct `s_obj.name = s;` without releasing",
        "void w(void) { struct rec_with_cb s_obj; char *s = x_dup(\"a\"); s_obj.name = s; }",
    );
    expect_not_safe(
        "storing owned value and freeing `r->name = s; x_free(s);`",
        "void w(struct rec_with_bitfield *r) { char *s = x_dup(\"a\"); r->name = s; x_free(s); }",
    );
    expect_not_safe(
        "storing formal pointer into tracked base `r->name = s;`",
        "void w(char *s) { struct rec_with_cb *r = x_rec_new(1); r->name = s; x_rec_free(r); }",
    );
    expect_not_safe(
        "storing through freed base `x_rec_free(r); r->err = 1;`",
        "void w(void) { struct rec_with_cb *r = x_rec_new(1); x_rec_free(r); r->err = 1; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_member_resolved.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_member_resolved",
        "w",
        "sub_object_store_member_resolved",
        &verdict_lock::canonical_contracts_sha256(&[(
            "sub_object_store_member_resolved.qv",
            CONTRACTS,
        )]),
        &[
            (
                "struct_with_function_pointer_siblings_admits_scalar_and_pointer_stores",
                struct_with_function_pointer_siblings_admits_scalar_and_pointer_stores as fn(),
            ),
            (
                "struct_with_bitfield_and_inline_union_siblings_admits_clean_members",
                struct_with_bitfield_and_inline_union_siblings_admits_clean_members as fn(),
            ),
            (
                "enum_and_defining_enum_typedef_field_stores_are_admitted",
                enum_and_defining_enum_typedef_field_stores_are_admitted as fn(),
            ),
            (
                "unreadable_members_and_unions_refuse",
                unreadable_members_and_unions_refuse as fn(),
            ),
            (
                "owned_formal_and_freed_base_controls_refuse",
                owned_formal_and_freed_base_controls_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/sub_object_store_member_resolved.verdicts.lock"
    ));
}
