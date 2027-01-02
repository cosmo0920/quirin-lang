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

//! Card **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED** — untagged `typedef struct { ... } T;`
//! and pointer typedefs (`typedef struct foo *foo_t;` / `typedef struct { ... } *T_ptr;`)
//! as sub-object store roots.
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

const DECLARATIONS: &str = "\
char *x_dup(const char *s); void x_free(void *p); \
void *x_rec_new(__SIZE_TYPE__ n); void x_rec_free(void *r); \
typedef struct { int x; char *p; } rec_t; \
typedef rec_t rec_alias_t; \
typedef rec_t *rec_anon_ptr_t; \
struct rec { int x; char *p; }; \
typedef struct rec *rec_ptr_t; \
typedef rec_ptr_t rec_ptr_alias_t; \
typedef struct { int x; char *p; } *anon_def_ptr_t; \
typedef anon_def_ptr_t anon_def_ptr_alias_t; \
typedef struct tagged_def { int x; char *p; } *tagged_def_ptr_t; \
typedef union { int x; char *p; } union_anon_t; \
union u_rec { int x; char *p; }; \
typedef union u_rec *union_ptr_t; \
typedef union { int x; char *p; } *union_def_ptr_t; \
typedef struct { int bits : 4; int x; char *p; } bitfield_rec_t; \
typedef bitfield_rec_t *bitfield_ptr_t; \
static rec_t g_rec; \
static rec_ptr_t g_rec_ptr;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_root_typedef.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store root typedef test: {reason}");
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

// -- Positive admissions: untagged `typedef struct { ... } rec_t;` -----------

#[test]
fn untagged_struct_typedef_roots_are_admitted() {
    expect_safe(
        "scalar store through `rec_t *r`",
        "void w(rec_t *r, int v) { r->x = v; }",
    );
    expect_safe(
        "null pointer store through `rec_t *r`",
        "void w(rec_t *r) { r->p = 0; }",
    );
    expect_safe(
        "string literal store through `rec_t *r`",
        "void w(rec_t *r) { r->p = \"lit\"; }",
    );
    expect_safe(
        "local object `rec_t s; s.x = v; s.p = 0;`",
        "void w(int v) { rec_t s; s.x = v; s.p = 0; }",
    );
    expect_safe(
        "local array `rec_t arr[2]; arr[i].x = v;`",
        "void w(int i, int v) { rec_t arr[2]; arr[i].x = v; }",
    );
    expect_safe(
        "alias to untagged struct typedef `rec_alias_t *r`",
        "void w(rec_alias_t *r, int v) { r->x += v; r->p = 0; }",
    );
    expect_safe(
        "live tracked `rec_t *r = x_rec_new(1); r->x = 1; x_rec_free(r);`",
        "void w(void) { rec_t *r = x_rec_new(1); r->x = 1; x_rec_free(r); }",
    );
}

// -- Positive admissions: pointer typedefs -----------------------------------

#[test]
fn pointer_typedef_roots_are_admitted() {
    expect_safe(
        "`typedef struct rec *rec_ptr_t;` scalar store",
        "void w(rec_ptr_t r, int v) { r->x = v; }",
    );
    expect_safe(
        "`typedef struct rec *rec_ptr_t;` null pointer store",
        "void w(rec_ptr_t r) { r->p = 0; }",
    );
    expect_safe(
        "`typedef struct rec *rec_ptr_t;` compound assign + literal store",
        "void w(rec_ptr_t r) { r->x += 1; r->p = \"ok\"; }",
    );
    expect_safe(
        "`typedef struct rec *rec_ptr_t;` subscripted element store",
        "void w(rec_ptr_t r, int i, int v) { r[i].x = v; }",
    );
    expect_safe(
        "`typedef rec_ptr_t rec_ptr_alias_t;` alias to pointer typedef",
        "void w(rec_ptr_alias_t r, int v) { r->x = v; r->p = 0; }",
    );
    expect_safe(
        "`rec_ptr_t *pp` dereference root `(*pp)->x = v;`",
        "void w(rec_ptr_t *pp, int v) { (*pp)->x = v; }",
    );
    expect_safe(
        "`typedef rec_t *rec_anon_ptr_t;` pointer typedef to untagged struct typedef",
        "void w(rec_anon_ptr_t r, int v) { r->x = v; r->p = 0; }",
    );
    expect_safe(
        "live tracked `rec_ptr_t r = x_rec_new(1); r->x = 1; x_rec_free(r);`",
        "void w(void) { rec_ptr_t r = x_rec_new(1); r->x = 1; x_rec_free(r); }",
    );
}

#[test]
fn defining_pointer_typedef_roots_are_admitted() {
    expect_safe(
        "`typedef struct { int x; char *p; } *anon_def_ptr_t;` scalar + null store",
        "void w(anon_def_ptr_t r, int v) { r->x = v; r->p = 0; }",
    );
    expect_safe(
        "`typedef anon_def_ptr_t anon_def_ptr_alias_t;` alias to anonymous defining pointer typedef",
        "void w(anon_def_ptr_alias_t r, int v) { r->x += v; r->p = \"ok\"; }",
    );
    expect_safe(
        "`anon_def_ptr_t *pp` dereference root `(*pp)->x = v;`",
        "void w(anon_def_ptr_t *pp, int v) { (*pp)->x = v; }",
    );
    expect_safe(
        "`typedef struct tagged_def { int x; char *p; } *tagged_def_ptr_t;`",
        "void w(tagged_def_ptr_t r, int v) { r->x = v; r->p = 0; }",
    );
    expect_safe(
        "`void *` cast to pointer typedef `((rec_ptr_t)v)->x = 1;`",
        "void w(void *v) { ((rec_ptr_t)v)->x = 1; }",
    );
    expect_safe(
        "`void *` cast to anonymous defining pointer typedef `((anon_def_ptr_t)v)->x = 1;`",
        "void w(void *v) { ((anon_def_ptr_t)v)->x = 1; }",
    );
}

// -- Fail-closed negative controls: MUST NEVER be Safe -----------------------

#[test]
fn union_and_incomplete_typedef_roots_refuse() {
    expect_not_safe(
        "anonymous union typedef pointer store `union_anon_t *u; u->p = 0;`",
        "void w(union_anon_t *u) { u->p = 0; }",
    );
    expect_not_safe(
        "named union pointer typedef pointer store `union_ptr_t u; u->p = 0;`",
        "void w(union_ptr_t u) { u->p = 0; }",
    );
    expect_not_safe(
        "anonymous defining union pointer typedef pointer store `union_def_ptr_t u; u->p = 0;`",
        "void w(union_def_ptr_t u) { u->p = 0; }",
    );
    expect_not_safe(
        "void* cast to anonymous union typedef `((union_anon_t *)v)->p = \"lit\";`",
        "void w(void *v) { ((union_anon_t *)v)->p = \"lit\"; }",
    );
    expect_not_safe(
        "void* cast to union pointer typedef `((union_ptr_t)v)->p = \"lit\";`",
        "void w(void *v) { ((union_ptr_t)v)->p = \"lit\"; }",
    );
}

#[test]
fn file_scope_roots_refuse() {
    expect_not_safe(
        "file-scope untagged struct pointer store `g_rec.p = \"lit\";` (CTWIN-PUBLISH)",
        "void w(void) { g_rec.p = \"lit\"; }",
    );
    expect_not_safe(
        "file-scope pointer typedef owned store `g_rec_ptr->p = s;` (CTWIN-PUBLISH)",
        "void w(void) { char *s = x_dup(\"a\"); g_rec_ptr->p = s; }",
    );
}

#[test]
fn owned_and_formal_value_stores_and_freed_bases_refuse() {
    expect_not_safe(
        "owned value stored into local untagged struct typedef `r.p = s;`",
        "void w(void) { rec_t r; char *s = x_dup(\"a\"); r.p = s; }",
    );
    expect_not_safe(
        "owned value stored and freed through pointer typedef `r->p = s; x_free(s);`",
        "void w(rec_ptr_t r) { char *s = x_dup(\"a\"); r->p = s; x_free(s); }",
    );
    expect_not_safe(
        "owned value stored and freed through anonymous defining pointer typedef `r->p = s; x_free(s);`",
        "void w(anon_def_ptr_t r) { char *s = x_dup(\"a\"); r->p = s; x_free(s); }",
    );
    expect_not_safe(
        "freed formal pointer stored through pointer typedef `x_free(s); r->p = s;`",
        "void w(rec_ptr_t r, char *s) { x_free(s); r->p = s; }",
    );
    expect_not_safe(
        "freed base through pointer typedef `r->x = 1;`",
        "void w(void) { rec_ptr_t r = x_rec_new(1); x_rec_free(r); r->x = 1; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_root_typedef.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_root_typedef",
        "w",
        "sub_object_store_root_typedef",
        &verdict_lock::canonical_contracts_sha256(&[(
            "sub_object_store_root_typedef.qv",
            CONTRACTS,
        )]),
        &[
            (
                "untagged_struct_typedef_roots_are_admitted",
                untagged_struct_typedef_roots_are_admitted as fn(),
            ),
            (
                "pointer_typedef_roots_are_admitted",
                pointer_typedef_roots_are_admitted as fn(),
            ),
            (
                "defining_pointer_typedef_roots_are_admitted",
                defining_pointer_typedef_roots_are_admitted as fn(),
            ),
            (
                "union_and_incomplete_typedef_roots_refuse",
                union_and_incomplete_typedef_roots_refuse as fn(),
            ),
            ("file_scope_roots_refuse", file_scope_roots_refuse as fn()),
            (
                "owned_and_formal_value_stores_and_freed_bases_refuse",
                owned_and_formal_value_stores_and_freed_bases_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/sub_object_store_root_typedef.verdicts.lock"
    ));
}
