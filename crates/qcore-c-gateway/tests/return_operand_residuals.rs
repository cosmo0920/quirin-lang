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

//! Card CG03-RETURN-OPERAND-RESIDUALS (gateway rule 10u): conformance boundary
//! for scalar `return` operands consulted by the single call-instantiation
//! point (`call_instantiation::accept` / `legacy_return_routes.rs` /
//! `legacy_call_instantiation.rs`).
//!
//! Positive controls confirm that clean contracted scalar return operands
//! (`return r_borrow_code(p) != 0;`, validated local callees, two identity
//! borrowed calls, and releasing a formal) certify `Safe`.
//!
//! Negative fail-closed controls confirm that every premise violation stays
//! non-Safe (`!safe()`):
//! 1. uncontracted callee in a return operand;
//! 2. custody-taking place actual (`return r_release_code(s->p) > 0;`);
//! 3. acquiring / custody-returning call cast to a scalar or tested in return
//!    (`return (int)(__SIZE_TYPE__)q_alloc();`, `return r_wrap(p) != 0;`);
//! 4. releasing call on an already-freed pointer in return (must be `Unsafe`);
//! 5. two non-identity calls in one return
//!    (`return r_release_code(p) + r_release_code(q);`);
//! 6. short-circuiting connective with a conditional release in return
//!    (`return cond && r_release_code(p);`);
//! 7. recursive-component callee and reserved synthetic-place collision.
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

// LLP64-safe record and prototype declarations (`__SIZE_TYPE__`, no plain `long`,
// no `typedef enum`).
const S: &str = "\
struct S { int a; void *p; void *slots[4]; };
int unknown_callee(void *p);
";

const LOCAL: &str = "static int loc(void *p) { return p != 0; }\n";

fn gs(source: &str) -> G {
    g(&format!("{S}{source}"))
}

// ---------------------------------------------------------------------------
// Positive controls: clean contracted scalar return operands certify Safe
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_contracted_scalar_return_operands_certify_safe() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "borrowed_declared_call_ne_zero",
            "int subject(void *p) { return r_borrow_code(p) != 0; }",
        ),
        (
            "borrowed_declared_call_negated",
            "int subject(void *p) { return !r_borrow_code(p); }",
        ),
        (
            "two_identity_borrowed_calls",
            "int subject(void *p) { return r_borrow_code(p) + r_borrow_code(p); }",
        ),
        (
            "released_formal_eq_zero",
            "int subject(void *p) { return r_release_code(p) == 0; }",
        ),
    ] {
        let run = gs(body);
        assert!(run.safe(), "{id}: expected Safe, got {run:?}");
    }
    let local_run = gs(&format!(
        "{LOCAL}int subject(void *p) {{ return loc(p) != 0; }}"
    ));
    assert!(
        local_run.safe(),
        "validated_local_callee: expected Safe, got {local_run:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative control 1: uncontracted callee in return operand
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_uncontracted_callee_in_return_operand_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "uncontracted_callee_ne_zero",
            "int subject(void *p) { return unknown_callee(p) != 0; }",
        ),
        (
            "uncontracted_opaque_plus_one",
            "int subject(void) { return opaque() + 1; }",
        ),
        (
            "uncontracted_callee_in_connective",
            "int subject(int cond, void *p) { return cond && unknown_callee(p); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 2: custody-taking place actual in return operand
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_custody_taking_place_actual_in_return_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "member_place_release_gt_zero",
            "int subject(struct S *s) { return r_release_code(s->p) > 0; }",
        ),
        (
            "member_place_release_direct",
            "int subject(struct S *s) { return r_release_code(s->p); }",
        ),
        (
            "subscript_place_release_eq_zero",
            "int subject(struct S *s, int i) { return r_release_code(s->slots[i]) == 0; }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 3: acquiring / custody-returning call cast to scalar
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_acquiring_call_cast_to_scalar_in_return_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "q_alloc_cast_to_int",
            "int subject(void) { return (int)(__SIZE_TYPE__)q_alloc(); }",
        ),
        (
            "q_alloc_cast_to_int_ne_zero",
            "int subject(void) { return (int)(__SIZE_TYPE__)q_alloc() != 0; }",
        ),
        (
            "r_wrap_tested_ne_zero",
            "int subject(void *p) { return r_wrap(p) != 0; }",
        ),
        (
            "r_wrap_cast_to_int",
            "int subject(void *p) { return (int)(__SIZE_TYPE__)r_wrap(p); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 4: releasing call on freed pointer in return (must be Unsafe)
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_releasing_call_on_freed_pointer_in_return_is_unsafe() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "double_release_eq_zero",
            "int subject(void) { void *p = q_alloc(); q_free(p); return r_release_code(p) == 0; }",
        ),
        (
            "double_release_ne_zero",
            "int subject(void) { void *p = q_alloc(); q_free(p); return r_release_code(p) != 0; }",
        ),
    ] {
        let run = gs(body);
        assert!(run.unsafe_(), "{id}: expected Unsafe, got {run:?}");
    }
    // A borrowed call in a scalar return escapes nothing: a held local leaks.
    let leak = gs("int subject(void) { void *p = q_alloc(); return r_borrow_code(p) != 0; }");
    assert!(
        leak.unsafe_() && leak.has("Leak"),
        "borrowed_local_leaks: expected Unsafe with Leak, got {leak:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative control 5: two non-identity calls in one return
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_two_non_identity_calls_in_one_return_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "two_releasing_calls_formals",
            "int subject(void *p, void *q) { return r_release_code(p) + r_release_code(q); }",
        ),
        (
            "releasing_plus_borrowing_formals",
            "int subject(void *p, void *q) { return r_release_code(p) + r_borrow_code(q); }",
        ),
        (
            "two_releasing_calls_locals",
            "int subject(void) { void *p = q_alloc(); void *q = q_alloc(); \
             return r_release_code(p) + r_release_code(q); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 6: short-circuiting connective with conditional release
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_short_circuit_connective_release_in_return_refuse() {
    if !clang_available() {
        return;
    }
    // CG03 refuses connectives; CG06 lowers `cond && r_release_code(p)` by
    // branching on `cond`, exposing the leak on the short-circuiting edge.
    let and_run =
        gs("int subject(int cond) { void *p = q_alloc(); return cond && r_release_code(p); }");
    assert!(
        and_run.unsafe_() && and_run.has("Leak"),
        "short_circuit_and_release: expected Unsafe with Leak, got {and_run:?}"
    );
    let or_run =
        gs("int subject(int cond) { void *p = q_alloc(); return cond || r_release_code(p); }");
    assert!(
        !or_run.safe(),
        "short_circuit_or_release: expected non-Safe, got {or_run:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative control 7: recursive-component callee and reserved-place collision
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_recursive_callee_and_reserved_place_refuse() {
    if !clang_available() {
        return;
    }
    let rec = gs("static int back(void *p); \
         int subject(void *p) { return back(p) + 1; } \
         static int back(void *p) { return subject(p); }");
    assert!(
        !rec.safe(),
        "recursive_component: expected non-Safe, got {rec:?}"
    );

    let reserved = gs(
        "int subject(void) { void *__qcore_returned_value = q_alloc(); \
         return r_release_code(__qcore_returned_value) + 1; }",
    );
    assert!(
        !reserved.safe(),
        "reserved_place_collision: expected non-Safe, got {reserved:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_operand_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_operand_residuals",
        "subject",
        "return_operand_residuals",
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
                "positive_controls_contracted_scalar_return_operands_certify_safe",
                positive_controls_contracted_scalar_return_operands_certify_safe as fn(),
            ),
            (
                "negative_controls_uncontracted_callee_in_return_operand_refuse",
                negative_controls_uncontracted_callee_in_return_operand_refuse as fn(),
            ),
            (
                "negative_controls_custody_taking_place_actual_in_return_refuse",
                negative_controls_custody_taking_place_actual_in_return_refuse as fn(),
            ),
            (
                "negative_controls_acquiring_call_cast_to_scalar_in_return_refuse",
                negative_controls_acquiring_call_cast_to_scalar_in_return_refuse as fn(),
            ),
            (
                "negative_controls_releasing_call_on_freed_pointer_in_return_is_unsafe",
                negative_controls_releasing_call_on_freed_pointer_in_return_is_unsafe as fn(),
            ),
            (
                "negative_controls_two_non_identity_calls_in_one_return_refuse",
                negative_controls_two_non_identity_calls_in_one_return_refuse as fn(),
            ),
            (
                "negative_controls_short_circuit_connective_release_in_return_refuse",
                negative_controls_short_circuit_connective_release_in_return_refuse as fn(),
            ),
            (
                "negative_controls_recursive_callee_and_reserved_place_refuse",
                negative_controls_recursive_callee_and_reserved_place_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/return_operand_residuals.verdicts.lock"));
}
