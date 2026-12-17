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
