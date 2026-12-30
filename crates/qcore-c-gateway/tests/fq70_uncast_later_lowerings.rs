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

//! Card FQ-70 (`GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`, gateway rule 12h
//! amended): route-G controls.
//!
//! Hook H-U0 reads an object view of a place at a call actual as that place,
//! but only one cast deep and only for the statement's first
//! classification. A chain of views (`(char *)(void *) t`) was read as no
//! place there, and a route that re-classifies the statement later (rule
//! 10u's substitution here) admitted it with no place as well, so a borrowed
//! use after release was `Safe`. The harness is CG00's
//! (`support/clang_gap.rs`); a `Safe` here is `Safe` over its trusted
//! fixture contracts.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available, contract_sources, g_function};

const RECORDS: &str = "struct T { int x; char *name; };\n\
                       struct R { int code; struct T *t; };\n";

fn source(statements: &str) -> String {
    format!("{RECORDS}void subject(struct R *r) {{ struct T *t = q_alloc(); {statements} }}\n")
}

fn run(statements: &str) -> clang_gap::G {
    g_function(&source(statements), "subject")
}

/// A borrowed use after release through a chain of views, read at the first
/// classification (H-U0, BEFORE `Safe` at base `ab2109b6f`) and through
/// parentheses and a trailing qualifier (both BEFORE `Safe`); the chain left
/// to W44 (BEFORE `Safe`); and the same use behind an alias, which leaves the
/// statement to the later routes (BEFORE `Unknown`). None is `Safe` now.
const RELEASED: &[(&str, &str)] = &[
    (
        "chain_first_classification",
        "q_free((void *) t); cg_pair((char *)(void *) t, 1);",
    ),
    (
        "parenthesised_chain",
        "q_free((void *) t); cg_pair((char *)((void *) t), 1);",
    ),
    (
        "qualified_pointer_view",
        "q_free((void *) t); cg_pair((char * const) t, 1);",
    ),
    (
        "chain_w44",
        "q_free((void *) t); cg_pair((char *)(void *) t, r->code + 1);",
    ),
    (
        "chain_alias_released",
        "struct T *u = t; q_free(u); cg_pair((char *)(void *) t, 1);",
    ),
    (
        "chain_alias_released_w44",
        "struct T *u = t; q_free(u); cg_pair((char *)(void *) t, r->code + 1);",
    ),
];

/// Controls: the same calls over a live place stay `Safe` (BEFORE `Safe`),
/// whichever route lowers them.
const LIVE: &[(&str, &str)] = &[
    (
        "one_cast_first_classification",
        "cg_pair((void *) t, 1); q_free(t);",
    ),
    (
        "qualified_pointer_view_live",
        "cg_pair((char * const) t, 1); q_free(t);",
    ),
    (
        "one_cast_w44",
        "cg_pair((void *) t, r->code + 1); q_free(t);",
    ),
    (
        "one_cast_nested_call_sibling",
        "cg_pair((void *) t, r_borrow_code(r)); q_free(t);",
    ),
    (
        "one_cast_nested_call",
        "cg_sink(r_borrow_code((void *) t)); q_free(t);",
    ),
    (
        "member_view_w44",
        "cg_pair((void *) r->t, r->code + 1); q_free(t);",
    ),
    ("chain_release", "q_free((char *)(void *) t);"),
];

/// The leak a view hides is still found: a borrowed view never releases.
const LEAKS: &[(&str, &str)] = &[
    ("chain_leak", "cg_pair((char *)(void *) t, 1);"),
    ("one_cast_w44_leak", "cg_pair((void *) t, r->code + 1);"),
];

#[test]
fn a_chain_of_views_hides_no_released_place() {
    if !clang_available() {
        return;
    }
    for (_, statements) in RELEASED {
        let run = run(statements);
        assert!(!run.safe(), "{statements}: {run:?}");
    }
}

#[test]
fn a_view_of_a_live_place_stays_safe() {
    if !clang_available() {
        return;
    }
    for (_, statements) in LIVE {
        let run = run(statements);
        assert!(run.safe(), "{statements}: {run:?}");
    }
}

#[test]
fn a_borrowed_view_releases_nothing() {
    if !clang_available() {
        return;
    }
    for (_, statements) in LEAKS {
        let run = run(statements);
        assert!(!run.safe(), "{statements}: {run:?}");
    }
}

/// Every case above, pinned by `locks/fq70_uncast_later_lowerings.verdicts.lock`.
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
    let mut session = verdict_lock::VerdictLockSession::new("fq70_uncast_later_lowerings");
    for (id, statements) in RELEASED.iter().chain(LIVE).chain(LEAKS) {
        let run = run(statements);
        let verdict = match run.status {
            qcore_c_gateway::legacy_c::AnalysisStatus::Safe => "Safe",
            qcore_c_gateway::legacy_c::AnalysisStatus::Unsafe => "Unsafe",
            qcore_c_gateway::legacy_c::AnalysisStatus::Unknown => "Unknown",
            qcore_c_gateway::legacy_c::AnalysisStatus::Pending => "Pending",
        };
        session.record(
            *id,
            "subject",
            "clang_gap",
            &contracts_sha,
            &format!("{DECLARATIONS}\n{}", source(statements)),
            verdict,
            run.diagnostics,
        );
    }
    assert_eq!(session.len(), 15);
    session.verify_or_emit(include_str!(
        "locks/fq70_uncast_later_lowerings.verdicts.lock"
    ));
}

/// Card FQ70-RETURN-FALLBACK-HIDDEN-PLACES: return-position fallbacks
/// (10s, 10u, 10y, 10z, 11g, 11i, 11u, 12f) must decline admissions when the
/// returned expression's Clang node hides an unread place behind a pointer
/// cast (e.g. a chain of views or a trailing-qualifier pointer view), or when
/// no unique Clang node is found for a cast-spelling return expression.
#[test]
fn return_fallbacks_never_admit_hidden_places() {
    if !clang_available() {
        return;
    }
    let released_cases = [
        (
            "return_10s_elaborated_chain_released",
            format!(
                "{RECORDS}int subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return (0, r_borrow_code((char *)(void *) t)); }}\n"
            ),
        ),
        (
            "return_10s_elaborated_qualified_released",
            format!(
                "{RECORDS}int subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return (0, r_borrow_code((char * const) t)); }}\n"
            ),
        ),
        (
            "return_10u_instantiated_chain_released",
            format!(
                "{RECORDS}static int local_borrow(void *p) {{ return r_borrow_code(p); }}\n\
                 int subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return local_borrow((char *)(void *) t); }}\n"
            ),
        ),
        (
            "return_10u_instantiated_qualified_released",
            format!(
                "{RECORDS}static int local_borrow(void *p) {{ return r_borrow_code(p); }}\n\
                 int subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return local_borrow((char * const) t); }}\n"
            ),
        ),
        (
            "return_10y_nested_call_chain_released",
            format!(
                "{RECORDS}int subject(struct R *r) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return r_borrow_code((char *)(void *) t) + r_borrow_code(r); }}\n"
            ),
        ),
        (
            "return_10z_connective_chain_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return cond && r_borrow_code((char *)(void *) t); }}\n"
            ),
        ),
        (
            "return_10z_connective_qualified_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return cond && r_borrow_code((char * const) t); }}\n"
            ),
        ),
        (
            "return_11g_stmt_expr_chain_released",
            format!(
                "{RECORDS}int subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return ({{ int v = r_borrow_code((char *)(void *) t); v; }}); }}\n"
            ),
        ),
        (
            "return_12f_scalar_return_chain_released",
            format!(
                "{RECORDS}static int helper_ignore(void *p) {{ (void)p; return 1; }}\n\
                 int subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 return helper_ignore((char *)(void *) t); }}\n"
            ),
        ),
        (
            "return_10z_no_node_chain_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return cond && r_borrow_code((char *)(void *) t); return cond && r_borrow_code((char *)(void *) t); }}\n"
            ),
        ),
    ];
    for (id, src) in released_cases {
        let run = g_function(&src, "subject");
        assert!(!run.safe(), "{id}: {run:?}");
    }
}

/// Card FQ70-RETURN-FALLBACK-HIDDEN-PLACES positive controls: return
/// fallbacks whose returned expression either holds no pointer cast or holds
/// only a single `cast_place`-readable view of a live place stay `Safe`.
#[test]
fn return_fallbacks_readable_or_uncast_live_stay_safe() {
    if !clang_available() {
        return;
    }
    let live_cases = [
        (
            "return_10s_elaborated_one_cast_live",
            format!(
                "{RECORDS}int subject(struct T *t) {{ return (0, r_borrow_code((void *) t)); }}\n"
            ),
        ),
        (
            "return_10z_connective_one_cast_live",
            format!(
                "{RECORDS}int subject(struct T *t, int cond) {{ return cond && r_borrow_code((void *) t); }}\n"
            ),
        ),
        (
            "return_10y_nested_call_one_cast_live",
            format!(
                "{RECORDS}int subject(struct T *t, struct R *r) {{ return r_borrow_code((void *) t) + r_borrow_code(r); }}\n"
            ),
        ),
        (
            "return_10u_instantiated_one_cast_live",
            format!(
                "{RECORDS}static int local_borrow(void *p) {{ return r_borrow_code(p); }}\n\
                 int subject(struct T *t) {{ return local_borrow((void *) t); }}\n"
            ),
        ),
        (
            "return_11g_stmt_expr_no_cast_live",
            format!(
                "{RECORDS}int subject(struct T *t) {{ return ({{ int v = r_borrow_code(t); v; }}); }}\n"
            ),
        ),
    ];
    for (id, src) in live_cases {
        let run = g_function(&src, "subject");
        assert!(run.safe(), "{id}: {run:?}");
    }
}

/// Card FQ70-FIRST-CLASSIFICATION-NO-NODE negative tests: when a statement or
/// returned call has no unique Clang node (e.g. a macro expansion or identical
/// call repeated on one line) and an actual spells a pointer cast that
/// `cast_place` does not read (`(char * const) t`, `(char *)(void *) t`,
/// `(char *)((void *) t)`), hook H-U0 must refuse the admitted first
/// classification fail-closed so a use after release is never `Safe`.
#[test]
fn first_classification_no_node_refuses_unread_pointer_cast() {
    if !clang_available() {
        return;
    }
    let released_cases = [
        (
            "macro_repeated_one_line_qualified_cast_released",
            format!(
                "{RECORDS}\
                 #define CALL_QUAL(p) cg_pair((char * const) (p), 1)\n\
                 void subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 CALL_QUAL(t); CALL_QUAL(t); }}\n"
            ),
        ),
        (
            "macro_repeated_one_line_chained_cast_released",
            format!(
                "{RECORDS}\
                 #define CALL_CHAIN(p) cg_pair((char *)(void *) (p), 1)\n\
                 void subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 CALL_CHAIN(t); CALL_CHAIN(t); }}\n"
            ),
        ),
        (
            "macro_repeated_one_line_parenthesised_chain_released",
            format!(
                "{RECORDS}\
                 #define CALL_PCHAIN(p) cg_pair((char *)((void *) (p)), 1)\n\
                 void subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 CALL_PCHAIN(t); CALL_PCHAIN(t); }}\n"
            ),
        ),
        (
            "repeated_statement_one_line_qualified_cast_released",
            format!(
                "{RECORDS}\
                 void subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 cg_pair((char * const) t, 1); cg_pair((char * const) t, 1); }}\n"
            ),
        ),
        (
            "repeated_return_one_line_qualified_cast_released",
            format!(
                "{RECORDS}\
                 int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return r_borrow_code((char * const) t); return r_borrow_code((char * const) t); }}\n"
            ),
        ),
        (
            "repeated_return_one_line_chained_cast_released",
            format!(
                "{RECORDS}\
                 int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return r_borrow_code((char *)(void *) t); return r_borrow_code((char *)(void *) t); }}\n"
            ),
        ),
        (
            "macro_repeated_one_line_readable_cast_released",
            format!(
                "{RECORDS}\
                 #define CALL_VOID(p) cg_pair((void *) (p), 1)\n\
                 void subject(void) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 CALL_VOID(t); CALL_VOID(t); }}\n"
            ),
        ),
    ];
    for (id, src) in released_cases {
        let run = g_function(&src, "subject");
        assert!(!run.safe(), "{id}: {run:?}");
    }
}

/// Card FQ70-FIRST-CLASSIFICATION-NO-NODE positive controls: repeated macros
/// or statements on one line whose actuals either carry no pointer cast or
/// carry a single `cast_place`-readable cast (`(void *) t`) over a live place
/// stay `Safe`, and a unique-node `(char * const) t` over a live place stays
/// `Safe`.
#[test]
fn first_classification_no_node_clean_controls_stay_safe() {
    if !clang_available() {
        return;
    }
    let live_cases = [
        (
            "macro_repeated_one_line_readable_cast_live",
            format!(
                "{RECORDS}\
                 #define CALL_VOID(p) cg_pair((void *) (p), 1)\n\
                 void subject(void) {{ struct T *t = q_alloc(); \
                 CALL_VOID(t); CALL_VOID(t); q_free(t); }}\n"
            ),
        ),
        (
            "repeated_statement_one_line_no_cast_live",
            format!(
                "{RECORDS}\
                 void subject(void) {{ struct T *t = q_alloc(); \
                 cg_pair(t, 1); cg_pair(t, 1); q_free(t); }}\n"
            ),
        ),
        (
            "repeated_return_one_line_readable_cast_live",
            format!(
                "{RECORDS}\
                 int subject(struct T *t, int cond) {{ \
                 if (cond) return r_borrow_code((void *) t); return r_borrow_code((void *) t); }}\n"
            ),
        ),
        (
            "unique_node_qualified_cast_live",
            format!(
                "{RECORDS}\
                 void subject(void) {{ struct T *t = q_alloc(); \
                 cg_pair((char * const) t, 1); q_free(t); }}\n"
            ),
        ),
    ];
    for (id, src) in live_cases {
        let run = g_function(&src, "subject");
        assert!(run.safe(), "{id}: {run:?}");
    }
}

/// Card FQ70-VIEW-CHAIN-PRECISION positive controls: chains of sound
/// object-pointer views over a live plain `DeclRef` name at value positions
/// (`CallActual` including W44-reclassified statements, `Initializer`,
/// `AssignmentValue`, and `VariadicTail`) are removed by hook H-U and prove
/// `Safe`.
#[test]
fn view_chain_over_live_plain_name_at_value_positions_is_safe() {
    if !clang_available() {
        return;
    }
    let live_cases = [
        (
            "chain_call_actual_live",
            "cg_pair((char *)(void *) t, 1); q_free(t);",
        ),
        (
            "parenthesised_chain_call_actual_live",
            "cg_pair((char *)((void *) t), 1); q_free(t);",
        ),
        (
            "three_link_chain_call_actual_live",
            "cg_pair((const char *)(char *)(void *) t, 1); q_free(t);",
        ),
        (
            "chain_w44_call_actual_live",
            "cg_pair((char *)(void *) t, r->code + 1); q_free(t);",
        ),
        (
            "parenthesised_chain_w44_call_actual_live",
            "cg_pair((char *)((void *) t), r->code + 1); q_free(t);",
        ),
        (
            "three_link_chain_w44_call_actual_live",
            "cg_pair((const char *)(char *)(void *) t, r->code + 1); q_free(t);",
        ),
        (
            "chain_initializer_live",
            "void *p = (char *)(void *) t; q_free(p);",
        ),
        (
            "chain_assignment_value_live",
            "void *p = 0; p = (char *)(void *) t; q_free(p);",
        ),
        (
            "chain_variadic_tail_live",
            "cg_log(\"%p\", (char *)(void *) t); q_free(t);",
        ),
    ];
    for (id, statements) in live_cases {
        let run = run(statements);
        assert!(run.safe(), "{id}: {run:?}");
    }
}

/// Card FQ70-VIEW-CHAIN-PRECISION negative fail-closed controls: chains of
/// casts over a plain name must stay non-`Safe` when the name is already
/// released, double-freed, or reassigned/leaked; when the chain includes an
/// integer roundtrip (`(char *)(uptr_t) t`), a function-pointer cast, a
/// `volatile` link, or a composed `punned-view` at a call actual; or when the
/// chain stands at a non-value position (dereference, member root, subscript).
#[test]
fn view_chain_unsound_or_non_value_positions_stay_non_safe() {
    if !clang_available() {
        return;
    }
    // Use __SIZE_TYPE__ (LLP64-safe on Windows) for pointer-width integer roundtrip casts.
    let ptr_int_prefix = "typedef __SIZE_TYPE__ uptr_t;\n";
    let non_safe_cases = [
        (
            "double_free_through_view_chain",
            source("q_free((char *)(void *) t); q_free((char *)(void *) t);"),
        ),
        (
            "alias_chain_initializer_use_after_free",
            source(
                "void *p = (char *)(void *) t; q_free(p); cg_pair((char *)(void *) t, r->code + 1);",
            ),
        ),
        (
            "alias_chain_assignment_double_free",
            source("void *p = 0; p = (char *)(void *) t; q_free(p); q_free(t);"),
        ),
        (
            "reassigned_name_leaks_original_allocation",
            source("t = q_alloc(); cg_pair((char *)(void *) t, r->code + 1); q_free(t);"),
        ),
        (
            "reassigned_to_freed_alias_used_via_chain",
            source(
                "struct T *u = q_alloc(); t = u; q_free(u); cg_pair((char *)(void *) t, r->code + 1);",
            ),
        ),
        (
            "integer_roundtrip_call_actual_w44",
            format!(
                "{ptr_int_prefix}{}",
                source("cg_pair((char *)(uptr_t) t, r->code + 1); q_free(t);")
            ),
        ),
        (
            "outer_byte_view_over_integer_roundtrip_w44",
            format!(
                "{ptr_int_prefix}{}",
                source("cg_pair((void *)(char *)(uptr_t) t, r->code + 1); q_free(t);")
            ),
        ),
        (
            "integer_roundtrip_initializer",
            format!(
                "{ptr_int_prefix}{}",
                source("void *p = (void *)(char *)(uptr_t) t; q_free(p);")
            ),
        ),
        (
            "function_pointer_cast_in_chain_call_actual",
            source("cg_pair((void *)(void (*)(void)) t, r->code + 1); q_free(t);"),
        ),
        (
            "function_pointer_cast_in_chain_initializer",
            source("void *p = (void *)(void (*)(void)) t; q_free(p);"),
        ),
        (
            "punned_composed_chain_call_actual_w44",
            source("cg_pair((int *)(void *) t, r->code + 1); q_free(t);"),
        ),
        (
            "volatile_inner_link_chain_call_actual_w44",
            source("cg_pair((char *)(volatile void *) t, r->code + 1); q_free(t);"),
        ),
        (
            "volatile_outer_link_chain_call_actual_w44",
            source("cg_pair((volatile char *)(void *) t, r->code + 1); q_free(t);"),
        ),
        (
            "non_value_dereference_chain",
            source("*(char *)(void *) t = 0; q_free(t);"),
        ),
        (
            "non_value_member_root_chain",
            source("((struct T *)(void *) t)->x = 1; q_free(t);"),
        ),
        (
            "non_value_subscript_base_chain",
            source("((char *)(void *) t)[0] = 0; q_free(t);"),
        ),
    ];
    for (id, src) in non_safe_cases {
        let run = g_function(&src, "subject");
        assert!(!run.safe(), "{id}: {run:?}");
    }
}
