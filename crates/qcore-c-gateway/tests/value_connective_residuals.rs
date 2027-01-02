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

//! Card **CG06-VALUE-CONNECTIVE-RESIDUALS** (gateway rules 10z, 11m):
//! conformance suite for value-connective (`&&`, `||`, `?:`, GNU `?:`)
//! fail-closed residual boundaries on route G.
//!
//! Every fixture uses only LLP64-safe types (`__SIZE_TYPE__` via
//! `clang_gap::DECLARATIONS`, no plain `long` at contract positions, no
//! `typedef enum`) and one isolated translation unit per test case.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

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

/// Negative fail-closed: a conditional `?:` with an uncontracted call in
/// either arm (in statement or `return` position) must stay non-`Safe`.
#[test]
fn uncontracted_call_in_conditional_arm_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int c) { void *p = q_alloc(); int x = c ? opaque() : 0; q_free(p); }",
        "void subject(int c) { int x = c ? 1 : opaque(); }",
        "int subject(int c) { return c ? opaque() : 1; }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "uncontracted call in conditional arm must stay non-Safe: {source}: {run:?}"
        );
        assert!(
            run.unknown(),
            "uncontracted call in conditional arm must refuse as Unknown: {source}: {run:?}"
        );
    }
}

/// Negative fail-closed: an assignment inside a `&&` or `||` value operand
/// must stay non-`Safe` (`Unknown`).
#[test]
fn assignment_inside_boolean_connective_operand_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "int opaque_i(void); int subject(int a, int b) { int ok = (a = opaque_i()) && (b > 0); return ok; }",
        "int opaque_i(void); int subject(int a, int b) { int ok = (a > 0) || (b = opaque_i()); return ok; }",
        "struct S { void *p; }; void subject(struct S *s) { int ok = (s->p = q_alloc()) && 1; }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "assignment inside &&/|| operand must stay non-Safe: {source}: {run:?}"
        );
        assert!(
            run.unknown(),
            "assignment inside &&/|| operand must refuse as Unknown: {source}: {run:?}"
        );
    }
}

/// Negative fail-closed: tracked allocation in one arm of `?:` without proper
/// release, partial release through a conditional pointer, or tracked
/// allocation under a refused condition shape must stay non-`Safe`.
#[test]
fn tracked_allocation_or_partial_release_in_conditional_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Tracked allocation in one arm without release leaks on the true edge.
        "void subject(int c) { void *p = c ? q_alloc() : ((void *)0); }",
        // Conditional yielding tracked pointer with partial release: false edge leaks p.
        "void subject(int c) { void *p = q_alloc(); void *q = c ? p : ((void *)0); q_free(q); }",
        // Tracked allocation under an impure deciding operand (refused shape).
        "void subject(int n) { void *p = n++ ? q_alloc() : ((void *)0); }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "tracked allocation / partial release in ?: must stay non-Safe: {source}: {run:?}"
        );
    }
}

/// Negative fail-closed: conditional inside a call actual when refused
/// (uncontracted deciding call, non-call sibling effect, or overlapping
/// sibling release) must stay non-`Safe` (`Unknown`).
#[test]
fn refused_conditional_inside_call_actual_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void *p, void *q) { r_borrow_code(opaque() ? p : q); }",
        "void subject(void *p, void *q, int n) { cg_sink2(r_borrow_code(n ? p : q), n++); }",
        "void subject(void *p) { cg_log(\"%d %d\", p ? r_borrow_code(p) : 0, r_release_code(p)); }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "refused conditional inside call actual must stay non-Safe: {source}: {run:?}"
        );
        assert!(
            run.unknown(),
            "refused conditional inside call actual must refuse as Unknown: {source}: {run:?}"
        );
    }
}

/// Negative fail-closed: GNU omitted-middle `a ?: b` with an unmodeled
/// fallback operand or an impure (non-reads-only) middle operand must stay
/// non-`Safe` (`Unknown`).
#[test]
fn gnu_omitted_middle_with_unmodeled_or_impure_operand_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int a) { int r = a ?: opaque(); }",
        "void subject(int n) { int r = n++ ?: 1; }",
        "void subject(int a) { int r = (a = 1) ?: 2; }",
    ] {
        let run = g(source);
        assert!(
            !run.safe(),
            "GNU a ?: b with unmodeled or impure operand must stay non-Safe: {source}: {run:?}"
        );
        assert!(
            run.unknown(),
            "GNU a ?: b with unmodeled or impure operand must refuse as Unknown: {source}: {run:?}"
        );
    }
}

/// Positive control: clean pure scalar value conditional (`int x = c ? 1 : 2;`)
/// and short-circuiting scalar connectives (`int ok = (a > 0) && (b > 0);`,
/// `int ok = (a > 0) || (b > 0);`) certify `Safe`.
#[test]
fn pure_scalar_value_connectives_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int c) { int x = c ? 1 : 2; return x; }",
        "int subject(int a, int b) { int ok = (a > 0) && (b > 0); return ok; }",
        "int subject(int a, int b) { int ok = (a > 0) || (b > 0); return ok; }",
    ] {
        let run = g(source);
        assert!(
            run.safe(),
            "pure scalar value connective should certify Safe: {source}: {run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/value_connective_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "value_connective_residuals",
        "subject",
        "value_connective_residuals",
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
                "uncontracted_call_in_conditional_arm_stays_non_safe",
                uncontracted_call_in_conditional_arm_stays_non_safe as fn(),
            ),
            (
                "assignment_inside_boolean_connective_operand_stays_non_safe",
                assignment_inside_boolean_connective_operand_stays_non_safe as fn(),
            ),
            (
                "tracked_allocation_or_partial_release_in_conditional_stays_non_safe",
                tracked_allocation_or_partial_release_in_conditional_stays_non_safe as fn(),
            ),
            (
                "refused_conditional_inside_call_actual_stays_non_safe",
                refused_conditional_inside_call_actual_stays_non_safe as fn(),
            ),
            (
                "gnu_omitted_middle_with_unmodeled_or_impure_operand_stays_non_safe",
                gnu_omitted_middle_with_unmodeled_or_impure_operand_stays_non_safe as fn(),
            ),
            (
                "pure_scalar_value_connectives_certify_safe",
                pure_scalar_value_connectives_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/value_connective_residuals.verdicts.lock"
    ));
}
