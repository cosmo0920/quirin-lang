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

//! Card `W45-REVIEW-HELD-DIAGNOSTIC-CATEGORY` boundary conformance suite:
//! a call whose declared contract (or any single clause of it) is withheld
//! awaiting human review (`resource_review_pending`) is consistently reported
//! under `LegacyDiagnosticKind::Unsupported` with held-call attribution
//! (`awaiting-human-review`), published under `UnrestrictedLegacyResult::Unknown`
//! (never silently dropped, never promoted to `Safe`, never falsely accusing a
//! custody violation), whereas the same contracted callee without a review hold
//! emits no diagnostics and certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Standalone contract-level review-held call (`k_noop()`) emits
//!      `LegacyDiagnosticKind::Unsupported` with exact held-call attribution,
//!      publishes as `UnrestrictedLegacyResult::Unknown` (`Pending`, non-`Safe`),
//!      and classifies the unit reason as `ReasonCategory::AwaitingHumanReview`.
//!   2. Review-held call alongside a live tracked allocation — both balanced
//!      release (`k_close`, contract-level and clause-level held) and borrowed
//!      inspection followed by `q_free` (`k_inspect`, contract-level held) —
//!      emits `LegacyDiagnosticKind::Unsupported` with held-call attribution,
//!      publishes as `UnrestrictedLegacyResult::Unknown` (non-`Safe`), and
//!      alleges no violation.
//!   3. Review-held call alongside an unreleased live tracked allocation
//!      (`q_alloc()` + `k_inspect(p)` without `q_free`) emits
//!      `LegacyDiagnosticKind::Unsupported` with held-call attribution and
//!      yields `AnalysisStatus::Unknown` (never `Pending`, never `Safe`, never
//!      `Unsafe`).
//!   4. Review-held call alongside a live tracked allocation and an
//!      uncontracted helper call (`unmodeled_ext()`) yields
//!      `AnalysisStatus::Unknown` and retains both `Unsupported` diagnostics
//!      without dropping held-call attribution.
//! - Positive controls:
//!   5. The same standalone callee (`k_noop()`) without a review hold emits no
//!   diagnostics and certifies `Safe` with certificate recheck.
//!   6. The same callees alongside a live tracked allocation (`k_close` and
//!   `k_inspect` + `q_free`) without a review hold emit no diagnostics and
//!   certify `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate, held_call, hold_description,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::reason::ReasonCategory;
use qcore_schemas::verdict::Verdict;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
void k_noop(void);
void k_inspect(void *p);
void k_close(void *p, int flags);
void unmodeled_ext(void);
";

const BASE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn k_noop() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn k_inspect(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn k_close(p: ptr<mut, u8>, flags: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};
";

fn load_contracts(text: &str) -> ResourceContracts {
    let files = BTreeMap::from([(
        "review_held_diagnostic_category.qv".to_owned(),
        text.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
}

fn contract_level_held(callee: &str) -> ResourceContracts {
    let marker = format!("extern fn {callee}(");
    let start = BASE_CONTRACTS_TEXT
        .find(&marker)
        .unwrap_or_else(|| panic!("callee `{callee}` declared in base contracts"));
    let selector = "    requires resource_contract_v1;\n";
    let insert_at = BASE_CONTRACTS_TEXT[start..]
        .find(selector)
        .map(|offset| start + offset + selector.len())
        .expect("contract selector present");
    let mut text = BASE_CONTRACTS_TEXT.to_owned();
    text.insert_str(
        insert_at,
        "    requires resource_review_pending(\"held for diagnostic category conformance\");\n",
    );
    let contracts = load_contracts(&text);
    assert!(
        contracts.pending_review().contains_key(callee),
        "`{callee}` must be recorded in pending_review"
    );
    contracts
}

fn clause_level_held_k_close() -> ResourceContracts {
    let target = "    ensures normal resource_released(p, nonnull);";
    assert!(BASE_CONTRACTS_TEXT.contains(target));
    // Replace only k_close's release clause (the second occurrence after q_free).
    let k_close_start = BASE_CONTRACTS_TEXT
        .find("extern fn k_close(")
        .expect("k_close declared");
    let rel = BASE_CONTRACTS_TEXT[k_close_start..]
        .find(target)
        .expect("k_close release clause present");
    let abs = k_close_start + rel;
    let mut text = BASE_CONTRACTS_TEXT.to_owned();
    text.replace_range(
        abs..abs + target.len(),
        "    ensures normal resource_review_pending(resource_released(p, nonnull), \"release clause under review\");",
    );
    let contracts = load_contracts(&text);
    assert!(
        contracts.pending_review().contains_key("k_close"),
        "`k_close` must be recorded in pending_review"
    );
    contracts
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent review-held-diagnostic-category test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    unit_is_unknown_variant: bool,
    unit_reason: Option<String>,
    unit_verdict: Verdict,
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn unsupported_descriptions(&self) -> Vec<&str> {
        self.diagnostics
            .iter()
            .filter_map(|kind| match kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.as_str()),
                _ => None,
            })
            .collect()
    }

    fn held_callees(&self) -> Vec<&str> {
        self.unsupported_descriptions()
            .into_iter()
            .filter_map(held_call)
            .collect()
    }

    fn has_exact_hold_diagnostic(&self, callee: &str) -> bool {
        let expected = hold_description(callee);
        self.unsupported_descriptions()
            .into_iter()
            .any(|description| description == expected)
    }

    fn has_violation(&self) -> bool {
        self.diagnostics.iter().any(|kind| {
            !matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { .. }
                    | LegacyDiagnosticKind::UnknownAlias { .. }
                    | LegacyDiagnosticKind::SummaryConflict { .. }
            )
        })
    }
}

fn run_subject(source: &str, contracts: &ResourceContracts) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        contracts,
        "contracts: the case's own set",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let unit_verdict = outcome.verdict();
    let (unit_is_unknown_variant, unit_reason, summary) = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => (false, None, Some(&certificate.summary)),
        UnrestrictedLegacyResult::Unsafe(summary) => (false, None, Some(summary)),
        UnrestrictedLegacyResult::Unknown {
            reason, partial, ..
        } => (true, Some(reason.clone()), partial.as_ref()),
    };
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        unit_is_unknown_variant,
        unit_reason,
        unit_verdict,
        status: subject.status,
        diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: review-held calls always emit
// `LegacyDiagnosticKind::Unsupported` with held-call attribution and stay
// non-Safe (never silently dropped, never promoted to Safe, never accusing
// a violation).
// ---------------------------------------------------------------------------

#[test]
fn standalone_contract_level_review_held_call_emits_unsupported_and_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    k_noop();
}
";
    let run = run_subject(source, &contract_level_held("k_noop"));
    assert!(
        run.unit_is_unknown_variant,
        "held call must publish under UnrestrictedLegacyResult::Unknown: {run:?}"
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Pending,
        "sole review-held call must stay Pending (non-Safe): {run:?}"
    );
    assert_eq!(run.unit_verdict, Verdict::Pending);
    assert!(
        run.has_exact_hold_diagnostic("k_noop"),
        "held call must emit LegacyDiagnosticKind::Unsupported with held-call attribution: {run:?}"
    );
    assert_eq!(run.held_callees(), ["k_noop"]);
    assert!(
        !run.has_violation(),
        "held call must not accuse a violation: {run:?}"
    );
    let reason = run
        .unit_reason
        .as_deref()
        .expect("Unknown unit result carries a reason");
    assert!(
        reason.ends_with(", 1 call(s) held awaiting human review"),
        "unit reason must count the held call: {reason}"
    );
    assert_eq!(
        ReasonCategory::classify(reason).expect("unit reason classifies"),
        ReasonCategory::AwaitingHumanReview
    );
}

#[test]
fn review_held_call_alongside_live_tracked_allocation_emits_unsupported_and_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let balanced_close = "\
void subject(void) {
    void *p = q_alloc();
    k_close(p, 0);
}
";
    for (label, contracts) in [
        (
            "contract-level hold on k_close",
            contract_level_held("k_close"),
        ),
        ("clause-level hold on k_close", clause_level_held_k_close()),
    ] {
        let run = run_subject(balanced_close, &contracts);
        assert!(
            run.unit_is_unknown_variant,
            "{label}: must publish under UnrestrictedLegacyResult::Unknown: {run:?}"
        );
        assert_eq!(
            run.status,
            AnalysisStatus::Pending,
            "{label}: must stay non-Safe (Pending): {run:?}"
        );
        assert_eq!(run.unit_verdict, Verdict::Pending, "{label}");
        assert!(
            run.has_exact_hold_diagnostic("k_close"),
            "{label}: must emit Unsupported with held-call attribution: {run:?}"
        );
        assert_eq!(run.held_callees(), ["k_close"], "{label}");
        assert!(
            !run.has_violation(),
            "{label}: must not accuse a leak or other violation: {run:?}"
        );
    }

    let borrowed_then_freed = "\
void subject(void) {
    void *p = q_alloc();
    k_inspect(p);
    q_free(p);
}
";
    let run = run_subject(borrowed_then_freed, &contract_level_held("k_inspect"));
    assert!(
        run.unit_is_unknown_variant,
        "held borrow beside live allocation must publish under Unknown: {run:?}"
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Pending,
        "held borrow beside live allocation must stay non-Safe (Pending): {run:?}"
    );
    assert_eq!(run.unit_verdict, Verdict::Pending);
    assert!(
        run.has_exact_hold_diagnostic("k_inspect"),
        "held borrow must emit Unsupported with held-call attribution: {run:?}"
    );
    assert_eq!(run.held_callees(), ["k_inspect"]);
    assert!(
        !run.has_violation(),
        "held borrow must not accuse a violation: {run:?}"
    );
}

#[test]
fn review_held_call_alongside_unreleased_live_allocation_yields_unknown_with_unsupported_diagnostic()
 {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    void *p = q_alloc();
    k_inspect(p);
}
";
    let run = run_subject(source, &contract_level_held("k_inspect"));
    assert!(
        run.unit_is_unknown_variant,
        "held call beside unreleased live allocation must publish under Unknown: {run:?}"
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "held call beside unreleased live allocation must yield Unknown: {run:?}"
    );
    assert_eq!(run.unit_verdict, Verdict::Unknown);
    assert!(
        run.has_exact_hold_diagnostic("k_inspect"),
        "held call must keep Unsupported diagnostic with held-call attribution: {run:?}"
    );
    assert_eq!(run.held_callees(), ["k_inspect"]);
    assert!(
        !run.has_violation(),
        "held call must not falsely promote to Unsafe: {run:?}"
    );
}

#[test]
fn review_held_call_alongside_uncontracted_call_yields_unknown_and_keeps_held_attribution() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    void *p = q_alloc();
    k_inspect(p);
    q_free(p);
    unmodeled_ext();
}
";
    let run = run_subject(source, &contract_level_held("k_inspect"));
    assert!(
        run.unit_is_unknown_variant,
        "held call beside uncontracted call must publish under Unknown: {run:?}"
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "held call beside uncontracted call must yield Unknown: {run:?}"
    );
    assert_eq!(run.unit_verdict, Verdict::Unknown);
    assert!(
        run.has_exact_hold_diagnostic("k_inspect"),
        "held call attribution must not be dropped beside another Unsupported diagnostic: {run:?}"
    );
    assert_eq!(run.held_callees(), ["k_inspect"]);
    assert!(
        run.unsupported_descriptions().len() >= 2,
        "both the held call and the uncontracted call must be reported under Unsupported: {run:?}"
    );
    assert!(!run.has_violation(), "must not accuse a violation: {run:?}");
}

// ---------------------------------------------------------------------------
// Positive controls: the same callees without a review hold emit no
// diagnostics and certify Safe with certificate recheck.
// ---------------------------------------------------------------------------

#[test]
fn unheld_contracted_standalone_call_emits_no_diagnostics_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    k_noop();
}
";
    let run = run_subject(source, &load_contracts(BASE_CONTRACTS_TEXT));
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "unheld contracted standalone call must certify Safe: {run:?}"
    );
    assert_eq!(run.unit_verdict, Verdict::Safe);
    assert!(
        run.diagnostics.is_empty(),
        "unheld contracted standalone call must emit no diagnostics: {run:?}"
    );
}

#[test]
fn unheld_contracted_calls_alongside_live_allocation_emit_no_diagnostics_and_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(BASE_CONTRACTS_TEXT);
    let cases = [
        "\
void subject(void) {
    void *p = q_alloc();
    k_close(p, 0);
}
",
        "\
void subject(void) {
    void *p = q_alloc();
    k_inspect(p);
    q_free(p);
}
",
    ];
    for source in cases {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "unheld contracted calls beside live allocation must certify Safe:\n{source}\n{run:?}"
        );
        assert_eq!(run.unit_verdict, Verdict::Safe);
        assert!(
            run.diagnostics.is_empty(),
            "unheld contracted calls beside live allocation must emit no diagnostics:\n{source}\n{run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/review_held_diagnostic_category.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("review_held_diagnostic_category","subject","review_held_diagnostic_category",&verdict_lock::canonical_contracts_sha256(&[("review_held_diagnostic_category.qv", BASE_CONTRACTS_TEXT)]),&[("standalone_contract_level_review_held_call_emits_unsupported_and_stays_non_safe", standalone_contract_level_review_held_call_emits_unsupported_and_stays_non_safe as fn()),("review_held_call_alongside_live_tracked_allocation_emits_unsupported_and_stays_non_safe", review_held_call_alongside_live_tracked_allocation_emits_unsupported_and_stays_non_safe as fn()),("review_held_call_alongside_unreleased_live_allocation_yields_unknown_with_unsupported_diagnostic", review_held_call_alongside_unreleased_live_allocation_yields_unknown_with_unsupported_diagnostic as fn()),("review_held_call_alongside_uncontracted_call_yields_unknown_and_keeps_held_attribution", review_held_call_alongside_uncontracted_call_yields_unknown_and_keeps_held_attribution as fn()),("unheld_contracted_standalone_call_emits_no_diagnostics_and_certifies_safe", unheld_contracted_standalone_call_emits_no_diagnostics_and_certifies_safe as fn()),("unheld_contracted_calls_alongside_live_allocation_emit_no_diagnostics_and_certify_safe", unheld_contracted_calls_alongside_live_allocation_emit_no_diagnostics_and_certify_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/review_held_diagnostic_category.verdicts.lock"
    ));
}
