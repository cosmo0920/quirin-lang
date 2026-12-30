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
    (
        "chain_released_three_deep",
        "q_free((void *) t); cg_pair((const char *)(char *)(void *) t, 1);",
    ),
    (
        "chain_released_initializer",
        "char *p = (char *)(void *) t; q_free(t); cg_pair(p, 1);",
    ),
];

/// Card FQ70-VIEW-CHAIN-PRECISION: chains with a non-identity /
/// carrier-crossing / integer / `volatile` / `_Atomic` link fail closed even
/// over a still-bound name. Uses `__UINTPTR_TYPE__` and `__SIZE_TYPE__` so
/// the fixture reads the same on LLP64 (Windows) and LP64 (Linux).
const NON_IDENTITY_CHAINS: &[(&str, &str)] = &[
    (
        "chain_carrier_crossing_uintptr",
        "cg_pair((char *)(void *)(__UINTPTR_TYPE__) t, 1); q_free(t);",
    ),
    (
        "chain_carrier_crossing_size_t",
        "cg_pair((char *)(__SIZE_TYPE__) t, 1); q_free(t);",
    ),
    (
        "chain_volatile_inner",
        "cg_pair((char *)(volatile void *) t, 1); q_free(t);",
    ),
    (
        "chain_volatile_outer",
        "cg_pair((volatile char *)(void *) t, 1); q_free(t);",
    ),
    (
        "chain_atomic_inner",
        "cg_pair((char *)(_Atomic int *)(void *) t, 1); q_free(t);",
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
    // Card FQ70-VIEW-CHAIN-PRECISION: chains of identity-preserving object
    // views over a still-bound plain name at value positions.
    (
        "chain_live_call_actual",
        "cg_pair((char *)(void *) t, 1); q_free(t);",
    ),
    (
        "chain_live_parenthesised",
        "cg_pair((char *)((void *) t), 1); q_free(t);",
    ),
    (
        "chain_live_three_deep",
        "cg_pair((const char *)(char *)(void *) t, 1); q_free(t);",
    ),
    (
        "chain_live_trailing_qual",
        "cg_pair((char * const)(void *) t, 1); q_free(t);",
    ),
    (
        "chain_live_w44",
        "cg_pair((char *)(void *) t, r->code + 1); q_free(t);",
    ),
    (
        "chain_live_initializer",
        "char *p = (char *)(void *) t; cg_pair(p, 1); q_free(t);",
    ),
    (
        "chain_live_assignment",
        "char *p = 0; p = (char *)(void *) t; cg_pair(p, 1); q_free(t);",
    ),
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

#[test]
fn a_non_identity_chain_fails_closed() {
    if !clang_available() {
        return;
    }
    for (_, statements) in NON_IDENTITY_CHAINS {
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
    for (id, statements) in RELEASED
        .iter()
        .chain(NON_IDENTITY_CHAINS)
        .chain(LIVE)
        .chain(LEAKS)
    {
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
    assert_eq!(session.len(), 29);
    session.verify_or_emit(include_str!(
        "locks/fq70_uncast_later_lowerings.verdicts.lock"
    ));
}

/// Card FQ70-FIRST-CLASSIFICATION-NO-NODE: identical statements or returned
/// calls on one line make `elaboration_node` return `None`. Hook H-U0 must
/// refuse fail-closed when an actual spells a pointer cast that `cast_place`
/// did not already read into the call's recorded arguments.
#[test]
fn no_node_unread_cast_actuals_are_never_safe() {
    if !clang_available() {
        return;
    }
    let statement_cases = [
        (
            "no_node_chain_statement_released",
            source(
                "q_free((void *) t);\ncg_pair((char *)(void *) t, 1); cg_pair((char *)(void *) t, 1);",
            ),
        ),
        (
            "no_node_qualified_statement_released",
            source(
                "q_free((void *) t);\ncg_pair((char * const) t, 1); cg_pair((char * const) t, 1);",
            ),
        ),
        (
            "no_node_parenthesised_chain_statement_released",
            source(
                "q_free((void *) t);\ncg_pair((char *)((void *) t), 1); cg_pair((char *)((void *) t), 1);",
            ),
        ),
        (
            "no_node_one_cast_statement_released",
            source("q_free((void *) t);\ncg_pair((void *) t, 1); cg_pair((void *) t, 1);"),
        ),
        (
            "no_node_macro_chain_released",
            "#define FQ70_CALL(p) cg_pair((char *)(void *) (p), 1)\n\
             struct T { int x; char *name; };\n\
             void subject(void) {\n\
               struct T *t = q_alloc();\n\
               q_free((void *) t);\n\
               FQ70_CALL(t); FQ70_CALL(t);\n\
             }\n"
            .to_owned(),
        ),
        (
            "no_node_return_w4_chain_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return r_borrow_code((char *)(void *) t); return r_borrow_code((char *)(void *) t); }}\n"
            ),
        ),
        (
            "no_node_return_w4_qualified_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return r_borrow_code((char * const) t); return r_borrow_code((char * const) t); }}\n"
            ),
        ),
        (
            "no_node_return_b01_chain_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return 1 + r_borrow_code((char *)(void *) t); return 1 + r_borrow_code((char *)(void *) t); }}\n"
            ),
        ),
        (
            "no_node_return_w45k_qualified_released",
            format!(
                "{RECORDS}int subject(int cond) {{ struct T *t = q_alloc(); q_free((void *) t); \
                 if (cond) return (int) r_borrow_code((char * const) t); return (int) r_borrow_code((char * const) t); }}\n"
            ),
        ),
    ];
    for (id, src) in statement_cases {
        let run = g_function(&src, "subject");
        assert!(!run.safe(), "{id}: {run:?}");
    }
}

/// Card FQ70-FIRST-CLASSIFICATION-NO-NODE positive controls: when no unique
/// Clang node is found, admissions whose cast actuals `cast_place` already
/// recorded into `arguments` (or where the cast is on the call result rather
/// than an actual) stay `Safe`.
#[test]
fn no_node_read_or_non_actual_casts_stay_safe() {
    if !clang_available() {
        return;
    }
    let live_cases = [
        (
            "no_node_one_cast_statement_live",
            source("cg_pair((void *) t, 1); cg_pair((void *) t, 1); q_free(t);"),
        ),
        (
            "no_node_result_cast_live",
            source("struct T *u = (struct T *) q_alloc(); q_free(u); q_free(t);"),
        ),
        (
            "no_node_return_w4_one_cast_live",
            format!(
                "{RECORDS}int subject(struct T *t, int cond) {{ \
                 if (cond) return r_borrow_code((void *) t); return r_borrow_code((void *) t); }}\n"
            ),
        ),
    ];
    for (id, src) in live_cases {
        let run = g_function(&src, "subject");
        assert!(run.safe(), "{id}: {run:?}");
    }
}
