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

//! Card `SCALAR-ROUTE-ZERO-SPELLINGS`: canonical C11 integer and character
//! literal zero spellings on the scalar value route (`is_null_constant` /
//! `is_null_constant_tokens`), distinct from `condition_is_literal_zero`
//! (`CONSTANT-DO-WHILE-ZERO-SPELLINGS`).
//!
//! Positive tests verify that canonical C11 integer/character literal zeros
//! (`0`, `0u`, `0U`, `0l`, `0L`, `0ul`, `0UL`, `0ll`, `0LL`, `0ull`, `0ULL`,
//! `0x0`, `0X0`, `00`, `'\0'`, `'\00'`, `'\000'`, `'\x0'`, `'\x00'`, plus
//! parenthesised and `(void *)` cast forms) are admitted both on initializer
//! right-hand sides and on `==`/`!=` operands, while loop exit-edge retention
//! (`SCALAR-ROUTE-EXIT-EDGE`) continues to prevent false `Safe` on inverted
//! loop headers.
//!
//! Negative controls verify fail-closed rejection of non-zero integer
//! literals, non-zero character literals (`'0'`, `'a'`, `'\1'`), string
//! literals (`"\0"`), floating-point literals (`0.0`, `0.0f`, `0e0`, `0x0p0`),
//! identifiers, arithmetic/unary expressions (`1 - 1`, `0 + 0`, `-0`, `+0`),
//! side-effecting calls, and that `do { ... } while (<zero>);` back-edge
//! removal remains decoupled (`condition_is_literal_zero` unchanged).
//!
//! All C fixtures declare only `void *` and `int` contract signatures (LLP64
//! and LP64 identical).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const RETAINED: &str = "loop exit edge retained: a modeled value cannot remove it";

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
    fn leaks(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            .count()
    }

    fn double_releases(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. }))
            .count()
    }

    fn retained_exit_edges(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| {
                matches!(kind, LegacyDiagnosticKind::Unsupported { description }
                    if description == RETAINED)
            })
            .count()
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
    .unwrap();
    match outcome {
        UnrestrictedLegacyResult::Safe(report) => {
            let func = report
                .summary
                .functions
                .get("subject")
                .expect("missing `subject`");
            Run {
                status: func.status,
                diagnostics: func.diagnostics.iter().map(|d| d.kind.clone()).collect(),
            }
        }
        UnrestrictedLegacyResult::Unsafe(report) => {
            let func = report.functions.get("subject").expect("missing `subject`");
            Run {
                status: func.status,
                diagnostics: func.diagnostics.iter().map(|d| d.kind.clone()).collect(),
            }
        }
        UnrestrictedLegacyResult::Unknown {
            reason, partial, ..
        } => {
            let Some(report) = partial else {
                panic!(
                    "gateway rejected subject without partial report:\n{source}\nreason: {reason}"
                )
            };
            let func = report.functions.get("subject").expect("missing `subject`");
            Run {
                status: func.status,
                diagnostics: func.diagnostics.iter().map(|d| d.kind.clone()).collect(),
            }
        }
    }
}

fn clang_available() -> bool {
    std::process::Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".to_owned()))
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

const CANONICAL_ZERO_SPELLINGS: &[&str] = &[
    "0", "0u", "0U", "0l", "0L", "0ul", "0UL", "0uL", "0Ul", "0lu", "0LU", "0lU", "0Lu", "0ll",
    "0LL", "0ull", "0ULL", "0uLL", "0Ull", "0llu", "0LLU", "0llU", "0LLu", "00", "000", "00u",
    "00L", "00ULL", "0x0", "0X0", "0x00", "0X0000", "0x0u", "0x0U", "0x0l", "0x0L", "0x0ul",
    "0x0UL", "0x0ll", "0x0LL", "0x0ull", "0x0ULL", "'\\0'", "'\\00'", "'\\000'", "'\\x0'",
    "'\\x00'", "(0u)", "((0x0))", "('\\0')",
];

/// Every canonical C11 integer/character literal zero spelling in an
/// initializer binds known null and enables path-sensitive `if` pruning.
#[test]
fn canonical_zero_spellings_in_initializer_prune_dead_if_arm() {
    if !clang_available() {
        return;
    }
    for spelling in CANONICAL_ZERO_SPELLINGS {
        let result = run(&format!(
            "void subject(void) {{ int flag = {spelling}; (void)flag; \
             void *p = q_alloc(); if (flag) {{ q_free(p); q_free(p); }} q_free(p); }}"
        ));
        assert_eq!(
            result.status,
            AnalysisStatus::Safe,
            "`int flag = {spelling};` must bind known null so dead `if (flag)` is pruned: {:?}",
            result.diagnostics
        );
    }
}

/// Every canonical C11 integer/character literal zero spelling on `==` and
/// `!=` operands (both left and right) is recognized by the scalar value
/// route.
#[test]
fn canonical_zero_spellings_in_equality_comparisons_are_admitted() {
    if !clang_available() {
        return;
    }
    for spelling in [
        "0", "0u", "0U", "0l", "0L", "0ul", "0UL", "0ll", "0LL", "0ull", "0ULL", "0x0", "0X0",
        "00", "'\\0'", "'\\000'", "'\\x00'", "(0L)",
    ] {
        for condition in [
            format!("flag != {spelling}"),
            format!("{spelling} != flag"),
            format!("!(flag == {spelling})"),
            format!("!({spelling} == flag)"),
        ] {
            let result = run(&format!(
                "void subject(void) {{ int flag = 0; (void)flag; \
                 void *p = q_alloc(); if ({condition}) {{ q_free(p); q_free(p); }} q_free(p); }}"
            ));
            assert_eq!(
                result.status,
                AnalysisStatus::Safe,
                "`if ({condition})` must prune dead branch: {:?}",
                result.diagnostics
            );
        }
    }
}

/// `(void *)` casts of canonical C11 zero literals are null pointer constants
/// (C11 §6.3.2.3p3) and are admitted in both pointer initializers and pointer
/// null comparisons.
#[test]
fn void_pointer_cast_zero_spellings_are_admitted() {
    if !clang_available() {
        return;
    }
    for spelling in [
        "(void *)0",
        "(void *)0u",
        "(void *)0L",
        "(void *)0ULL",
        "(void *)0x0",
        "(void *)00",
        "(void *)'\\0'",
        "((void *)(0x0UL))",
    ] {
        let init_run = run(&format!(
            "void subject(void) {{ void *q = {spelling}; (void)q; \
             void *p = q_alloc(); if (q) {{ q_free(p); q_free(p); }} q_free(p); }}"
        ));
        assert_eq!(
            init_run.status,
            AnalysisStatus::Safe,
            "`void *q = {spelling};` must bind known null: {:?}",
            init_run.diagnostics
        );

        let cmp_run = run(&format!(
            "void subject(void) {{ void *p = q_alloc(); \
             if (p == {spelling}) {{ return; }} q_free(p); }}"
        ));
        assert_eq!(
            cmp_run.status,
            AnalysisStatus::Safe,
            "`if (p == {spelling})` must refine null/non-null branches: {:?}",
            cmp_run.diagnostics
        );
    }
}

/// Interaction with `SCALAR-ROUTE-EXIT-EDGE`: widening zero spellings creates
/// known-null bindings at inverted loop headers, and exit-edge retention keeps
/// the exit reachable so the post-loop leak is still reported (never false
/// `Safe`).
#[test]
fn canonical_zero_spellings_at_inverted_loop_header_retain_exit_edge() {
    if !clang_available() {
        return;
    }
    for spelling in ["0u", "0L", "0ULL", "0x0", "0X0", "00", "'\\0'", "'\\x00'"] {
        let result = run(&format!(
            "void subject(void) {{ int flag = {spelling}; (void)flag; \
             void *p = q_alloc(); while (!flag) {{ }} (void)p; }}"
        ));
        assert_eq!(
            result.retained_exit_edges(),
            1,
            "`int flag = {spelling}; while (!flag)` must retain exit edge: {:?}",
            result.diagnostics
        );
        assert_eq!(
            result.leaks(),
            1,
            "`int flag = {spelling}; while (!flag)` must still report leak: {:?}",
            result.diagnostics
        );
    }
}

/// Fail-closed negative controls: non-zero integer literals, non-zero
/// character literals (`'0'` is ASCII 48, not 0!), string literals (`"\0"`),
/// floating-point literals, identifiers, arithmetic/unary expressions, and
/// calls must NOT bind known null or prune `if (flag)`.
#[test]
fn non_zero_floats_chars_strings_identifiers_and_expressions_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    let non_zero_int_inits = [
        "1",
        "1u",
        "01",
        "01L",
        "0x1",
        "0X10",
        "0x0a",
        "0x0f",
        "'0'",
        "'a'",
        "'\\1'",
        "'\\x01'",
        "0.0",
        "0.0f",
        "0.0L",
        "0e0",
        "0E0",
        "0x0p0",
        "1 - 1",
        "0 + 0",
        "-0",
        "+0",
        "!1",
        "z_unknown(0)",
    ];
    for expr in non_zero_int_inits {
        let result = run(&format!(
            "void subject(void) {{ int flag = {expr}; (void)flag; \
             void *p = q_alloc(); if (flag) {{ q_free(p); q_free(p); }} q_free(p); }}"
        ));
        assert_ne!(
            result.status,
            AnalysisStatus::Safe,
            "`int flag = {expr};` must NOT bind known null or prune `if (flag)`: {:?}",
            result.diagnostics
        );
        assert!(
            result.double_releases() >= 1,
            "`int flag = {expr};` must keep the `if (flag)` arm reachable: {:?}",
            result.diagnostics
        );
    }

    // String literal `"\0"` is a non-null pointer to a static 1-byte array,
    // never a null pointer constant.
    let string_lit = run("void subject(void) { const char *s = \"\\0\"; (void)s; \
         void *p = q_alloc(); if (s) { q_free(p); q_free(p); } q_free(p); }");
    assert_ne!(
        string_lit.status,
        AnalysisStatus::Safe,
        "string literal `\"\\0\"` must never be treated as null: {:?}",
        string_lit.diagnostics
    );

    // Parameter / identifier is not a literal zero.
    let param_init = run("void subject(int param) { int flag = param; (void)flag; \
         void *p = q_alloc(); if (flag) { q_free(p); q_free(p); } q_free(p); }");
    assert_ne!(
        param_init.status,
        AnalysisStatus::Safe,
        "identifier `param` must not bind known null: {:?}",
        param_init.diagnostics
    );

    // Non-zero / float / char / expression operands in `==` comparisons must
    // not be treated as null comparisons.
    for rhs in [
        "1", "01", "0x1", "'0'", "'a'", "0.0", "0e0", "1 - 1", "param",
    ] {
        let cmp = run(&format!(
            "void subject(int param) {{ (void)param; int flag = 0; (void)flag; \
             void *p = q_alloc(); if (flag != {rhs}) {{ q_free(p); q_free(p); }} q_free(p); }}"
        ));
        assert_ne!(
            cmp.status,
            AnalysisStatus::Safe,
            "`if (flag != {rhs})` must stay fail-closed: {:?}",
            cmp.diagnostics
        );
    }
}

/// Decoupling from `CONSTANT-DO-WHILE-ZERO-SPELLINGS`: `is_null_constant`
/// admits `(void *)0` and `(void *)0x0` on the scalar value route, whereas
/// `condition_is_literal_zero` on `do ... while (E)` refuses pointer-cast
/// expressions and keeps the back edge (reporting double release on the second
/// iteration).
#[test]
fn constant_do_while_zero_spellings_remains_decoupled() {
    if !clang_available() {
        return;
    }
    for spelling in ["(void *)0", "(void *)0x0", "1 - 1"] {
        let result = run(&format!(
            "void subject(void) {{ void *p = q_alloc(); \
             do {{ q_free(p); }} while ({spelling}); }}"
        ));
        assert!(
            result.double_releases() >= 1,
            "`do {{ q_free(p); }} while ({spelling});` must keep its back edge \
             (decoupled from SCALAR-ROUTE-ZERO-SPELLINGS): {:?}",
            result.diagnostics
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/scalar_route_zero_spellings.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "scalar_route_zero_spellings",
        "subject",
        "scalar_route_zero_spellings",
        &verdict_lock::canonical_contracts_sha256(&[(
            "q_base.qcore",
            include_str!("fixtures/contracts/q_base.qv"),
        )]),
        &[
            (
                "canonical_zero_spellings_in_initializer_prune_dead_if_arm",
                canonical_zero_spellings_in_initializer_prune_dead_if_arm as fn(),
            ),
            (
                "canonical_zero_spellings_in_equality_comparisons_are_admitted",
                canonical_zero_spellings_in_equality_comparisons_are_admitted as fn(),
            ),
            (
                "void_pointer_cast_zero_spellings_are_admitted",
                void_pointer_cast_zero_spellings_are_admitted as fn(),
            ),
            (
                "canonical_zero_spellings_at_inverted_loop_header_retain_exit_edge",
                canonical_zero_spellings_at_inverted_loop_header_retain_exit_edge as fn(),
            ),
            (
                "non_zero_floats_chars_strings_identifiers_and_expressions_stay_fail_closed",
                non_zero_floats_chars_strings_identifiers_and_expressions_stay_fail_closed
                    as fn(),
            ),
            (
                "constant_do_while_zero_spellings_remains_decoupled",
                constant_do_while_zero_spellings_remains_decoupled as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/scalar_route_zero_spellings.verdicts.lock"
    ));
}
