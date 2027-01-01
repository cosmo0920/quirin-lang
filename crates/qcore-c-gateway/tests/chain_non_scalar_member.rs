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

//! Card **W44-CHAIN-NON-SCALAR-MEMBER** — bounded read-only / non-custody
//! member chains ending in a pointer, array, or complete non-union aggregate
//! member (null-checks in conditions and scalar-destination statements,
//! borrowed call actuals, and non-custody sub-object addresses), while keeping
//! custody stores/extractions/transfers, pointer-slot addresses, union hops,
//! incomplete records, `->` after non-pointers, and depth > 4 fail-closed.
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
extern fn x_use_ptr(p: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use_buf(p: ptr<const, u8>, n: usize) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use_agg(p: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_take(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` instead of `unsigned long`, no
// `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
int x_use_ptr(const void *p);\n\
int x_use_buf(const void *p, my_size_t n);\n\
int x_use_agg(const void *p);\n\
void *x_alloc(void);\n\
void x_free(void *p);\n\
void x_take(void *p);\n\
struct fwd_s;\n\
struct partial_s { union { int a; char *s; } u; char *p; };\n\
struct leaf_s { int n; char *s; char buf[16]; };\n\
struct mid_s { struct leaf_s *c; struct leaf_s inner; struct leaf_s items[4]; struct leaf_s *ptrs[4]; int k; };\n\
struct outer_s { struct mid_s *b; int m; };\n\
union u_s { int x; char *s; struct leaf_s *c; };\n\
struct with_union_s { union u_s u; union u_s *up; struct fwd_s *fp; struct partial_s *pp; };\n\
struct deep_s { struct deep_s *next; char *tag; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_non_scalar_member.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent chain_non_scalar_member test: {reason}");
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

// ============================================================================
// Positive admissions: bounded read-only / non-custody non-scalar member chains
// ============================================================================

#[test]
fn pointer_member_chain_in_compound_condition_is_safe() {
    expect_safe(
        "compound condition reading nested pointer member + scalar member",
        "int w(struct outer_s *p) {\n\
             if (p->b->c->s != (void *)0 && p->b->k > 0) {\n\
                 return 1;\n\
             }\n\
             return 0;\n\
         }",
    );
}

#[test]
fn pointer_member_chain_null_check_in_scalar_statement_is_safe() {
    expect_safe(
        "scalar destination reading nested pointer member null check",
        "int w(struct outer_s *p) {\n\
             int ok = (p->b->c->s != (void *)0);\n\
             return ok;\n\
         }",
    );
}

#[test]
fn pointer_member_chain_in_scalar_return_is_safe() {
    expect_safe(
        "scalar-result return reading nested pointer member null check",
        "int w(struct outer_s *p) {\n\
             return p->b->c->s != (void *)0;\n\
         }",
    );
}

#[test]
fn pointer_array_element_chain_in_condition_is_safe() {
    expect_safe(
        "condition checking pointer-array element chain for null",
        "int w(struct outer_s *p, int i) {\n\
             if (p->b->ptrs[i] != (void *)0) {\n\
                 return 1;\n\
             }\n\
             return 0;\n\
         }",
    );
}

#[test]
fn scalar_array_member_chain_in_condition_and_borrowed_actual_is_safe() {
    expect_safe(
        "scalar array member chain read in condition and passed to borrowed callee",
        "int w(struct outer_s *p) {\n\
             if (p->b->c->buf != (void *)0) {\n\
                 return x_use_buf(p->b->c->buf, 16);\n\
             }\n\
             return 0;\n\
         }",
    );
}

#[test]
fn struct_array_member_chain_as_borrowed_actual_and_address_is_safe() {
    expect_safe(
        "struct array member chain and element address at borrowed formal",
        "int w(struct outer_s *p, int i) {\n\
             int a = x_use_agg(p->b->items);\n\
             int b = x_use_agg(&p->b->items[i]);\n\
             return a + b;\n\
         }",
    );
}

#[test]
fn aggregate_member_chain_address_at_borrowed_formal_is_safe() {
    expect_safe(
        "complete non-union aggregate member address at borrowed formal",
        "int w(struct outer_s *p) {\n\
             return x_use_agg(&p->b->inner);\n\
         }",
    );
}

#[test]
fn pointer_member_chain_at_borrowed_formal_is_safe() {
    expect_safe(
        "pointer member chain passed to borrowed formal",
        "int w(struct outer_s *p) {\n\
             return x_use_ptr(p->b->c->s);\n\
         }",
    );
}

// ============================================================================
// Fail-closed negative controls: custody, pointer-slot address, union,
// incomplete record, `->` after non-pointer, depth > 4, released root
// ============================================================================

#[test]
fn storing_tracked_identity_into_pointer_member_chain_stays_refused() {
    expect_not_safe(
        "custody store into nested pointer member chain",
        "void w(struct outer_s *p) {\n\
             char *q = (char *)x_alloc();\n\
             p->b->c->s = q;\n\
         }",
    );
}

#[test]
fn extracting_pointer_member_chain_into_pointer_local_stays_refused() {
    expect_not_safe(
        "pointer extraction from nested pointer member into tracked-eligible local",
        "void w(struct outer_s *p) {\n\
             char *q = p->b->c->s;\n\
             x_free(q);\n\
         }",
    );
}

#[test]
fn transferring_pointer_member_chain_to_custody_callee_stays_refused() {
    expect_not_safe(
        "custody transfer of nested pointer member",
        "void w(struct outer_s *p) {\n\
             x_take(p->b->c->s);\n\
         }",
    );
}

#[test]
fn address_of_pointer_member_chain_stays_refused() {
    expect_not_safe(
        "address of pointer member chain exposes mutable pointer slot",
        "int w(struct outer_s *p) {\n\
             return x_use_ptr(&p->b->c->s);\n\
         }",
    );
}

#[test]
fn pointer_array_member_chain_as_borrowed_actual_stays_refused() {
    expect_not_safe(
        "pointer-array member decays to pointer-to-pointer slot",
        "int w(struct outer_s *p) {\n\
             return x_use_ptr(p->b->ptrs);\n\
         }",
    );
}

#[test]
fn union_hop_chain_stays_refused() {
    expect_not_safe(
        "union member hop in tracked-root condition",
        "int w(void) {\n\
             struct with_union_s *p = (struct with_union_s *)x_alloc();\n\
             int r = 0;\n\
             if (p->up->s != (void *)0) {\n\
                 r = 1;\n\
             }\n\
             x_free(p);\n\
             return r;\n\
         }",
    );
    expect_not_safe(
        "embedded union member chain address at borrowed formal on tracked root",
        "int w(void) {\n\
             struct with_union_s *p = (struct with_union_s *)x_alloc();\n\
             int r = x_use_agg(&p->up->c);\n\
             x_free(p);\n\
             return r;\n\
         }",
    );
}

#[test]
fn incomplete_or_unreadable_record_chain_stays_refused() {
    expect_not_safe(
        "record with inline union (incomplete in TypedAccessModel) hop on tracked root",
        "int w(void) {\n\
             struct with_union_s *p = (struct with_union_s *)x_alloc();\n\
             int r = x_use_ptr(p->pp->p);\n\
             x_free(p);\n\
             return r;\n\
         }",
    );
}

#[test]
fn depth_beyond_limit_pointer_chain_stays_refused() {
    expect_not_safe(
        "5-selection pointer chain on tracked root exceeds CHAIN_SELECTION_LIMIT (4)",
        "int w(void) {\n\
             struct deep_s *d = (struct deep_s *)x_alloc();\n\
             int r = x_use_ptr(d->next->next->next->next->tag);\n\
             x_free(d);\n\
             return r;\n\
         }",
    );
}

#[test]
fn released_root_with_pointer_member_chain_is_not_safe() {
    expect_not_safe(
        "use-after-release of root in pointer member chain condition",
        "int w(void) {\n\
             struct outer_s *p = (struct outer_s *)x_alloc();\n\
             x_free(p);\n\
             if (p->b->c->s != (void *)0) {\n\
                 return 1;\n\
             }\n\
             return 0;\n\
         }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_non_scalar_member.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_non_scalar_member",
        "w",
        "chain_non_scalar_member",
        &verdict_lock::canonical_contracts_sha256(&[("chain_non_scalar_member.qv", CONTRACTS)]),
        &[
            (
                "pointer_member_chain_in_compound_condition_is_safe",
                pointer_member_chain_in_compound_condition_is_safe as fn(),
            ),
            (
                "pointer_member_chain_null_check_in_scalar_statement_is_safe",
                pointer_member_chain_null_check_in_scalar_statement_is_safe as fn(),
            ),
            (
                "pointer_member_chain_in_scalar_return_is_safe",
                pointer_member_chain_in_scalar_return_is_safe as fn(),
            ),
            (
                "pointer_array_element_chain_in_condition_is_safe",
                pointer_array_element_chain_in_condition_is_safe as fn(),
            ),
            (
                "scalar_array_member_chain_in_condition_and_borrowed_actual_is_safe",
                scalar_array_member_chain_in_condition_and_borrowed_actual_is_safe as fn(),
            ),
            (
                "struct_array_member_chain_as_borrowed_actual_and_address_is_safe",
                struct_array_member_chain_as_borrowed_actual_and_address_is_safe as fn(),
            ),
            (
                "aggregate_member_chain_address_at_borrowed_formal_is_safe",
                aggregate_member_chain_address_at_borrowed_formal_is_safe as fn(),
            ),
            (
                "pointer_member_chain_at_borrowed_formal_is_safe",
                pointer_member_chain_at_borrowed_formal_is_safe as fn(),
            ),
            (
                "storing_tracked_identity_into_pointer_member_chain_stays_refused",
                storing_tracked_identity_into_pointer_member_chain_stays_refused as fn(),
            ),
            (
                "extracting_pointer_member_chain_into_pointer_local_stays_refused",
                extracting_pointer_member_chain_into_pointer_local_stays_refused as fn(),
            ),
            (
                "transferring_pointer_member_chain_to_custody_callee_stays_refused",
                transferring_pointer_member_chain_to_custody_callee_stays_refused as fn(),
            ),
            (
                "address_of_pointer_member_chain_stays_refused",
                address_of_pointer_member_chain_stays_refused as fn(),
            ),
            (
                "pointer_array_member_chain_as_borrowed_actual_stays_refused",
                pointer_array_member_chain_as_borrowed_actual_stays_refused as fn(),
            ),
            (
                "union_hop_chain_stays_refused",
                union_hop_chain_stays_refused as fn(),
            ),
            (
                "incomplete_or_unreadable_record_chain_stays_refused",
                incomplete_or_unreadable_record_chain_stays_refused as fn(),
            ),
            (
                "depth_beyond_limit_pointer_chain_stays_refused",
                depth_beyond_limit_pointer_chain_stays_refused as fn(),
            ),
            (
                "released_root_with_pointer_member_chain_is_not_safe",
                released_root_with_pointer_member_chain_is_not_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_non_scalar_member.verdicts.lock"));
}
