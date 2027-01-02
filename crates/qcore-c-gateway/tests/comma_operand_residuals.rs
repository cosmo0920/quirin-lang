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

//! Card CG02-COMMA-OPERAND-RESIDUALS (gateway rules 10s / 10v / 11b):
//! conformance boundary for comma returns (`return (P = V), K;`) split by
//! CG02/FQ-17 whose operands are refused by other cards' forms.
//!
//! Positive controls confirm that nanopb's `PB_RETURN_ERROR` comma return
//! (`return (s->errmsg = s->errmsg ? s->errmsg : "err"), 0;`) and direct
//! literal store comma returns (`return (s->errmsg = "err"), 0;`) on an
//! untracked formal `struct S *s` certify `Safe` (for both `int` and `_Bool`
//! scalar return types).
//!
//! Negative fail-closed controls confirm that every operand residual stays
//! refused (`!safe()`):
//! 1. comma return storing into a tracked, freed, or unresolved owner;
//! 2. comma return whose right operand is a non-constant variable or an
//!    unmodeled call;
//! 3. comma return with a non-admitted pointer value (`s->p = t->p`,
//!    `s->p = q_alloc()`);
//! 4. comma return with an unmodeled value `?:` under the comma;
//! 5. comma return in a pointer-returning function or with >2 comma operands.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `clang_gap::DECLARATIONS`,
//! no plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions, not library facts.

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

// LLP64-safe record and prototype declarations (no plain `long`, no `typedef enum`).
const S: &str = "\
struct S { const char *errmsg; void *p; int n; };
struct S *opaque_stream(void);
";

fn gs(source: &str) -> G {
    g(&format!("{S}{source}"))
}

// ---------------------------------------------------------------------------
// Positive controls: admitted comma returns on an untracked formal
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_nanopb_pb_return_error_and_literal_store_certify_safe() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "pb_return_error_int",
            "int subject(struct S *s) { \
                 return (s->errmsg = s->errmsg ? s->errmsg : \"err\"), 0; \
             }",
        ),
        (
            "pb_return_error_bool",
            "_Bool subject(struct S *s) { \
                 return (s->errmsg = (s)->errmsg ? (s)->errmsg : \"err\"), 0; \
             }",
        ),
        (
            "literal_store_comma_return",
            "int subject(struct S *s) { \
                 return (s->errmsg = \"err\"), 0; \
             }",
        ),
        (
            "null_store_negative_constant",
            "int subject(struct S *s) { \
                 return (s->p = 0), -1; \
             }",
        ),
    ] {
        let run = gs(body);
        assert!(run.safe(), "{id}: expected Safe, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 1: tracked, freed, or unresolved owner
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_tracked_freed_or_unresolved_owner_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "tracked_local_owner_literal",
            "int subject(int cond) { \
                 struct S *s = q_alloc(); \
                 if (cond) { return (s->errmsg = \"err\"), 0; } \
                 q_free(s); \
                 return 1; \
             }",
        ),
        (
            "tracked_local_owner_pb_return_error",
            "int subject(int cond) { \
                 struct S *s = q_alloc(); \
                 if (cond) { return (s->errmsg = s->errmsg ? s->errmsg : \"err\"), 0; } \
                 q_free(s); \
                 return 1; \
             }",
        ),
        (
            "freed_local_owner",
            "int subject(void) { \
                 struct S *s = q_alloc(); \
                 q_free(s); \
                 return (s->errmsg = \"err\"), 0; \
             }",
        ),
        (
            "freed_formal_owner",
            "int subject(struct S *s) { \
                 q_free(s); \
                 return (s->errmsg = s->errmsg ? s->errmsg : \"err\"), 0; \
             }",
        ),
        (
            "unresolved_opaque_owner",
            "int subject(void) { \
                 struct S *s = opaque_stream(); \
                 return (s->errmsg = \"err\"), 0; \
             }",
        ),
        (
            "unresolved_nullable_owner",
            "int subject(int cond) { \
                 struct S *s = q_maybe_alloc(); \
                 if (cond) { return (s->errmsg = \"err\"), 0; } \
                 q_nullable_free(s); \
                 return 1; \
             }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: must refuse fail-closed, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 2: non-constant or unmodeled right operand
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_non_constant_or_unmodeled_right_operand_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "right_operand_local_variable",
            "int subject(struct S *s, int n) { \
                 return (s->errmsg = \"err\"), n; \
             }",
        ),
        (
            "right_operand_unmodeled_call",
            "int subject(struct S *s) { \
                 return (s->errmsg = \"err\"), opaque(); \
             }",
        ),
        (
            "right_operand_unmodeled_call_pb_return_error",
            "int subject(struct S *s) { \
                 return (s->errmsg = s->errmsg ? s->errmsg : \"err\"), opaque(); \
             }",
        ),
        (
            "right_operand_conditional",
            "int subject(struct S *s, int n) { \
                 return (s->errmsg = \"err\"), (n ? 1 : 0); \
             }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: must refuse fail-closed, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 3: non-admitted pointer value in the left store
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_non_admitted_pointer_values_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "pointer_read_from_tracked_other_object",
            "int subject(struct S *s) { \
                 struct S *t = q_alloc(); \
                 return (s->p = t->p), 0; \
             }",
        ),
        (
            "owned_alloc_call_value",
            "int subject(struct S *s) { \
                 return (s->p = q_alloc()), 0; \
             }",
        ),
        (
            "unmodeled_call_value",
            "int subject(struct S *s) { \
                 return (s->p = opaque_stream()), 0; \
             }",
        ),
        (
            "owned_local_pointer_value",
            "int subject(struct S *s) { \
                 void *q = q_alloc(); \
                 return (s->p = q), 0; \
             }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: must refuse fail-closed, got {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative control 4: unmodeled value `?:` under a comma, pointer result, >2 operands
// ---------------------------------------------------------------------------

#[test]
fn negative_controls_unmodeled_conditional_and_shape_residuals_refuse() {
    if !clang_available() {
        return;
    }
    for (id, body) in [
        (
            "conditional_condition_not_place",
            "int subject(struct S *s, int n) { \
                 return (s->errmsg = n ? s->errmsg : \"err\"), 0; \
             }",
        ),
        (
            "conditional_other_object_arm",
            "int subject(struct S *s, struct S *t) { \
                 return (s->errmsg = s->errmsg ? t->errmsg : \"err\"), 0; \
             }",
        ),
        (
            "conditional_non_neutral_arm",
            "int subject(struct S *s, const char *msg) { \
                 return (s->errmsg = s->errmsg ? s->errmsg : msg), 0; \
             }",
        ),
        (
            "pointer_returning_function",
            "void *subject(struct S *s) { \
                 return (s->errmsg = \"err\"), (void *) 0; \
             }",
        ),
        (
            "three_operand_comma_return",
            "int subject(struct S *s) { \
                 return (s->errmsg = \"err\"), (s->p = 0), 0; \
             }",
        ),
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{id}: must refuse fail-closed, got {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/comma_operand_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "comma_operand_residuals",
        "subject",
        "comma_operand_residuals",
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
                "positive_controls_nanopb_pb_return_error_and_literal_store_certify_safe",
                positive_controls_nanopb_pb_return_error_and_literal_store_certify_safe as fn(),
            ),
            (
                "negative_controls_tracked_freed_or_unresolved_owner_refuse",
                negative_controls_tracked_freed_or_unresolved_owner_refuse as fn(),
            ),
            (
                "negative_controls_non_constant_or_unmodeled_right_operand_refuse",
                negative_controls_non_constant_or_unmodeled_right_operand_refuse as fn(),
            ),
            (
                "negative_controls_non_admitted_pointer_values_refuse",
                negative_controls_non_admitted_pointer_values_refuse as fn(),
            ),
            (
                "negative_controls_unmodeled_conditional_and_shape_residuals_refuse",
                negative_controls_unmodeled_conditional_and_shape_residuals_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/comma_operand_residuals.verdicts.lock"));
}
