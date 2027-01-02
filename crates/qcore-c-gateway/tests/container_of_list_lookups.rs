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

//! Card CG17-CONTAINER-OF-LIST-LOOKUPS (gateway rule 11u): conformance
//! boundary for `container_of` / negative-offset pointer arithmetic over list
//! lookups without established member provenance (`layout_extents.rs` and
//! `legacy_layout_extents.rs`).
//!
//! Negative fail-closed controls (never `Safe`):
//! - `container_of` over a formal list-link pointer (`struct Link *link`)
//!   followed by member access (`n->val = 1;`) or returned directly stays
//!   `Unknown` (non-`Safe`).
//! - `container_of` over a loaded list head link (`head->next`) or a local
//!   initialized from `head->next` stays `Unknown` (non-`Safe`).
//! - `container_of` over an unestablished list link followed by `q_free(n)`
//!   stays `Unknown` (non-`Safe`).
//!
//! Positive controls (`Safe` with certificate recheck):
//! - Direct `struct Node *n` member access (`n->val = 1;`) certifies `Safe`.
//! - Direct `q_alloc()` / `q_free()` without unproven `container_of`
//!   certifies `Safe`.
//! - `container_of` over established member provenance (`&x->link`) certifies
//!   `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, one `subject` function per `source` string).
//! Contracts are synthetic trusted test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::layout_extents::{
    ContainerDecision, LayoutReport, PropertyVerdict, Provenance, container_of, layout_report,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Link { struct Link *next; };
struct Node { int val; struct Link link; };
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
";

const CONTRACTS_TEXT: &str = "\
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

extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "container_of_list_lookups.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic contracts load")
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

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn report(source: &str) -> LayoutReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    layout_report(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &|_| None,
    )
    .expect("fixture parses for layout_report")
}

// ---------------------------------------------------------------------------
// Pure decision boundary controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_container_of_boundary_refuses_unestablished_and_mismatched_provenance() {
    let unestablished: Provenance<&str, &str, &str> =
        Provenance::Unestablished("not-a-member-address");
    assert_eq!(
        container_of(&unestablished, &"struct Node", &["link"]),
        ContainerDecision::Unestablished("not-a-member-address")
    );

    let established = Provenance::MemberOf {
        base: "x",
        record: "struct Node",
        path: vec!["link"],
    };
    assert_eq!(
        container_of(&established, &"struct Node", &["link"]),
        ContainerDecision::Enclosing("x")
    );
    assert_eq!(
        container_of(&established, &"struct Node", &["val"]),
        ContainerDecision::MemberMismatch
    );
    assert_eq!(
        container_of(&established, &"struct Link", &["link"]),
        ContainerDecision::RecordMismatch
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: unproven container_of over list lookups
// ---------------------------------------------------------------------------

#[test]
fn container_of_over_formal_list_link_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Link *link) { \
             struct Node *n = (struct Node *)((char *)link - __builtin_offsetof(struct Node, link)); \
             n->val = 1; \
         }",
        "struct Node *subject(struct Link *link) { \
             return (struct Node *)((char *)link - __builtin_offsetof(struct Node, link)); \
         }",
    ] {
        let outcome = run(source);
        assert!(
            !outcome.safe() && outcome.unknown(),
            "unproven container_of over formal link must stay Unknown for {source}: {outcome:?}"
        );
        let layout = report(source);
        assert_eq!(
            layout.verdict,
            PropertyVerdict::Unknown,
            "layout alignment report must also stay Unknown for {source}: {layout:?}"
        );
    }
}

#[test]
fn container_of_over_loaded_list_head_link_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Link *head) { \
             struct Node *n = (struct Node *)((char *)head->next - __builtin_offsetof(struct Node, link)); \
             n->val = 1; \
         }",
        "struct Node *subject(struct Link *head) { \
             return (struct Node *)((char *)head->next - __builtin_offsetof(struct Node, link)); \
         }",
        "void subject(struct Link *head) { \
             struct Link *l = head->next; \
             struct Node *n = (struct Node *)((char *)l - __builtin_offsetof(struct Node, link)); \
             n->val = 1; \
         }",
    ] {
        let outcome = run(source);
        assert!(
            !outcome.safe() && outcome.unknown(),
            "unproven container_of over head->next must stay Unknown for {source}: {outcome:?}"
        );
        let layout = report(source);
        assert_eq!(
            layout.verdict,
            PropertyVerdict::Unknown,
            "layout alignment report must also stay Unknown for {source}: {layout:?}"
        );
    }
}

#[test]
fn container_of_over_list_lookup_followed_by_free_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Link *link) { \
             struct Node *n = (struct Node *)((char *)link - __builtin_offsetof(struct Node, link)); \
             q_free(n); \
         }",
        "void subject(struct Link *head) { \
             struct Node *n = (struct Node *)((char *)head->next - __builtin_offsetof(struct Node, link)); \
             q_free(n); \
         }",
    ] {
        let outcome = run(source);
        assert!(
            !outcome.safe() && outcome.unknown(),
            "container_of over list lookup followed by q_free must stay Unknown for {source}: {outcome:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: direct struct Node * access and direct q_alloc / q_free
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_direct_node_access_and_direct_alloc_free_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Node *n) { n->val = 1; }",
        "int subject(struct Node *n) { n->val = 1; return n->val; }",
        "void subject(void) { struct Node *n = q_alloc(); n->val = 1; q_free(n); }",
        "void subject(void) { void *p = q_alloc(); q_observe(p); q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
        let layout = report(source);
        assert!(layout.alignment.is_empty(), "{source}: {layout:?}");
        assert_eq!(layout.verdict, PropertyVerdict::Safe);
    }
}

#[test]
fn positive_control_container_of_with_established_member_provenance_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void) { \
        struct Node *x = q_alloc(); \
        struct Node *n = (struct Node *)((char *)&x->link - __builtin_offsetof(struct Node, link)); \
        q_free(n); \
    }";
    let outcome = run(source);
    assert!(outcome.safe(), "{source}: {outcome:?}");
}

/// Every case above, replayed and pinned by
/// `locks/container_of_list_lookups.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "container_of_list_lookups",
        "subject",
        "container_of_list_lookups",
        &verdict_lock::canonical_contracts_sha256(&[(
            "container_of_list_lookups.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "pure_container_of_boundary_refuses_unestablished_and_mismatched_provenance",
                pure_container_of_boundary_refuses_unestablished_and_mismatched_provenance
                    as fn(),
            ),
            (
                "container_of_over_formal_list_link_stays_fail_closed",
                container_of_over_formal_list_link_stays_fail_closed as fn(),
            ),
            (
                "container_of_over_loaded_list_head_link_stays_fail_closed",
                container_of_over_loaded_list_head_link_stays_fail_closed as fn(),
            ),
            (
                "container_of_over_list_lookup_followed_by_free_stays_fail_closed",
                container_of_over_list_lookup_followed_by_free_stays_fail_closed as fn(),
            ),
            (
                "positive_controls_direct_node_access_and_direct_alloc_free_certify_safe",
                positive_controls_direct_node_access_and_direct_alloc_free_certify_safe as fn(),
            ),
            (
                "positive_control_container_of_with_established_member_provenance_certifies_safe",
                positive_control_container_of_with_established_member_provenance_certifies_safe
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/container_of_list_lookups.verdicts.lock"
    ));
}
