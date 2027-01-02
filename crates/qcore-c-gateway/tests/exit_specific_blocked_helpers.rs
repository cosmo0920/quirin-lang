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

//! Card CG23-EXIT-SPECIFIC-BLOCKED-HELPERS: conformance boundary for local
//! integer helpers returning literal status codes (`return 0;` / `return -1;`)
//! whose own bodies are `Unknown`.
//!
//! Negative fail-closed controls confirm that a local helper returning literal
//! `0` / `-1` whose body contains:
//! 1. an uncontracted call (`opaque_step(p)`) on the releasing branch, on the
//!    borrowing branch, or before branching; or
//! 2. an unmodeled indirect write (`*(int *)((char *)p + 4) = 1;`) on either
//!    branch
//! produces `Unknown` for the helper itself AND publishes NO exit-specific
//! relational summary, so callers testing the helper's return code
//! (`if (blocked_helper(p, c) == 0) { } else { q_free(p); }`, `!= 0`, or
//! stored-return `int rc = blocked_helper(p, c); if (rc == 0) ...`) stay
//! `Unknown` (never `Safe`).
//!
//! Positive controls confirm that a clean local helper returning `0` on
//! release (or transfer) and `-1` on borrow establishes an exit-specific
//! summary and certifies its callers `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `clang_gap::DECLARATIONS`,
//! no plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions, not library facts.

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

// LLP64-safe uncontracted helper declaration (`__SIZE_TYPE__` via
// `clang_gap::DECLARATIONS`, no plain `long`, no `typedef enum`).
const EXTRA: &str = "\
void opaque_step(void *p);
";

fn gs(source: &str) -> G {
    g(&format!("{EXTRA}{source}"))
}

fn gs_function(source: &str, function: &str) -> G {
    g_function(&format!("{EXTRA}{source}"), function)
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 1: uncontracted call inside literal-return helper
// ---------------------------------------------------------------------------

#[test]
fn blocked_helper_with_uncontracted_call_stays_unknown_and_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    let helpers = [
        (
            "opaque_on_release_branch",
            "static int blocked_helper(void *p, int c) {\n\
               if (c) { opaque_step(p); q_free(p); return 0; }\n\
               return -1;\n\
             }\n",
        ),
        (
            "opaque_on_borrow_branch",
            "static int blocked_helper(void *p, int c) {\n\
               if (c) { q_free(p); return 0; }\n\
               opaque_step(p);\n\
               return -1;\n\
             }\n",
        ),
        (
            "opaque_before_branch",
            "static int blocked_helper(void *p, int c) {\n\
               opaque_step(p);\n\
               if (c) { q_free(p); return 0; }\n\
               return -1;\n\
             }\n",
        ),
    ];

    let callers = [
        (
            "eq_zero_if_else",
            "void subject(int c) { void *p = q_alloc(); if (blocked_helper(p, c) == 0) { } else { q_free(p); } }",
        ),
        (
            "ne_zero_if",
            "void subject(int c) { void *p = q_alloc(); if (blocked_helper(p, c) != 0) { q_free(p); } }",
        ),
        (
            "stored_return_eq_zero",
            "void subject(int c) { void *p = q_alloc(); int rc = blocked_helper(p, c); if (rc == 0) { } else { q_free(p); } }",
        ),
    ];

    for (helper_id, helper) in helpers {
        let helper_run = gs_function(helper, "blocked_helper");
        assert!(
            !helper_run.safe() && helper_run.unknown(),
            "{helper_id}: helper itself must be Unknown, got {helper_run:?}"
        );

        for (caller_id, caller) in callers {
            let unit = format!("{helper}{caller}");
            let run = gs(&unit);
            assert!(
                !run.safe() && run.unknown(),
                "{helper_id}/{caller_id}: caller must stay fail-closed Unknown, got {run:?}"
            );
            assert!(
                !run.calls.iter().any(|name| name == "blocked_helper"),
                "{helper_id}/{caller_id}: blocked_helper must not receive a ContractCall summary, got calls={:?}",
                run.calls
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 2: unmodeled indirect write inside helper
// ---------------------------------------------------------------------------

#[test]
fn blocked_helper_with_unmodeled_indirect_write_stays_unknown_and_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    let helpers = [
        (
            "indirect_write_on_release_branch",
            "static int blocked_helper(void *p, int c) {\n\
               if (c) { *(int *)((char *)p + 4) = 1; q_free(p); return 0; }\n\
               return -1;\n\
             }\n",
        ),
        (
            "indirect_write_on_borrow_branch",
            "static int blocked_helper(void *p, int c) {\n\
               if (c) { q_free(p); return 0; }\n\
               *(int *)((char *)p + 4) = 1;\n\
               return -1;\n\
             }\n",
        ),
    ];

    for (helper_id, helper) in helpers {
        let helper_run = gs_function(helper, "blocked_helper");
        assert!(
            !helper_run.safe() && helper_run.unknown(),
            "{helper_id}: helper itself must be Unknown, got {helper_run:?}"
        );

        let unit = format!(
            "{helper}void subject(int c) {{ void *p = q_alloc(); if (blocked_helper(p, c) == 0) {{ }} else {{ q_free(p); }} }}"
        );
        let run = gs(&unit);
        assert!(
            !run.safe() && run.unknown(),
            "{helper_id}: caller must stay fail-closed Unknown, got {run:?}"
        );
        assert!(
            !run.calls.iter().any(|name| name == "blocked_helper"),
            "{helper_id}: blocked_helper must not receive a ContractCall summary, got calls={:?}",
            run.calls
        );
    }
}

// ---------------------------------------------------------------------------
// Positive control: clean helper establishes exit-specific summary -> Safe
// ---------------------------------------------------------------------------

#[test]
fn positive_control_clean_helper_establishes_exit_specific_summary_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let release_helper = "static int clean_helper(void *p, int c) {\n\
                            if (c) { q_free(p); return 0; }\n\
                            return -1;\n\
                          }\n";
    let transfer_helper = "static int clean_transfer(void *p, int c) {\n\
                             if (c) { q_transfer(p); return 0; }\n\
                             return -1;\n\
                           }\n";

    for (id, source) in [
        (
            "clean_release_eq_zero",
            format!(
                "{release_helper}void subject(int c) {{ void *p = q_alloc(); if (clean_helper(p, c) == 0) {{ }} else {{ q_free(p); }} }}"
            ),
        ),
        (
            "clean_release_ne_zero",
            format!(
                "{release_helper}void subject(int c) {{ void *p = q_alloc(); if (clean_helper(p, c) != 0) {{ q_free(p); }} }}"
            ),
        ),
        (
            "clean_release_stored_return",
            format!(
                "{release_helper}void subject(int c) {{ void *p = q_alloc(); int rc = clean_helper(p, c); if (rc == 0) {{ }} else {{ q_free(p); }} }}"
            ),
        ),
        (
            "clean_transfer_eq_zero",
            format!(
                "{transfer_helper}void subject(int c) {{ void *p = q_alloc(); if (clean_transfer(p, c) == 0) {{ }} else {{ q_free(p); }} }}"
            ),
        ),
    ] {
        let run = gs(&source);
        assert!(run.safe(), "{id}: expected Safe, got {run:?}");
    }
}
