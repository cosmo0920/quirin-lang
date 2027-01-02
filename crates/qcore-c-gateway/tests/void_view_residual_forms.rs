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

//! Card **CG12-VIEW-RESIDUAL-FORMS** (gateway rule 11j): views of `void *`
//! that CG12 does NOT read stay refused fail-closed (`Unknown`, never `Safe`),
//! while direct scalar/member views of an untracked `void *` formal certify
//! `Safe`.
//!
//! Negative fail-closed controls:
//! 1. `char *` pointer-arithmetic view (`*(int *)((char *)p + 4)`),
//! 2. chained assignment as value (`x = *(int *)p = 1`),
//! 3. view over a call result (`*(int *)cg_get()`),
//! 4. double-indirection residual stores:
//!    - `**(int **)p = 1` on `void **p` (`void **` -> `int **` object-pointer pun),
//!    - `**(int ***)p = q` on `void *p` (non-neutral formal pointer store),
//!    - `**(int **)p = 1` on a tracked `x_alloc()` `void *`,
//! 5. view over a tracked `x_alloc()` identity (`*(int *)p`,
//!    `((struct S *)p)->a`, and `((struct S *)h->v)->a` over a tracked owner).
//!
//! Positive controls:
//! - clean typed view of an untracked `void *` formal via local alias
//!   (`const struct S *s = (const struct S *)p; return s->a;`),
//! - direct member and scalar views of an untracked `void *` formal
//!   (`return ((const struct S *)p)->a;`, `return *(const int *)p;`).
//!
//! Lean parity: `proof/QCore/VoidViewResidualForms.lean`, audited by
//! `proof/AuditVoidViewResidualForms.lean`.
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
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn sink(v: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(v);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void sink(int v);\n\
void *cg_get(void);\n\
struct S { int a; int b; };\n\
struct H { void *v; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "void_view_residual_forms.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent void-view residual forms test: {reason}");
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

// -- Negative fail-closed controls: CG12 residual view forms -----------------

#[test]
fn char_ptr_arithmetic_view_refuses() {
    assert_non_safe(
        "`*(int *)((char *)p + 4)`",
        "void w(void *p) { int x = *(int *)((char *)p + 4); sink(x); }",
    );
}

#[test]
fn char_ptr_arithmetic_view_in_return_refuses() {
    assert_non_safe(
        "`*(int *)((char *)p + 4) = 1;`",
        "int w(void *p) { *(int *)((char *)p + 4) = 1; return 0; }",
    );
}

#[test]
fn chained_assignment_as_value_through_void_view_refuses() {
    assert_non_safe(
        "`x = *(int *)p = 1;`",
        "void w(void *p) { int x = 0; x = *(int *)p = 1; sink(x); }",
    );
}

#[test]
fn view_over_call_result_refuses() {
    assert_non_safe(
        "`*(int *)cg_get()`",
        "void w(void) { int x = *(int *)cg_get(); sink(x); }",
    );
}

#[test]
fn double_indirection_store_over_void_ptr_ptr_pun_refuses() {
    // `p` has type `void **` (as in `cio_file_native_lookup_*` out-parameters):
    // `(int **)p` casts object pointer `void **` to `int **` (punned view).
    assert_non_safe(
        "`**(int **)p = 1;` on `void **p`",
        "void w(void **p) { **(int **)p = 1; }",
    );
}

#[test]
fn double_indirection_pointer_store_through_void_view_refuses() {
    assert_non_safe(
        "`**(int ***)p = q;` (non-neutral formal pointer store)",
        "void w(void *p, int *q) { **(int ***)p = q; }",
    );
}

#[test]
fn double_indirection_store_over_tracked_void_ptr_refuses() {
    assert_non_safe(
        "`**(int **)p = 1;` on tracked `x_alloc()` `void *`",
        "void w(void) { void *p = x_alloc(16); **(int **)p = 1; x_free(p); }",
    );
}

#[test]
fn scalar_view_over_tracked_alloc_identity_refuses() {
    assert_non_safe(
        "`*(int *)p` on tracked `x_alloc()` `void *`",
        "void w(void) { void *p = x_alloc(16); int x = *(int *)p; sink(x); x_free(p); }",
    );
}

#[test]
fn member_view_over_tracked_alloc_identity_refuses() {
    assert_non_safe(
        "`((struct S *)p)->a` on tracked `x_alloc()` `void *`",
        "void w(void) { void *p = x_alloc(16); int x = ((struct S *)p)->a; sink(x); x_free(p); }",
    );
}

#[test]
fn view_over_loaded_link_of_tracked_owner_refuses() {
    assert_non_safe(
        "`((struct S *)h->v)->a` over tracked owner `h`",
        "void w(void) { struct H *h = x_alloc(16); struct S *t = x_alloc(8); h->v = t; \
         int x = ((struct S *)h->v)->a; sink(x); h->v = 0; x_free(t); x_free(h); }",
    );
}

// -- Positive controls: clean typed views of untracked `void *` formal -------

#[test]
fn untracked_void_formal_typed_alias_view_is_safe() {
    assert_safe(
        "`const struct S *s = (const struct S *)p; return s->a;`",
        "int w(const void *p) { const struct S *s = (const struct S *)p; return s->a; }",
    );
}

#[test]
fn untracked_void_formal_direct_member_view_is_safe() {
    assert_safe(
        "`return ((const struct S *)p)->a;`",
        "int w(const void *p) { return ((const struct S *)p)->a; }",
    );
}

#[test]
fn untracked_void_formal_direct_scalar_view_is_safe() {
    assert_safe(
        "`return *(const int *)p;`",
        "int w(const void *p) { return *(const int *)p; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/void_view_residual_forms.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "void_view_residual_forms",
        "w",
        "void_view_residual_forms",
        &verdict_lock::canonical_contracts_sha256(&[("void_view_residual_forms.qcore", CONTRACTS)]),
        &[
            (
                "char_ptr_arithmetic_view_refuses",
                char_ptr_arithmetic_view_refuses as fn(),
            ),
            (
                "char_ptr_arithmetic_view_in_return_refuses",
                char_ptr_arithmetic_view_in_return_refuses as fn(),
            ),
            (
                "chained_assignment_as_value_through_void_view_refuses",
                chained_assignment_as_value_through_void_view_refuses as fn(),
            ),
            (
                "view_over_call_result_refuses",
                view_over_call_result_refuses as fn(),
            ),
            (
                "double_indirection_store_over_void_ptr_ptr_pun_refuses",
                double_indirection_store_over_void_ptr_ptr_pun_refuses as fn(),
            ),
            (
                "double_indirection_pointer_store_through_void_view_refuses",
                double_indirection_pointer_store_through_void_view_refuses as fn(),
            ),
            (
                "double_indirection_store_over_tracked_void_ptr_refuses",
                double_indirection_store_over_tracked_void_ptr_refuses as fn(),
            ),
            (
                "scalar_view_over_tracked_alloc_identity_refuses",
                scalar_view_over_tracked_alloc_identity_refuses as fn(),
            ),
            (
                "member_view_over_tracked_alloc_identity_refuses",
                member_view_over_tracked_alloc_identity_refuses as fn(),
            ),
            (
                "view_over_loaded_link_of_tracked_owner_refuses",
                view_over_loaded_link_of_tracked_owner_refuses as fn(),
            ),
            (
                "untracked_void_formal_typed_alias_view_is_safe",
                untracked_void_formal_typed_alias_view_is_safe as fn(),
            ),
            (
                "untracked_void_formal_direct_member_view_is_safe",
                untracked_void_formal_direct_member_view_is_safe as fn(),
            ),
            (
                "untracked_void_formal_direct_scalar_view_is_safe",
                untracked_void_formal_direct_scalar_view_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/void_view_residual_forms.verdicts.lock"));
}
