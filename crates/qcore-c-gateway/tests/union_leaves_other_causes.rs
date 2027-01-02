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

//! Card **CG13-UNION-LEAVES-OTHER-CAUSES** — union-member and bit-field path
//! leaves that gateway rule 10w (`crates/qcore-c-gateway/src/union_bitfield.rs`)
//! reads past, but another cause keeps refused, must stay fail-closed
//! (`!safe()`), while clean scalar union and struct bit-field reads/writes on
//! an untracked formal certify `Safe`.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) and one
//! function per `source` string so every contract position reads identically
//! on LP64 Linux and LLP64 Windows.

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
extern fn q_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn q_observe(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64
// Windows; no plain `long` and no `typedef enum`.
const DECLARATIONS: &str = "\
void *q_alloc(void);\n\
void q_free(void *p);\n\
void q_observe(const void *p);\n\
union u_ptr { int a; void *p; void *b; };\n\
union u_scalar { int a; __SIZE_TYPE__ n; };\n\
union u_vol { volatile int v; int a; };\n\
union u_atom { _Atomic int av; int a; };\n\
union u_bf { unsigned int bf : 3; int a; };\n\
struct s_bf { unsigned int bf : 3; unsigned int bg : 5; int a; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "union_leaves_other_causes.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent union leaves other causes test: {reason}");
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

fn assert_not_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe (fail-closed) for `{label}`, got {result:?}\n{body}"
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

// -- Negative fail-closed controls ------------------------------------------

#[test]
fn storing_owned_allocation_into_union_pointer_member_is_not_safe() {
    assert_not_safe(
        "owned allocation stored directly into union pointer member",
        "void w(union u_ptr *u) { u->p = q_alloc(); }",
    );
}

#[test]
fn storing_formal_pointer_into_union_pointer_member_is_not_safe() {
    assert_not_safe(
        "formal pointer stored into union pointer member",
        "void w(union u_ptr *u, void *q) { u->p = q; }",
    );
}

#[test]
fn writing_union_member_through_freed_owner_is_not_safe() {
    assert_not_safe(
        "scalar write to union member after owner is freed",
        "void w(void) { union u_scalar *u = q_alloc(); q_free(u); u->a = 1; }",
    );
}

#[test]
fn writing_volatile_union_member_is_not_safe() {
    assert_not_safe(
        "scalar write to volatile union member",
        "void w(union u_vol *u) { u->v = 1; }",
    );
}

#[test]
fn writing_through_volatile_union_base_is_not_safe() {
    assert_not_safe(
        "scalar write through volatile-qualified union pointer",
        "void w(volatile union u_scalar *u) { u->a = 1; }",
    );
}

#[test]
fn writing_atomic_union_member_is_not_safe() {
    assert_not_safe(
        "scalar write to _Atomic union member",
        "void w(union u_atom *u) { u->av = 1; }",
    );
}

#[test]
fn cross_member_union_type_punning_pointer_return_is_not_safe() {
    assert_not_safe(
        "cross-member union type punning: write scalar member then return pointer member",
        "void *w(union u_ptr *u) { u->a = 1; return u->b; }",
    );
}

#[test]
fn cross_member_union_type_punning_pointer_read_is_not_safe() {
    assert_not_safe(
        "cross-member union type punning: write scalar member then read pointer member",
        "void w(union u_ptr *u) { u->a = 1; void *x = u->b; (void)x; }",
    );
}

#[test]
fn releasing_pointer_read_through_union_is_not_safe() {
    assert_not_safe(
        "freeing a borrowed pointer read through a union member",
        "void w(union u_ptr *u) { void *x = u->p; q_free(x); }",
    );
}

#[test]
fn taking_address_of_union_pointer_member_is_not_safe() {
    assert_not_safe(
        "taking address of union pointer member into local pointer-to-pointer",
        "void w(union u_ptr *u) { void **pp = &u->p; (void)pp; }",
    );
}

#[test]
fn union_punned_address_of_sibling_with_pointer_read_is_not_safe() {
    assert_not_safe(
        "observing address of sibling member then reading union pointer member",
        "void w(union u_ptr *u) { q_observe(&u->a); void *x = u->p; (void)x; }",
    );
}

#[test]
fn union_bitfield_write_is_not_safe() {
    assert_not_safe(
        "write to bit-field inside a union",
        "void w(union u_bf *u) { u->bf = 1; }",
    );
}

// -- Positive controls: clean scalar union and struct bit-field accesses ----

#[test]
fn clean_union_scalar_write_and_read_on_untracked_formal_is_safe() {
    assert_safe(
        "clean scalar write and read on custody-free union formal",
        "int w(union u_scalar *u) { u->a = 1; return u->a; }",
    );
}

#[test]
fn clean_union_with_pointer_sibling_scalar_write_and_read_is_safe() {
    assert_safe(
        "clean scalar write and read on single scalar member of pointer-bearing union formal",
        "int w(union u_ptr *u) { u->a = 1; return u->a; }",
    );
}

#[test]
fn clean_struct_bitfield_write_and_read_on_untracked_formal_is_safe() {
    assert_safe(
        "clean scalar write and read of struct bit-field on untracked formal",
        "unsigned int w(struct s_bf *s) { s->bf = 2; return s->bf; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/union_leaves_other_causes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "union_leaves_other_causes",
        "w",
        "union_leaves_other_causes",
        &verdict_lock::canonical_contracts_sha256(&[(
            "union_leaves_other_causes.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "storing_owned_allocation_into_union_pointer_member_is_not_safe",
                storing_owned_allocation_into_union_pointer_member_is_not_safe as fn(),
            ),
            (
                "storing_formal_pointer_into_union_pointer_member_is_not_safe",
                storing_formal_pointer_into_union_pointer_member_is_not_safe as fn(),
            ),
            (
                "writing_union_member_through_freed_owner_is_not_safe",
                writing_union_member_through_freed_owner_is_not_safe as fn(),
            ),
            (
                "writing_volatile_union_member_is_not_safe",
                writing_volatile_union_member_is_not_safe as fn(),
            ),
            (
                "writing_through_volatile_union_base_is_not_safe",
                writing_through_volatile_union_base_is_not_safe as fn(),
            ),
            (
                "writing_atomic_union_member_is_not_safe",
                writing_atomic_union_member_is_not_safe as fn(),
            ),
            (
                "cross_member_union_type_punning_pointer_return_is_not_safe",
                cross_member_union_type_punning_pointer_return_is_not_safe as fn(),
            ),
            (
                "cross_member_union_type_punning_pointer_read_is_not_safe",
                cross_member_union_type_punning_pointer_read_is_not_safe as fn(),
            ),
            (
                "releasing_pointer_read_through_union_is_not_safe",
                releasing_pointer_read_through_union_is_not_safe as fn(),
            ),
            (
                "taking_address_of_union_pointer_member_is_not_safe",
                taking_address_of_union_pointer_member_is_not_safe as fn(),
            ),
            (
                "union_punned_address_of_sibling_with_pointer_read_is_not_safe",
                union_punned_address_of_sibling_with_pointer_read_is_not_safe as fn(),
            ),
            (
                "union_bitfield_write_is_not_safe",
                union_bitfield_write_is_not_safe as fn(),
            ),
            (
                "clean_union_scalar_write_and_read_on_untracked_formal_is_safe",
                clean_union_scalar_write_and_read_on_untracked_formal_is_safe as fn(),
            ),
            (
                "clean_union_with_pointer_sibling_scalar_write_and_read_is_safe",
                clean_union_with_pointer_sibling_scalar_write_and_read_is_safe as fn(),
            ),
            (
                "clean_struct_bitfield_write_and_read_on_untracked_formal_is_safe",
                clean_struct_bitfield_write_and_read_on_untracked_formal_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/union_leaves_other_causes.verdicts.lock"
    ));
}
