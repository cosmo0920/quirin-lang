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

//! Card COUNTED-LOOP-CONSTANT-FIRST-ITERATION — a `for` loop whose constant
//! integer initialization and constant integer bound statically satisfy its
//! entry condition suppresses the impossible zero-iteration entry exit while
//! preserving the back-edge exit and keeping the zero-iteration exit for
//! every false, non-constant, or ambiguous-signedness/type loop.
//!
//! Uses `__SIZE_TYPE__` for `size_t` so every fixture is LLP64-safe.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = include_str!("fixtures/contracts/resource_kinds_generic.qv");

// Uses `__SIZE_TYPE__` so `size_t` matches both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *k_alloc(size_t size);\n\
void k_free(void *p);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "resource_kinds_generic.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .unwrap()
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent counted-loop first-iteration test: {reason}");
            false
        }
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("these fixtures project partially")
        }
    }
}

fn analyze(body: &str) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome);
    let result = &summary.functions["subject"];
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    )
}

#[test]
fn positive_constant_entry_suppresses_zero_iteration_leak() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        (
            "fq27_for_guarded_lt_2",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (p != 0) { k_free(p); p = 0; } } }",
        ),
        (
            "fq27_for_untested_lt_2",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        (
            "for_le_1",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i <= 1; i++) { k_free(p); p = 0; } }",
        ),
        (
            "for_c99_decl_int",
            "void subject(size_t n) { void *p = k_alloc(n); for (int i = 0; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        (
            "for_c99_decl_size_t",
            "void subject(size_t n) { void *p = k_alloc(n); for (size_t i = 0; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        (
            "for_countdown_gt_0",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 2; i > 0; i--) { k_free(p); p = 0; } }",
        ),
        (
            "for_flipped_bound",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; 2 > i; i++) { k_free(p); p = 0; } }",
        ),
        (
            "for_signed_negative_start",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = -1; i < 2; i++) { k_free(p); p = 0; } }",
        ),
    ] {
        let (status, diagnostics) = analyze(body);
        assert_eq!(status, AnalysisStatus::Safe, "{name}: {diagnostics:?}");
        assert!(diagnostics.is_empty(), "{name}: {diagnostics:?}");
    }
}

#[test]
fn negative_controls_keep_zero_iteration_exit_and_real_leaks() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        // False entry condition: loop runs 0 times -> p really leaks!
        (
            "false_entry_lt",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 2; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        (
            "false_entry_le",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 2; i <= 1; i++) { k_free(p); p = 0; } }",
        ),
        // Non-constant bound: m may be 0 -> p may leak!
        (
            "non_constant_bound",
            "void subject(size_t n, int m) { int i; void *p = k_alloc(n); for (i = 0; i < m; i++) { k_free(p); p = 0; } }",
        ),
        // Non-constant start: start may be >= 2 -> p may leak!
        (
            "non_constant_start",
            "void subject(size_t n, int start) { int i; void *p = k_alloc(n); for (i = start; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        // Unsigned index with negative start: -1 wraps to UINT_MAX, loop runs 0 times -> real leak!
        (
            "unsigned_neg_start",
            "void subject(size_t n) { unsigned int i; void *p = k_alloc(n); for (i = -1; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        // Signed index compared to unsigned literal with negative start: -1 converts to UINT_MAX -> real leak!
        (
            "signed_neg_start_unsigned_bound",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = -1; i < 2U; i++) { k_free(p); p = 0; } }",
        ),
        // Narrow type (signed char): refused fail-closed!
        (
            "narrow_signed_char",
            "void subject(size_t n) { signed char i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        // Comma in init modifying i before condition: i = 0, i = 5 -> runs 0 times -> real leak!
        (
            "comma_init_overwrites_index",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0, i = 5; i < 2; i++) { k_free(p); p = 0; } }",
        ),
        // Break before release on first iteration -> real leak!
        (
            "break_before_release",
            "void subject(size_t n, int c) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (c) break; k_free(p); p = 0; } }",
        ),
        // Continue before release on first iteration -> exits at header with p live -> real leak!
        (
            "continue_before_release",
            "void subject(size_t n, int c) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (c) continue; k_free(p); p = 0; } }",
        ),
    ] {
        let (status, diagnostics) = analyze(body);
        assert_eq!(status, AnalysisStatus::Unsafe, "{name}: {diagnostics:?}");
        assert!(
            diagnostics
                .iter()
                .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
            "{name}: expected Leak diagnostic, got {diagnostics:?}"
        );
    }
    // Volatile index: refused fail-closed as Unknown (rule 11h) and never Safe.
    let (status, diagnostics) = analyze(
        "void subject(size_t n) { volatile int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_free(p); p = 0; } }",
    );
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "volatile_index: {diagnostics:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/counted_loop_first_iteration.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "counted_loop_first_iteration",
        "subject",
        "resource_kinds_generic",
        &verdict_lock::canonical_contracts_sha256(&[("resource_kinds_generic.qv", CONTRACTS)]),
        &[
            (
                "positive_constant_entry_suppresses_zero_iteration_leak",
                positive_constant_entry_suppresses_zero_iteration_leak as fn(),
            ),
            (
                "negative_controls_keep_zero_iteration_exit_and_real_leaks",
                negative_controls_keep_zero_iteration_exit_and_real_leaks as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/counted_loop_first_iteration.verdicts.lock"
    ));
}
