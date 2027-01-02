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

//! Card **W44-CHAIN-CLASS-NOT-A-CHAIN** — LLP64-safe conformance suite
//! verifying the strict partition between admitted bounded member chains
//! (`p->b->k`, `p->b->c->n`, `(*p).b->k`, `p->b->inner.n`, 4-hop chains) and
//! non-chain indirect accesses (dereference of non-member pointer, double
//! dereference, bare/multi-dim/pointer-array subscripts, cast-rooted accesses,
//! pointer-arithmetic and address-of rooted accesses, call-result rooted
//! accesses, typed pointer declarators with indirect initializers, and
//! depth-limit/scalar-cast refusals). Every non-chain indirect access stays
//! strictly fail-closed (`Unknown`).
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`).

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
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` keeps `my_size_t` identical to
// Clang's target model on both LP64 Linux and LLP64 Windows MSVC; no plain
// `long` at contract positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
void *x_alloc(my_size_t n);\n\
void x_free(void *p);\n\
struct outer_s;\n\
struct outer_s *x_get_outer(void);\n\
struct leaf_s { int n; char *s; int *ip; };\n\
struct mid_s { struct leaf_s *c; struct leaf_s inner; struct leaf_s items[4]; int k; };\n\
struct outer_s { struct mid_s *b; int m; };\n\
struct deep_s { struct deep_s *next; int n; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w44_chain_class_not_a_chain.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent w44_chain_class_not_a_chain test: {reason}");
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

fn expect_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    assert_eq!(
        status_of(body),
        "Unknown",
        "fail-closed violation ({label})\n{body}"
    );
}

// ============================================================================
// Positive controls: admitted bounded member chains
// ============================================================================

#[test]
fn admitted_two_and_three_hop_record_pointer_chains_are_safe() {
    expect_safe(
        "two-hop write and three-hop read on record-pointer chains",
        "int w(struct outer_s *p, int x) {\n\
             void *buf = x_alloc(16);\n\
             if (!buf) { return -1; }\n\
             p->b->k = x;\n\
             int y = p->b->c->n + 1;\n\
             x_free(buf);\n\
             return y;\n\
         }",
    );
}

#[test]
fn admitted_dereferenced_root_and_nested_aggregate_chains_are_safe() {
    expect_safe(
        "dereferenced root (*p).b->k and embedded struct p->b->inner.n",
        "int w(struct outer_s *p, int x) {\n\
             void *buf = x_alloc(32);\n\
             if (!buf) { return -1; }\n\
             (*p).b->k = x;\n\
             p->b->inner.n = x + 1;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn admitted_four_hop_chain_and_condition_chain_are_safe() {
    expect_safe(
        "four-hop chain at exact CHAIN_SELECTION_LIMIT and chain condition",
        "int w(struct deep_s *d, struct outer_s *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             if (p->b->c->n > 0) {\n\
                 d->next->next->next->n = 1;\n\
             }\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

// ============================================================================
// Negative controls: non-chain indirect accesses stay strictly fail-closed
// ============================================================================

#[test]
fn non_chain_double_pointer_dereference_fails_closed() {
    expect_unknown(
        "double pointer dereference **pp = 1 is not a member chain",
        "int w(int **pp) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             **pp = 1;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn non_chain_dereference_of_member_pointer_fails_closed() {
    expect_unknown(
        "dereference of member pointer *(void **)(p->b->c->ip) = buf is not a member chain",
        "int w(struct outer_s *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             *(void **)(p->b->c->ip) = buf;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn non_chain_cast_rooted_access_in_statement_and_condition_fails_closed() {
    expect_unknown(
        "cast-rooted indirect pointer store ((struct outer_s *)vp)->b->c = 0",
        "int w(void *vp) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             ((struct outer_s *)vp)->b->c = 0;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "cast-rooted indirect pointer release x_free(((struct outer_s *)vp)->b->c)",
        "int w(void *vp) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_free(((struct outer_s *)vp)->b->c);\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn non_chain_pointer_arithmetic_and_address_of_roots_fail_closed() {
    expect_unknown(
        "pointer-arithmetic root (p + 1)->b->c = 0",
        "int w(struct outer_s *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             (p + 1)->b->c = 0;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "address-of root (&s)->c->s = 0",
        "int w(struct mid_s s) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             (&s)->c->s = 0;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn non_chain_call_result_root_fails_closed() {
    expect_unknown(
        "call-result root x_get_outer()->b->k = 1",
        "int w(void) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             x_get_outer()->b->k = 1;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn non_chain_array_subscripts_fail_closed() {
    expect_unknown(
        "pointer-to-pointer subscript ptrs[i]->c = 0",
        "int w(struct mid_s **ptrs, int i) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             ptrs[i]->c = 0;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "2D array subscript mat[i][j] = 1",
        "int w(int (*mat)[4], int i, int j) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             mat[i][j] = 1;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "subscript with indirect index p->b->items[p->m].s = 0",
        "int w(struct outer_s *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             p->b->items[p->m].s = 0;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn non_chain_typed_declarator_and_cast_extraction_fail_closed() {
    expect_unknown(
        "typed pointer declarator initialized from address of chain pointer member",
        "int w(struct outer_s *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             struct inner_s **q = &p->b->c;\n\
             *q = 0;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "scalar cast of pointer-valued chain member",
        "int w(struct outer_s *p) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             my_size_t raw = (my_size_t)p->b->c->s;\n\
             x_free(buf);\n\
             return raw != 0;\n\
         }",
    );
}

#[test]
fn chain_beyond_depth_limit_fails_closed() {
    expect_unknown(
        "five-hop chain exceeds CHAIN_SELECTION_LIMIT (4)",
        "int w(struct deep_s *d) {\n\
             void *buf = x_alloc(8);\n\
             if (!buf) { return -1; }\n\
             d->next->next->next->next->next = (struct deep_s *)buf;\n\
             x_free(buf);\n\
             return 0;\n\
         }",
    );
}
