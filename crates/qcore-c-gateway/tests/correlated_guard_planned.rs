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

//! Card **CB2-PLANNED-GUARD-NODES** (gateway rule 11qc amended, with rule
//! 5h's FQ-26 amendment): an `if` whose pure conjunction FQ-26 lowers through
//! rule 5h's plan (a call-free connective with a null leaf) is still a CB-2
//! guard, on the plan node whose edge 0 is the plan's only true exit.
//!
//! The probe recorded at the FQ7 integration
//! (`docs/reports/fq7-integration/integration/cb2-planned-guard-probe.rs`) is
//! `pos_01`; its converse is `pos_02`. Negative controls: every case where
//! the correlation does not hold, or the plan has no single deciding node,
//! keeps the base reading. This suite's own lock is new; CB-2's
//! (`correlated_guard`) and FQ-26's (`bare_connective_null_leaf`) locks are
//! unchanged.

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

/// `(id, body, verdict, diagnostics)`; every body defines `subject`.
const CASES: &[(&str, &str, &str, &[&str])] = &[
    // --- positive controls -------------------------------------------------
    (
        "pos_01_fq7_probe_null_leaf_in_the_first_test",
        "int subject(int flag) { void *nb; nb = q_maybe_alloc(); if (nb == 0) return -1; \
         q_nullable_free(nb); nb = 0; \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_02_fq7_converse_nested_second_test",
        "int subject(int flag, void *seed) { void *nb; nb = seed; \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; \
         if (flag == 1) { q_nullable_free(nb); } } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_03_null_comparison_leaf_last",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && nb == 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_04_null_leaf_first_neutral_leaf_decides",
        "int subject(int flag, void *m) { void *nb; nb = 0; \
         if (!m && flag == 1) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_05_planned_second_test",
        "int subject(int flag, void *m, unsigned n) { void *nb; nb = 0; \
         if (flag == 1 && !m && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1 && !m) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    (
        "pos_06_negated_group_decides_on_edge_1",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && !(nb != 0)) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Safe",
        &[],
    ),
    // --- negative controls -------------------------------------------------
    (
        "neg_01_operand_written_between",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         flag = 0; if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_02_second_test_stronger_than_first",
        "int subject(int flag, int k) { void *nb; nb = 0; \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1 && k > 0) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_03_genuine_leak_on_the_true_edge",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { return 1; } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_04_null_leaf_operand_written_between",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1 && !nb) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_05_disjunction_with_a_null_leaf",
        "int subject(int flag, void *m) { void *nb; nb = 0; \
         if (flag == 1 || !m) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_06_negated_group_operand_written_between",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && !(nb != 0)) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         flag = 0; if (flag == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_07_tests_inside_a_loop",
        "int subject(int flag) { void *nb; int i; nb = 0; \
         for (i = 0; i < 2; i++) { \
         if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { q_nullable_free(nb); } } return 0; }",
        "Unsafe",
        &["DoubleRelease", "leak"],
    ),
    (
        "neg_08_negated_group_genuine_leak_on_true_edge",
        "int subject(int flag) { void *nb; nb = 0; \
         if (flag == 1 && !(nb != 0)) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (flag == 1) { return 1; } return 0; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "neg_09_negated_group_uncorrelated_second_test",
        "int subject(int flag, int other) { void *nb; nb = 0; \
         if (flag == 1 && !(nb != 0)) { nb = q_maybe_alloc(); if (nb == 0) return -1; } \
         if (other == 1) { q_nullable_free(nb); } return 0; }",
        "Unsafe",
        &["leak"],
    ),
];

/// Every case against its stated verdict and leaves.
#[test]
fn correlated_guard_planned_cases() {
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
    let mut session = verdict_lock::VerdictLockSession::new("correlated_guard_planned");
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
    session.verify_or_emit(include_str!("locks/correlated_guard_planned.verdicts.lock"));
}
