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

//! Card **W44-CHAIN-UNDECLARED-ROOT** — bounded member chains whose root is an
//! unshadowed file-scope record object, record pointer, or record array
//! declared at translation-unit scope, preserving the `CTWIN-PUBLISH`
//! publication premise and fail-closed declaration checks.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long` at contract positions, no `typedef enum`, no hosted headers).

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
extern fn x_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_a_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_a_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_c_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_c_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_open(path: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(path);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };\n\
extern fn k_close(fd: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor); ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` instead of `unsigned long`, no
// `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *x_new(void); void x_free(void *r); \
int k_open(const char *path); int k_close(int fd); \
struct c { int n; char *s; }; \
struct b { struct c *c; int k; struct c inner; int arr[4]; }; \
struct a { struct b *b; int m; }; \
typedef struct a a_t; \
typedef struct a *a_ptr_t; \
struct loop { struct loop *next; int v; }; \
union u_leaf { int k; char *p; }; \
struct u_wrap { union u_leaf u; }; \
struct vol_box { volatile int v; struct b *b; }; \
struct a *x_a_new(void); void x_a_free(struct a *r); \
struct c *x_c_new(void); void x_c_free(struct c *r); \
extern struct a *g_ptr; \
static struct a *g_static_ptr; \
extern struct a *g_redecl; \
struct a *g_redecl = 0; \
extern a_t *g_typed_ptr; \
extern a_ptr_t g_ptr_alias; \
static struct b g_obj; \
static struct b g_arr[4]; \
extern struct loop *g_loop; \
extern struct u_wrap *g_u_wrap; \
extern volatile struct a *g_vol_ptr; \
extern struct vol_box *g_vol_box; \
extern _Atomic(struct a *) g_atom_ptr;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_undeclared_root.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent chain_undeclared_root test: {reason}");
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

#[test]
fn file_scope_record_pointer_chains_admitted() {
    if !clang_available() {
        return;
    }
    // 1. Read, scalar store, compound store, increment through extern file-scope pointer.
    assert_eq!(
        status_of(
            "int w(int x) { \
                 int y = g_ptr->b->k; \
                 g_ptr->b->k = x; \
                 g_ptr->b->c->n += y; \
                 g_ptr->b->k++; \
                 return g_ptr->b->c->n; \
             }"
        ),
        "Safe"
    );
    // 2. Controlling expression (condition) reading a file-scope record pointer chain.
    assert_eq!(
        status_of(
            "int w(void) { \
                 void *h = x_new(); \
                 int out = 0; \
                 if (g_ptr->b->k > 0) { \
                     out = g_ptr->b->c->n; \
                 } \
                 x_free(h); \
                 return out; \
             }"
        ),
        "Safe"
    );
    // 3. Dereferenced `(*g_ptr).b->k`, `static` file-scope pointer, agreeing redeclaration,
    //    and typedef-spelled file-scope record pointers.
    assert_eq!(
        status_of(
            "int w(int x) { \
                 (*g_ptr).b->k = x; \
                 g_static_ptr->b->k = x; \
                 g_redecl->b->k = x; \
                 g_typed_ptr->b->k = x; \
                 g_ptr_alias->b->k = x; \
                 return g_typed_ptr->b->c->n; \
             }"
        ),
        "Safe"
    );
    // 4. Max-depth (4 selections) chain on file-scope pointer.
    assert_eq!(
        status_of("void w(int x) { g_loop->next->next->next->v = x; }"),
        "Safe"
    );
}

#[test]
fn file_scope_record_object_and_array_chains_admitted() {
    if !clang_available() {
        return;
    }
    // 1. Nested aggregate member read, store, and condition on file-scope record object.
    assert_eq!(
        status_of(
            "int w(int x) { \
                 int y = g_obj.inner.n; \
                 g_obj.inner.n = x; \
                 if (g_obj.inner.n > 0) { \
                     g_obj.arr[0] = y; \
                 } \
                 return g_obj.inner.n; \
             }"
        ),
        "Safe"
    );
    // 2. Subscripted file-scope record array (`g_arr[i].k`, `g_arr[i].inner.n`).
    assert_eq!(
        status_of(
            "int w(int i, int x) { \
                 int y = g_arr[i].k; \
                 g_arr[i].k = x; \
                 g_arr[i].inner.n = y; \
                 return g_arr[i].inner.n; \
             }"
        ),
        "Safe"
    );
    // 3. Coexistence with tracked local resources: leak is still caught as Unsafe.
    assert_eq!(
        status_of(
            "int w(int x) { \
                 void *h = x_new(); \
                 g_obj.inner.n = x; \
                 return g_ptr->b->k; \
             }"
        ),
        "Unsafe"
    );
}

#[test]
fn publication_premise_remains_fail_closed() {
    if !clang_available() {
        return;
    }
    // 1. Storing a tracked allocation into a file-scope record pointer publishes it -> Unknown.
    assert_eq!(
        status_of(
            "int w(void) { \
                 struct a *h = x_a_new(); \
                 g_ptr = h; \
                 int y = g_ptr->b->k; \
                 x_a_free(h); \
                 return y; \
             }"
        ),
        "Unknown"
    );
    // 2. Direct acquisition into a file-scope record pointer -> Unknown.
    assert_eq!(
        status_of(
            "int w(void) { \
                 g_ptr = x_a_new(); \
                 int y = g_ptr->b->k; \
                 x_a_free(g_ptr); \
                 return y; \
             }"
        ),
        "Unknown"
    );
    // 3. Storing a tracked pointer into a pointer member of a file-scope chain -> Unknown.
    assert_eq!(
        status_of(
            "void w(void) { \
                 struct c *h = x_c_new(); \
                 g_ptr->b->c = h; \
                 x_c_free(h); \
             }"
        ),
        "Unknown"
    );
    // 4. Storing a tracked integer descriptor into a scalar member of a file-scope chain -> Unknown.
    assert_eq!(
        status_of(
            "void w(const char *path) { \
                 int fd = k_open(path); \
                 if (fd < 0) { return; } \
                 g_ptr->b->k = fd; \
                 k_close(fd); \
             }"
        ),
        "Unknown"
    );
    // 5. Assigning NULL to a file-scope record pointer before dereferencing its chain -> Unknown.
    assert_eq!(
        status_of(
            "int w(void) { \
                 g_ptr = 0; \
                 return g_ptr->b->k; \
             }"
        ),
        "Unknown"
    );
}

#[test]
fn invalid_file_scope_roots_and_shadowing_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    // 1. Volatile / _Atomic file-scope roots refuse fail-closed.
    assert_eq!(
        status_of("void w(int x) { g_vol_ptr->b->k = x; }"),
        "Unknown"
    );
    assert_eq!(
        status_of("void w(int x) { g_atom_ptr->b->k = x; }"),
        "Unknown"
    );
    // 2. Record-value pointer member dereference (`g_obj.c->n`) still refuses
    //    (preserves RECORD-VALUE-NULL-MEMBER-DEREF).
    assert_eq!(status_of("void w(int x) { g_obj.c->n = x; }"), "Unknown");
    assert_eq!(
        status_of("int w(void) { int y = g_obj.c->n; return y; }"),
        "Unknown"
    );
    // 3. Local variable shadowing a file-scope record pointer takes precedence:
    //    a parameter `volatile struct a *g_ptr` shadows `extern struct a *g_ptr` -> Unknown.
    assert_eq!(
        status_of(
            "void w(volatile struct a *g_ptr, int x) { \
                 g_ptr->b->k = x; \
             }"
        ),
        "Unknown"
    );
    // 4. Local shadowing a file-scope pointer with a released allocation -> Unknown/Unsafe
    //    (never Safe).
    assert_ne!(
        status_of(
            "void w(int x) { \
                 struct a *g_ptr = x_a_new(); \
                 x_a_free(g_ptr); \
                 g_ptr->b->k = x; \
             }"
        ),
        "Safe"
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_undeclared_root.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_undeclared_root",
        "w",
        "chain_undeclared_root",
        &verdict_lock::canonical_contracts_sha256(&[("chain_undeclared_root.qcore", CONTRACTS)]),
        &[
            (
                "file_scope_record_pointer_chains_admitted",
                file_scope_record_pointer_chains_admitted as fn(),
            ),
            (
                "file_scope_record_object_and_array_chains_admitted",
                file_scope_record_object_and_array_chains_admitted as fn(),
            ),
            (
                "publication_premise_remains_fail_closed",
                publication_premise_remains_fail_closed as fn(),
            ),
            (
                "invalid_file_scope_roots_and_shadowing_refuse_fail_closed",
                invalid_file_scope_roots_and_shadowing_refuse_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_undeclared_root.verdicts.lock"));
}
