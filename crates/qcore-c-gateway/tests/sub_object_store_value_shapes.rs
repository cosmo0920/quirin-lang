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

//! Card **W45-SUB-OBJECT-STORE-VALUE-SHAPES** — non-owning pointer-member RHS
//! reads (`x->p = y->p`, `x->p = s.p`, `x->p = y->inner->p`) and pointer +
//! scalar offset arithmetic (`w->limit = w->base + len`, `w->end = buf + n`)
//! in sub-object stores, with fail-closed controls for tracked/owned bases,
//! freed bases, formal pointers stored into caller records, unknown bindings,
//! local stack arrays, and address-of-local escapes.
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
extern fn x_name(s: ptr<const, u8>) -> ptr<const, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
char *x_dup(const char *s); void x_free(void *p); \
const char *x_name(const char *s); \
int y_unknown(int n); \
struct x_inner { char *p; int len; }; \
struct x_rec { char *p; char *base; char *limit; char *end; int len; char buf[16]; struct x_inner *inner; }; \
struct x_rec *x_rec_new(void); void x_rec_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sub_object_store_value_shapes.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent sub-object store value shapes test: {reason}");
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

// -- Positive admissions: (a) non-owning pointer-member reads ----------------

#[test]
fn non_owning_pointer_member_reads_are_admitted() {
    expect_safe(
        "`x->p = y->p;` through resolved non-tracked bases",
        "void w(struct x_rec *x, struct x_rec *y) { x->p = y->p; }",
    );
    expect_safe(
        "`x->p = (char *)y->p;` with qualified pointer cast",
        "void w(struct x_rec *x, struct x_rec *y) { x->p = (char *)y->p; }",
    );
    expect_safe(
        "`x->p = y[i].p;` subscripted pointer-member read",
        "void w(struct x_rec *x, struct x_rec *y, int i) { x->p = y[i].p; }",
    );
    expect_safe(
        "`x->p = s.p;` pointer-member read from untracked local struct",
        "void w(struct x_rec *x) { struct x_rec s; s.p = 0; x->p = s.p; }",
    );
    expect_safe(
        "`x->p = y->inner->p;` multi-hop non-owning pointer-member chain",
        "void w(struct x_rec *x, struct x_rec *y) { x->p = y->inner->p; }",
    );
}

// -- Positive admissions: (b) pointer + scalar offset arithmetic -------------

#[test]
fn pointer_member_plus_scalar_offset_is_admitted() {
    expect_safe(
        "`w->limit = w->base + len;`",
        "void w(struct x_rec *w, __SIZE_TYPE__ len) { w->limit = w->base + len; }",
    );
    expect_safe(
        "`w->limit = w->base + w->len;` with typed scalar member offset",
        "void w(struct x_rec *w) { w->limit = w->base + w->len; }",
    );
    expect_safe(
        "`w->limit = w->base + len - 1;` chained additive scalar offsets",
        "void w(struct x_rec *w, int len) { w->limit = w->base + len - 1; }",
    );
    expect_safe(
        "`w->limit = w->buf + len;` dereferenced record array field + offset",
        "void w(struct x_rec *w, int len) { w->limit = w->buf + len; }",
    );
    expect_safe(
        "`w->limit = y->inner->p + y->len;` multi-hop pointer chain + scalar member",
        "void w(struct x_rec *w, struct x_rec *y) { w->limit = y->inner->p + y->len; }",
    );
}

#[test]
fn local_untracked_pointer_plus_scalar_offset_is_admitted() {
    expect_safe(
        "`w->end = buf + n;` with null-initialised local pointer",
        "void w(struct x_rec *w, int n) { char *buf = 0; w->end = buf + n; }",
    );
    expect_safe(
        "`w->end = buf + n;` with non-owning call result local pointer",
        "void w(struct x_rec *w, const char *s, int n) { char *buf = (char *)x_name(s); w->end = buf + n; }",
    );
    expect_safe(
        "`w->end = (char *)buf + n;` with cast local pointer",
        "void w(struct x_rec *w, const char *s, int n) { const char *buf = x_name(s); w->end = (char *)buf + n; }",
    );
}

// -- Fail-closed negative controls: MUST NEVER be Safe -----------------------

#[test]
fn tracked_or_owned_base_pointer_arithmetic_refuses() {
    expect_not_safe(
        "owned local pointer + offset stored into caller record",
        "void w(struct x_rec *w, const char *s, int n) { char *buf = x_dup(s); w->end = buf + n; x_free(buf); }",
    );
    expect_not_safe(
        "freed local pointer + offset stored into caller record",
        "void w(struct x_rec *w, const char *s, int n) { char *buf = x_dup(s); x_free(buf); w->end = buf + n; }",
    );
    expect_not_safe(
        "pointer-member read from tracked/owned record base",
        "void w(struct x_rec *x) { struct x_rec *y = x_rec_new(); x->p = y->p; x_rec_free(y); }",
    );
    expect_not_safe(
        "pointer-member + offset from tracked/owned record base",
        "void w(struct x_rec *w, int len) { struct x_rec *y = x_rec_new(); w->limit = y->base + len; x_rec_free(y); }",
    );
    expect_not_safe(
        "pointer-member store into tracked/owned destination base",
        "void w(struct x_rec *y, int len) { struct x_rec *dst = x_rec_new(); dst->limit = y->base + len; x_rec_free(dst); }",
    );
}

#[test]
fn freed_or_null_base_refuses() {
    expect_not_safe(
        "freed base `y` in `x->p = y->p`",
        "void w(struct x_rec *x, struct x_rec *y) { x_rec_free(y); x->p = y->p; }",
    );
    expect_not_safe(
        "freed base `y` in `w->limit = y->base + len`",
        "void w(struct x_rec *w, struct x_rec *y, int len) { x_rec_free(y); w->limit = y->base + len; }",
    );
    expect_not_safe(
        "freed base `z` in scalar offset `w->limit = w->base + z->len`",
        "void w(struct x_rec *w, struct x_rec *z) { x_rec_free(z); w->limit = w->base + z->len; }",
    );
    expect_not_safe(
        "null base `y` in `x->p = y->p`",
        "void w(struct x_rec *x) { struct x_rec *y = 0; x->p = y->p; }",
    );
}

#[test]
fn formal_pointer_and_address_of_local_escapes_refuse() {
    expect_not_safe(
        "formal pointer + offset stored into caller record",
        "void w(struct x_rec *w, char *buf, int n) { w->end = buf + n; }",
    );
    expect_not_safe(
        "address-of local scalar stored into caller record",
        "void w(struct x_rec *w) { int local = 0; w->end = (char *)&local; }",
    );
    expect_not_safe(
        "address-of local scalar + offset stored into caller record",
        "void w(struct x_rec *w) { char local = 0; w->end = &local + 1; }",
    );
    expect_not_safe(
        "local stack array + offset stored into caller record",
        "void w(struct x_rec *w, int n) { char local_buf[16]; w->end = local_buf + n; }",
    );
    expect_not_safe(
        "local struct array field + offset stored into caller record",
        "void w(struct x_rec *w, int n) { struct x_rec local; w->end = local.buf + n; }",
    );
    expect_not_safe(
        "non-pure call in scalar offset",
        "void w(struct x_rec *w, int n) { w->limit = w->base + y_unknown(n); }",
    );
    expect_not_safe(
        "arithmetic on owned call result",
        "void w(struct x_rec *w, const char *s, int n) { w->end = x_dup(s) + n; }",
    );
    expect_not_safe(
        "pointer minus pointer cast into pointer member",
        "void w(struct x_rec *w) { char *a = 0; char *b = 0; w->end = (char *)(a - b); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/sub_object_store_value_shapes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sub_object_store_value_shapes",
        "w",
        "sub_object_store_value_shapes",
        &verdict_lock::canonical_contracts_sha256(&[(
            "sub_object_store_value_shapes.qv",
            CONTRACTS,
        )]),
        &[
            (
                "non_owning_pointer_member_reads_are_admitted",
                non_owning_pointer_member_reads_are_admitted as fn(),
            ),
            (
                "pointer_member_plus_scalar_offset_is_admitted",
                pointer_member_plus_scalar_offset_is_admitted as fn(),
            ),
            (
                "local_untracked_pointer_plus_scalar_offset_is_admitted",
                local_untracked_pointer_plus_scalar_offset_is_admitted as fn(),
            ),
            (
                "tracked_or_owned_base_pointer_arithmetic_refuses",
                tracked_or_owned_base_pointer_arithmetic_refuses as fn(),
            ),
            (
                "freed_or_null_base_refuses",
                freed_or_null_base_refuses as fn(),
            ),
            (
                "formal_pointer_and_address_of_local_escapes_refuse",
                formal_pointer_and_address_of_local_escapes_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/sub_object_store_value_shapes.verdicts.lock"
    ));
}
