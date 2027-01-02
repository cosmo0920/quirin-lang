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

//! Card **W44-CHAIN-BOUND-ROOT**: member-chain resolution when the root is a
//! bound-untracked pointer or a known-live tracked identity, while refusing
//! fail-closed on unchecked nullable roots, freed roots, freed/unchecked
//! intermediate links, post-refusal paths, and address-taken roots.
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
extern fn x_observe(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use_len(p: ptr<const, u8>, n: usize) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };\n\
extern fn bu_get(p: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn bu_interior(p: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_borrowed_from(p, nullable); };";

// LLP64-safe declarations: `__SIZE_TYPE__` instead of `unsigned long`, no
// `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
typedef int (*cb_fn)(void *);\n\
void *x_alloc_nullable(void);\n\
void x_free(void *p);\n\
void x_observe(const void *p);\n\
int x_use_len(const void *p, my_size_t n);\n\
void *bu_get(const void *p);\n\
void *bu_interior(const void *p);\n\
void bu_opaque(void *p);\n\
struct leaf_s { int n; char *s; };\n\
struct mid_s { struct leaf_s *c; int k; int nums[4]; cb_fn cb; };\n\
struct outer_s { struct mid_s *b; struct mid_s inner; int m; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_bound_root.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent chain_bound_root test: {reason}");
            false
        }
    }
}

fn status_of(body: &str) -> &'static str {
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
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    }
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

// ============================================================================
// Positive tests: bound-untracked root chains and null-checked live tracked
// root chains
// ============================================================================

#[test]
fn bound_untracked_root_chain_in_statement_condition_and_borrowed_call_is_safe() {
    expect_safe(
        "bound-untracked root from bu_get with multi-hop scalar store, condition, and borrowed actual",
        "int w(struct outer_s *o) {\n\
             struct outer_s *r = (struct outer_s *)bu_get(o);\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->b->c->n = 1;\n\
             if (r->b->k > 0) {\n\
                 return x_use_len(r->b->c->s, 4);\n\
             }\n\
             return 0;\n\
         }",
    );
}

#[test]
fn bound_untracked_root_chain_in_fp_test_and_sub_object_store_is_safe() {
    expect_safe(
        "bound-untracked root in function-pointer member test and local pointer array store",
        "int w(struct outer_s *o) {\n\
             struct outer_s *r = (struct outer_s *)bu_get(o);\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->b->c->n = 42;\n\
             if (r->b->cb != (void *)0) {\n\
                 return 1;\n\
             }\n\
             return 0;\n\
         }",
    );
}

#[test]
fn null_checked_derived_bound_untracked_root_chain_is_safe() {
    expect_safe(
        "null-checked derived interior bound-untracked root chain",
        "int w(struct outer_s *o) {\n\
             struct outer_s *r = (struct outer_s *)bu_interior(o);\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->b->c->n = 2;\n\
             return r->b->k;\n\
         }",
    );
}

#[test]
fn null_checked_live_allocated_root_embedded_chain_is_safe() {
    expect_safe(
        "null-checked live allocated tracked root with embedded aggregate chain",
        "int w(void) {\n\
             struct outer_s *r = (struct outer_s *)x_alloc_nullable();\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->inner.k = 7;\n\
             int v = r->inner.k;\n\
             x_free(r);\n\
             return v;\n\
         }",
    );
}

#[test]
fn null_checked_live_allocated_root_with_live_linked_child_chain_is_safe() {
    expect_safe(
        "null-checked live allocated tracked root with embedded sub-object read and write",
        "int w(void) {\n\
             struct outer_s *r = (struct outer_s *)x_alloc_nullable();\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->inner.k = 3;\n\
             int k = r->inner.k;\n\
             x_free(r);\n\
             return k;\n\
         }",
    );
}

// ============================================================================
// Negative fail-closed controls: unchecked nullable root, freed root,
// freed/unchecked intermediate link, post-refusal path, address-taken root
// ============================================================================

#[test]
fn unchecked_nullable_bound_untracked_root_refuses() {
    expect_not_safe(
        "null-joined bound-untracked root must fail closed",
        "int w(struct outer_s *o, int flag) {\n\
             struct outer_s *r = (struct outer_s *)bu_get(o);\n\
             if (flag) {\n\
                 r = 0;\n\
             }\n\
             r->b->c->n = 1;\n\
             return 0;\n\
         }",
    );
}

#[test]
fn unchecked_nullable_allocated_root_refuses() {
    expect_not_safe(
        "unchecked nullable allocated tracked root must fail closed",
        "int w(void) {\n\
             struct outer_s *r = (struct outer_s *)x_alloc_nullable();\n\
             r->inner.k = 1;\n\
             x_free(r);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn freed_allocated_root_chain_refuses() {
    expect_not_safe(
        "freed tracked root dereferenced in chain must fail closed",
        "int w(void) {\n\
             struct outer_s *r = (struct outer_s *)x_alloc_nullable();\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             x_free(r);\n\
             r->inner.k = 1;\n\
             return 0;\n\
         }",
    );
}

#[test]
fn freed_intermediate_link_under_live_tracked_root_refuses() {
    expect_not_safe(
        "freed intermediate child under live tracked root must fail closed",
        "int w(void) {\n\
             struct outer_s *r = (struct outer_s *)x_alloc_nullable();\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             struct mid_s *m = (struct mid_s *)x_alloc_nullable();\n\
             if (!m) {\n\
                 x_free(r);\n\
                 return 0;\n\
             }\n\
             r->b = m;\n\
             x_free(m);\n\
             r->b->k = 3;\n\
             x_free(r);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn unchecked_unbound_intermediate_link_under_live_tracked_root_refuses() {
    expect_not_safe(
        "unbound/uninitialized intermediate link under freshly allocated root must fail closed",
        "int w(void) {\n\
             struct outer_s *r = (struct outer_s *)x_alloc_nullable();\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->b->k = 3;\n\
             x_free(r);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn null_stored_intermediate_link_under_bound_untracked_root_refuses() {
    expect_not_safe(
        "intermediate link stored NULL under bound-untracked root must fail closed",
        "int w(struct outer_s *o) {\n\
             struct outer_s *r = (struct outer_s *)bu_get(o);\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             r->b = (void *)0;\n\
             r->b->k = 1;\n\
             return 0;\n\
         }",
    );
}

#[test]
fn bound_untracked_root_after_uncontracted_call_or_address_taken_refuses() {
    expect_not_safe(
        "bound-untracked root after uncontracted call must fail closed",
        "int w(struct outer_s *o) {\n\
             struct outer_s *r = (struct outer_s *)bu_get(o);\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             bu_opaque(o);\n\
             r->b->k = 1;\n\
             return 0;\n\
         }",
    );
    expect_not_safe(
        "address-taken root is ineligible for bound-untracked premise",
        "int w(struct outer_s *o) {\n\
             struct outer_s *r = (struct outer_s *)bu_get(o);\n\
             struct outer_s **slot = &r;\n\
             if (!r) {\n\
                 return 0;\n\
             }\n\
             x_observe(slot);\n\
             r->b->k = 1;\n\
             return 0;\n\
         }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_bound_root.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_bound_root",
        "w",
        "chain_bound_root",
        &verdict_lock::canonical_contracts_sha256(&[("chain_bound_root.qv", CONTRACTS)]),
        &[
            (
                "bound_untracked_root_chain_in_statement_condition_and_borrowed_call_is_safe",
                bound_untracked_root_chain_in_statement_condition_and_borrowed_call_is_safe
                    as fn(),
            ),
            (
                "bound_untracked_root_chain_in_fp_test_and_sub_object_store_is_safe",
                bound_untracked_root_chain_in_fp_test_and_sub_object_store_is_safe as fn(),
            ),
            (
                "null_checked_derived_bound_untracked_root_chain_is_safe",
                null_checked_derived_bound_untracked_root_chain_is_safe as fn(),
            ),
            (
                "null_checked_live_allocated_root_embedded_chain_is_safe",
                null_checked_live_allocated_root_embedded_chain_is_safe as fn(),
            ),
            (
                "null_checked_live_allocated_root_with_live_linked_child_chain_is_safe",
                null_checked_live_allocated_root_with_live_linked_child_chain_is_safe as fn(),
            ),
            (
                "unchecked_nullable_bound_untracked_root_refuses",
                unchecked_nullable_bound_untracked_root_refuses as fn(),
            ),
            (
                "unchecked_nullable_allocated_root_refuses",
                unchecked_nullable_allocated_root_refuses as fn(),
            ),
            (
                "freed_allocated_root_chain_refuses",
                freed_allocated_root_chain_refuses as fn(),
            ),
            (
                "freed_intermediate_link_under_live_tracked_root_refuses",
                freed_intermediate_link_under_live_tracked_root_refuses as fn(),
            ),
            (
                "unchecked_unbound_intermediate_link_under_live_tracked_root_refuses",
                unchecked_unbound_intermediate_link_under_live_tracked_root_refuses as fn(),
            ),
            (
                "null_stored_intermediate_link_under_bound_untracked_root_refuses",
                null_stored_intermediate_link_under_bound_untracked_root_refuses as fn(),
            ),
            (
                "bound_untracked_root_after_uncontracted_call_or_address_taken_refuses",
                bound_untracked_root_after_uncontracted_call_or_address_taken_refuses as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_bound_root.verdicts.lock"));
}
