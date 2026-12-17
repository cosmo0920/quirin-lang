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

use clang_gap::{clang_available, g_function};

const RECORDS: &str = "struct T { int x; char *name; };\n\
                       struct R { int code; struct T *t; };\n";

fn run(statements: &str) -> clang_gap::G {
    let source =
        format!("{RECORDS}void subject(struct R *r) {{ struct T *t = q_alloc(); {statements} }}\n");
    g_function(&source, "subject")
}

/// A borrowed use after release through a chain of views, read at the first
/// classification (H-U0, BEFORE `Safe` at base `ab2109b6f`) and through
/// parentheses and a trailing qualifier; and the same use behind an alias, which
/// leaves the statement to the later routes (rule 10u admitted it, BEFORE
/// `Safe`). None is `Safe` now.
#[test]
fn a_chain_of_views_hides_no_released_place() {
    if !clang_available() {
        return;
    }
    for statements in [
        "q_free((void *) t); cg_pair((char *)(void *) t, 1);",
        "q_free((void *) t); cg_pair((char *)((void *) t), 1);",
        "q_free((void *) t); cg_pair((char * const) t, 1);",
        "q_free((void *) t); cg_pair((char *)(void *) t, r->code + 1);",
        "struct T *u = t; q_free(u); cg_pair((char *)(void *) t, 1);",
        "struct T *u = t; q_free(u); cg_pair((char *)(void *) t, r->code + 1);",
    ] {
        let run = run(statements);
        assert!(!run.safe(), "{statements}: {run:?}");
    }
}

/// Controls: the same calls over a live place stay `Safe`, whichever route
/// lowers them (the first classification, W44's call actuals, a nested call,
/// a member view W44 reads, and hook H-U's uncast lowering, which now admits
/// the statements the later routes decline).
#[test]
fn a_view_of_a_live_place_stays_safe() {
    if !clang_available() {
        return;
    }
    for statements in [
        "cg_pair((void *) t, 1); q_free(t);",
        "cg_pair((char * const) t, 1); q_free(t);",
        "cg_pair((void *) t, r->code + 1); q_free(t);",
        "cg_pair((void *) t, r_borrow_code(r)); q_free(t);",
        "cg_sink(r_borrow_code((void *) t)); q_free(t);",
        "cg_pair((void *) r->t, r->code + 1); q_free(t);",
        "q_free((char *)(void *) t);",
    ] {
        let run = run(statements);
        assert!(run.safe(), "{statements}: {run:?}");
    }
}

/// The leak a view hides is still found: a borrowed view never releases.
#[test]
fn a_borrowed_view_releases_nothing() {
    if !clang_available() {
        return;
    }
    for statements in [
        "cg_pair((char *)(void *) t, 1);",
        "cg_pair((void *) t, r->code + 1);",
    ] {
        let run = run(statements);
        assert!(!run.safe(), "{statements}: {run:?}");
    }
}
