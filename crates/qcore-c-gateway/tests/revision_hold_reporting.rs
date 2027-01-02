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

//! Card `W45-REVISION-HOLD-REPORTING`:
//! a contract whose pinned revision does not match the audited source revision
//! is withheld fail-closed (`UnrestrictedLegacyResult::Unknown`, never `Safe`),
//! every held call site records a `LegacyDiagnosticKind::Unsupported` refusal
//! diagnostic naming `contract-pin-mismatch`, and the unit summary tallies
//! recorded held-call refusals under `ReasonCategory::ContractPinMismatch`.
//!
//! Negative fail-closed controls:
//! 1. `PinMismatchReason::SourceChanged` on a pinned-by-default contract holds
//!    the call site fail-closed as `UnrestrictedLegacyResult::Unknown` with an
//!    `Unsupported` diagnostic matching `pin_hold::held_call` and unit reason
//!    `ReasonCategory::ContractPinMismatch`.
//! 2. Every other human-resolvable `PinMismatchReason` (`NoLock`, `NotInLock`,
//!    `ContractChanged`, `TipUnresolved`, `LibraryVersionChanged`,
//!    `DependencyChanged`) holds the call site with the exact same fail-closed
//!    `Unsupported` refusal and `ContractPinMismatch` unit reason.
//! 3. Non-human-resolvable `PinMismatchReason` values
//!    (`LibraryVersionOutOfRange`, `LibraryVersionUnreadable`,
//!    `LibraryVersionAmbiguous`, `DependencyUnresolved`) hold fail-closed as
//!    strictly `AnalysisStatus::Unknown` / `Verdict::Unknown` (never `Pending`,
//!    never `Safe`).
//! 4. An explicit `requires resource_revision(pinned);` contract whose pin was
//!    never evaluated (`mark_pin_evaluated` not called) holds fail-closed as
//!    strictly `Unknown` (`unevaluated-pin`), never `Pending` or `Safe`.
//! 5. A clause-level `ensures normal resource_revision(..., pinned);` inside a
//!    `flexible` contract pins the whole contract; withholding it holds the
//!    call site fail-closed.
//! 6. Multiple call sites to a withheld callee record one `Unsupported`
//!    refusal diagnostic per held call site and count them in the unit reason;
//!    a parenthesised callee `(r_close)(p)` is also held fail-closed.
//! 7. Joining a pin-mismatch hold with a standing refusal stays `Unknown`, and
//!    a violation the held declaration would allege once accepted stays
//!    `Unknown` (a withheld declaration accuses nothing while held, and
//!    accepting it would not make the function `Safe`).
//! 8. A source-spelled `qcore_pin_mismatch__r_close(p)` is escaped and cannot
//!    forge a `Pending` pin-mismatch hold (`Unknown`, `held_call == None`).
//!
//! Positive controls:
//! 9. Matching revision (pinned-by-default contract in force, explicit pinned
//!    contract marked evaluated via `mark_pin_evaluated`, and flexible
//!    contract) admits the contract, certifies `Safe`, and rechecks the
//!    certificate.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__`, no plain `long` at
//! contract positions, no `typedef enum`). Synthetic trusted test contracts use
//! the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate, pin_hold,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract_revision::{PinMismatchReason, RevisionMode};
use qcore_schemas::reason::ReasonCategory;
use qcore_schemas::verdict::Verdict;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct box_node {
    int tag;
};
void *r_open(size_t n);
void r_close(void *p);
void qcore_pin_mismatch__r_close(void *p);
";

const DEFAULT_PINNED_CONTRACTS: &str = "\
module contract;

extern fn r_open(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn r_close(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

const EXPLICIT_PINNED_CONTRACTS: &str = "\
module contract;

extern fn r_open(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn r_close(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(pinned);
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

const CLAUSE_PINNED_CONTRACTS: &str = "\
module contract;

extern fn r_open(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn r_close(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_revision(resource_released(p, nonnull), pinned);
    ensures normal resource_return_none();
};
";

const FLEXIBLE_CONTRACTS: &str = "\
module contract;

extern fn r_open(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn r_close(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

const MODULE_KEY: &str = "revision_hold_reporting.qv";

fn load_contracts(text: &str) -> ResourceContracts {
    let files = BTreeMap::from([(MODULE_KEY.to_owned(), text.to_owned())]);
    load_resource_contract_sources(&files).expect("synthetic .qv resource contracts load")
}

fn withhold_r_close(contracts: &mut ResourceContracts, reason: PinMismatchReason) {
    contracts
        .withhold_for_pin_mismatch(
            "r_close",
            MODULE_KEY.to_owned(),
            reason,
            Some("contracts.lock".to_owned()),
            format!("audited revision mismatch ({})", reason.as_str()),
        )
        .expect("pinned r_close contract can be withheld");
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

fn analyze(body: &str, contracts: &ResourceContracts) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        contracts,
        "contracts: the case's own set",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn subject_row<'a>(
    result: &'a UnrestrictedLegacyResult,
    name: &str,
) -> (&'a str, &'a LegacyFunctionSummary) {
    match result {
        UnrestrictedLegacyResult::Unknown {
            reason,
            partial: Some(summary),
            ..
        } => (
            reason.as_str(),
            summary
                .functions
                .get(name)
                .unwrap_or_else(|| panic!("expected function `{name}` in partial summary")),
        ),
        other => {
            panic!("expected UnrestrictedLegacyResult::Unknown with partial summary, got {other:?}")
        }
    }
}

fn unsupported_descriptions(row: &LegacyFunctionSummary) -> Vec<&str> {
    row.diagnostics
        .iter()
        .filter_map(|diag| match &diag.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.as_str()),
            _ => None,
        })
        .collect()
}

fn assert_safe_and_rechecks(body: &str, contracts: &ResourceContracts) {
    let result = analyze(body, contracts);
    let cert = match result {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("expected Safe certificate, got {other:?}"),
    };
    check_legacy_safety_certificate(&cert).expect("Safe certificate must recheck");
}

const BALANCED_SUBJECT: &str = "\
void subject(size_t n) {
    void *p = r_open(n);
    if (!p) {
        return;
    }
    r_close(p);
}
";

// ---------------------------------------------------------------------------
// Positive controls: matching revision and flexible contracts certify Safe.
// ---------------------------------------------------------------------------

#[test]
fn matching_revision_default_pinned_admits_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
    assert_eq!(contracts.revision_mode("r_close"), RevisionMode::Pinned);
    assert!(!contracts.pin_mismatch().contains_key("r_close"));
    assert_safe_and_rechecks(BALANCED_SUBJECT, &contracts);
}

#[test]
fn matching_revision_explicit_pinned_marked_evaluated_certifies_safe() {
    if !clang_available() {
        return;
    }
    let mut contracts = load_contracts(EXPLICIT_PINNED_CONTRACTS);
    assert_eq!(contracts.revision_mode("r_close"), RevisionMode::Pinned);
    assert!(contracts.is_unevaluated_pin("r_close"));

    contracts.mark_pin_evaluated("r_close");
    assert!(!contracts.is_unevaluated_pin("r_close"));
    assert_safe_and_rechecks(BALANCED_SUBJECT, &contracts);
}

#[test]
fn flexible_contract_admits_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(FLEXIBLE_CONTRACTS);
    assert_eq!(contracts.revision_mode("r_close"), RevisionMode::Flexible);
    assert_safe_and_rechecks(BALANCED_SUBJECT, &contracts);
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: pin mismatch holds call site as Unknown.
// ---------------------------------------------------------------------------

#[test]
fn source_changed_pin_mismatch_holds_fail_closed_with_unsupported_diagnostic() {
    if !clang_available() {
        return;
    }
    let mut contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
    withhold_r_close(&mut contracts, PinMismatchReason::SourceChanged);

    let result = analyze(BALANCED_SUBJECT, &contracts);
    assert_eq!(result.verdict(), Verdict::Pending);

    let (reason, row) = subject_row(&result, "subject");
    assert_eq!(row.status, AnalysisStatus::Pending);
    assert!(
        reason.contains("1 call(s) held for a contract pin mismatch"),
        "expected pin-held count in unit reason, got: {reason}"
    );
    assert_eq!(
        ReasonCategory::classify(reason),
        Ok(ReasonCategory::ContractPinMismatch)
    );

    let descriptions = unsupported_descriptions(row);
    assert_eq!(
        descriptions.len(),
        1,
        "expected exactly one Unsupported refusal diagnostic, got: {descriptions:?}"
    );
    assert_eq!(pin_hold::held_call(descriptions[0]), Some("r_close"));
    assert!(
        descriptions[0].contains(pin_hold::CONTRACT_PIN_MISMATCH),
        "expected `{}` in diagnostic: {}",
        pin_hold::CONTRACT_PIN_MISMATCH,
        descriptions[0]
    );
}

#[test]
fn all_human_resolvable_pin_mismatch_reasons_hold_fail_closed() {
    if !clang_available() {
        return;
    }
    let reasons = [
        PinMismatchReason::NoLock,
        PinMismatchReason::NotInLock,
        PinMismatchReason::ContractChanged,
        PinMismatchReason::SourceChanged,
        PinMismatchReason::TipUnresolved,
        PinMismatchReason::LibraryVersionChanged,
        PinMismatchReason::DependencyChanged,
    ];

    for reason_kind in reasons {
        assert!(reason_kind.is_human_resolvable(), "{reason_kind:?}");
        let mut contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
        withhold_r_close(&mut contracts, reason_kind);

        let result = analyze(BALANCED_SUBJECT, &contracts);
        assert_eq!(
            result.verdict(),
            Verdict::Pending,
            "human-resolvable mismatch {reason_kind:?} must yield Pending (non-Safe)"
        );
        let (reason, row) = subject_row(&result, "subject");
        assert_eq!(row.status, AnalysisStatus::Pending);
        assert_eq!(
            ReasonCategory::classify(reason),
            Ok(ReasonCategory::ContractPinMismatch),
            "mismatch {reason_kind:?} must classify unit reason as ContractPinMismatch"
        );
        let descriptions = unsupported_descriptions(row);
        assert!(
            descriptions
                .iter()
                .any(|d| pin_hold::held_call(d) == Some("r_close")),
            "mismatch {reason_kind:?} must record contract-pin-mismatch Unsupported diagnostic, got: {descriptions:?}"
        );
    }
}

#[test]
fn non_human_resolvable_pin_mismatch_reasons_stay_strictly_unknown() {
    if !clang_available() {
        return;
    }
    let reasons = [
        PinMismatchReason::LibraryVersionOutOfRange,
        PinMismatchReason::LibraryVersionUnreadable,
        PinMismatchReason::LibraryVersionAmbiguous,
        PinMismatchReason::DependencyUnresolved,
    ];

    for reason_kind in reasons {
        assert!(!reason_kind.is_human_resolvable(), "{reason_kind:?}");
        let mut contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
        withhold_r_close(&mut contracts, reason_kind);

        let result = analyze(BALANCED_SUBJECT, &contracts);
        assert_eq!(
            result.verdict(),
            Verdict::Unknown,
            "non-human mismatch {reason_kind:?} must stay strictly Unknown, never Pending or Safe"
        );
        let (_, row) = subject_row(&result, "subject");
        assert_eq!(row.status, AnalysisStatus::Unknown);
        let descriptions = unsupported_descriptions(row);
        assert!(
            !descriptions.is_empty(),
            "mismatch {reason_kind:?} must record an Unsupported diagnostic"
        );
        assert!(
            descriptions
                .iter()
                .all(|d| pin_hold::held_call(d).is_none()),
            "non-human mismatch {reason_kind:?} must not match held_call: {descriptions:?}"
        );
        assert!(
            descriptions
                .iter()
                .any(|d| d.contains(reason_kind.as_str())),
            "non-human mismatch {reason_kind:?} must name `{}` in diagnostic: {descriptions:?}",
            reason_kind.as_str()
        );
    }
}

#[test]
fn unevaluated_explicit_pin_holds_fail_closed_as_strictly_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(EXPLICIT_PINNED_CONTRACTS);
    assert!(contracts.is_unevaluated_pin("r_close"));

    let result = analyze(BALANCED_SUBJECT, &contracts);
    assert_eq!(result.verdict(), Verdict::Unknown);

    let (_, row) = subject_row(&result, "subject");
    assert_eq!(row.status, AnalysisStatus::Unknown);
    let descriptions = unsupported_descriptions(row);
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("unevaluated-pin") && pin_hold::held_call(d).is_none()),
        "expected unevaluated-pin Unsupported diagnostic (not Pending), got: {descriptions:?}"
    );
}

#[test]
fn clause_level_pinned_marker_pins_whole_contract_and_holds_on_mismatch() {
    if !clang_available() {
        return;
    }
    let mut contracts = load_contracts(CLAUSE_PINNED_CONTRACTS);
    assert_eq!(contracts.revision_mode("r_close"), RevisionMode::Pinned);
    withhold_r_close(&mut contracts, PinMismatchReason::ContractChanged);

    let result = analyze(BALANCED_SUBJECT, &contracts);
    assert_eq!(result.verdict(), Verdict::Pending);

    let (reason, row) = subject_row(&result, "subject");
    assert_eq!(
        ReasonCategory::classify(reason),
        Ok(ReasonCategory::ContractPinMismatch)
    );
    let descriptions = unsupported_descriptions(row);
    assert!(
        descriptions
            .iter()
            .any(|d| pin_hold::held_call(d) == Some("r_close")),
        "expected held-call Unsupported diagnostic, got: {descriptions:?}"
    );
}

#[test]
fn multiple_and_parenthesised_held_call_sites_record_refusals_fail_closed() {
    if !clang_available() {
        return;
    }
    let mut contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
    withhold_r_close(&mut contracts, PinMismatchReason::SourceChanged);

    let body = "\
void subject(size_t n, int flag) {
    void *p = r_open(n);
    if (!p) {
        return;
    }
    if (flag) {
        r_close(p);
    } else {
        (r_close)(p);
    }
}
";
    let result = analyze(body, &contracts);
    assert_eq!(result.verdict(), Verdict::Pending);

    let (reason, row) = subject_row(&result, "subject");
    assert!(
        reason.contains("2 call(s) held for a contract pin mismatch"),
        "expected 2 recorded held-call refusals in unit reason, got: {reason}"
    );
    let held_count = unsupported_descriptions(row)
        .into_iter()
        .filter(|d| pin_hold::held_call(d) == Some("r_close"))
        .count();
    assert_eq!(
        held_count, 2,
        "both normal and parenthesised call sites must be held"
    );
}

#[test]
fn pin_hold_joined_with_standing_refusal_or_held_alleged_violation_stays_unknown() {
    if !clang_available() {
        return;
    }
    let mut contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
    withhold_r_close(&mut contracts, PinMismatchReason::SourceChanged);

    // Standing unmodeled indirect access alongside a pin-held call: must stay
    // Unknown (never downgraded to Pending or Safe).
    let with_standing_refusal = "\
int subject(size_t n, struct box_node **pp) {
    void *p = r_open(n);
    if (!p) {
        return 0;
    }
    int v = (*pp)->tag;
    r_close(p);
    return v;
}
";
    let result = analyze(with_standing_refusal, &contracts);
    assert_eq!(result.verdict(), Verdict::Unknown);
    let (_, row) = subject_row(&result, "subject");
    assert_eq!(row.status, AnalysisStatus::Unknown);

    // Double release that the held declaration would allege once accepted: a
    // withheld declaration accuses nothing while held, and accepting it would
    // not make the row Safe, so it stays strictly Unknown (never Pending,
    // never Unsafe, never Safe).
    let double_release = "\
void subject(size_t n) {
    void *p = r_open(n);
    if (!p) {
        return;
    }
    r_close(p);
    r_close(p);
}
";
    let result_held_violation = analyze(double_release, &contracts);
    assert_eq!(
        result_held_violation.verdict(),
        Verdict::Unknown,
        "a violation alleged only by a withheld declaration must stay strictly Unknown"
    );
    let (_, row_held_violation) = subject_row(&result_held_violation, "subject");
    assert_eq!(row_held_violation.status, AnalysisStatus::Unknown);
}

#[test]
fn source_spelled_reserved_pin_prefix_cannot_forge_pending_hold() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(DEFAULT_PINNED_CONTRACTS);
    let body = "\
void subject(void *p) {
    qcore_pin_mismatch__r_close(p);
}
";
    let result = analyze(body, &contracts);
    assert_eq!(
        result.verdict(),
        Verdict::Unknown,
        "source-spelled reserved prefix must stay Unknown, never Pending or Safe"
    );
    let (_, row) = subject_row(&result, "subject");
    assert_eq!(row.status, AnalysisStatus::Unknown);
    let descriptions = unsupported_descriptions(row);
    assert!(
        descriptions
            .iter()
            .all(|d| pin_hold::held_call(d).is_none()),
        "source-spelled reserved prefix must never match pin_hold::held_call: {descriptions:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/revision_hold_reporting.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "revision_hold_reporting",
        "subject",
        "revision_hold_reporting",
        &verdict_lock::canonical_contracts_sha256(&[
            ("revision_hold_reporting.qv", DEFAULT_PINNED_CONTRACTS),
            (
                "revision_hold_reporting.explicit_pinned_contracts.qv",
                EXPLICIT_PINNED_CONTRACTS,
            ),
            (
                "revision_hold_reporting.clause_pinned_contracts.qv",
                CLAUSE_PINNED_CONTRACTS,
            ),
            (
                "revision_hold_reporting.flexible_contracts.qv",
                FLEXIBLE_CONTRACTS,
            ),
        ]),
        &[
            (
                "matching_revision_default_pinned_admits_and_certifies_safe",
                matching_revision_default_pinned_admits_and_certifies_safe as fn(),
            ),
            (
                "matching_revision_explicit_pinned_marked_evaluated_certifies_safe",
                matching_revision_explicit_pinned_marked_evaluated_certifies_safe as fn(),
            ),
            (
                "flexible_contract_admits_and_certifies_safe",
                flexible_contract_admits_and_certifies_safe as fn(),
            ),
            (
                "source_changed_pin_mismatch_holds_fail_closed_with_unsupported_diagnostic",
                source_changed_pin_mismatch_holds_fail_closed_with_unsupported_diagnostic as fn(),
            ),
            (
                "all_human_resolvable_pin_mismatch_reasons_hold_fail_closed",
                all_human_resolvable_pin_mismatch_reasons_hold_fail_closed as fn(),
            ),
            (
                "non_human_resolvable_pin_mismatch_reasons_stay_strictly_unknown",
                non_human_resolvable_pin_mismatch_reasons_stay_strictly_unknown as fn(),
            ),
            (
                "unevaluated_explicit_pin_holds_fail_closed_as_strictly_unknown",
                unevaluated_explicit_pin_holds_fail_closed_as_strictly_unknown as fn(),
            ),
            (
                "clause_level_pinned_marker_pins_whole_contract_and_holds_on_mismatch",
                clause_level_pinned_marker_pins_whole_contract_and_holds_on_mismatch as fn(),
            ),
            (
                "multiple_and_parenthesised_held_call_sites_record_refusals_fail_closed",
                multiple_and_parenthesised_held_call_sites_record_refusals_fail_closed as fn(),
            ),
            (
                "pin_hold_joined_with_standing_refusal_or_held_alleged_violation_stays_unknown",
                pin_hold_joined_with_standing_refusal_or_held_alleged_violation_stays_unknown
                    as fn(),
            ),
            (
                "source_spelled_reserved_pin_prefix_cannot_forge_pending_hold",
                source_spelled_reserved_pin_prefix_cannot_forge_pending_hold as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/revision_hold_reporting.verdicts.lock"));
}
