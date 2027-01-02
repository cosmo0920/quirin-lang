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

//! Card CG27-LOOP-RECURSION-RESIDUALS: conformance controls for loop and
//! recursion shapes that CG27 leaves refused across Route T (`typed_source.rs`
//! / `typed_source_control.rs`) and Route G (`legacy_c`).
//!
//! Fixture declarations use `__SIZE_TYPE__` (via `clang_gap::DECLARATIONS`)
//! with no plain `long` at contract positions and no `typedef enum`, so every
//! fixture reads identically under LP64 and LLP64.
//!
//! * **Negative fail-closed controls (Route T)**: `while (n > 0) { n = n - 1; }`,
//!   `for (int i = 0; i < n; i = i + 1) {}`, `do { n = n - 1; } while (n > 0);`,
//!   backward `goto again;`, and direct self-recursion stay refused (`Err(...)`)
//!   under acyclic control admission.
//! * **Negative fail-closed controls (Route G)**: a `while` loop acquiring a
//!   resource on every iteration without releasing (`while (n > 0) { p = q_alloc(); n = n - 1; }`)
//!   and an unguarded self-recursive call stay non-`Safe`.
//! * **Positive control**: acyclic `do { void *p = q_alloc(); q_free(p); } while (0);`
//!   is accepted on Route T and certifies `Safe` on Route G.

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::typed_source::{
    ControlAdmission, SourceImportProfile, SourceResult, SourceSummary,
    import_source_functions_admitting_control,
};
use qcore_c_gateway::typed_source_nodes::NodeAdmission;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available};

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

/// Acyclic control admission for Route T (`switch`, `break`, `continue`,
/// forward `goto`); back-edge forms cannot be listed (CG09 / CG27).
const ACYCLIC_CONTROL: ControlAdmission = ControlAdmission::new(
    "CG27 acyclic control consumer",
    &["switch", "break", "continue", "goto"],
);

fn import_acyclic(body: &str) -> Result<SourceSummary, String> {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let results = import_source_functions_admitting_control(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "cg27-loop-recursion-residuals",
        &["subject"],
        &SourceImportProfile {
            records: &[],
            sizeof_types: &["int"],
            signature_constraints: &[],
            restricted_calls: &[],
        },
        &NodeAdmission::LEGACY,
        &ACYCLIC_CONTROL,
    )
    .unwrap_or_else(|error| panic!("Route T rejected unit before import: {error}\n{source}"));
    match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("Route T returned no result for `subject`"),
    }
}

#[test]
fn route_t_while_loop_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let reason = import_acyclic("int subject(int n) { while (n > 0) { n = n - 1; } return n; }")
        .expect_err("while loop must stay refused on Route T");
    assert!(
        reason.contains("loop while") && reason.contains("CG27"),
        "unexpected while-loop refusal: {reason}"
    );
}

#[test]
fn route_t_general_for_loop_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let reason =
        import_acyclic("int subject(int n) { for (int i = 0; i < n; i = i + 1) {} return n; }")
            .expect_err("general for loop must stay refused on Route T");
    assert!(
        reason.contains("loop for") && reason.contains("CG27"),
        "unexpected for-loop refusal: {reason}"
    );
}

#[test]
fn route_t_nonzero_do_while_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let reason =
        import_acyclic("int subject(int n) { do { n = n - 1; } while (n > 0); return n; }")
            .expect_err("non-zero do-while loop must stay refused on Route T");
    assert!(
        reason.contains("loop do") && reason.contains("CG27"),
        "unexpected do-while refusal: {reason}"
    );
}

#[test]
fn route_t_backward_goto_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let reason =
        import_acyclic("int subject(int n) { again: if (n == 0) { return 0; } goto again; }")
            .expect_err("backward goto loop must stay refused on Route T");
    assert!(
        reason.contains("goto backward") && reason.contains("CG27"),
        "unexpected backward-goto refusal: {reason}"
    );
}

#[test]
fn route_t_direct_self_recursion_is_refused_fail_closed() {
    if !clang_available() {
        return;
    }
    let reason =
        import_acyclic("int subject(int n) { if (n == 0) { return 0; } return subject(0); }")
            .expect_err("direct self-recursion must stay refused on Route T");
    assert!(
        reason.contains("direct recursion") && reason.contains("CG27"),
        "unexpected direct-recursion refusal: {reason}"
    );
}

#[test]
fn route_g_leaking_while_loop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let outcome = g(
        "void subject(int n) { void *p = (void *)0; while (n > 0) { p = q_alloc(); n = n - 1; } }",
    );
    assert!(
        !outcome.safe(),
        "loop acquiring a resource without releasing must not certify Safe: {outcome:?}"
    );
}

#[test]
fn route_g_unguarded_recursion_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let outcome = g(
        "int subject(void *p, int n) { if (n <= 0) { return p != 0; } if (subject(p, n - 1) != 0) { return 1; } return 0; }",
    );
    assert!(
        !outcome.safe(),
        "unguarded self-recursion must not certify Safe: {outcome:?}"
    );
}

#[test]
fn positive_acyclic_do_while_zero_accepted_on_t_and_safe_on_g() {
    if !clang_available() {
        return;
    }
    let body = "void subject(void) { do { void *p = q_alloc(); q_free(p); } while (0); }";
    let summary = import_acyclic(body).unwrap_or_else(|reason| {
        panic!("acyclic do-while(0) must be accepted on Route T: {reason}")
    });
    assert!(
        !summary.paths().is_empty(),
        "acyclic do-while(0) should produce at least one path on Route T"
    );
    let outcome = g(body);
    assert!(
        outcome.safe(),
        "acyclic do-while(0) with balanced custody must certify Safe on Route G: {outcome:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/loop_recursion_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "loop_recursion_residuals",
        "subject",
        "loop_recursion_residuals",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "route_t_while_loop_is_refused_fail_closed",
                route_t_while_loop_is_refused_fail_closed as fn(),
            ),
            (
                "route_t_general_for_loop_is_refused_fail_closed",
                route_t_general_for_loop_is_refused_fail_closed as fn(),
            ),
            (
                "route_t_nonzero_do_while_is_refused_fail_closed",
                route_t_nonzero_do_while_is_refused_fail_closed as fn(),
            ),
            (
                "route_t_backward_goto_is_refused_fail_closed",
                route_t_backward_goto_is_refused_fail_closed as fn(),
            ),
            (
                "route_t_direct_self_recursion_is_refused_fail_closed",
                route_t_direct_self_recursion_is_refused_fail_closed as fn(),
            ),
            (
                "route_g_leaking_while_loop_stays_non_safe",
                route_g_leaking_while_loop_stays_non_safe as fn(),
            ),
            (
                "route_g_unguarded_recursion_stays_non_safe",
                route_g_unguarded_recursion_stays_non_safe as fn(),
            ),
            (
                "positive_acyclic_do_while_zero_accepted_on_t_and_safe_on_g",
                positive_acyclic_do_while_zero_accepted_on_t_and_safe_on_g as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/loop_recursion_residuals.verdicts.lock"));
}
