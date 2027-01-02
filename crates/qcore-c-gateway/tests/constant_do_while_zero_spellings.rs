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

//! Card `CONSTANT-DO-WHILE-ZERO-SPELLINGS`: canonical C11 integer and character
//! literal zero spellings (and parenthesized forms) in `do … while (<zero>)`.
//!
//! Extends `condition_is_literal_zero` beyond the single token `0` to admit
//! canonical C11 integer/character literal zero spellings (`0`, `0u`, `0U`,
//! `0l`, `0L`, `0ul`, `0UL`, `0lu`, `0LU`, `0ll`, `0LL`, `0ull`, `0ULL`,
//! `0llu`, `0LLU`, `0x0`, `0X0`, `00`, `000`, `0x0u`, `0x0UL`, `'\0'`, and
//! parenthesized forms like `(0)`, `(0U)`, `('\0')`) while keeping every
//! non-zero literal, float, identifier, call, and multi-token expression
//! strictly refused (fail-closed).
//!
//! Lean parity: `QCore.ConstantDoWhileZeroSpellings`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *); \
int z_unknown(int n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &[(
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        )]
        .into_iter()
        .collect(),
    )
    .unwrap()
}

struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn double_releases(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. }))
            .count()
    }

    fn leaks(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            .count()
    }

    fn kinds(&self) -> Vec<String> {
        let mut kinds: Vec<String> = self
            .diagnostics
            .iter()
            .map(|kind| format!("{kind:?}"))
            .collect();
        kinds.sort();
        kinds
    }
}

fn run(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary.clone(),
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.expect("these fixtures always project partially")
        }
    };
    let function = summary
        .functions
        .get("subject")
        .expect("the entry is projected");
    Run {
        status: function.status,
        diagnostics: function
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

/// Every canonical C11 integer/character literal zero spelling (and balanced
/// parenthesized forms) loses the spurious back edge, so a single release
/// inside the body is not reported as a repeated release.
#[test]
fn canonical_literal_zero_spellings_lose_the_back_edge() {
    if !clang_available() {
        return;
    }
    let admitted = [
        "0",
        "0u",
        "0U",
        "0l",
        "0L",
        "0ul",
        "0UL",
        "0lu",
        "0LU",
        "0ll",
        "0LL",
        "0ull",
        "0ULL",
        "0llu",
        "0LLU",
        "0x0",
        "0X0",
        "00",
        "000",
        "0x0u",
        "0x0UL",
        "0X0ULL",
        "00u",
        "000ULL",
        "'\\0'",
        "(0)",
        "(0U)",
        "((0))",
        "((0x0UL))",
        "('\\0')",
        "(('\\0'))",
    ];
    for condition in admitted {
        let result = run(&format!(
            "void subject(void) {{ void *p = q_alloc(); \
             do {{ if (p) q_free(p); }} while ({condition}); }}"
        ));
        assert_eq!(
            result.double_releases(),
            0,
            "`do ... while ({condition})` must execute once with no double release: {:?}",
            result.diagnostics
        );
        assert_eq!(
            result.leaks(),
            0,
            "`do ... while ({condition})` must reach exit cleanly: {:?}",
            result.diagnostics
        );
    }
}

/// Wrapping a body in `do { ... } while (<zero>)` matches the bare body's
/// diagnostics and status for representative widened spellings.
#[test]
fn widened_zero_spellings_preserve_body_equivalence() {
    if !clang_available() {
        return;
    }
    let bare = run("void subject(void) { void *p = q_alloc(); q_free(p); }");
    for condition in ["0u", "0x0UL", "000", "'\\0'", "(0)", "(0U)"] {
        let wrapped = run(&format!(
            "void subject(void) {{ void *p = q_alloc(); \
             do {{ q_free(p); }} while ({condition}); }}"
        ));
        assert_eq!(
            bare.kinds(),
            wrapped.kinds(),
            "wrapper with `{condition}` must match bare body"
        );
        assert_eq!(
            bare.status, wrapped.status,
            "status with `{condition}` must match bare body"
        );
    }
}

/// Fail-closed negative controls: non-zero integer/character literals, floats,
/// calls, and multi-token expressions must keep the back edge and must NOT
/// become Safe.
#[test]
fn non_zero_floats_and_multi_token_expressions_keep_the_back_edge() {
    if !clang_available() {
        return;
    }
    let refused = [
        // Non-zero integer literals
        "1",
        "01",
        "0x1",
        "0X1",
        "0x01",
        "0x0a",
        "1u",
        "1UL",
        // Non-zero character literals (including '0' = ASCII 48)
        "'a'",
        "'0'",
        "'\\1'",
        "'\\01'",
        // Floating-point zero literals
        "0.0",
        "0.0f",
        "0e0",
        "0x0p0",
        "(0.0)",
        // Calls and multi-token expressions
        "z_unknown(0)",
        "1 - 1",
        "0 == 0",
        "0 && 0",
        "(0) + (0)",
        "-0",
        "+0",
        "(-0)",
        "(int)0",
        "0, 0",
    ];
    for condition in refused {
        let result = run(&format!(
            "void subject(void) {{ void *p = q_alloc(); \
             do {{ q_free(p); }} while ({condition}); }}"
        ));
        assert!(
            result.double_releases() >= 1,
            "`while ({condition})` must keep the back edge (fail-closed): {:?}",
            result.diagnostics
        );
        assert_ne!(
            result.status,
            AnalysisStatus::Safe,
            "`while ({condition})` must not become Safe"
        );
    }
}

/// Fail-closed negative controls for identifiers (`x`, `ZERO`, and an untagged
/// enum constant `ZERO = 0`): none of these is a literal zero token, so each
/// must keep the back edge and must NOT become Safe.
#[test]
fn identifiers_keep_the_back_edge() {
    if !clang_available() {
        return;
    }
    for (label, fixture) in [
        (
            "parameter x",
            "void subject(int x) { void *p = q_alloc(); \
             do { q_free(p); } while (x); }",
        ),
        (
            "parameter ZERO",
            "void subject(int ZERO) { void *p = q_alloc(); \
             do { q_free(p); } while (ZERO); }",
        ),
        (
            "enum constant ZERO",
            "enum { ZERO = 0 }; \
             void subject(void) { void *p = q_alloc(); \
             do { q_free(p); } while (ZERO); }",
        ),
    ] {
        let result = run(fixture);
        assert!(
            result.double_releases() >= 1,
            "{label} must keep the back edge (fail-closed): {:?}",
            result.diagnostics
        );
        assert_ne!(
            result.status,
            AnalysisStatus::Safe,
            "{label} must not become Safe"
        );
    }
}

/// Accusing direction: real leaks and real double releases inside a widened
/// constant `do { ... } while (<zero>)` are still caught as non-Safe.
#[test]
fn real_leaks_and_double_releases_inside_widened_zero_loops_are_still_caught() {
    if !clang_available() {
        return;
    }
    for condition in ["0u", "0x0", "000", "'\\0'", "(0)", "(0U)"] {
        let leak_run = run(&format!(
            "void subject(void) {{ do {{ void *p = q_alloc(); (void)p; }} while ({condition}); }}"
        ));
        assert!(
            leak_run.leaks() >= 1,
            "real leak inside `do ... while ({condition})` must still be reported: {:?}",
            leak_run.diagnostics
        );
        assert_ne!(
            leak_run.status,
            AnalysisStatus::Safe,
            "real leak inside `do ... while ({condition})` must not become Safe"
        );

        let double_free_run = run(&format!(
            "void subject(void) {{ void *p = q_alloc(); \
             do {{ q_free(p); q_free(p); }} while ({condition}); }}"
        ));
        assert!(
            double_free_run.double_releases() >= 1,
            "real double release inside `do ... while ({condition})` must still be reported: {:?}",
            double_free_run.diagnostics
        );
        assert_ne!(
            double_free_run.status,
            AnalysisStatus::Safe,
            "real double release inside `do ... while ({condition})` must not become Safe"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/constant_do_while_zero_spellings.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "constant_do_while_zero_spellings",
        "subject",
        "constant_do_while_zero_spellings",
        &verdict_lock::canonical_contracts_sha256(&[(
            "q_base.qcore",
            include_str!("fixtures/contracts/q_base.qv"),
        )]),
        &[
            (
                "canonical_literal_zero_spellings_lose_the_back_edge",
                canonical_literal_zero_spellings_lose_the_back_edge as fn(),
            ),
            (
                "widened_zero_spellings_preserve_body_equivalence",
                widened_zero_spellings_preserve_body_equivalence as fn(),
            ),
            (
                "non_zero_floats_and_multi_token_expressions_keep_the_back_edge",
                non_zero_floats_and_multi_token_expressions_keep_the_back_edge as fn(),
            ),
            (
                "identifiers_keep_the_back_edge",
                identifiers_keep_the_back_edge as fn(),
            ),
            (
                "real_leaks_and_double_releases_inside_widened_zero_loops_are_still_caught",
                real_leaks_and_double_releases_inside_widened_zero_loops_are_still_caught as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/constant_do_while_zero_spellings.verdicts.lock"
    ));
}
