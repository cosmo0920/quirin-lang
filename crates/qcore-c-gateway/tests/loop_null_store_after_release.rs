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

//! Card LOOP-NULL-STORE-AFTER-RELEASE — a null store after a release inside
//! a loop reaches the back edge: the next iteration's null-accepting release
//! through the stored name is a no-op on the paths where the object is
//! already released, and is no longer accused as a double release
//! (`legacy_released_binding::release_status`,
//! `QCore.ReleasedBindingCorrelation.releaseStrips`).
//!
//! Every fixture runs the real Clang-backed gateway over the synthetic `k_*`
//! surface (`fixtures/contracts/resource_kinds_generic.qv`: `k_alloc` returns
//! a nullable owned pointer, `k_free` releases a nullable one). `Safe` here is
//! `Safe` over synthetic trusted test assumptions and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = include_str!("fixtures/contracts/resource_kinds_generic.qv");

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
void *k_alloc(size_t size); void k_free(void *p); \
void *k_dlopen(const char *path); int k_dlclose(void *handle);\n";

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
            eprintln!("skipping Clang-dependent loop null-store test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
    lines: Vec<(usize, LegacyDiagnosticKind)>,
}

impl Run {
    /// `<kind>@<line>`, the row's diagnostics in a stable spelling.
    fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .lines
            .iter()
            .map(|(line, kind)| format!("{kind:?}@{line}"))
            .collect();
        keys.sort();
        keys
    }

    fn double_releases(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. }))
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

fn source_of(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n")
}

fn analyze(body: &str) -> Run {
    let source = source_of(body);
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
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
        lines: result
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.line, diagnostic.kind.clone()))
            .collect(),
    }
}

/// `(name, body)`: every fixture of the suite. The leading rows are the
/// follow-up's own shapes and the shapes the change decides; the trailing
/// rows are controls whose accusation or refusal must stay.
const CASES: [(&str, &str); 16] = [
    // The follow-up's `while` form: decided by the non-null edge's
    // refinement (`refine_non_null`) since `fdb042981`, before this card.
    (
        "while_tested_store",
        "void subject(size_t n) { void *p = k_alloc(n); while (p != 0) { k_free(p); p = 0; } }",
    ),
    (
        "while_truth_store",
        "void subject(size_t n) { void *p = k_alloc(n); while (p) { k_free(p); p = (void *)0; } }",
    ),
    // The straight-line twin the follow-up compares against.
    (
        "straight_line_store",
        "void subject(size_t n) { void *p = k_alloc(n); k_free(p); p = 0; if (p != 0) k_free(p); }",
    ),
    // The follow-up's `for` form: no double release; the leak left is the
    // zero-iteration exit (COUNTED-LOOP-CONSTANT-FIRST-ITERATION).
    (
        "for_guarded_store",
        "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (p != 0) { k_free(p); p = 0; } } }",
    ),
    // An untested release then a null store: the next iteration releases
    // null. Accused as a double release before this card.
    (
        "for_untested_store",
        "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_free(p); p = 0; } }",
    ),
    (
        "for_untested_store_then_release",
        "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_free(p); p = 0; } k_free(p); }",
    ),
    (
        "for_guarded_store_then_release",
        "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { if (p != 0) { k_free(p); p = 0; } } k_free(p); }",
    ),
    (
        "do_untested_store",
        "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { k_free(p); p = 0; i++; } while (i < 2); }",
    ),
    (
        "do_guarded_store",
        "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { if (p != 0) { k_free(p); p = 0; } i++; } while (i < 2); }",
    ),
    // Controls. No store: the second iteration releases the object again.
    (
        "for_no_store",
        "void subject(size_t n) { int i; void *p = k_alloc(n); for (i = 0; i < 2; i++) { k_free(p); } }",
    ),
    (
        "do_no_store",
        "void subject(size_t n) { int i = 0; void *p = k_alloc(n); do { k_free(p); i++; } while (i < 2); }",
    ),
    // A store on some paths only: the path without it releases again.
    (
        "do_conditional_store",
        "void subject(size_t n, int c) { int i = 0; void *p = k_alloc(n); do { k_free(p); if (c) p = 0; i++; } while (i < 2); }",
    ),
    // The released name is not the stored name: `q` still designates it.
    (
        "do_alias_release",
        "void subject(size_t n) { int i = 0; void *p = k_alloc(n); void *q = p; do { k_free(q); p = 0; i++; } while (i < 2); }",
    ),
    (
        "for_store_then_alias_release",
        "void subject(size_t n) { int i; void *p = k_alloc(n); void *q = p; for (i = 0; i < 2; i++) { k_free(p); p = 0; } k_free(q); }",
    ),
    // A pointer that is never null releases the object twice.
    (
        "do_non_null_no_store",
        "void subject(size_t n) { int i = 0; void *p = k_alloc(n); if (!p) return; do { k_free(p); i++; } while (i < 2); }",
    ),
    // A release whose contract refuses null keeps its refusal: the reading
    // applies to null-accepting releases only.
    (
        "do_non_null_contract_store",
        "void subject(const char *s) { int i = 0; void *h = k_dlopen(s); do { k_dlclose(h); h = 0; i++; } while (i < 2); }",
    ),
];

fn rows() -> BTreeMap<&'static str, Run> {
    CASES
        .iter()
        .map(|(name, body)| (*name, analyze(body)))
        .collect()
}

fn status_name(status: AnalysisStatus) -> &'static str {
    match status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Unknown => "Unknown",
        AnalysisStatus::Pending => "Pending",
    }
}

/// A release then a null store of the same name inside a loop: the next
/// iteration's release is not accused, whether the loop tests the name or
/// not.
#[test]
fn a_null_store_after_a_release_reaches_the_back_edge() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "while_tested_store",
        "while_truth_store",
        "straight_line_store",
        "for_untested_store_then_release",
        "for_guarded_store_then_release",
        "do_untested_store",
        "do_guarded_store",
    ] {
        let run = &rows[name];
        assert_eq!(run.status, AnalysisStatus::Safe, "{name}: {run:?}");
        assert!(run.diagnostics.is_empty(), "{name}: {run:?}");
    }
    // The follow-up's `for` forms: no double release; the one leak is the
    // loop's zero-iteration exit (line 0, the function's end), which a
    // trailing release or a `do` loop removes above.
    for name in ["for_guarded_store", "for_untested_store"] {
        let run = &rows[name];
        assert_eq!(run.double_releases(), 0, "{name}: {run:?}");
        assert_eq!(
            run.keys(),
            ["Leak { acquisition_line: 2 }@0"],
            "{name}: {run:?}"
        );
    }
}

/// Every shape where some path releases the object a second time keeps its
/// accusation; a non-null contract keeps its refusal and is never Safe.
#[test]
fn a_second_release_of_the_object_is_still_accused() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "for_no_store",
        "do_no_store",
        "do_conditional_store",
        "do_alias_release",
        "for_store_then_alias_release",
        "do_non_null_no_store",
    ] {
        let run = &rows[name];
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{name}: {run:?}");
        assert_eq!(run.double_releases(), 1, "{name}: {run:?}");
    }
    let run = &rows["do_non_null_contract_store"];
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// The fixture rows' verdicts, pinned by
/// `locks/loop_null_store_after_release.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("resource_kinds_generic.qcore", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("loop_null_store_after_release");
    let rows = rows();
    for (name, body) in CASES {
        let run = &rows[name];
        session.record(
            name,
            "subject",
            "resource_kinds_generic",
            &contracts_sha,
            &source_of(body),
            status_name(run.status),
            run.keys(),
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!(
        "locks/loop_null_store_after_release.verdicts.lock"
    ));
}
