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

//! Card **CB-2** (gateway rule 11qc): an acquisition guarded by a test that a
//! later outermost test of the same unchanged operands repeats is not live on
//! the later test's false edge.
//!
//! The measured shape is Fluent Bit 26af7778b95's
//! `plugins/processor_cumulative_to_delta/cumulative_to_delta_core.c`
//! (`series_state_update_histogram`, `series_state_update_exp_histogram`).
//! Positive controls: the correlated edge drops the identity (no leak leaf);
//! negative controls: every declined premise keeps the base reading, and a
//! genuine leak stays reported.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available, contract_sources, contracts};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn full(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n")
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = full(body);
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{source}"));
    let (status, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            ("Safe", Some(&certificate.summary))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", Some(summary)),
        UnrestrictedLegacyResult::Unknown { partial, .. } => ("Unknown", partial.as_ref()),
    };
    let mut keys = summary
        .and_then(|summary| summary.functions.get("subject"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| key(&diagnostic.kind))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    keys.sort();
    keys.dedup();
    (status, keys)
}

const STORE: &str = "unsupported:indirect memory access is outside the resource projection";
const MEMBER_RELEASE: &str = "unsupported:release of `s->buf`, a member of the formal `s` \
                              (member-release-through-formal)";

/// `(id, body, verdict, diagnostics)`; every body defines `subject`.
const CASES: &[(&str, &str, &str, &[&str])] = &[
    // --- positive controls -------------------------------------------------
    (
        "pos_01_conjunction_entails_its_first_atom",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_02_plain_name_test_repeated",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_03_macro_constant_after_preprocessing",
        "#define TRUE_ 1\nint subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == TRUE_ && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == TRUE_) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_04_two_interleaved_pairs",
        "int subject(int a, unsigned n, int b, unsigned m) { void *p; void *q; p = 0; q = 0; \
         if (a == 1 && n > 0) { p = q_maybe_alloc(); if (p == 0) return -1; } \
         if (b == 1 && m > 0) { q = q_maybe_alloc(); if (q == 0) { q_nullable_free(p); return -1; } } \
         if (a == 1) { q_nullable_free(p); } \
         if (b == 1) { q_nullable_free(q); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_05_measured_shape_member_store",
        "struct st { void *buf; unsigned n; }; \
         int subject(struct st *s, unsigned n) { int resize; void *nb; \
         resize = (s->n != n || (n > 0 && s->buf == 0)); nb = 0; \
         if (resize == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (resize == 1) { if (s->buf != 0) q_nullable_free(s->buf); s->buf = nb; s->n = n; } \
         return 0; }",
        "Unknown",
        // `void *buf` may be `s` itself (card MAY-ALIAS-VOID-RELEASE).
        &[
            "unknown_alias:s",
            "unknown_alias:s/s->buf",
            STORE,
            MEMBER_RELEASE,
        ],
    ),
    (
        "pos_06_member_store_alone",
        "struct st { void *buf; unsigned n; }; \
         int subject(struct st *s, int resize, unsigned n) { void *nb; nb = 0; \
         if (resize == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (resize == 1) { s->buf = nb; } return 0; }",
        "Unknown",
        &[STORE],
    ),
    // --- negative controls -------------------------------------------------
    (
        "neg_01_operand_written_between",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         flag = 0; if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_02_operand_written_in_the_guarded_arm",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag) { nb = q_maybe_alloc(); if (nb == 0) return -1; flag = 0; } \
         if (flag) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_03_disjunction_does_not_entail",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1 || n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_04_second_test_stronger_than_first",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1 && n > 0) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_05_address_taken_operand",
        "void cb2_touch(int *p); \
         int subject(int flag, unsigned n) { void *nb; nb = 0; cb2_touch(&flag); \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &[
            "leak",
            "unsupported:call to uncontracted function `cb2_touch`",
        ],
    ),
    (
        "neg_06_genuine_leak_on_the_true_edge",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { return 1; } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_07_tests_inside_a_loop",
        "int subject(int flag, unsigned n) { void *nb; int i; nb = 0; \
         for (i = 0; i < 2; i++) { \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } } return 0; }",
        "Unsafe",
        &["DoubleRelease", "leak"],
    ),
    (
        "neg_08_second_test_not_outermost",
        "int subject(int flag, unsigned n, int k) { void *nb; nb = 0; \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (k) { if (flag == 1) { q_nullable_free(nb); } } else { if (flag == 1) { q_nullable_free(nb); } } \
         return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_09_goto_in_the_body",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) goto fail; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; fail: return -1; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_10_volatile_operand",
        "int subject(int f, unsigned n) { volatile int flag = f; void *nb; nb = 0; \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unknown",
        &[
            "unknown_alias:nb",
            "unsupported:custody decision on a volatile read: the branch's arms differ in \
             custody and the value may change asynchronously (rule 11h)",
            "unsupported:custody through the volatile object `flag` is outside the resource \
             projection: its value may change asynchronously (rule 11h)",
        ],
    ),
    (
        "neg_11_call_in_the_condition",
        "int subject(unsigned n) { void *nb; nb = 0; \
         if (opaque() && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (opaque()) { q_nullable_free(nb); } return 0; }",
        "Unknown",
        &["unsupported:call to uncontracted function `opaque` in branch condition"],
    ),
    (
        "neg_12_second_test_before_the_first",
        "int subject(int flag, unsigned n) { void *nb; nb = 0; \
         if (flag == 1) { q_nullable_free(nb); } \
         if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         return 0; }",
        "Unsafe",
        &["leak"],
    ),
];

/// Every case against its stated verdict and leaves.
#[test]
fn correlated_guard_cases() {
    if !clang_available() {
        return;
    }
    let mut differences = Vec::new();
    for &(id, body, verdict, diagnostics) in CASES {
        let (measured, keys) = outcome(body);
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, keys.as_slice()) != (verdict, diagnostics) {
            differences.push(format!(
                "{id}: measured {measured} {keys:?}, expected {verdict} {diagnostics:?}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources = contract_sources();
    let named = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect::<Vec<_>>();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&named);
    let mut session = verdict_lock::VerdictLockSession::new("correlated_guard");
    for &(id, body, _, _) in CASES {
        let (verdict, diagnostics) = outcome(body);
        session.record(
            id,
            "subject",
            "clang_gap",
            &contracts_sha,
            &full(body),
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/correlated_guard.verdicts.lock"));
}
