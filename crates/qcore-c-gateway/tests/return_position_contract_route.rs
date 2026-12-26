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

//! Card FQ-71 (RETURN-POSITION-PREMISE-CONTRACT-ROUTE): the contract route to
//! rule 5b's premise `TrackedBasesAreBound`, measured end to end.
//!
//! Rule 5b answers a `return` of an admitted pointer-valued access chain with
//! `returned_place: None`, sound only while every place the projection tracks
//! is rooted at a name `may_bind` reports bound
//! (`QCore.ReturnPositionEscape.TrackedBasesAreBound`). The follow-up asked
//! whether a `resource_stored` / `resource_removed` declaration is a second
//! route, beside member typing, to a tracked place on an admitted chain. The
//! measured answer at base `ab2109b6f` has three parts, each pinned here:
//!
//! * a `Stored` or `Removed` **parameter** effect writes only the site-keyed
//!   containment relation (`attach_contained_resource` /
//!   `detach_contained_resource` in `legacy_transfer.rs`); it inserts no place
//!   binding and no `field_links` entry, so it tracks no place at all;
//! * every actual of such a call — owner and item — is a name inside a call's
//!   argument list, which the lexical closure
//!   (`typed_field_access::bound_names`) binds whatever the contract says, so a
//!   chain rooted at either is refused by `admitted_chain`;
//! * the one place a `Removed` **result** can bind is the call's destination;
//!   a member destination is a field store, refused before any effect unless
//!   its owner resolves to one live identity this body acquired
//!   (`resolved_aggregate_owner`), and such an owner is written by the body.
//!
//! Each refusal is paired with a control whose chain is rooted at a formal the
//! contracted call never names: there the chain is admitted, so the refusal is
//! about the base, not about the fixture. The discharging direction is pinned
//! too: an admitted return beside a stored child that is never released
//! reports the leak rather than laundering it through the returned chain.
//!
//! Nothing here promotes a corpus verdict. `Safe` in this family is `Safe` for
//! a synthetic declared custody projection under the premises this file names.
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// Card REACH-GATE's record family, so the chains read exactly as rule 5b's
/// own suite (`return_position_pointer_leaf.rs`) reads them.
const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *); \
void q_store(void *owner, void *item); void q_remove(void *owner, void *item); \
void *z_detach(void *owner, void *item); \
struct z_leaf { int size; void *opaque; }; \
struct z_node { int flag; struct z_leaf *leaf; struct z_node *next; }; \
struct z_view { int kind; struct z_node *head; struct z_node *tail; };";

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
    (
        "z_detach.qcore",
        include_str!("fixtures/contracts/z_detach.qv"),
    ),
];

const CONTRACTS_LABEL: &str = "q_base+q_container_remove+q_container_store+z_detach";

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
            eprintln!("skipping Clang-dependent contract-route test: {reason}");
            false
        }
    }
}

/// The refusal `admitted_chain`'s base premise produces in a `return`.
const RETURN_REFUSAL: &str = "unmodeled call, aggregate or indirect access in return expression";

/// `(id, body)`. A `*_refused` row's chain is rooted at an actual of a
/// `Stored`/`Removed` call or at a `Removed` result's member destination; its
/// `*_control` row roots the same chain at a formal no contracted call names.
const CASES: &[(&str, &str)] = &[
    // Stored: the owner actual.
    (
        "stored_owner_chain_refused",
        "struct z_node *subject(struct z_view *other) { struct z_view *view; void *item; \
         view = q_alloc(); item = q_alloc(); q_store(view, item); q_free(view); \
         return view->head->next; }",
    ),
    (
        "stored_owner_formal_chain_refused",
        "struct z_node *subject(struct z_view *view) { void *item; item = q_alloc(); \
         q_store(view, item); return view->head->next; }",
    ),
    (
        "stored_owner_formal_chain_control",
        "struct z_node *subject(struct z_view *view, struct z_view *other) { void *item; \
         item = q_alloc(); q_store(view, item); return other->head->next; }",
    ),
    // Stored: the item actual.
    (
        "stored_item_chain_refused",
        "struct z_node *subject(struct z_view *other) { void *owner; struct z_view *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); q_free(owner); \
         return item->head->next; }",
    ),
    (
        "stored_item_chain_control",
        "struct z_node *subject(struct z_view *other) { void *owner; struct z_view *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); q_free(owner); \
         return other->head->next; }",
    ),
    // Discharging direction: the stored child is still owed at the exit.
    (
        "stored_child_owed_control_reports_leak",
        "struct z_node *subject(struct z_view *other) { void *owner; void *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); \
         return other->head->next; }",
    ),
    // Removed: the item and owner actuals.
    (
        "removed_item_chain_refused",
        "struct z_node *subject(struct z_view *other) { void *owner; struct z_view *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); q_remove(owner, item); \
         q_free(item); q_free(owner); return item->head->next; }",
    ),
    (
        "removed_owner_formal_chain_refused",
        "struct z_node *subject(struct z_view *view, void *item) { \
         q_remove(view, item); return view->head->next; }",
    ),
    (
        "removed_chain_control",
        "struct z_node *subject(struct z_view *other) { void *owner; struct z_view *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); q_remove(owner, item); \
         q_free(item); q_free(owner); return other->head->next; }",
    ),
    // Removed result: bound into a member of a body-acquired aggregate.
    (
        "removed_result_member_chain_refused",
        "struct z_node *subject(struct z_view *other) { struct z_view *box; void *owner; \
         void *item; box = q_alloc(); owner = q_alloc(); item = q_alloc(); \
         q_store(owner, item); box->head = z_detach(owner, item); q_free(owner); \
         return box->head->next; }",
    ),
    (
        "removed_result_member_chain_control",
        "struct z_node *subject(struct z_view *other) { struct z_view *box; void *owner; \
         void *item; box = q_alloc(); owner = q_alloc(); item = q_alloc(); \
         q_store(owner, item); box->head = z_detach(owner, item); q_free(owner); \
         return other->head->next; }",
    ),
    // Adversarial: a Removed result bound into a member of a formal the body
    // never writes. The owner resolves to no identity of this body, so the
    // store is refused before its effect and the member is never tracked.
    (
        "removed_result_formal_member_never_safe",
        "struct z_node *subject(struct z_view *other) { void *owner; void *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); \
         other->head = z_detach(owner, item); q_free(item); q_free(owner); \
         return other->head->next; }",
    ),
    // The same refused store with no later release of the item. It separated
    // the row above's former `CustodyConflict` from the refusal; rule 5l (7)
    // withdraws that conflict, so both rows read the refusal alone
    // (`refused_removal_hand_on.rs`).
    (
        "removed_result_formal_member_item_kept_never_safe",
        "struct z_node *subject(struct z_view *other) { void *owner; void *item; \
         owner = q_alloc(); item = q_alloc(); q_store(owner, item); \
         other->head = z_detach(owner, item); \
         return other->head->next; }",
    ),
];

// Every case's verdict, complete diagnostic vector, source digest and contract
// digest is pinned by `locks/return_position_contract_route.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(CONTRACT_SOURCES);
    let mut session = verdict_lock::VerdictLockSession::new("return_position_contract_route");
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
    session.verify_or_emit(include_str!(
        "locks/return_position_contract_route.verdicts.lock"
    ));
}

/// The pairing that makes each refusal evidence about the base premise: every
/// `*_refused` row carries the return-position refusal, and every `*_control`
/// row — the same body with the chain rooted at an unnamed formal — does not.
/// Read from the measured diagnostics, not from the lock, so a drift in either
/// direction fails here with the row named.
#[test]
fn refusals_are_the_base_premise_and_controls_admit() {
    if !clang_available() {
        return;
    }
    for (id, body) in CASES {
        let measured = run(body);
        let refused = measured.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description }
                if description == RETURN_REFUSAL)
        });
        if id.ends_with("_refused") {
            assert!(refused, "{id}: chain on a contracted actual was admitted");
            assert_ne!(measured.status, AnalysisStatus::Safe, "{id}");
        } else if id.contains("_control") {
            assert!(
                !refused,
                "{id}: control chain was refused; pairing is vacuous"
            );
        }
        if id.ends_with("_never_safe") {
            assert_ne!(measured.status, AnalysisStatus::Safe, "{id}");
        }
    }
}
