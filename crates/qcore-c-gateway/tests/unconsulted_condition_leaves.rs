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

//! Card CG04-UNCONSULTED-CONDITION-LEAVES: conformance boundary for branch,
//! loop, and switch condition refusals that neither condition desugaring
//! (`legacy_condition_desugar.rs` / `condition_acquisition.rs`) nor the
//! expression elaborator (`elaboration.rs` / `legacy_elaboration.rs`) answers.
//!
//! Negative fail-closed controls confirm that unconsulted / refused condition
//! leaves stay non-`Safe` (`!safe()`):
//! 1. indirect function-pointer call in `if (cb(p))` (and `(*cb)(p)`, `while (cb(p))`);
//! 2. uncontracted call in `while (opaque_cond(p))` (and `for (; opaque_cond(p); )`,
//!    `switch (opaque_cond(p))`);
//! 3. GNU statement expression in `if (({ int k = opaque_i(); k; }))` and
//!    braced compound literal in `if ((struct S){ 1 }.a)`;
//! 4. unmodeled pointer-arithmetic dereference in `if (*(int *)((char *)p + 4))`;
//! 5. side-effectful pointer acquisition in a condition with leak or unsplit shape
//!    (`if ((p = q_alloc()) != 0) {}`, `if (q_alloc() != 0) {}`,
//!    `if ((p = q_alloc()) != (void *)1) { q_free(p); }`).
//!
//! Positive controls confirm that clean contracted borrowed condition calls
//! (`if (r_borrow_code(p) != 0)`) and plain null tests (`if (p != 0)`) certify
//! `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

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

// LLP64-safe record, callback typedef, and prototype declarations
// (`__SIZE_TYPE__` via `clang_gap::DECLARATIONS`, no plain `long`, no `typedef enum`).
const EXTRA: &str = "\
struct S { int a; };
typedef int (*cond_cb_t)(void *);
int opaque_cond(void *p);
int opaque_i(void);
";

fn gs(source: &str) -> G {
    g(&format!("{EXTRA}{source}"))
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 1: indirect function-pointer call in condition
// ---------------------------------------------------------------------------

#[test]
fn indirect_function_pointer_call_in_condition_is_refused() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "if_direct_fp_call",
            "int subject(cond_cb_t cb, void *p) { if (cb(p)) { return 1; } return 0; }",
        ),
        (
            "if_deref_fp_call",
            "int subject(cond_cb_t cb, void *p) { if ((*cb)(p)) { return 1; } return 0; }",
        ),
        (
            "while_fp_call",
            "void subject(cond_cb_t cb, void *p) { while (cb(p)) { } }",
        ),
    ] {
        let run = gs(body);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: expected fail-closed Unknown, got {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 2: uncontracted call in while/for/switch
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_call_in_loop_or_switch_condition_is_refused() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "while_opaque_cond",
            "void subject(void *p) { while (opaque_cond(p)) { } }",
        ),
        (
            "for_opaque_cond",
            "void subject(void *p) { for (; opaque_cond(p); ) { } }",
        ),
        (
            "switch_opaque_cond",
            "int subject(void *p) { switch (opaque_cond(p)) { case 0: return 0; default: return 1; } }",
        ),
    ] {
        let run = gs(body);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: expected fail-closed Unknown, got {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 3: GNU statement expression / braced literal
// ---------------------------------------------------------------------------

#[test]
fn statement_expression_and_braced_literal_in_condition_are_refused() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "if_gnu_stmt_expr",
            "int subject(void) { if (({ int k = opaque_i(); k; })) { return 1; } return 0; }",
        ),
        (
            "if_braced_compound_literal",
            "int subject(void) { if ((struct S){ 1 }.a) { return 1; } return 0; }",
        ),
    ] {
        let run = gs(body);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: expected fail-closed Unknown, got {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 4: unmodeled pointer-arithmetic dereference
// ---------------------------------------------------------------------------

#[test]
fn unmodeled_pointer_arithmetic_deref_in_condition_is_refused() {
    if !clang_available() {
        return;
    }
    let run = gs("int subject(void *p) { if (*(int *)((char *)p + 4)) { return 1; } return 0; }");
    assert!(
        !run.safe() && run.unknown(),
        "if_ptr_arith_deref: expected fail-closed Unknown, got {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed control 5: side-effectful pointer acquisition shapes
// ---------------------------------------------------------------------------

#[test]
fn side_effectful_pointer_assignment_in_condition_leak_or_unsplit_is_not_safe() {
    if !clang_available() {
        return;
    }
    // Acquired in condition and never freed: must be Unsafe (Leak), never Safe.
    let leak = gs("void subject(void) { void *p = 0; if ((p = q_alloc()) != 0) { } }");
    assert!(
        !leak.safe() && leak.unsafe_() && leak.has("Leak"),
        "if_alloc_leak: expected Unsafe with Leak, got {leak:?}"
    );

    // Unassigned / unsplit custody-returning call in condition: must stay Unknown.
    for (id, body) in [
        (
            "if_unassigned_alloc",
            "int subject(void) { if (q_alloc() != 0) { return 1; } return 0; }",
        ),
        (
            "if_unsplit_alloc_non_null_cmp",
            "void subject(void) { void *p = 0; if ((p = q_alloc()) != (void *)1) { q_free(p); } }",
        ),
    ] {
        let run = gs(body);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: expected fail-closed Unknown, got {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: contracted borrowed call and plain null check certify Safe
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_contracted_borrowed_call_and_null_test_certify_safe() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "if_contracted_borrowed_call",
            "int subject(void *p) { if (r_borrow_code(p) != 0) { return 1; } return 0; }",
        ),
        (
            "if_plain_null_test",
            "int subject(void *p) { if (p != 0) { return 1; } return 0; }",
        ),
        (
            "while_plain_null_test",
            "void subject(void *p) { while (p != 0) { break; } }",
        ),
    ] {
        let run = gs(body);
        assert!(run.safe(), "{id}: expected Safe, got {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/unconsulted_condition_leaves.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "unconsulted_condition_leaves",
        "subject",
        "unconsulted_condition_leaves",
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
                "indirect_function_pointer_call_in_condition_is_refused",
                indirect_function_pointer_call_in_condition_is_refused as fn(),
            ),
            (
                "uncontracted_call_in_loop_or_switch_condition_is_refused",
                uncontracted_call_in_loop_or_switch_condition_is_refused as fn(),
            ),
            (
                "statement_expression_and_braced_literal_in_condition_are_refused",
                statement_expression_and_braced_literal_in_condition_are_refused as fn(),
            ),
            (
                "unmodeled_pointer_arithmetic_deref_in_condition_is_refused",
                unmodeled_pointer_arithmetic_deref_in_condition_is_refused as fn(),
            ),
            (
                "side_effectful_pointer_assignment_in_condition_leak_or_unsplit_is_not_safe",
                side_effectful_pointer_assignment_in_condition_leak_or_unsplit_is_not_safe
                    as fn(),
            ),
            (
                "positive_controls_contracted_borrowed_call_and_null_test_certify_safe",
                positive_controls_contracted_borrowed_call_and_null_test_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/unconsulted_condition_leaves.verdicts.lock"
    ));
}
