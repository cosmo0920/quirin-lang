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

//! Card **W45-SUB-OBJECT-STORE-FORMAL-VALUE** — boundary conformance tests
//! verifying that storing a formal parameter's pointer into a record member
//! (into a tracked record, into a local struct, through a cast, through a
//! local alias, through a multi-hop chain such as `next->prev = new`, with
//! pointer arithmetic, or via a list-link helper `link_node(head, item)`
//! called by an allocating caller) never validates as `Safe` with the stored
//! formal marked `Borrowed` or hides an escape.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long` at contract positions, no `typedef enum`, no hosted headers).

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
extern fn x_rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_node_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_node_free(n: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(n, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__`, no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
struct x_rec { char *p; const char *label; int count; __SIZE_TYPE__ size; struct x_rec *next; }; \
struct x_node { struct x_node *prev; struct x_node *next; }; \
struct x_rec *x_rec_new(void); void x_rec_free(struct x_rec *r); \
struct x_node *x_node_new(void); void x_node_free(struct x_node *n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_formal_value.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store formal value test: {reason}");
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

// -- Negative fail-closed controls: formal pointers stored into records ------

#[test]
fn formal_pointer_into_tracked_record_refuses() {
    expect_not_safe(
        "direct formal pointer stored into tracked record `r->p = arg`",
        "void w(char *arg) { struct x_rec *r = x_rec_new(); r->p = arg; x_rec_free(r); }",
    );
    expect_not_safe(
        "cast formal pointer stored into tracked record `r->p = (char *)arg`",
        "void w(const char *arg) { struct x_rec *r = x_rec_new(); r->p = (char *)arg; x_rec_free(r); }",
    );
    expect_not_safe(
        "local alias of formal stored into tracked record `tmp = arg; r->p = tmp`",
        "void w(char *arg) { struct x_rec *r = x_rec_new(); char *tmp = arg; r->p = tmp; x_rec_free(r); }",
    );
}

#[test]
fn formal_pointer_into_local_struct_refuses() {
    expect_not_safe(
        "direct formal pointer stored into local struct `s.p = arg`",
        "void w(char *arg) { struct x_rec s; s.p = arg; }",
    );
    expect_not_safe(
        "cast formal pointer stored into local struct `s.p = (char *)arg`",
        "void w(const char *arg) { struct x_rec s; s.p = (char *)arg; }",
    );
    expect_not_safe(
        "formal pointer stored via address of local struct `(&s)->p = arg`",
        "void w(char *arg) { struct x_rec s; (&s)->p = arg; }",
    );
    expect_not_safe(
        "local alias of formal stored into local struct `tmp = arg; s.p = tmp`",
        "void w(char *arg) { struct x_rec s; char *tmp = arg; s.p = tmp; }",
    );
}

#[test]
fn formal_pointer_chain_cast_and_offset_refuse() {
    expect_not_safe(
        "multi-hop list-link store `head->next->prev = item` (cfl_list_add / mk_list_add shape)",
        "void w(struct x_node *head, struct x_node *item) { head->next->prev = item; }",
    );
    expect_not_safe(
        "cast formal pointer in multi-hop store `head->next->prev = (struct x_node *)arg`",
        "void w(struct x_node *head, void *arg) { head->next->prev = (struct x_node *)arg; }",
    );
    expect_not_safe(
        "rebound formal base with cast formal value `r = r->next; r->p = (char *)arg`",
        "void w(struct x_rec *r, const char *arg) { r = r->next; r->p = (char *)arg; }",
    );
    expect_not_safe(
        "formal pointer + scalar offset stored into record `r->p = arg + len`",
        "void w(struct x_rec *r, char *arg, __SIZE_TYPE__ len) { r->p = arg + len; }",
    );
}

#[test]
fn list_link_helper_called_by_allocating_caller_never_hides_escape() {
    expect_not_safe(
        "direct link_node(&local_head, item) called by allocating caller that exits without freeing item",
        "static void link_node(struct x_node *head, struct x_node *item) { head->next = item; }\n\
         void w(void) { struct x_node local_head; struct x_node *item = x_node_new(); link_node(&local_head, item); }",
    );
    expect_not_safe(
        "direct link_node(head, item) called by allocating caller that frees linked item",
        "static void link_node(struct x_node *head, struct x_node *item) { head->next = item; }\n\
         void w(struct x_node *head) { struct x_node *item = x_node_new(); link_node(head, item); x_node_free(item); }",
    );
    expect_not_safe(
        "multi-hop link_node(head, item) (`head->next->prev = item`) called by allocating caller",
        "static void link_node(struct x_node *head, struct x_node *item) { head->next->prev = item; }\n\
         void w(struct x_node *head) { struct x_node *item = x_node_new(); link_node(head, item); x_node_free(item); }",
    );
}

// -- Positive controls: custody-neutral values remain Safe -------------------

#[test]
fn null_and_string_literal_pointer_stores_are_safe() {
    expect_safe(
        "null constant `0` stored into record pointer member `r->p = 0`",
        "void w(struct x_rec *r) { r->p = 0; }",
    );
    expect_safe(
        "cast null constant `((void *)0)` stored into record pointer member",
        "void w(struct x_rec *r) { r->p = ((void *)0); }",
    );
    expect_safe(
        "string literal stored into record pointer member `r->label = \"ok\"`",
        "void w(struct x_rec *r) { r->label = \"ok\"; }",
    );
    expect_safe(
        "null and string literal stored into local struct pointer members",
        "void w(void) { struct x_rec s; s.p = 0; s.label = \"ok\"; }",
    );
    expect_safe(
        "untracked null-initialized local pointer stored into `r->p`",
        "void w(struct x_rec *r) { char *p = 0; r->p = p; }",
    );
}

#[test]
fn untracked_scalar_stores_are_safe() {
    expect_safe(
        "untracked local scalar stored into `r->count`",
        "void w(struct x_rec *r) { int n = 42; r->count = n; }",
    );
    expect_safe(
        "__SIZE_TYPE__ scalar formal stored into `r->size`",
        "void w(struct x_rec *r, __SIZE_TYPE__ n) { r->size = n; }",
    );
    expect_safe(
        "untracked local scalar stored into local struct `s.count`",
        "void w(void) { struct x_rec s; int n = 7; s.count = n; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_formal_value.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_formal_value",
        "w",
        "sub_object_store_formal_value",
        &verdict_lock::canonical_contracts_sha256(&[(
            "sub_object_store_formal_value.qv",
            CONTRACTS,
        )]),
        &[
            (
                "formal_pointer_into_tracked_record_refuses",
                formal_pointer_into_tracked_record_refuses as fn(),
            ),
            (
                "formal_pointer_into_local_struct_refuses",
                formal_pointer_into_local_struct_refuses as fn(),
            ),
            (
                "formal_pointer_chain_cast_and_offset_refuse",
                formal_pointer_chain_cast_and_offset_refuse as fn(),
            ),
            (
                "list_link_helper_called_by_allocating_caller_never_hides_escape",
                list_link_helper_called_by_allocating_caller_never_hides_escape as fn(),
            ),
            (
                "null_and_string_literal_pointer_stores_are_safe",
                null_and_string_literal_pointer_stores_are_safe as fn(),
            ),
            (
                "untracked_scalar_stores_are_safe",
                untracked_scalar_stores_are_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/sub_object_store_formal_value.verdicts.lock"
    ));
}
