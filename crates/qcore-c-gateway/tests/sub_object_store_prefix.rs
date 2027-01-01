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

//! Card **W45-SUB-OBJECT-STORE-PREFIX** — checked cast roots (`((T *)p)->f = v`)
//! and dereference roots (`(*pp)->f = v`) in sub-object stores.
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
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_pp_new(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_pp_free(pp: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(pp, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_open(path: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(path);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };\n\
extern fn k_close(fd: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor); ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
char *x_dup(const char *s); void x_free(void *p); \
int k_open(const char *path); int k_close(int fd); \
struct x_conf { int level; int flags; }; \
typedef struct x_rec { \
    int count; \
    char *name; \
    void *data; \
    struct x_conf conf; \
    volatile int vol_f; \
    _Atomic int atom_f; \
} x_rec_t; \
struct x_other { int count; char *name; }; \
typedef union x_u { int count; char *name; } x_u_t; \
struct x_rec *x_rec_new(void); void x_rec_free(void *r); \
struct x_rec **x_pp_new(__SIZE_TYPE__ n); void x_pp_free(struct x_rec **pp);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_prefix.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store prefix test: {reason}");
            false
        }
    }
}

fn status_of(body: &str) -> (&'static str, String) {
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
    let (status, detail) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            ("Safe", String::new())
        }
        UnrestrictedLegacyResult::Unsafe(d) => ("Unsafe", format!("{d:?}")),
        UnrestrictedLegacyResult::Unknown { .. } => ("Unknown", format!("{result:?}")),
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
    (status, detail)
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

// -- Positive admissions: checked cast roots ---------------------------------

#[test]
fn matching_struct_cast_root_is_admitted() {
    expect_safe(
        "`((struct x_rec *)p)->count = v;` matching declared struct type",
        "void w(struct x_rec *p, int v) { ((struct x_rec *)p)->count = v; }",
    );
    expect_safe(
        "`((x_rec_t *)p)->count = v;` typedef matching declared struct type",
        "void w(struct x_rec *p, int v) { ((x_rec_t *)p)->count = v; }",
    );
    expect_safe(
        "`((struct x_rec *)p)->name = 0;` null pointer store through matching cast",
        "void w(struct x_rec *p) { ((struct x_rec *)p)->name = 0; }",
    );
    expect_safe(
        "live tracked `struct x_rec *` with matching cast root",
        "void w(void) { struct x_rec *p = x_rec_new(); ((struct x_rec *)p)->count = 1; x_rec_free(p); }",
    );
    expect_safe(
        "matching cast root with nested aggregate scalar store",
        "void w(struct x_rec *p, int v) { ((struct x_rec *)p)->conf.level = v; }",
    );
}

#[test]
fn void_pointer_cast_to_complete_struct_root_is_admitted() {
    expect_safe(
        "`((struct x_rec *)p)->count = v;` untracked void * cast to struct *",
        "void w(void *p, int v) { ((struct x_rec *)p)->count = v; }",
    );
    expect_safe(
        "`((x_rec_t *)p)->count += 1;` typedef struct cast with compound assign",
        "void w(void *p) { ((x_rec_t *)p)->count += 1; }",
    );
    expect_safe(
        "`((struct x_rec *)p)->name = 0;` null pointer store through void * cast",
        "void w(void *p) { ((struct x_rec *)p)->name = 0; }",
    );
    expect_safe(
        "`((struct x_rec *)p)->name = \"lit\";` literal store through void * cast",
        "void w(void *p) { ((struct x_rec *)p)->name = \"lit\"; }",
    );
    expect_safe(
        "`((struct x_rec *)p)->conf.level = v;` nested aggregate through void * cast",
        "void w(void *p, int v) { ((struct x_rec *)p)->conf.level = v; }",
    );
}

// -- Positive admissions: dereference roots (*pp)->f -------------------------

#[test]
fn double_pointer_dereference_root_is_admitted() {
    expect_safe(
        "`(*pp)->count = v;` through `struct x_rec **`",
        "void w(struct x_rec **pp, int v) { (*pp)->count = v; }",
    );
    expect_safe(
        "`(*tpp)->count += 1;` through typedef `x_rec_t **`",
        "void w(x_rec_t **tpp) { (*tpp)->count += 1; }",
    );
    expect_safe(
        "`(*pp)->name = 0;` null pointer store through `(*pp)`",
        "void w(struct x_rec **pp) { (*pp)->name = 0; }",
    );
    expect_safe(
        "`(*pp)->name = \"lit\";` literal store through `(*pp)`",
        "void w(struct x_rec **pp) { (*pp)->name = \"lit\"; }",
    );
    expect_safe(
        "`(*pp)->conf.level = v;` nested aggregate through `(*pp)`",
        "void w(struct x_rec **pp, int v) { (*pp)->conf.level = v; }",
    );
    expect_safe(
        "`(*pp)[i].count = v;` subscripted element through `(*pp)`",
        "void w(struct x_rec **pp, int i, int v) { (*pp)[i].count = v; }",
    );
}

// -- Fail-closed negative controls: MUST NEVER be Safe -----------------------

#[test]
fn union_and_mismatched_struct_casts_refuse() {
    expect_not_safe(
        "union cast `((union x_u *)p)->count = 1`",
        "void w(void *p) { ((union x_u *)p)->count = 1; }",
    );
    expect_not_safe(
        "typedef union double-pointer dereference `(*upp)->count = 1`",
        "void w(x_u_t **upp) { (*upp)->count = 1; }",
    );
    expect_not_safe(
        "mismatched struct cast `struct x_other *` -> `struct x_rec *`",
        "void w(struct x_other *p) { ((struct x_rec *)p)->count = 1; }",
    );
    expect_not_safe(
        "non-struct pointer cast `int *` -> `struct x_rec *`",
        "void w(int *p) { ((struct x_rec *)p)->count = 1; }",
    );
    expect_not_safe(
        "dereference of union double pointer `(*upp)->count = 1`",
        "void w(union x_u **upp) { (*upp)->count = 1; }",
    );
}

#[test]
fn tracked_bases_and_tracked_values_refuse() {
    expect_not_safe(
        "tracked `void *` cast root (rule 11j: object type unchecked)",
        "void w(void) { void *p = x_rec_new(); ((struct x_rec *)p)->count = 1; x_rec_free(p); }",
    );
    expect_not_safe(
        "tracked/owned value stored through `void *` cast root",
        "void w(void *p) { char *s = x_dup(\"a\"); ((struct x_rec *)p)->name = s; }",
    );
    expect_not_safe(
        "tracked/owned value stored through `(*pp)` root",
        "void w(struct x_rec **pp) { char *s = x_dup(\"a\"); (*pp)->name = s; }",
    );
    expect_not_safe(
        "formal pointer stored through `void *` cast root",
        "void w(void *p, char *s) { ((struct x_rec *)p)->name = s; }",
    );
    expect_not_safe(
        "formal pointer stored through `(*pp)` root",
        "void w(struct x_rec **pp, char *s) { (*pp)->name = s; }",
    );
    expect_not_safe(
        "tracked descriptor RHS through `void *` cast root",
        "void w(void *p) { int fd = k_open(\"x\"); ((struct x_rec *)p)->count = fd; k_close(fd); }",
    );
    expect_not_safe(
        "tracked descriptor RHS through `(*pp)` root",
        "void w(struct x_rec **pp) { int fd = k_open(\"x\"); (*pp)->count = fd; k_close(fd); }",
    );
}

#[test]
fn freed_null_and_volatile_atomic_controls_refuse() {
    expect_not_safe(
        "freed base through matching struct cast",
        "void w(void) { struct x_rec *p = x_rec_new(); x_rec_free(p); ((struct x_rec *)p)->count = 1; }",
    );
    expect_not_safe(
        "freed double-pointer base `pp`",
        "void w(void) { struct x_rec **pp = x_pp_new(1); x_pp_free(pp); (*pp)->count = 1; }",
    );
    expect_not_safe(
        "null inner slot `*pp = 0; (*pp)->count = 1;`",
        "void w(struct x_rec **pp) { *pp = 0; (*pp)->count = 1; }",
    );
    expect_not_safe(
        "volatile member through `void *` cast root",
        "void w(void *p) { ((struct x_rec *)p)->vol_f = 1; }",
    );
    expect_not_safe(
        "_Atomic member through `(*pp)` root",
        "void w(struct x_rec **pp) { (*pp)->atom_f = 1; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_prefix.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_prefix",
        "w",
        "sub_object_store_prefix",
        &verdict_lock::canonical_contracts_sha256(&[("sub_object_store_prefix.qv", CONTRACTS)]),
        &[
            (
                "matching_struct_cast_root_is_admitted",
                matching_struct_cast_root_is_admitted as fn(),
            ),
            (
                "void_pointer_cast_to_complete_struct_root_is_admitted",
                void_pointer_cast_to_complete_struct_root_is_admitted as fn(),
            ),
            (
                "double_pointer_dereference_root_is_admitted",
                double_pointer_dereference_root_is_admitted as fn(),
            ),
            (
                "union_and_mismatched_struct_casts_refuse",
                union_and_mismatched_struct_casts_refuse as fn(),
            ),
            (
                "tracked_bases_and_tracked_values_refuse",
                tracked_bases_and_tracked_values_refuse as fn(),
            ),
            (
                "freed_null_and_volatile_atomic_controls_refuse",
                freed_null_and_volatile_atomic_controls_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/sub_object_store_prefix.verdicts.lock"));
}
