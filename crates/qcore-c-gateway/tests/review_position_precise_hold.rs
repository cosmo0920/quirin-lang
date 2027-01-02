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

//! Card `W45-REVIEW-POSITION-PRECISE-HOLD`:
//! a clause-level `resource_review_pending(...)` marker withholds its entire
//! declaration fail-closed and holds **every** call site of that callee — even
//! when the caller does not exercise the marked position (e.g., a scalar
//! `resource_borrowed(n)` passed a literal `0`, a `resource_return_none()`
//! clause, or an auxiliary pointer `resource_borrowed(aux)` passed `NULL`).
//!
//! Negative fail-closed controls verify:
//! 1. Deferring a non-load-bearing scalar `resource_borrowed(n)` clause holds
//!    every call site of that callee (stays non-`Safe`, never `Safe`).
//! 2. Deferring a `resource_return_none()` clause holds every call site.
//! 3. Deferring an auxiliary pointer `resource_borrowed(aux)` clause holds a
//!    call site passing `((void *)0)` at `aux` (no tracked identity at the
//!    marked position).
//! 4. Deferring a clause holds multiple distinct callers across the same
//!    translation unit uniformly (no call site leaks to `Safe`).
//! 5. Deferring a clause on a caller with a would-be double release or leak
//!    accuses nothing (`Unknown`, never `Safe` and never `Unsafe`).
//! 6. Combining a `quant variant { ... };` block with a review marker is
//!    rejected fail-closed at contract load time.
//! 7. Under the full Clang-backed `analyze_unrestricted_c11` route, a deferred
//!    non-load-bearing clause stays non-`Safe` (`Unknown` / `Pending`, never
//!    `Safe`).
//!
//! Positive controls verify that removing the review marker from the exact
//! same `.qv` contract certifies `Safe` across both the token-stream and full
//! Clang-backed routes, and that the emitted safety certificate rechecks.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult,
    analyze_legacy_c_translation_unit, check_legacy_safety_certificate, held_call,
    hold_description,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
void *rp_open(int bytes);
void rp_close(void *h, int flags);
void rp_close_aux(void *h, void *aux, int flags);
";

const BARE_CONTRACTS: &str = "\
module contract;

extern fn rp_open(bytes: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_owned(nullable);
};

extern fn rp_close(h: ptr<mut, u8>, flags: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};

extern fn rp_close_aux(h: ptr<mut, u8>, aux: ptr<mut, u8>, flags: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(aux);
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};
";

const CALLER_BALANCED: &str = "\
void w_balanced(void) {
    void *h;
    h = rp_open(32);
    if (!h) {
        return;
    }
    rp_close(h, 0);
}
";

const CALLER_NULL_AUX: &str = "\
void w_null_aux(void) {
    void *h;
    void *aux;
    h = rp_open(32);
    if (!h) {
        return;
    }
    aux = 0;
    rp_close_aux(h, aux, 0);
}
";

const CALLERS_TWO_SITES: &str = "\
void w_first(void) {
    void *h;
    h = rp_open(16);
    if (!h) {
        return;
    }
    rp_close(h, 0);
}

void w_second(int mode) {
    void *h;
    h = rp_open(64);
    if (!h) {
        return;
    }
    rp_close(h, mode);
}
";

const CALLER_DOUBLE_CLOSE: &str = "\
void w_double(void) {
    void *h;
    h = rp_open(32);
    if (!h) {
        return;
    }
    rp_close(h, 0);
    rp_close(h, 0);
}
";

fn load_qv(text: &str) -> ResourceContracts {
    let files = BTreeMap::from([(
        "review_position_precise_hold.qv".to_owned(),
        text.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic .qv contracts load")
}

fn with_deferred_clause(base: &str, clause: &str) -> String {
    assert!(
        base.contains(clause),
        "expected clause `{clause}` in base contract"
    );
    let inner = clause
        .strip_prefix("ensures normal ")
        .and_then(|rest| rest.strip_suffix(';'))
        .expect("ensures normal clause");
    let wrapped = format!("ensures normal resource_review_pending({inner}, \"position review\");");
    base.replacen(clause, &wrapped, 1)
}

fn analyze_unit(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    let source = format!("{DECLARATIONS}{body}");
    analyze_legacy_c_translation_unit(&source, entry, contracts)
        .expect("synthetic C unit tokenizes")
}

fn function_summary<'a>(
    summary: &'a LegacyProgramSummary,
    name: &str,
) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .expect("target function present in summary")
}

fn held_callees(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                held_call(description).map(str::to_owned)
            }
            _ => None,
        })
        .collect()
}

fn unsupported_descriptions(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn deferred_non_load_bearing_scalar_and_return_clauses_hold_call_site() {
    for clause in [
        "ensures normal resource_borrowed(flags);",
        "ensures normal resource_return_none();",
    ] {
        let contracts = load_qv(&with_deferred_clause(BARE_CONTRACTS, clause));
        assert!(
            contracts.pending_review().contains_key("rp_close"),
            "rp_close must be withheld in pending_review for `{clause}`"
        );
        let summary = analyze_unit(CALLER_BALANCED, "w_balanced", &contracts);
        let w = function_summary(&summary, "w_balanced");
        assert_ne!(
            w.status,
            AnalysisStatus::Safe,
            "deferred clause `{clause}` must never certify Safe"
        );
        assert_eq!(w.status, AnalysisStatus::Pending, "{clause}");
        assert_eq!(held_callees(w), vec!["rp_close"], "{clause}");
        assert!(
            unsupported_descriptions(w).contains(&hold_description("rp_close")),
            "expected review hold diagnostic for `{clause}`"
        );
    }
}

#[test]
fn deferred_auxiliary_pointer_clause_holds_call_site_passing_null() {
    let contracts = load_qv(&with_deferred_clause(
        BARE_CONTRACTS,
        "ensures normal resource_borrowed(aux);",
    ));
    assert!(contracts.pending_review().contains_key("rp_close_aux"));

    let summary = analyze_unit(CALLER_NULL_AUX, "w_null_aux", &contracts);
    let w = function_summary(&summary, "w_null_aux");
    assert_ne!(
        w.status,
        AnalysisStatus::Safe,
        "passing NULL at the deferred position must still hold the call site"
    );
    assert_eq!(w.status, AnalysisStatus::Pending);
    assert_eq!(held_callees(w), vec!["rp_close_aux"]);
    assert!(unsupported_descriptions(w).contains(&hold_description("rp_close_aux")));
}

#[test]
fn deferred_clause_holds_every_call_site_across_multiple_callers() {
    let contracts = load_qv(&with_deferred_clause(
        BARE_CONTRACTS,
        "ensures normal resource_borrowed(flags);",
    ));
    for entry in ["w_first", "w_second"] {
        let summary = analyze_unit(CALLERS_TWO_SITES, entry, &contracts);
        let f = function_summary(&summary, entry);
        assert_ne!(
            f.status,
            AnalysisStatus::Safe,
            "caller `{entry}` must stay non-Safe while rp_close carries a review marker"
        );
        assert_eq!(f.status, AnalysisStatus::Pending, "{entry}");
        assert_eq!(held_callees(f), vec!["rp_close"], "{entry}");
    }
}

#[test]
fn deferred_clause_on_double_close_stays_unknown_and_never_accuses() {
    let bare = load_qv(BARE_CONTRACTS);
    assert_eq!(
        function_summary(
            &analyze_unit(CALLER_DOUBLE_CLOSE, "w_double", &bare),
            "w_double"
        )
        .status,
        AnalysisStatus::Unsafe,
        "bare contract must diagnose the double close"
    );

    let held = load_qv(&with_deferred_clause(
        BARE_CONTRACTS,
        "ensures normal resource_borrowed(flags);",
    ));
    let summary = analyze_unit(CALLER_DOUBLE_CLOSE, "w_double", &held);
    let w = function_summary(&summary, "w_double");
    assert_eq!(w.status, AnalysisStatus::Unknown);
    assert_ne!(w.status, AnalysisStatus::Safe);
    assert_ne!(w.status, AnalysisStatus::Unsafe);
    assert!(!held_callees(w).is_empty());
    assert!(
        w.diagnostics.iter().all(|diagnostic| matches!(
            diagnostic.kind,
            LegacyDiagnosticKind::Unsupported { .. } | LegacyDiagnosticKind::UnknownAlias { .. }
        )),
        "held call must not allege a violation: {:?}",
        w.diagnostics
    );
}

#[test]
fn quant_variant_with_review_marker_is_rejected_fail_closed() {
    let contract_level = "\
module contract;

extern fn rp_qv(item: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_review_pending(\"pending quant variant review\");
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries none;
        on_return(ne, 0) carries custody(item);
    };
};
";
    let clause_level = "\
module contract;

extern fn rp_qv(item: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_review_pending(resource_return_none(), \"pending return clause\");
    quant variant {
        on_return(eq, 0) carries none;
        on_return(ne, 0) carries custody(item);
    };
};
";
    for (label, text) in [
        ("contract-level", contract_level),
        ("clause-level", clause_level),
    ] {
        let files = BTreeMap::from([("quant_variant_review.qv".to_owned(), text.to_owned())]);
        let err = load_resource_contract_sources(&files)
            .expect_err("quant variant combined with a review marker must be rejected fail-closed");
        assert!(
            err.contains("review marker"),
            "{label}: unexpected rejection message: {err}"
        );
    }
}

#[test]
fn clearing_review_markers_certifies_safe_on_all_positive_controls() {
    let bare = load_qv(BARE_CONTRACTS);
    assert!(bare.pending_review().is_empty());

    for (body, entry) in [
        (CALLER_BALANCED, "w_balanced"),
        (CALLER_NULL_AUX, "w_null_aux"),
        (CALLERS_TWO_SITES, "w_first"),
        (CALLERS_TWO_SITES, "w_second"),
    ] {
        let summary = analyze_unit(body, entry, &bare);
        let f = function_summary(&summary, entry);
        assert_eq!(
            f.status,
            AnalysisStatus::Safe,
            "unmarked positive control `{entry}` must certify Safe: {:?}",
            f.diagnostics
        );
        assert!(
            f.diagnostics.is_empty(),
            "positive control `{entry}` should have no diagnostics: {:?}",
            f.diagnostics
        );
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[test]
fn clang_unrestricted_route_holds_deferred_clause_and_certifies_unmarked_control() {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}{CALLER_BALANCED}");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };

    // Negative control: deferred non-load-bearing scalar clause holds the call site.
    let deferred = load_qv(&with_deferred_clause(
        BARE_CONTRACTS,
        "ensures normal resource_borrowed(flags);",
    ));
    let held_result =
        verdict_lock::analyze_recorded_c11(&unit, "w_balanced", &deferred, "contracts: deferred")
            .expect("Clang analyzes held unit");
    assert!(
        !matches!(held_result, UnrestrictedLegacyResult::Safe(_)),
        "Clang route must never certify Safe while a clause review marker is active: {held_result:?}"
    );

    // Positive control: unmarked contract certifies Safe and rechecks its certificate.
    let bare = load_qv(BARE_CONTRACTS);
    let safe_result =
        verdict_lock::analyze_recorded_c11(&unit, "w_balanced", &bare, "contracts: bare")
            .expect("Clang analyzes unmarked unit");
    match safe_result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("positive control certificate must recheck");
        }
        other => panic!("unmarked positive control must certify Safe via Clang: {other:?}"),
    }
}

/// Every case above, replayed and pinned by
/// `locks/review_position_precise_hold.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "review_position_precise_hold",
        "w_balanced",
        "review_position_precise_hold",
        &verdict_lock::canonical_contracts_sha256(&[(
            "review_position_precise_hold.qv",
            BARE_CONTRACTS,
        )]),
        &[
            (
                "deferred_non_load_bearing_scalar_and_return_clauses_hold_call_site",
                deferred_non_load_bearing_scalar_and_return_clauses_hold_call_site as fn(),
            ),
            (
                "deferred_auxiliary_pointer_clause_holds_call_site_passing_null",
                deferred_auxiliary_pointer_clause_holds_call_site_passing_null as fn(),
            ),
            (
                "deferred_clause_holds_every_call_site_across_multiple_callers",
                deferred_clause_holds_every_call_site_across_multiple_callers as fn(),
            ),
            (
                "deferred_clause_on_double_close_stays_unknown_and_never_accuses",
                deferred_clause_on_double_close_stays_unknown_and_never_accuses as fn(),
            ),
            (
                "quant_variant_with_review_marker_is_rejected_fail_closed",
                quant_variant_with_review_marker_is_rejected_fail_closed as fn(),
            ),
            (
                "clearing_review_markers_certifies_safe_on_all_positive_controls",
                clearing_review_markers_certifies_safe_on_all_positive_controls as fn(),
            ),
            (
                "clang_unrestricted_route_holds_deferred_clause_and_certifies_unmarked_control",
                clang_unrestricted_route_holds_deferred_clause_and_certifies_unmarked_control
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/review_position_precise_hold.verdicts.lock"
    ));
}
