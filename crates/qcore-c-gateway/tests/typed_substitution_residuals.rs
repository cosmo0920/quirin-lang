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

//! Card CG03-TYPED-SUBSTITUTION-RESIDUALS (gateway rule 10u): conformance
//! boundary for call-statement typed formal substitution
//! (`call_instantiation::substitute` / `legacy_call_instantiation::substituted_call`).
//!
//! Positive controls confirm that value-preserving object-pointer casts on a
//! fresh allocation (`struct S *s = q_alloc(); q_free((void *)s);`) and clean
//! plain-name custody actuals certify `Safe`, while a double release through a
//! value-preserving cast is caught as `Unsafe`.
//!
//! Negative fail-closed controls confirm that every substitution residual
//! stays non-Safe (`!safe()`):
//! 1. complex places at a releasing formal (`q_free(s->p);`, `q_free(s->slots[i]);`,
//!    `q_free(s->in.p);`, and cast-wrapped complex places);
//! 2. non-value-preserving integer-to-pointer casts at a releasing formal
//!    (`q_free((void *)(__SIZE_TYPE__)x);`);
//! 3. pointer-arithmetic offsets at a releasing formal (`q_free((char *)p + 1);`);
//! 4. double-dereference places at a releasing formal (`q_free(*pp);`);
//! 5. mismatched / untyped custody actuals (address-of `&p`, conditional
//!    expression `cond ? p : q`).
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

// LLP64-safe record declaration (`__SIZE_TYPE__`, no plain `long`, no `typedef enum`).
const S: &str = "\
struct S { int a; void *p; struct I { void *p; int x; } in; void *slots[4]; };
";

fn gs(source: &str) -> G {
    g(&format!("{S}{source}"))
}

// ---------------------------------------------------------------------------
// Positive controls: value-preserving pointer casts and plain-name actuals
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_value_preserving_cast_and_plain_name_certify_safe() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "fresh_alloc_value_preserving_void_cast",
            "void subject(void) { struct S *s = q_alloc(); q_free((void *)s); }",
        ),
        (
            "fresh_alloc_plain_name_release",
            "void subject(void) { struct S *s = q_alloc(); q_free(s); }",
        ),
        (
            "fresh_alloc_chained_object_pointer_cast",
            "void subject(void) { struct S *s = q_alloc(); q_free((void *)(char *)s); }",
        ),
        (
            "formal_value_preserving_cast",
            "void subject(struct S *s) { q_free((void *)s); }",
        ),
    ] {
        let run = gs(body);
        assert!(run.safe(), "{id}: expected Safe, got {run:?}");
    }
    // Value-preserving cast preserves object identity: a second release is Unsafe.
    let double_free =
        gs("void subject(void) { struct S *s = q_alloc(); q_free((void *)s); q_free(s); }");
    assert!(
        double_free.unsafe_(),
        "double_free_through_cast: expected Unsafe, got {double_free:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative control 1: complex places at releasing formal
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_complex_places_at_releasing_formal_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "member_place_release",
            "void subject(struct S *s) { q_free(s->p); }",
        ),
        (
            "nested_member_place_release",
            "void subject(struct S *s) { q_free(s->in.p); }",
        ),
        (
            "subscript_place_release",
            "void subject(struct S *s, int i) { q_free(s->slots[i]); }",
        ),
        (
            "cast_wrapped_member_place_release",
            "void subject(struct S *s) { q_free((void *)s->p); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 2: integer-to-pointer cast at releasing formal
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_integer_to_pointer_cast_at_releasing_formal_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "size_type_int_to_ptr_cast",
            "void subject(__SIZE_TYPE__ x) { q_free((void *)(__SIZE_TYPE__)x); }",
        ),
        (
            "int_via_size_type_to_ptr_cast",
            "void subject(int x) { q_free((void *)(__SIZE_TYPE__)x); }",
        ),
        (
            "alloc_roundtrip_through_size_type",
            "void subject(void) { void *p = q_alloc(); __SIZE_TYPE__ x = (__SIZE_TYPE__)p; \
             q_free((void *)(__SIZE_TYPE__)x); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 3: pointer-arithmetic offset at releasing formal
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_pointer_arithmetic_offset_at_releasing_formal_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "cast_char_ptr_plus_one_local",
            "void subject(void) { void *p = q_alloc(); q_free((char *)p + 1); }",
        ),
        (
            "char_ptr_plus_one_formal",
            "void subject(char *p) { q_free((char *)p + 1); }",
        ),
        (
            "plain_ptr_offset_formal",
            "void subject(char *p) { q_free(p + 1); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 4: double-dereference at releasing formal
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_double_dereference_at_releasing_formal_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "double_deref_release",
            "void subject(void **pp) { q_free(*pp); }",
        ),
        (
            "cast_wrapped_double_deref_release",
            "void subject(void **pp) { q_free((void *)*pp); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 5: mismatched / untyped custody actuals
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_mismatched_custody_actuals_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "address_of_pointer_at_releasing_formal",
            "void subject(void *p) { q_free(&p); }",
        ),
        (
            "address_of_scalar_at_releasing_formal",
            "void subject(void) { int n = 0; q_free(&n); }",
        ),
        (
            "conditional_actual_at_releasing_formal",
            "void subject(int cond, void *p, void *q) { q_free(cond ? p : q); }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: expected non-Safe, got {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/typed_substitution_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "typed_substitution_residuals",
        "subject",
        "typed_substitution_residuals",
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
                "positive_controls_value_preserving_cast_and_plain_name_certify_safe",
                positive_controls_value_preserving_cast_and_plain_name_certify_safe as fn(),
            ),
            (
                "negative_controls_complex_places_at_releasing_formal_refuse",
                negative_controls_complex_places_at_releasing_formal_refuse as fn(),
            ),
            (
                "negative_controls_integer_to_pointer_cast_at_releasing_formal_refuse",
                negative_controls_integer_to_pointer_cast_at_releasing_formal_refuse as fn(),
            ),
            (
                "negative_controls_pointer_arithmetic_offset_at_releasing_formal_refuse",
                negative_controls_pointer_arithmetic_offset_at_releasing_formal_refuse as fn(),
            ),
            (
                "negative_controls_double_dereference_at_releasing_formal_refuse",
                negative_controls_double_dereference_at_releasing_formal_refuse as fn(),
            ),
            (
                "negative_controls_mismatched_custody_actuals_refuse",
                negative_controls_mismatched_custody_actuals_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/typed_substitution_residuals.verdicts.lock"
    ));
}
