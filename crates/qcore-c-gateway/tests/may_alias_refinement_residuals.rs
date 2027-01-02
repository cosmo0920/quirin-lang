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

//! Card `C02-P-ALIAS-O` — may-alias refinement residuals conformance suite.
//!
//! Pins the exact `BranchOnDistinct` (`if (p != q)` / `if (p == q)`) boundary:
//! - `if (p != q)` refines only the exact tested pointer pair on its distinct
//!   edge and never refines unrelated pairs (e.g. a third formal `r`);
//! - `if (p == q)` never refines on its `then` (equal) edge;
//! - reassigning either pointer after the check (e.g. `q = p;` or `q = r;`)
//!   invalidates distinctness;
//! - a clean `if (p != q) { q_free(p); q_free(q); } else { q_free(p); }` or
//!   `if (p == q) { q_free(p); } else { q_free(p); q_free(q); }` certifies
//!   `Safe`.
//!
//! All fixtures are LLP64-safe (using `__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = include_str!("fixtures/contracts/q_base.qv");

// LLP64/LP64 identical declarations (`__SIZE_TYPE__`, no `long`, no `typedef enum`).
const DECLARATIONS: &str = "\
struct item { __SIZE_TYPE__ len; int tag; }; \
void *q_alloc(void); \
void q_free(void *p); \
void q_observe(void *p);";

fn contracts() -> ResourceContracts {
    let observe_qv = "\
module contract;
extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";
    load_resource_contract_sources(&BTreeMap::from([
        ("q_base.qv".to_owned(), CONTRACTS.to_owned()),
        ("q_observe.qv".to_owned(), observe_qv.to_owned()),
    ]))
    .expect("q_base.qv contract fixture loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent C02-P-ALIAS-O test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS} {body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection summary produced: {other:?}"),
    }
}

fn entry(summary: &LegacyProgramSummary) -> &LegacyFunctionSummary {
    summary.functions.get("w").expect("missing function `w`")
}

/// The `place/peer` may-alias obligations reported for `w`, sorted and deduped.
fn obligations(summary: &LegacyFunctionSummary) -> Vec<String> {
    let mut names = summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } if variable.contains('/') => {
                Some(variable.clone())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    names
}

fn assert_refused(label: &str, body: &str, expected_obligations: &[&str]) {
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: expected non-Safe, got Safe"
    );
    let w = entry(program(&result));
    let actual = obligations(w);
    let expected: Vec<String> = expected_obligations
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    assert_eq!(
        actual, expected,
        "{label}: unexpected may-alias obligations (diagnostics: {:?})",
        w.diagnostics
    );
}

fn assert_safe(label: &str, body: &str) {
    let result = analyze(body);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("{label}: expected Safe, got {result:?}");
    };
    check_legacy_safety_certificate(&certificate)
        .unwrap_or_else(|error| panic!("{label}: certificate recheck failed: {error:?}"));
    let w = entry(&certificate.summary);
    assert!(
        w.diagnostics.is_empty(),
        "{label}: expected zero diagnostics, got {:?}",
        w.diagnostics
    );
}

// --------------------------------------------------------------------------
// Negative fail-closed controls
// --------------------------------------------------------------------------

#[test]
fn negative_unguarded_release_pair_stays_non_safe() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "unguarded q_free(p); q_free(q); on two formals",
        "void w(struct item *p, struct item *q) { q_free(p); q_free(q); }",
        &["q/p"],
    );
}

#[test]
fn negative_equal_edge_release_pair_stays_non_safe() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "releasing both on the p == q edge",
        "void w(struct item *p, struct item *q) \
         { if (p == q) { q_free(p); q_free(q); } else { q_free(p); } }",
        &["q/p"],
    );
}

#[test]
fn negative_unrelated_third_formal_is_not_refined() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "checking p != q does not refine unrelated third formal r",
        "void w(struct item *p, struct item *q, struct item *r) \
         { if (p != q) { q_free(p); q_free(r); } else { q_free(p); } }",
        &["r/p"],
    );
}

#[test]
fn negative_reassignment_to_peer_invalidates_distinctness() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "reassigning q = p after if (p != q) invalidates distinctness",
        "void w(struct item *p, struct item *q) \
         { if (p != q) { q = p; q_free(p); q_free(q); } else { q_free(p); } }",
        &["q/p"],
    );
}

#[test]
fn negative_reassignment_to_third_formal_invalidates_distinctness() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "reassigning q = r after if (p != q) invalidates distinctness",
        "void w(struct item *p, struct item *q, struct item *r) \
         { if (p != q) { q = r; q_free(p); q_free(q); } else { q_free(p); } }",
        &["q/p"],
    );
}

// --------------------------------------------------------------------------
// Positive controls
// --------------------------------------------------------------------------

#[test]
fn positive_guarded_ne_release_pair_certifies_safe() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "guarded by p != q",
        "void w(struct item *p, struct item *q) \
         { if (p != q) { q_free(p); q_observe(q); } else { q_free(p); } }",
    );
}

#[test]
fn positive_guarded_eq_else_release_pair_certifies_safe() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "guarded by p == q with release+observe on else edge",
        "void w(struct item *p, struct item *q) \
         { if (p == q) { q_free(p); } else { q_free(p); q_observe(q); } }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/may_alias_refinement_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "may_alias_refinement_residuals",
        "w",
        "may_alias_refinement_residuals",
        &verdict_lock::canonical_contracts_sha256(&[("q_base.qv", CONTRACTS)]),
        &[
            (
                "negative_unguarded_release_pair_stays_non_safe",
                negative_unguarded_release_pair_stays_non_safe as fn(),
            ),
            (
                "negative_equal_edge_release_pair_stays_non_safe",
                negative_equal_edge_release_pair_stays_non_safe as fn(),
            ),
            (
                "negative_unrelated_third_formal_is_not_refined",
                negative_unrelated_third_formal_is_not_refined as fn(),
            ),
            (
                "negative_reassignment_to_peer_invalidates_distinctness",
                negative_reassignment_to_peer_invalidates_distinctness as fn(),
            ),
            (
                "negative_reassignment_to_third_formal_invalidates_distinctness",
                negative_reassignment_to_third_formal_invalidates_distinctness as fn(),
            ),
            (
                "positive_guarded_ne_release_pair_certifies_safe",
                positive_guarded_ne_release_pair_certifies_safe as fn(),
            ),
            (
                "positive_guarded_eq_else_release_pair_certifies_safe",
                positive_guarded_eq_else_release_pair_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/may_alias_refinement_residuals.verdicts.lock"
    ));
}
