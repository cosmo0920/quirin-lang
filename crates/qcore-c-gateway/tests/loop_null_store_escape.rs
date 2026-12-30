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

//! Card LOOP-NULL-STORE-ESCAPE — a null store after a null-accepting
//! consumption (`Consumed { nullable: true }`) inside a loop reaches the back
//! edge: the next iteration's null-accepting consumption through the stored
//! name is a no-op on the paths where the object is already consumed
//! (`ESCAPED`), and no longer reports a custody conflict
//! (`legacy_released_binding::release_status`,
//! `QCore.ReleasedBindingCorrelation.releaseStrips`).
//!
//! Every fixture runs the real Clang-backed gateway over a synthetic `k_*`
//! surface (`k_alloc` returns a nullable owned pointer, `k_take` consumes a
//! nullable one, `k_take_nonnull` consumes a non-null one). `Safe` here is
//! `Safe` over synthetic trusted test assumptions and promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe: uses `__SIZE_TYPE__` so `size_t` matches `usize` on Linux and Windows.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *k_alloc(size_t size); \
void k_take(void *p); \
void k_take_nonnull(void *p);\n";

const CONTRACTS: &str = r#"
module contract;

extern fn k_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn k_take(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nullable);
    ensures normal resource_return_none();
};

extern fn k_take_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "loop_null_store_escape.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent loop null-store escape test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn custody_conflicts(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::CustodyConflict { .. }))
            .count()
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
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

/// Positive cases: a null-accepting consumption followed by a null store of
/// the same name inside a loop no longer reports a custody conflict on the
/// back edge or trailing consumption.
#[test]
fn a_null_store_after_a_nullable_consumption_reaches_the_back_edge() {
    if !clang_available() {
        return;
    }
    let safe_cases = [
        (
            "straight_line_consume",
            "void subject(size_t n) { void *p = k_alloc(n); k_take(p); }",
        ),
        (
            "straight_line_store_then_guarded",
            "void subject(size_t n) { void *p = k_alloc(n); k_take(p); p = 0; if (p != 0) k_take(p); }",
        ),
        (
            "while_tested_store",
            "void subject(size_t n) { void *p = k_alloc(n); while (p != 0) { k_take(p); p = 0; } }",
        ),
        (
            "while_truth_store",
            "void subject(size_t n) { void *p = k_alloc(n); while (p) { k_take(p); p = (void *)0; } }",
        ),
        (
            "do_untested_store",
            "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { k_take(p); p = 0; i++; } while (i < 2); }",
        ),
        (
            "do_guarded_store",
            "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { if (p != 0) { k_take(p); p = 0; } i++; } while (i < 2); }",
        ),
        (
            "for_untested_store_then_consume",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_take(p); p = 0; } k_take(p); }",
        ),
        (
            "for_guarded_store_then_consume",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (p != 0) { k_take(p); p = 0; } } k_take(p); }",
        ),
    ];
    for (name, body) in safe_cases {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{name}: {run:?}");
        assert!(run.diagnostics.is_empty(), "{name}: {run:?}");
    }

    // `for` without trailing consumption: both back-edge null-store stripping
    // (LOOP-NULL-STORE-ESCAPE) and constant-entry first-iteration suppression
    // (COUNTED-LOOP-CONSTANT-FIRST-ITERATION) discharge the loop to `Safe`.
    for (name, body) in [
        (
            "for_untested_store",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_take(p); p = 0; } }",
        ),
        (
            "for_guarded_store",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (p != 0) { k_take(p); p = 0; } } }",
        ),
    ] {
        let run = analyze(body);
        assert_eq!(run.custody_conflicts(), 0, "{name}: {run:?}");
        assert_eq!(run.status, AnalysisStatus::Safe, "{name}: {run:?}");
        assert!(run.diagnostics.is_empty(), "{name}: {run:?}");
    }
}

/// Negative controls: missing null store, conditional store, alias
/// consumption, straight-line double consumption, non-null binding without
/// store, and non-nullable consumption contract must all remain caught or
/// refused (never Safe).
#[test]
fn double_consumption_and_non_nullable_contracts_stay_refused_or_caught() {
    if !clang_available() {
        return;
    }
    let conflict_cases = [
        (
            "straight_line_double_consume",
            "void subject(size_t n) { void *p = k_alloc(n); k_take(p); k_take(p); }",
        ),
        (
            "do_no_store",
            "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { k_take(p); i++; } while (i < 2); }",
        ),
        (
            "for_no_store",
            "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_take(p); } }",
        ),
        (
            "do_conditional_store",
            "void subject(size_t n, int c) { int i = 0; void *p = k_alloc(n); do { k_take(p); if (c) p = 0; i++; } while (i < 2); }",
        ),
        (
            "do_alias_consume",
            "void subject(size_t n) { int i = 0; void *p = k_alloc(n); void *q = p; do { k_take(q); p = 0; i++; } while (i < 2); }",
        ),
        (
            "for_store_then_alias_consume",
            "void subject(size_t n) { int i; void *p = k_alloc(n); void *q = p; for (i = 0; i < 2; i++) { k_take(p); p = 0; } k_take(q); }",
        ),
        (
            "do_non_null_no_store",
            "void subject(size_t n) { int i = 0; void *p = k_alloc(n); if (!p) return; do { k_take(p); i++; } while (i < 2); }",
        ),
    ];
    for (name, body) in conflict_cases {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{name}: {run:?}");
        assert_eq!(run.custody_conflicts(), 1, "{name}: {run:?}");
    }

    // Non-nullable consumption contract (`Consumed { nullable: false }`):
    // must be refused (Unknown, never Safe) even with a back-edge null store.
    let nonnull_cases = [
        (
            "do_non_null_contract_store",
            "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { k_take_nonnull(p); p = 0; i++; } while (i < 2); }",
        ),
        (
            "for_non_null_contract_store_after_guard",
            "void subject(size_t n) { int i; void *p = k_alloc(n); if (!p) return; for (i = 0; i < 2; i++) { k_take_nonnull(p); p = 0; } }",
        ),
    ];
    for (name, body) in nonnull_cases {
        let run = analyze(body);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{name}: {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/loop_null_store_escape.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "loop_null_store_escape",
        "subject",
        "loop_null_store_escape",
        &verdict_lock::canonical_contracts_sha256(&[("loop_null_store_escape.qcore", CONTRACTS)]),
        &[
            (
                "a_null_store_after_a_nullable_consumption_reaches_the_back_edge",
                a_null_store_after_a_nullable_consumption_reaches_the_back_edge as fn(),
            ),
            (
                "double_consumption_and_non_nullable_contracts_stay_refused_or_caught",
                double_consumption_and_non_nullable_contracts_stay_refused_or_caught as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/loop_null_store_escape.verdicts.lock"));
}
