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

//! Card CG06-VALUE-CONNECTIVES-AND-CONDITIONAL (gateway rule 10z): value
//! `&&`, `||`, `?:` and GNU `?:` in statements, declarations, stores, returns
//! and call actuals on route G, lowered by branching on each region's
//! deciding operand. `Safe` is over the synthetic CG00 fixture contracts.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

const S: &str = "struct S { int a; int b; unsigned bf : 3; void *p; void *v; \
struct I { void *p; int x; } in; int arr[4]; void *slots[4]; void (*cb)(void); };\n";

fn gs(source: &str) -> G {
    g(&format!("{S}{source}"))
}

// Inline verdict assertions retired after side-by-side parity (card TA-5;
// docs/reports/test-arch-pilot-parity/README.md). Every case's verdict,
// complete diagnostic vector, source digest and contract digest is pinned
// exclusively by `locks/cg06_value_connectives.verdicts.lock`.
// `lean_merge_vectors_run_through_route_g` is retained because it checks
// agreement with `proof/QCore/ValueConnectives.lean`'s `mergeVectors`.

/// The mechanical binding of `mergeVectors` in
/// `proof/QCore/ValueConnectives.lean`.
#[test]
fn lean_merge_vectors_run_through_route_g() {
    if !clang_available() {
        return;
    }
    let lean = include_str!("../../../proof/QCore/ValueConnectives.lean");
    let body = lean
        .split("def mergeVectors : List (String × Bool) := [")
        .nth(1)
        .unwrap();
    let body = &body[..body.find("\n]").unwrap()];
    let mut count = 0;
    for row in body.split("\n  (\"").skip(1) {
        let (source, rest) = row.split_once('"').unwrap();
        let expected = rest.contains("true");
        let run = gs(source);
        assert_eq!(run.safe(), expected, "{source}: {run:?}");
        count += 1;
    }
    assert_eq!(count, 5);
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources_map = contract_sources();
    let source_pairs: Vec<(&str, &str)> = sources_map
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&source_pairs);
    let mut session = verdict_lock::VerdictLockSession::new("cg06_value_connectives");

    let mut record_case = |id: &str, source: &str| {
        let full_source = format!("{DECLARATIONS}\n{S}{source}\n");
        let run = gs(source);
        let verdict = match run.status {
            qcore_c_gateway::legacy_c::AnalysisStatus::Safe => "Safe",
            qcore_c_gateway::legacy_c::AnalysisStatus::Unsafe => "Unsafe",
            qcore_c_gateway::legacy_c::AnalysisStatus::Unknown => "Unknown",
            qcore_c_gateway::legacy_c::AnalysisStatus::Pending => "Pending",
        };
        session.record(
            id,
            "subject",
            "clang_gap",
            &contracts_sha,
            &full_source,
            verdict,
            run.diagnostics,
        );
    };

    let static_cases: &[(&str, &str)] = &[
        (
            "value_region_01_decl_and",
            "int subject(int a, int b) { int ok = a && b; return ok; }",
        ),
        (
            "value_region_02_assign_or",
            "int subject(int a, int b) { int ok = 0; ok = a || b; return ok; }",
        ),
        (
            "value_region_03_member_store_cond",
            "void subject(struct S *s, int n) { s->a = n < s->b ? n : s->b; }",
        ),
        (
            "value_region_04_decl_null_guard_cond",
            "void subject(struct S *s, int n) { int m = s ? s->a : n; }",
        ),
        (
            "value_region_05_compound_assign_cond",
            "void subject(struct S *s) { s->a += s->b > 0 ? 1 : 0; }",
        ),
        (
            "value_region_06_call_actual_ptr_cond",
            "void subject(struct S *s) { cg_log(\"%p\", s ? s->p : 0); }",
        ),
        (
            "value_region_07_call_actual_nested_str_cond",
            "void subject(struct S *s, int n) { cg_log(\"%s\", n == 1 ? \"a\" : (n == 2 ? \"b\" : \"c\")); }",
        ),
        (
            "value_region_08_return_borrow_cond",
            "int subject(void *p) { return r_borrow_code(p) ? 1 : 0; }",
        ),
        (
            "value_region_09_return_cast_member_cond",
            "void *subject(struct S *s) { return s->p ? (char *)s->p : 0; }",
        ),
        (
            "value_region_10_return_guard_member_cond",
            "void *subject(struct S *s) { return s ? s->p : 0; }",
        ),
        (
            "value_region_11_place_base_cond",
            "void subject(struct S *s, int c) { (c ? s : s)->a = 1; }",
        ),
        (
            "value_region_12_discarded_release_or_consume",
            "void subject(int c) { void *p = q_alloc(); c ? r_release_code(p) : r_consume_code(p); }",
        ),
        (
            "value_region_13_chained_assign_cond",
            "void subject(int c) { int y; int x; x = (y = c ? 1 : 2); }",
        ),
        (
            "value_region_14_arith_borrow_cond",
            "void subject(void *p, int cnt) { int x = cnt + (r_borrow_code(p) ? 1 : 0); }",
        ),
        (
            "release_one_edge_assigned_leaks",
            "void subject(int c) { void *p = q_alloc(); int x = c && r_release_code(p); }",
        ),
        (
            "release_one_edge_discarded_leaks",
            "void subject(int c) { void *p = q_alloc(); c && r_release_code(p); }",
        ),
        (
            "release_on_nonnull_edge_safe",
            "void subject(void) { void *p = q_alloc(); int x = p && r_release_code(p); }",
        ),
        (
            "merged_owned_identities_release_refused",
            "void subject(int c) { void *a = q_alloc(); void *b = q_alloc(); void *r = c ? a : b; q_free(r); }",
        ),
        (
            "each_edge_releases_one_other_leaks",
            "void subject(int c) { void *a = q_alloc(); void *b = q_alloc(); c ? r_release_code(a) : r_release_code(b); }",
        ),
        (
            "each_edge_releases_one_then_flipped_free_refused",
            "void subject(int c) { void *a = q_alloc(); void *b = q_alloc(); c ? r_release_code(a) : r_release_code(b); q_free(c ? b : a); }",
        ),
        (
            "gnu_elvis_release_on_zero_leaks",
            "void subject(int x) { void *p = q_alloc(); int r = x ?: r_release_code(p); }",
        ),
        (
            "gnu_elvis_release_then_free_double_release",
            "void subject(int x) { void *p = q_alloc(); int r = x ?: r_release_code(p); q_free(p); }",
        ),
        (
            "gnu_elvis_borrow_then_free_safe",
            "void subject(int x) { void *p = q_alloc(); int r = x ?: r_borrow_code(p); q_free(p); }",
        ),
        (
            "gnu_elvis_impure_lhs_refused",
            "void subject(int n) { void *p = q_alloc(); int r = n++ ?: r_borrow_code(p); q_free(p); }",
        ),
        (
            "sibling_effect_beside_region_refused",
            "void subject(int n, int c) { int x = n++ + (c ? 1 : 2); }",
        ),
        (
            "region_inside_statement_expr_refused",
            "void subject(int c) { cg_sink(({ int t = c ? 1 : 2; t; })); }",
        ),
        (
            "unparenthesised_comma_middle_refused",
            "void subject(int c, int a, int b) { int x = c ? a, b : 0; }",
        ),
        (
            "parenthesised_comma_middle_safe",
            "void subject(int c, int a, int b) { int x = c ? (a, b) : 0; }",
        ),
        (
            "uncontracted_call_on_one_edge_refused",
            "void subject(int c) { void *p = q_alloc(); cg_sink(c ? opaque() : 0); q_free(p); }",
        ),
        (
            "connective_in_if_condition_safe",
            "void subject(int flag) { void *p = q_alloc(); if (flag ? r_release_code(p) : r_consume_code(p)) { } }",
        ),
        (
            "rule114_flb_json_mut_obj_contracted_owned_ternary",
            "void *subject(struct S *document) { return (document != ((void *)0)) ? r_wrap(document) : ((void *)0); }",
        ),
        (
            "rule114_flb_json_mut_obj_contracted_owned_if",
            "void *subject(struct S *document) { if (document != ((void *)0)) { return r_wrap(document); } else { return ((void *)0); } }",
        ),
        (
            "rule114_null_refined_owned_local_ternary",
            "void *subject(void) { void *p = q_alloc(); return (p != ((void *)0)) ? p : ((void *)0); }",
        ),
        (
            "rule114_null_refined_owned_local_if",
            "void *subject(void) { void *p = q_alloc(); if (p != ((void *)0)) { return p; } else { return ((void *)0); } }",
        ),
        (
            "rule114_null_refined_nullable_consumed_ternary",
            "int subject(void) { void *p = q_maybe_alloc(); return (p != ((void *)0)) ? r_consume_code(p) : 0; }",
        ),
        (
            "rule114_null_refined_nullable_consumed_if",
            "int subject(void) { void *p = q_maybe_alloc(); if (p != ((void *)0)) { return r_consume_code(p); } else { return 0; } }",
        ),
        (
            "rule114_nested_ternary_return_ternary",
            "void *subject(struct S *a, struct S *b) { return (a != ((void *)0)) ? r_wrap(a) : (b != ((void *)0)) ? r_wrap(b) : ((void *)0); }",
        ),
        (
            "rule114_nested_ternary_return_if",
            "void *subject(struct S *a, struct S *b) { if (a != ((void *)0)) { return r_wrap(a); } else if (b != ((void *)0)) { return r_wrap(b); } else { return ((void *)0); } }",
        ),
        (
            "rule114_leak_on_false_arm_ternary",
            "void *subject(int c) { void *p = q_alloc(); return c ? p : ((void *)0); }",
        ),
        (
            "rule114_leak_on_false_arm_if",
            "void *subject(int c) { void *p = q_alloc(); if (c) { return p; } else { return ((void *)0); } }",
        ),
        (
            "rule114_stack_local_interior_address_arm_refused",
            "struct I *subject(int c) { struct S local; return c ? &local.in : ((void *)0); }",
        ),
        (
            "rule114_flb_json_mut_obj_uncontracted_arm",
            "void *uncontracted_create(struct S *document, int kind); \
             void *subject(struct S *document) { return (document != ((void *)0)) ? uncontracted_create(document, 1) : ((void *)0); }",
        ),
        (
            "rule114_reallocated_local_call_arm_refused",
            "void *subject(void) { void *p = q_alloc(); return (p != ((void *)0)) ? q_realloc(p, 8) : ((void *)0); }",
        ),
        (
            "rule114_impure_uncontracted_call_in_condition_refused",
            "void *subject(struct S *s) { return (opaque()) ? r_wrap(s) : ((void *)0); }",
        ),
        (
            "rule114_impure_pointer_store_in_condition_refused",
            "void *subject(struct S *s) { return (s->p = q_alloc()) ? r_wrap(s) : ((void *)0); }",
        ),
        (
            "rule114_115_realloc_wrapper_ternary",
            "void *subject(void *p) { return (p != ((void *)0)) ? q_realloc(p, 8) : ((void *)0); }",
        ),
        (
            "rule114_115_realloc_wrapper_if",
            "void *subject(void *p) { if (p != ((void *)0)) { return q_realloc(p, 8); } else { return ((void *)0); } }",
        ),
        (
            "rule114_119_doc_interior_ternary",
            "struct I *subject(struct S *document) { return (document != ((void *)0)) ? &document->in : ((void *)0); }",
        ),
        (
            "rule114_119_doc_interior_if",
            "struct I *subject(struct S *document) { if (document != ((void *)0)) { return &document->in; } else { return ((void *)0); } }",
        ),
    ];

    for (id, source) in static_cases {
        record_case(id, source);
    }

    let lean = include_str!("../../../proof/QCore/ValueConnectives.lean");
    let body = lean
        .split("def mergeVectors : List (String × Bool) := [")
        .nth(1)
        .unwrap();
    let body = &body[..body.find("\n]").unwrap()];
    for (idx, row) in body.split("\n  (\"").skip(1).enumerate() {
        let (source, _) = row.split_once('"').unwrap();
        let id = format!("lean_merge_vector_{}", idx + 1);
        record_case(&id, source);
    }

    assert_eq!(session.len(), 54);
    session.verify_or_emit(include_str!("locks/cg06_value_connectives.verdicts.lock"));
}
