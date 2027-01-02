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

//! Card **W44-CHAIN-INCOMPLETE-RECORD**: member chains through single-definition,
//! non-`union` `struct`s whose only unreadable siblings are bitfields,
//! function-pointer declarators, or non-colliding inline aggregates resolve
//! cleanly for their non-`volatile`, non-`_Atomic` pointer links and scalar
//! leaves, while strictly refusing `union` records, two-definition ambiguous
//! structs, accesses to bitfield/function-pointer/union/`volatile`/`_Atomic`
//! members themselves, freed roots, and unchecked nullable roots.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`).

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
extern fn x_alloc_nullable() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use_len(p: ptr<const, u8>, n: usize) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_incomplete_record.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent chain_incomplete_record test: {reason}");
            false
        }
    }
}

fn status_of(source: &str) -> &'static str {
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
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
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    }
}

fn expect_safe(label: &str, source: &str) {
    if !clang_available() {
        return;
    }
    assert_eq!(status_of(source), "Safe", "{label}\n{source}");
}

fn expect_not_safe(label: &str, source: &str) {
    if !clang_available() {
        return;
    }
    let status = status_of(source);
    assert_ne!(status, "Safe", "fail-closed violation ({label})\n{source}");
}

// ============================================================================
// Positive tests: member chains `a->b->x` and `if (a->b->x)` through structs
// with bitfield, function-pointer, or non-colliding inline-aggregate siblings.
// ============================================================================

#[test]
fn chain_through_struct_with_bitfield_siblings_is_safe() {
    // LLP64-safe types (`__SIZE_TYPE__`, `int`, `unsigned int`).
    const SOURCE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct leaf_bf { int x; unsigned int flag : 1; unsigned int mode : 3; };\n\
struct outer_bf { struct leaf_bf *b; unsigned int dirty : 1; };\n\
int w(struct outer_bf *a) {\n\
    a->b->x = 1;\n\
    if (a->b->x) {\n\
        return a->b->x;\n\
    }\n\
    return 0;\n\
}\n";
    expect_safe(
        "member chain a->b->x and if (a->b->x) through structs with bitfield siblings",
        SOURCE,
    );
}

#[test]
fn chain_through_struct_with_function_pointer_siblings_is_safe() {
    // LLP64-safe types (`__SIZE_TYPE__`, `int`).
    const SOURCE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct leaf_fp { int x; void (*on_event)(int); };\n\
struct outer_fp { struct leaf_fp *b; int (*cb)(void *, my_size_t); };\n\
int w(struct outer_fp *a) {\n\
    a->b->x = 7;\n\
    if (a->b->x) {\n\
        return a->b->x;\n\
    }\n\
    return 0;\n\
}\n";
    expect_safe(
        "member chain a->b->x and if (a->b->x) through structs with function-pointer siblings",
        SOURCE,
    );
}

#[test]
fn chain_through_struct_with_non_colliding_inline_aggregate_siblings_is_safe() {
    // LLP64-safe types (`__SIZE_TYPE__`, `int`).
    const SOURCE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct leaf_ia {\n\
    int x;\n\
    union { int u_i; void *u_p; };\n\
    struct { int nested_a; } tag_box;\n\
};\n\
struct outer_ia {\n\
    struct leaf_ia *b;\n\
    union { int raw; char *str; } payload;\n\
    unsigned int active : 1;\n\
    void (*notify)(int);\n\
};\n\
int w(struct outer_ia *a) {\n\
    a->b->x = 42;\n\
    if (a->b->x) {\n\
        return a->b->x;\n\
    }\n\
    return 0;\n\
}\n";
    expect_safe(
        "member chain a->b->x and if (a->b->x) through structs with inline-aggregate, bitfield, and fp siblings",
        SOURCE,
    );
}

// ============================================================================
// Negative fail-closed controls: unions, two-definition ambiguous structs,
// accesses to bitfield/function-pointer/union/volatile/atomic members,
// freed root, unchecked nullable root.
// ============================================================================

#[test]
fn chain_through_union_record_refuses() {
    const SOURCE: &str = "\
struct leaf_u { char *p; };\n\
union u_root { struct leaf_u *b; int raw; };\n\
char *w(union u_root *a) {\n\
    return a->b->p;\n\
}\n";
    expect_not_safe("pointer return through union root must fail closed", SOURCE);
}

#[test]
fn chain_through_union_pointee_refuses() {
    const SOURCE: &str = "\
union u_leaf { int x; void *p; };\n\
struct outer_u { union u_leaf *b; int k; };\n\
void *w(struct outer_u *a) {\n\
    return a->b->p;\n\
}\n";
    expect_not_safe(
        "pointer return through union pointee must fail closed",
        SOURCE,
    );
}

#[test]
fn chain_through_two_definition_ambiguous_struct_refuses() {
    // Valid C11: block-scope struct tag beside file-scope struct tag produces
    // two definitions of `dup_s` in the translation unit, which must refuse.
    const SOURCE: &str = "\
void *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
struct leaf_d { char *p; };\n\
static void other_scope(void) {\n\
    struct dup_s { struct leaf_d *b; int y; };\n\
    (void)sizeof(struct dup_s);\n\
}\n\
struct dup_s { struct leaf_d *b; int y; };\n\
int w(void) {\n\
    struct dup_s *a = (struct dup_s *)x_alloc(16);\n\
    a->b->p = \"x\";\n\
    x_free(a);\n\
    return 0;\n\
}\n";
    expect_not_safe(
        "pointer store through two-definition ambiguous struct must fail closed",
        SOURCE,
    );
}

#[test]
fn chain_accessing_bitfield_member_itself_refuses() {
    const SOURCE: &str = "\
struct leaf_bf { int x; void (*cb)(int); };\n\
struct outer_bf { struct leaf_bf *b; };\n\
void (*w(struct outer_bf *a))(int) {\n\
    return a->b->cb;\n\
}\n";
    expect_not_safe(
        "returning function-pointer member itself must fail closed",
        SOURCE,
    );
}

#[test]
fn chain_accessing_anonymous_union_member_itself_refuses() {
    const SOURCE: &str = "\
struct leaf_au { int x; union { int u_val; void *u_ptr; }; };\n\
struct outer_au { struct leaf_au *b; };\n\
void *w(struct outer_au *a) {\n\
    return a->b->u_ptr;\n\
}\n";
    expect_not_safe(
        "returning anonymous union pointer member itself must fail closed",
        SOURCE,
    );
}

#[test]
fn chain_accessing_volatile_member_refuses() {
    const SOURCE: &str = "\
struct leaf_vol { volatile int vx; unsigned int flag : 1; };\n\
struct outer_vol { struct leaf_vol *b; };\n\
int w(struct outer_vol *a) {\n\
    if (a->b->vx) {\n\
        return 1;\n\
    }\n\
    return 0;\n\
}\n";
    expect_not_safe("accessing volatile member must fail closed", SOURCE);
}

#[test]
fn chain_accessing_atomic_member_refuses() {
    const SOURCE: &str = "\
struct leaf_atom { _Atomic int ax; unsigned int flag : 1; };\n\
struct outer_atom { struct leaf_atom *b; };\n\
int w(struct outer_atom *a) {\n\
    if (a->b->ax) {\n\
        return 1;\n\
    }\n\
    return 0;\n\
}\n";
    expect_not_safe("accessing _Atomic member must fail closed", SOURCE);
}

#[test]
fn chain_through_freed_root_refuses() {
    const SOURCE: &str = "\
void *x_alloc_nullable(void);\n\
void x_free(void *p);\n\
struct leaf_fr { int x; unsigned int flag : 1; };\n\
struct outer_fr { struct leaf_fr *b; unsigned int dirty : 1; };\n\
int w(void) {\n\
    struct outer_fr *a = (struct outer_fr *)x_alloc_nullable();\n\
    if (!a) {\n\
        return 0;\n\
    }\n\
    x_free(a);\n\
    if (a->b->x) {\n\
        return 1;\n\
    }\n\
    return 0;\n\
}\n";
    expect_not_safe(
        "chain through freed root on bitfield-sibling struct must fail closed",
        SOURCE,
    );
}

#[test]
fn chain_through_unchecked_nullable_root_refuses() {
    const SOURCE: &str = "\
void *x_alloc_nullable(void);\n\
void x_free(void *p);\n\
struct leaf_nr { int x; unsigned int flag : 1; };\n\
struct outer_nr { struct leaf_nr *b; unsigned int dirty : 1; };\n\
int w(void) {\n\
    struct outer_nr *a = (struct outer_nr *)x_alloc_nullable();\n\
    a->b->x = 1;\n\
    x_free(a);\n\
    return 0;\n\
}\n";
    expect_not_safe(
        "chain through unchecked nullable root on bitfield-sibling struct must fail closed",
        SOURCE,
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_incomplete_record.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_incomplete_record",
        "w",
        "chain_incomplete_record",
        &verdict_lock::canonical_contracts_sha256(&[("chain_incomplete_record.qv", CONTRACTS)]),
        &[
            (
                "chain_through_struct_with_bitfield_siblings_is_safe",
                chain_through_struct_with_bitfield_siblings_is_safe as fn(),
            ),
            (
                "chain_through_struct_with_function_pointer_siblings_is_safe",
                chain_through_struct_with_function_pointer_siblings_is_safe as fn(),
            ),
            (
                "chain_through_struct_with_non_colliding_inline_aggregate_siblings_is_safe",
                chain_through_struct_with_non_colliding_inline_aggregate_siblings_is_safe as fn(),
            ),
            (
                "chain_through_union_record_refuses",
                chain_through_union_record_refuses as fn(),
            ),
            (
                "chain_through_union_pointee_refuses",
                chain_through_union_pointee_refuses as fn(),
            ),
            (
                "chain_through_two_definition_ambiguous_struct_refuses",
                chain_through_two_definition_ambiguous_struct_refuses as fn(),
            ),
            (
                "chain_accessing_bitfield_member_itself_refuses",
                chain_accessing_bitfield_member_itself_refuses as fn(),
            ),
            (
                "chain_accessing_anonymous_union_member_itself_refuses",
                chain_accessing_anonymous_union_member_itself_refuses as fn(),
            ),
            (
                "chain_accessing_volatile_member_refuses",
                chain_accessing_volatile_member_refuses as fn(),
            ),
            (
                "chain_accessing_atomic_member_refuses",
                chain_accessing_atomic_member_refuses as fn(),
            ),
            (
                "chain_through_freed_root_refuses",
                chain_through_freed_root_refuses as fn(),
            ),
            (
                "chain_through_unchecked_nullable_root_refuses",
                chain_through_unchecked_nullable_root_refuses as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_incomplete_record.verdicts.lock"));
}
