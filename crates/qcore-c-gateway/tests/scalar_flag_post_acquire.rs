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

//! Card SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE — post-acquisition non-zero
//! scalar-flag correlation (`update_nonzero_scalar_flags`).
//!
//! When a non-address-taken, non-volatile automatic scalar flag is assigned a
//! known non-zero constant after a resource acquisition on the same path
//! (`h = k_alloc(8); found = 1; break; ... if (found) k_free(h);`), the flag
//! is soundly correlated with every site already live at that node. Joins
//! intersect across live paths, and any zero, non-constant, or poisoning write
//! clears the flag.
//!
//! Every fixture runs the real Clang-backed gateway over the synthetic `k_*`
//! surface (`fixtures/contracts/resource_kinds_generic.qv`). `size_t` is
//! spelled `__SIZE_TYPE__` so the text reads the same under LLP64. `Safe`
//! here is `Safe` over synthetic trusted test assumptions and promotes
//! nothing.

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

// `size_t` through `__SIZE_TYPE__`: the same text under LP64 and LLP64.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *k_alloc(size_t size); void k_free(void *p);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "resource_kinds_generic.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent scalar-flag post-acquire test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    lines: Vec<(usize, LegacyDiagnosticKind)>,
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

fn analyze(body: &str) -> Run {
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
    let result = &summary_of(&outcome).functions["subject"];
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    Run {
        status: result.status,
        lines: result
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.line, diagnostic.kind.clone()))
            .collect(),
    }
}

#[test]
fn post_acquire_nonzero_flag_writes_prove_safe() {
    if !clang_available() {
        return;
    }
    let safe_cases: [(&str, &str); 5] = [
        (
            "acquire_before_flag_write_loop_break",
            "void subject(unsigned int n) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; break; } } if (found) k_free(h); }",
        ),
        (
            "acquire_before_nonzero_non_one_flag_write",
            "void subject(unsigned int n) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 7; break; } } if (found) k_free(h); }",
        ),
        (
            "acquire_before_flag_write_negated_guard_return",
            "void subject(unsigned int n) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; break; } } if (!found) return; k_free(h); }",
        ),
        (
            "acquire_before_flag_write_branch_merge",
            "void subject(int c) { int found = 0; void *h = 0; if (c) { h = k_alloc(8); found = 1; } if (found) k_free(h); }",
        ),
        (
            "acquire_before_flag_write_else_releases",
            "void subject(int n, int c) { int found = 0; void *h = 0; if (n == 2) { h = k_alloc(8); if (c) { found = 1; } else { k_free(h); return; } } if (found) k_free(h); }",
        ),
    ];

    for (name, body) in safe_cases {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{name}: {run:?}");
        assert!(run.lines.is_empty(), "{name}: {run:?}");
    }
}

#[test]
fn conditional_reset_unknown_and_real_leaks_stay_unsafe() {
    if !clang_available() {
        return;
    }
    let unsafe_cases: [(&str, &str); 7] = [
        (
            "conditional_flag_write_after_acquire_leaks",
            "void subject(unsigned int n, int c) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); if (c) found = 1; break; } } if (found) k_free(h); }",
        ),
        (
            "missing_flag_write_after_acquire_leaks",
            "void subject(unsigned int n) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); break; } } if (found) k_free(h); }",
        ),
        (
            "flag_reset_to_zero_after_write_leaks",
            "void subject(unsigned int n) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; found = 0; break; } } if (found) k_free(h); }",
        ),
        (
            "flag_conditionally_reset_after_write_leaks",
            "void subject(unsigned int n, int c) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; if (c) found = 0; break; } } if (found) k_free(h); }",
        ),
        (
            "flag_overwritten_with_unknown_after_write_leaks",
            "void subject(unsigned int n, int ext) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; found = ext; break; } } if (found) k_free(h); }",
        ),
        (
            "real_leak_without_free_on_found_branch",
            "void subject(unsigned int n) { int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; break; } } if (!found) return; }",
        ),
        (
            "address_taken_flag_not_correlated_leaks",
            "void subject(unsigned int n) { int found = 0; int *fp = &found; (void)fp; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; break; } } if (found) k_free(h); }",
        ),
    ];

    for (name, body) in unsafe_cases {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{name}: {run:?}");
        assert!(
            run.lines
                .iter()
                .any(|(_, kind)| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
            "{name}: {run:?}"
        );
    }

    // Rule 11h refuses custody decisions on a volatile read fail-closed (`Unknown`).
    let volatile_run = analyze(
        "void subject(unsigned int n) { volatile int found = 0; void *h = 0; for (; n > 0; n--) { if (n == 2) { h = k_alloc(8); found = 1; break; } } if (found) k_free(h); }",
    );
    assert_eq!(
        volatile_run.status,
        AnalysisStatus::Unknown,
        "volatile_flag_not_correlated_refuses_fail_closed: {volatile_run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/scalar_flag_post_acquire.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "scalar_flag_post_acquire",
        "subject",
        "resource_kinds_generic",
        &verdict_lock::canonical_contracts_sha256(&[("resource_kinds_generic.qcore", CONTRACTS)]),
        &[
            (
                "post_acquire_nonzero_flag_writes_prove_safe",
                post_acquire_nonzero_flag_writes_prove_safe as fn(),
            ),
            (
                "conditional_reset_unknown_and_real_leaks_stay_unsafe",
                conditional_reset_unknown_and_real_leaks_stay_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/scalar_flag_post_acquire.verdicts.lock"));
}
