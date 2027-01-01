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

//! Card **W45-SUB-OBJECT-STORE-CHAIN** — custody-free scalar stores through
//! bounded member chains and nested aggregates (`rk->rk_conf.log_level = level`,
//! `a->b->f = v`, `a->b.c->f = v`, compound assignments, and subscripted
//! array-of-struct elements), composing `W44-INDIRECT-CHAIN-ACCESS`'s link
//! obligations with the scalar sub-object store effect.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long` at contract positions, no `typedef enum`).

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
extern fn x_outer_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_outer_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_inner_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_inner_free(r: ptr<mut, u8>) -> unit\n\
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
char *x_dup(const char *s); void x_free(void *p); \
int k_open(const char *path); int k_close(int fd); \
int y_unknown(int n); \
struct x_conf { int log_level; int flags; }; \
typedef struct x_rk_s { struct x_conf rk_conf; } x_rk_t; \
struct x_leaf { int f; volatile int vol_f; _Atomic int atom_f; char *ptr; }; \
struct x_mid { struct x_leaf *c; int v; }; \
struct x_item { int f; }; \
union x_union { int f; struct x_leaf *u_leaf; }; \
struct x_outer { \
    struct x_leaf *b; \
    struct x_mid mid; \
    struct x_conf conf; \
    struct x_item items[4]; \
    struct x_leaf *ptrs[4]; \
    int arr[4]; \
    struct x_outer *next; \
    union x_union u_mid; \
    volatile struct x_conf vol_conf; \
}; \
struct x_outer *x_outer_new(void); void x_outer_free(struct x_outer *r); \
struct x_leaf *x_inner_new(void); void x_inner_free(struct x_leaf *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_chain.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store chain test: {reason}");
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

fn expect_not_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let status = status_of(body);
    assert_ne!(status, "Safe", "fail-closed violation ({label})\n{body}");
}

// -- Positive cases: nested aggregates, chains, subscripts, compound assigns --

#[test]
fn nested_aggregate_scalar_store_is_admitted() {
    expect_safe(
        "`rk->rk_conf.log_level = level;` through typedef struct pointer",
        "void w(x_rk_t *rk, int level) { rk->rk_conf.log_level = level; }",
    );
    expect_safe(
        "`(rk)->rk_conf.log_level = level;` parenthesized root",
        "void w(x_rk_t *rk, int level) { (rk)->rk_conf.log_level = level; }",
    );
    expect_safe(
        "`(&s)->rk_conf.log_level = level;` local record address",
        "void w(int level) { x_rk_t s; (&s)->rk_conf.log_level = level; }",
    );
    expect_safe(
        "`s.rk_conf.log_level = level;` local record object",
        "void w(int level) { x_rk_t s; s.rk_conf.log_level = level; }",
    );
}

#[test]
fn pointer_chain_and_mixed_aggregate_scalar_stores_are_admitted() {
    expect_safe(
        "`a->b->f = v;`",
        "void w(struct x_outer *a, int v) { a->b->f = v; }",
    );
    expect_safe(
        "`(a)->b->f = v;` parenthesized root through sub-object store route",
        "void w(struct x_outer *a, int v) { (a)->b->f = v; }",
    );
    expect_safe(
        "`a->mid.c->f = v;` mixed nested aggregate and pointer link",
        "void w(struct x_outer *a, int v) { a->mid.c->f = v; }",
    );
    expect_safe(
        "`(a)->mid.c->f = v;` parenthesized mixed chain",
        "void w(struct x_outer *a, int v) { (a)->mid.c->f = v; }",
    );
    expect_safe(
        "bounded depth-4 chain `(a)->next->next->b->f = v;`",
        "void w(struct x_outer *a, int v) { (a)->next->next->b->f = v; }",
    );
}

#[test]
fn subscripted_array_of_struct_and_pointer_chain_stores_are_admitted() {
    expect_safe(
        "`a->items[i].f = v;` embedded struct array",
        "void w(struct x_outer *a, int i, int v) { a->items[i].f = v; }",
    );
    expect_safe(
        "`(a)->items[i].f = v;` parenthesized embedded struct array",
        "void w(struct x_outer *a, int i, int v) { (a)->items[i].f = v; }",
    );
    expect_safe(
        "`(a)->ptrs[i]->f = v;` record pointer array",
        "void w(struct x_outer *a, int i, int v) { (a)->ptrs[i]->f = v; }",
    );
    expect_safe(
        "`(a)->arr[i] = v;` embedded scalar array",
        "void w(struct x_outer *a, int i, int v) { (a)->arr[i] = v; }",
    );
    expect_safe(
        "`(recs)[i].conf.log_level = v;` subscripted root + nested aggregate",
        "void w(struct x_outer *recs, int i, int v) { (recs)[i].conf.log_level = v; }",
    );
}

#[test]
fn compound_assignments_and_chain_rhs_are_admitted() {
    expect_safe(
        "`rk->rk_conf.log_level += 1;`",
        "void w(x_rk_t *rk) { rk->rk_conf.log_level += 1; }",
    );
    expect_safe(
        "`(rk)->rk_conf.flags |= mask;`",
        "void w(x_rk_t *rk, int mask) { (rk)->rk_conf.flags |= mask; }",
    );
    expect_safe(
        "`(a)->b->f += v;`",
        "void w(struct x_outer *a, int v) { (a)->b->f += v; }",
    );
    expect_safe(
        "`(a)->mid.c->f -= 1;`",
        "void w(struct x_outer *a) { (a)->mid.c->f -= 1; }",
    );
    expect_safe(
        "`(a)->b->f = other->b->f + 1;` scalar chain RHS",
        "void w(struct x_outer *a, struct x_outer *other) { (a)->b->f = other->b->f + 1; }",
    );
}

// -- Negative controls: MUST stay Unsafe or Unknown (NEVER Safe) --------------

#[test]
fn freed_root_is_never_safe() {
    expect_not_safe(
        "freed root `a->b->f = 1`",
        "void w(void) { struct x_outer *a = x_outer_new(); x_outer_free(a); a->b->f = 1; }",
    );
    expect_not_safe(
        "freed root `(a)->b->f = 1`",
        "void w(void) { struct x_outer *a = x_outer_new(); x_outer_free(a); (a)->b->f = 1; }",
    );
    expect_not_safe(
        "freed root `(a)->conf.log_level = 1`",
        "void w(void) { struct x_outer *a = x_outer_new(); x_outer_free(a); (a)->conf.log_level = 1; }",
    );
}

#[test]
fn unchecked_null_root_or_intermediate_link_is_never_safe() {
    expect_not_safe(
        "NULL root `(a)->conf.log_level = 1`",
        "void w(void) { struct x_outer *a = 0; (a)->conf.log_level = 1; }",
    );
    expect_not_safe(
        "NULL root `(a)->b->f = 1`",
        "void w(void) { struct x_outer *a = 0; (a)->b->f = 1; }",
    );
    expect_not_safe(
        "NULL intermediate link `a->b = 0; (a)->b->f = 1;`",
        "void w(struct x_outer *a) { a->b = 0; (a)->b->f = 1; }",
    );
    expect_not_safe(
        "NULL intermediate link `a->b = 0; a->b->f = 1;`",
        "void w(struct x_outer *a) { a->b = 0; a->b->f = 1; }",
    );
    expect_not_safe(
        "local struct unguarded pointer link `(&s)->b->f = 1`",
        "void w(void) { struct x_outer s; (&s)->b->f = 1; }",
    );
}

#[test]
fn freed_or_unbound_intermediate_link_on_tracked_root_is_never_safe() {
    expect_not_safe(
        "unbound intermediate link on tracked root `(a)->b->f = 1`",
        "void w(void) { struct x_outer *a = x_outer_new(); (a)->b->f = 1; x_outer_free(a); }",
    );
    expect_not_safe(
        "freed intermediate link on tracked root",
        "void w(void) { struct x_outer *a = x_outer_new(); struct x_leaf *b = x_inner_new(); \
         a->b = b; x_inner_free(b); (a)->b->f = 1; x_outer_free(a); }",
    );
}

#[test]
fn union_volatile_atomic_and_depth_limit_are_refused() {
    expect_not_safe(
        "pointer hop through union on tracked record `a->u_mid.u_leaf->f = 1`",
        "void w(void) { struct x_outer *a = x_outer_new(); a->u_mid.u_leaf->f = 1; x_outer_free(a); }",
    );
    expect_not_safe(
        "volatile intermediate `(a)->vol_conf.log_level = 1`",
        "void w(struct x_outer *a) { (a)->vol_conf.log_level = 1; }",
    );
    expect_not_safe(
        "volatile leaf `(a)->b->vol_f = 1`",
        "void w(struct x_outer *a) { (a)->b->vol_f = 1; }",
    );
    expect_not_safe(
        "_Atomic leaf `(a)->b->atom_f = 1`",
        "void w(struct x_outer *a) { (a)->b->atom_f = 1; }",
    );
    expect_not_safe(
        "depth > 4 chain on tracked record `a->next->next->next->b->f = 1`",
        "void w(void) { struct x_outer *a = x_outer_new(); a->next->next->next->b->f = 1; x_outer_free(a); }",
    );
}

#[test]
fn tracked_descriptor_tracked_pointer_and_uncontracted_call_rhs_are_refused() {
    expect_not_safe(
        "tracked descriptor stored into chain `(a)->b->f = fd`",
        "void w(struct x_outer *a, const char *p) { int fd = k_open(p); \
         if (fd < 0) { return; } (a)->b->f = fd; }",
    );
    expect_not_safe(
        "tracked descriptor stored into nested aggregate `rk->rk_conf.log_level = fd`",
        "void w(x_rk_t *rk, const char *p) { int fd = k_open(p); \
         if (fd < 0) { return; } rk->rk_conf.log_level = fd; }",
    );
    expect_not_safe(
        "tracked pointer stored into pointer leaf on chain `(a)->b->ptr = n`",
        "void w(struct x_outer *a, const char *s) { char *n = x_dup(s); (a)->b->ptr = n; }",
    );
    expect_not_safe(
        "uncontracted call RHS `(a)->b->f = y_unknown(1)`",
        "void w(struct x_outer *a) { (a)->b->f = y_unknown(1); }",
    );
    expect_not_safe(
        "uncontracted call RHS `rk->rk_conf.log_level = y_unknown(1)`",
        "void w(x_rk_t *rk) { rk->rk_conf.log_level = y_unknown(1); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_chain.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_chain",
        "w",
        "sub_object_store_chain",
        &verdict_lock::canonical_contracts_sha256(&[("sub_object_store_chain.qcore", CONTRACTS)]),
        &[
            (
                "nested_aggregate_scalar_store_is_admitted",
                nested_aggregate_scalar_store_is_admitted as fn(),
            ),
            (
                "pointer_chain_and_mixed_aggregate_scalar_stores_are_admitted",
                pointer_chain_and_mixed_aggregate_scalar_stores_are_admitted as fn(),
            ),
            (
                "subscripted_array_of_struct_and_pointer_chain_stores_are_admitted",
                subscripted_array_of_struct_and_pointer_chain_stores_are_admitted as fn(),
            ),
            (
                "compound_assignments_and_chain_rhs_are_admitted",
                compound_assignments_and_chain_rhs_are_admitted as fn(),
            ),
            ("freed_root_is_never_safe", freed_root_is_never_safe as fn()),
            (
                "unchecked_null_root_or_intermediate_link_is_never_safe",
                unchecked_null_root_or_intermediate_link_is_never_safe as fn(),
            ),
            (
                "freed_or_unbound_intermediate_link_on_tracked_root_is_never_safe",
                freed_or_unbound_intermediate_link_on_tracked_root_is_never_safe as fn(),
            ),
            (
                "union_volatile_atomic_and_depth_limit_are_refused",
                union_volatile_atomic_and_depth_limit_are_refused as fn(),
            ),
            (
                "tracked_descriptor_tracked_pointer_and_uncontracted_call_rhs_are_refused",
                tracked_descriptor_tracked_pointer_and_uncontracted_call_rhs_are_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/sub_object_store_chain.verdicts.lock"));
}
