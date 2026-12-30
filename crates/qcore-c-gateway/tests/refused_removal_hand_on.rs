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

//! Card REFUSED-REMOVED-RESULT-STORE-ACCUSATION (gateway rule 5l (7)): a
//! contracted removal the projection refuses before its effect.
//!
//! `other->head = z_detach(owner, item);` through a caller-held `other` is
//! refused at lowering, so the declared `resource_removed` effect never
//! applied: `item` stayed contained under `owner`, and every later correct
//! statement read that stale containment as a violation (`q_free(item)` a
//! custody conflict, `q_free(owner); q_free(item);` a double release). The
//! membership is unresolved from the refused call on, so those accusations are
//! withdrawn and the refusal keeps the function `Unknown`.
//!
//! Three families, told apart by the suffix of the case id and checked by
//! [`families_hold`] from the measured verdicts, not from the lock:
//!
//! * `*_withdrawn`: correct C beside a refused effect; `Unknown`.
//! * `*_validated`: a violation that holds whatever the refused call did;
//!   `Unsafe` without the withdrawn accusation.
//! * `*_undecided`: a use of an object released only by its owner's cascade
//!   after an unresolved mark; `Unknown`, never false-positive `Unsafe`
//!   (card `UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED`).
//! * `*_admitted`: the same shape with the effect applied; the rule is silent.
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *); void q_transfer(void *); \
void q_store(void *owner, void *item); void q_remove(void *owner, void *item); \
void *z_detach(void *owner, void *item); void *q_look(void *owner, void *item); \
struct z_view { int kind; void *head; };";

const CONTRACT_SOURCES: &[(&str, &str)] = &[
    ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
    (
        "q_container_remove.qcore",
        include_str!("fixtures/contracts/q_container_remove.qv"),
    ),
    (
        "q_container_store.qcore",
        include_str!("fixtures/contracts/q_container_store.qv"),
    ),
    ("q_look.qcore", include_str!("fixtures/contracts/q_look.qv")),
    (
        "z_detach.qcore",
        include_str!("fixtures/contracts/z_detach.qv"),
    ),
];

const CONTRACTS_LABEL: &str = "q_base+q_container_remove+q_container_store+q_look+z_detach";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &CONTRACT_SOURCES
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect(),
    )
    .unwrap()
}

struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run(body: &str) -> Run {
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
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe certificate must recheck independently");
            certificate.summary.clone()
        }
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
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent refused-removal test: {reason}");
            false
        }
    }
}

/// `(id, body)`; the id's suffix names its family (module header).
const CASES: &[(&str, &str)] = &[
    // The follow-up's shape.
    (
        "detached_item_released_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(item);
q_free(owner);
}",
    ),
    // The other correct order: the owner no longer releases the item.
    (
        "owner_released_first_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(owner);
q_free(item);
}",
    ),
    // A transfer of the detached item.
    (
        "item_transferred_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_transfer(item);
q_free(owner);
}",
    ),
    // Refused for its discarded result, not for its destination.
    (
        "discarded_result_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
z_detach(owner, item);
q_free(item);
q_free(owner);
}",
    ),
    // The refused statement is a condition.
    (
        "refused_condition_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
if (other->head == z_detach(owner, item)) {
other->kind = 1;
}
q_free(item);
q_free(owner);
}",
    ),
    // Read by identity: the item is released through another name.
    (
        "alias_released_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
void *alias = item;
other->head = z_detach(owner, item);
q_free(alias);
q_free(owner);
}",
    ),
    // The removed actual names no tracked place, so it may be any member.
    (
        "unreadable_item_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, other->head);
q_free(item);
q_free(owner);
}",
    ),
    // The owner is unresolved after the first refusal, so the admitted-looking second removal is refused in the transfer.
    (
        "second_removal_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
void *next = q_alloc();
q_store(owner, next);
other->head = z_detach(owner, item);
q_remove(owner, next);
q_free(next);
q_free(item);
q_free(owner);
}",
    ),
    // The same through the same-item result.
    (
        "second_detach_withdrawn",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
void *next = q_alloc();
q_store(owner, next);
other->head = z_detach(owner, item);
void *got = z_detach(owner, next);
q_free(next);
q_free(item);
q_free(owner);
}",
    ),
    // A store under a caller-held owner this body never binds.
    (
        "stored_under_formal_withdrawn",
        "\
void subject(struct z_view *other) {
void *item = q_alloc();
q_store(other, item);
}",
    ),
    // Two releases of the detached item.
    (
        "double_release_beside_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(item);
q_free(item);
q_free(owner);
}",
    ),
    // Two releases of an object the refused call never names.
    (
        "double_release_elsewhere_validated",
        "\
void subject(struct z_view *other) {
void *p = q_alloc();
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(p);
q_free(p);
q_free(item);
q_free(owner);
}",
    ),
    // An object the refused call never names leaks.
    (
        "leak_beside_validated",
        "\
void subject(struct z_view *other) {
void *p = q_alloc();
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(item);
q_free(owner);
}",
    ),
    // The same beside a store under a caller-held owner.
    (
        "stored_under_formal_leak_beside_validated",
        "\
void subject(struct z_view *other) {
void *p = q_alloc();
void *item = q_alloc();
q_store(other, item);
}",
    ),
    // The detached item is used after it was handed on.
    (
        "release_after_transfer_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_transfer(item);
q_free(item);
q_free(owner);
}",
    ),
    // A read of an object released beside the refused call.
    (
        "use_after_release_beside_validated",
        "\
void subject(struct z_view *other) {
struct z_view *p = q_alloc();
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(p);
int kind = p->kind;
q_free(item);
q_free(owner);
}",
    ),
    // A read of the detached item after its direct release (card
    // UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED).
    (
        "item_use_after_release_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
struct z_view *item = q_alloc();
q_store(owner, item);
other->head = z_detach(owner, item);
q_free(item);
int kind = item->kind;
q_free(owner);
}",
    ),
    // An object a refused statement names, then ended by a direct release of
    // that settled identity, is accused as UseAfterRelease (card
    // UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED).
    (
        "named_object_use_after_release_validated",
        "\
void subject(struct z_view *other) {
struct z_view *p = q_alloc();
if (other->head == q_look(p, p) && sizeof(q_alloc()) > 1) {
other->kind = 1;
}
q_free(p);
int kind = p->kind;
}",
    ),
    // Fail-closed control (card UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED):
    // a child marked unresolved and released only by its owner's cascade stays
    // Unknown (never false-positive Unsafe).
    (
        "owner_cascade_use_after_release_undecided",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
struct z_view *item = q_alloc();
q_store(owner, item);
if (other->head == q_look(owner, item) && sizeof(q_alloc()) > 1) {
other->kind = 1;
}
q_free(owner);
int kind = item->kind;
}",
    ),
    // Direct-release counterpart to the cascade control: reading the directly
    // released owner itself is a validated UseAfterRelease.
    (
        "owner_direct_use_after_release_validated",
        "\
void subject(struct z_view *other) {
struct z_view *owner = q_alloc();
struct z_view *item = q_alloc();
q_store(owner, item);
if (other->head == q_look(owner, item) && sizeof(q_alloc()) > 1) {
other->kind = 1;
}
q_free(owner);
int kind = owner->kind;
}",
    ),
    // The item was released while contained, before the refused call.
    (
        "conflict_before_refusal_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
q_free(item);
other->head = z_detach(owner, item);
q_free(owner);
}",
    ),
    // Another member of the same owner: the contract removes only the item.
    (
        "other_member_conflict_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
void *kept = q_alloc();
q_store(owner, kept);
other->head = z_detach(owner, item);
q_free(kept);
q_free(item);
q_free(owner);
}",
    ),
    // The refused call names an owner that does not contain the item.
    (
        "other_owner_conflict_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
void *wrong = q_alloc();
other->head = z_detach(wrong, item);
q_free(item);
q_free(owner);
q_free(wrong);
}",
    ),
    // A refused call whose contract moves nothing.
    (
        "borrowed_actuals_conflict_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
if (other->head == q_look(owner, item) && sizeof(q_alloc()) > 1) {
other->kind = 1;
}
q_free(item);
q_free(owner);
}",
    ),
    // A removal in an unevaluated operand never runs.
    (
        "unevaluated_removal_conflict_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
if (other->head == q_look(owner, other->head) && sizeof(z_detach(owner, item)) > 1) {
other->kind = 1;
}
q_free(item);
q_free(owner);
}",
    ),
    // The path that skips the refused call releases a contained item.
    (
        "skipped_removal_conflict_validated",
        "\
void subject(struct z_view *other, int flag) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
if (flag) {
other->head = z_detach(owner, item);
}
q_free(item);
q_free(owner);
}",
    ),
    // The owner released the item before the refused call.
    (
        "owner_already_released_validated",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
q_free(owner);
other->head = z_detach(owner, item);
q_free(item);
}",
    ),
    (
        "admitted_removal_admitted",
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
void *got = z_detach(owner, item);
q_free(got);
q_free(owner);
}",
    ),
    // The destination is an object this body acquired.
    (
        "admitted_member_store_admitted",
        "\
void subject(struct z_view *other) {
struct z_view *box = q_alloc();
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
box->head = z_detach(owner, item);
q_free(item);
q_free(owner);
box->head = 0;
q_free(box);
}",
    ),
    // Rule 124: the plain destructor may release the member still linked to
    // the released item.
    (
        "linked_member_plain_release_undecided",
        "\
void subject(struct z_view *other) {
struct z_view *box = q_alloc();
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
box->head = z_detach(owner, item);
q_free(item);
q_free(owner);
q_free(box);
}",
    ),
];

// Every case's verdict, complete diagnostic vector, source digest and contract
// digest is pinned by `locks/refused_removal_hand_on.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(CONTRACT_SOURCES);
    let mut session = verdict_lock::VerdictLockSession::new("refused_removal_hand_on");
    for (id, body) in CASES {
        let full_source = format!("{DECLARATIONS}\n{body}\n");
        let measured = run(body);
        let verdict = match measured.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        let diags = measured
            .diagnostics
            .iter()
            .map(|kind| match kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect();
        session.record(
            *id,
            "subject",
            CONTRACTS_LABEL,
            &contracts_sha,
            &full_source,
            verdict,
            diags,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/refused_removal_hand_on.verdicts.lock"));
}

/// The families the ids name, read from the measured verdicts: a drift in
/// either direction fails here with the row named.
#[test]
fn families_hold() {
    if !clang_available() {
        return;
    }
    for (id, body) in CASES {
        let measured = run(body);
        let expected = if id.ends_with("_withdrawn") || id.ends_with("_undecided") {
            AnalysisStatus::Unknown
        } else if id.ends_with("_validated") {
            AnalysisStatus::Unsafe
        } else {
            assert!(id.ends_with("_admitted"), "{id}: no family");
            AnalysisStatus::Safe
        };
        assert_eq!(
            measured.status, expected,
            "{id}: {:?}",
            measured.diagnostics
        );
    }
}

/// Card UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED: direct release of a
/// settled unresolved identity accuses `UseAfterRelease`, while a child
/// released only by its owner's cascade stays `Unknown` with no
/// `UseAfterRelease`.
#[test]
fn unresolved_site_direct_release_vs_owner_cascade() {
    if !clang_available() {
        return;
    }
    let find = |target: &str| {
        CASES
            .iter()
            .find(|(id, _)| *id == target)
            .map(|(_, body)| run(body))
            .unwrap_or_else(|| panic!("missing case {target}"))
    };
    for id in [
        "item_use_after_release_validated",
        "named_object_use_after_release_validated",
        "owner_direct_use_after_release_validated",
    ] {
        let measured = find(id);
        assert_eq!(measured.status, AnalysisStatus::Unsafe, "{id}");
        assert!(
            measured
                .diagnostics
                .iter()
                .any(|d| matches!(d, LegacyDiagnosticKind::UseAfterRelease { .. })),
            "{id}: expected UseAfterRelease, got {:?}",
            measured.diagnostics
        );
    }
    let cascade = find("owner_cascade_use_after_release_undecided");
    assert_eq!(cascade.status, AnalysisStatus::Unknown);
    assert!(
        !cascade
            .diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "cascade control must not accuse UseAfterRelease: {:?}",
        cascade.diagnostics
    );
}

fn run_with_declarations(declarations: &str, body: &str) -> Run {
    let source = format!("{declarations}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe certificate must recheck independently");
            certificate.summary.clone()
        }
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

/// Card UNCONTRACTED-CALL-CONTAINMENT-ACCUSATION: an uncontracted call handed
/// a container may have detached its members, so later correct releases are
/// `Unknown` rather than `Unsafe`, while conflicts before the call and on
/// containers never handed to the call remain `Unsafe`.
#[test]
fn uncontracted_call_containment_accusation() {
    if !clang_available() {
        return;
    }
    let declarations = format!(
        "{DECLARATIONS} void *foreign(void *owner, void *item); void foreign_one(void *arg);"
    );

    let withdrawn_cases: &[(&str, &str)] = &[
        (
            "uncontracted_item_released_withdrawn",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
foreign(owner, item);
q_free(item);
q_free(owner);
}",
        ),
        (
            "uncontracted_owner_released_first_withdrawn",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
other->head = foreign(owner, item);
q_free(owner);
q_free(item);
}",
        ),
        (
            "uncontracted_container_only_withdrawn",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
foreign_one(owner);
q_free(item);
q_free(owner);
}",
        ),
        (
            "uncontracted_condition_withdrawn",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
if (foreign(owner, item)) {
other->kind = 1;
}
q_free(item);
q_free(owner);
}",
        ),
    ];

    for (id, body) in withdrawn_cases {
        let measured = run_with_declarations(&declarations, body);
        assert_eq!(
            measured.status,
            AnalysisStatus::Unknown,
            "{id}: {:?}",
            measured.diagnostics
        );
        assert!(
            !measured.diagnostics.iter().any(|kind| matches!(
                kind,
                LegacyDiagnosticKind::CustodyConflict { .. }
                    | LegacyDiagnosticKind::DoubleRelease { .. }
            )),
            "{id}: unexpected containment accusation: {:?}",
            measured.diagnostics
        );
    }

    // Regression control (1): a conflict BEFORE the uncontracted call stays Unsafe.
    let before = run_with_declarations(
        &declarations,
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
q_free(item);
foreign(owner, item);
q_free(owner);
}",
    );
    assert_eq!(
        before.status,
        AnalysisStatus::Unsafe,
        "conflict before uncontracted call must stay Unsafe: {:?}",
        before.diagnostics
    );
    assert!(
        before
            .diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::CustodyConflict { .. })),
        "conflict before uncontracted call must report CustodyConflict: {:?}",
        before.diagnostics
    );

    // Regression control (2): a conflict on a container NEVER handed to the
    // uncontracted call stays Unsafe.
    let never_handed_cases: &[(&str, &str)] = &[
        (
            "uncontracted_other_container_conflict_validated",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
void *other_owner = q_alloc();
void *other_item = q_alloc();
q_store(owner, item);
q_store(other_owner, other_item);
foreign(owner, item);
q_free(other_item);
q_free(other_owner);
q_free(item);
q_free(owner);
}",
        ),
        (
            "uncontracted_wrong_owner_conflict_validated",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
void *wrong = q_alloc();
q_store(owner, item);
foreign(wrong, item);
q_free(item);
q_free(owner);
q_free(wrong);
}",
        ),
        (
            "uncontracted_formal_arg_conflict_validated",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
foreign_one(other);
q_free(item);
q_free(owner);
}",
        ),
        (
            "uncontracted_unevaluated_conflict_validated",
            "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
if (other->head == q_look(owner, other->head) && sizeof(foreign(owner, item)) > 1) {
other->kind = 1;
}
q_free(item);
q_free(owner);
}",
        ),
    ];

    for (id, body) in never_handed_cases {
        let measured = run_with_declarations(&declarations, body);
        assert_eq!(
            measured.status,
            AnalysisStatus::Unsafe,
            "{id}: {:?}",
            measured.diagnostics
        );
        assert!(
            measured
                .diagnostics
                .iter()
                .any(|kind| matches!(kind, LegacyDiagnosticKind::CustodyConflict { .. })),
            "{id}: expected CustodyConflict: {:?}",
            measured.diagnostics
        );
    }

    // Genuine double release after the uncontracted call stays Unsafe.
    let double_release = run_with_declarations(
        &declarations,
        "\
void subject(struct z_view *other) {
void *owner = q_alloc();
void *item = q_alloc();
q_store(owner, item);
foreign(owner, item);
q_free(item);
q_free(item);
q_free(owner);
}",
    );
    assert_eq!(
        double_release.status,
        AnalysisStatus::Unsafe,
        "double release after uncontracted call must stay Unsafe: {:?}",
        double_release.diagnostics
    );
    assert!(
        double_release
            .diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "double release after uncontracted call must report DoubleRelease: {:?}",
        double_release.diagnostics
    );
}
