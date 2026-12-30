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

//! Card **RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES**: token-position pruning of
//! unevaluated constant-conditional arms in Family S's direct tests, rules
//! 74r/74t/74w/74y walks, and may-bind refusal, end to end through the real
//! gateway.
//!
//! A module of `return_family_untracked_conditional_access.rs`, whose helpers
//! it reuses, so the suite gains no test target binary.

use super::{clang_available, expect};

const P: &[&str] = &["unknown_alias:p"];

/// `p` is a null untracked local, `q` is an unbound formal, `c` is a formal
/// integer condition. Uses `int` (no plain `long`) for Windows LLP64 parity.
/// Bare `return {expression};` exercises both rule 114 (top-level `?:`) and
/// Family S (parenthesised / sub-expression `?:`).
fn null_p_bare(expression: &str) -> String {
    format!(
        "int w(int c, const struct s *q) {{ \
         const struct s *p = 0; return {expression}; }}"
    )
}

/// Wrapped in `(int)(...)` so rule 114's top-level ternary desugar declines
/// and the expression goes directly through Family S's `scalar_read`.
fn null_p_family_s(expression: &str) -> String {
    format!(
        "int w(int c, const struct s *q) {{ \
         const struct s *p = 0; return (int)({expression}); }}"
    )
}

/// Untaken constant-conditional arms are pruned in direct tests (`->`, `[]`,
/// `*`), loaded arms, and rules 74r/74t/74w/74y walks: null `p` in the
/// untaken arm yields `Safe`.
#[test]
fn untaken_arm_direct_and_walk_bases_yield_safe() {
    if !clang_available() {
        return;
    }
    for (label, expression) in [
        ("direct arrow, constant false", "0 ? p->n : q->n"),
        ("loaded arm, constant false", "(0 ? p->next : q)->n"),
        ("direct arrow, constant true", "1 ? q->n : p->n"),
        ("parenthesised zero", "(2 - 2) ? p->n : q->n"),
        ("direct subscript, constant false", "0 ? p[0].n : q->n"),
        ("direct deref, constant false", "0 ? (*p).n : q->n"),
        (
            "74t cast member, constant false",
            "0 ? ((const struct s *)p)->n : q->n",
        ),
        ("74w arith member, constant false", "0 ? (p + 1)->n : q->n"),
        ("nested decided conditionals", "0 ? p->n : 1 ? q->n : p->n"),
    ] {
        expect(label, &null_p_bare(expression), "Safe", &[]);
        expect(label, &null_p_family_s(expression), "Safe", &[]);
    }
    // Rule 74r dereference through cast in untaken arm (bare and Family S).
    expect(
        "74r deref through cast, constant false (bare)",
        "int w(const int *q) { const void *p = 0; return 0 ? *(const int *)p : *q; }",
        "Safe",
        &[],
    );
    expect(
        "74r deref through cast, constant false (family S)",
        "int w(const int *q) { const void *p = 0; return (0 ? *(const int *)p : 0[q]) + 0; }",
        "Safe",
        &[],
    );
    // Rule 74y reversed subscript in untaken arm (bare and Family S).
    expect(
        "74y reversed subscript, constant false (bare)",
        "int w(const int *q) { const int *p = 0; return 0 ? 1[p] : *q; }",
        "Safe",
        &[],
    );
    expect(
        "74y reversed subscript, constant false (family S)",
        "int w(const int *q) { const int *p = 0; return (0 ? 1[p] : 0[q]) + 0; }",
        "Safe",
        &[],
    );
}

/// Taken arm and undecided condition are NOT pruned (fail-closed): null `p`
/// stays `Unknown` (`unknown_alias:p`).
#[test]
fn taken_arm_and_undecided_condition_stay_unknown() {
    if !clang_available() {
        return;
    }
    for (label, expression) in [
        ("taken arm, constant false", "0 ? q->n : p->n"),
        ("taken arm, constant true", "1 ? p->n : q->n"),
        ("undecided condition", "c ? p->n : q->n"),
        ("undecided loaded arm", "(c ? p->next : q)->n"),
        ("undecided sizeof", "sizeof(int) - 4 ? p->n : q->n"),
        ("undecided div by zero", "1 / 0 ? p->n : q->n"),
        ("undecided cast", "(int)0 ? p->n : q->n"),
        ("undecided sum with formal", "c + 0 ? p->n : q->n"),
        ("p in both arms", "0 ? p->n : p->n"),
        ("p in untaken arm and outside", "(0 ? p->n : q->n) + p->n"),
    ] {
        expect(label, &null_p_bare(expression), "Unknown", P);
        expect(label, &null_p_family_s(expression), "Unknown", P);
    }
}

/// May-bind root in untaken arm is pruned (`Safe` when released before return);
/// in taken arm or under an undecided condition it keeps its refusal / error
/// (fail-closed).
#[test]
fn may_bind_root_untaken_vs_taken_arm() {
    if !clang_available() {
        return;
    }
    // Released may-bind local `m` in the UNTAKEN arm (both bare and Family S):
    // `m->n` is never evaluated, so neither use_after_release nor conditional
    // may-bind refusal fires.
    for (label, ret) in [
        ("untaken arm, constant false (bare)", "0 ? m->n : q->n"),
        ("untaken arm, constant true (bare)", "1 ? q->n : m->n"),
        (
            "untaken arm, constant false (family S)",
            "(0 ? m->n : q->n) + 0",
        ),
        (
            "untaken arm, constant true (family S)",
            "(1 ? q->n : m->n) + 0",
        ),
    ] {
        expect(
            label,
            &format!(
                "int w(const struct s *q) {{ \
                 struct s *m = k_alloc(sizeof(struct s)); \
                 if (!m) return 0; \
                 k_free(m); \
                 return {ret}; }}"
            ),
            "Safe",
            &[],
        );
    }
    // May-bind local `m` in the TAKEN arm or under an undecided condition in
    // Family S: stays non-Safe (Unsafe UseAfterRelease on freed `m`, or Unknown
    // conditional may-bind refusal when undecided).
    for (label, ret, want_status, want_keys) in [
        (
            "taken arm, constant false (family S)",
            "(0 ? q->n : m->n) + 0",
            "Unsafe",
            &["UseAfterRelease", "unknown_alias:m"][..],
        ),
        (
            "taken arm, constant true (family S)",
            "(1 ? m->n : q->n) + 0",
            "Unsafe",
            &["UseAfterRelease", "unknown_alias:m"][..],
        ),
        (
            "undecided condition (family S)",
            "(c ? m->n : q->n) + 0",
            "Unsafe",
            &["UseAfterRelease", "unknown_alias:m"][..],
        ),
    ] {
        expect(
            label,
            &format!(
                "int w(int c, const struct s *q) {{ \
                 struct s *m = k_alloc(sizeof(struct s)); \
                 if (!m) return 0; \
                 k_free(m); \
                 return {ret}; }}"
            ),
            want_status,
            want_keys,
        );
    }
    // Bare taken arm with freed `m` is NOT pruned: reports UseAfterRelease.
    expect(
        "taken arm, constant false (bare, freed m)",
        "int w(const struct s *q) { \
         struct s *m = k_alloc(sizeof(struct s)); \
         if (!m) return 0; \
         k_free(m); \
         return 0 ? q->n : m->n; }",
        "Unsafe",
        &["UseAfterRelease", "unknown_alias:m"],
    );
}
