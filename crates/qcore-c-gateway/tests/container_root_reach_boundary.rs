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

//! Card `W45-CONTAINER-ROOT-REACH` boundary conformance suite:
//! a contracted container publication (`c_push` with `resource_published`)
//! discharges a live owned allocation only when the target container is
//! reached from an admitted root that outlives the call (an unrebound formal,
//! a single-write local derived from an unrebound formal, or a static-duration
//! object). Publication into a non-rooted or rebound container must stay
//! refused fail-closed (never `Safe`).
//!
//! - Negative fail-closed controls:
//!   1. Rebound container formal before `c_push` (`c = alt; c_push(p, c);`)
//!      stays non-`Safe` (`Unknown`) with a container-outlives refusal.
//!   2. Overwritten derived container pointer before `c_push`
//!      (`d = c; d = alt; c_push(p, d);`) stays non-`Safe` (`Unknown`).
//!   3. Publication into a container loaded from an uncontracted call
//!      (`c = get_container(); c_push(p, c);`) stays non-`Safe` (`Unknown`).
//!   4. Publication into a local unattached container that goes out of scope
//!      (`struct Container local; c_push(p, &local);`) stays non-`Safe`
//!      (`Unknown`) with a container-outlives refusal.
//!   5. Publication into a pointer-valued global (`global_container_ptr`)
//!      stays non-`Safe` (`Unknown`).
//!   6. Publication into a formal container released in the same body
//!      (`c_push(p, c); q_free(c);`) stays non-`Safe` (`Unknown`).
//! - Positive controls:
//!   7. Publication of an owned allocation into an unrebound formal container
//!   via contracted `c_push` certifies `Safe` with certificate recheck.
//!   8. Publication into a member of an unrebound formal container
//!   (`&c->head`) and into a single-write local derived from an unrebound
//!   formal (`struct Container *d = c; c_push(p, d);`) certify `Safe` with
//!   certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Slot {
    int tag;
};
struct Container {
    struct Slot head;
    struct Container *next;
};
void *q_alloc(void);
void q_free(void *p);
void c_push(void *entry, void *container);
struct Container *get_container(void);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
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

extern fn c_push(entry: ptr<mut, u8>, container: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(container);
    ensures normal resource_published(entry, container);
    ensures normal resource_return_none();
};
";

const CONTAINER_REFUSAL_PREFIX: &str = "publication by `c_push` into a container";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "container_root_reach_boundary.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent container-root-reach-boundary test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn has_container_refusal(&self) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.starts_with(CONTAINER_REFUSAL_PREFIX)
            )
        })
    }

    fn leak_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            .count()
    }
}

fn run_subject(source: &str) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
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
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        status: subject.status,
        diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: publication into rebound, uncontracted,
// local, global-pointer, or released container roots stays non-Safe (Unknown)
// ---------------------------------------------------------------------------

#[test]
fn rebound_container_formal_before_push_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(struct Container *c, struct Container *alt) {
    void *p = q_alloc();
    c = alt;
    c_push(p, c);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "rebound container formal before `c_push` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_container_refusal(),
        "rebound container formal must keep container-outlives refusal: {run:?}"
    );
    assert_eq!(
        run.leak_count(),
        0,
        "refused container publication must not falsely accuse a leak: {run:?}"
    );
}

#[test]
fn overwritten_derived_container_pointer_before_push_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(struct Container *c, struct Container *alt) {
    struct Container *d = c;
    void *p = q_alloc();
    d = alt;
    c_push(p, d);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "overwritten derived container pointer before `c_push` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_container_refusal(),
        "overwritten derived container pointer must keep container-outlives refusal: {run:?}"
    );
    assert_eq!(
        run.leak_count(),
        0,
        "refused overwritten container publication must not falsely accuse a leak: {run:?}"
    );
}

#[test]
fn container_loaded_from_uncontracted_call_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    struct Container *c = get_container();
    void *p = q_alloc();
    c_push(p, c);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "publication into container loaded from uncontracted call must stay Unknown: {run:?}"
    );
    assert!(
        run.has_container_refusal(),
        "publication into uncontracted callee container must keep container-outlives refusal: {run:?}"
    );
    assert_eq!(
        run.leak_count(),
        0,
        "refused uncontracted container publication must not falsely accuse a leak: {run:?}"
    );
}

#[test]
fn local_unattached_container_out_of_scope_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    struct Container local;
    void *p = q_alloc();
    c_push(p, &local);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "publication into local unattached container must stay Unknown: {run:?}"
    );
    assert!(
        run.has_container_refusal(),
        "publication into local unattached container must keep container-outlives refusal: {run:?}"
    );
    assert_eq!(
        run.leak_count(),
        0,
        "refused local container publication must not falsely accuse a leak: {run:?}"
    );
}

#[test]
fn pointer_valued_global_container_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
struct Container *global_container_ptr;
void subject(void) {
    void *p = q_alloc();
    c_push(p, global_container_ptr);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "publication into pointer-valued global container must stay Unknown: {run:?}"
    );
    assert_eq!(
        run.leak_count(),
        0,
        "refused global-pointer container publication must not falsely accuse a leak: {run:?}"
    );
}

#[test]
fn formal_container_released_in_body_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(struct Container *c) {
    void *p = q_alloc();
    c_push(p, c);
    q_free(c);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "publication into formal container released in same body must stay Unknown: {run:?}"
    );
    assert!(
        run.has_container_refusal(),
        "publication into released formal container must keep container-outlives refusal: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: publication of an owned allocation into an unrebound
// formal container (direct, member address, or single-write derived local)
// via contracted `c_push` certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn publication_into_unrebound_formal_container_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(struct Container *c) {
    void *p = q_alloc();
    c_push(p, c);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "publication into unrebound formal container must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "publication into unrebound formal container must have no diagnostics: {run:?}"
    );
}

#[test]
fn publication_into_unrebound_formal_member_and_derived_local_certifies_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        "\
void subject(struct Container *c) {
    void *p = q_alloc();
    c_push(p, &c->head);
}
",
        "\
void subject(struct Container *c) {
    struct Container *d = c;
    void *p = q_alloc();
    c_push(p, d);
}
",
    ];
    for source in cases {
        let run = run_subject(source);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "publication into unrebound formal chain must certify Safe:\n{source}\n{run:?}"
        );
        assert!(
            run.diagnostics.is_empty(),
            "publication into unrebound formal chain must have no diagnostics:\n{source}\n{run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/container_root_reach_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "container_root_reach_boundary",
        "subject",
        "container_root_reach_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "container_root_reach_boundary.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "rebound_container_formal_before_push_stays_non_safe",
                rebound_container_formal_before_push_stays_non_safe as fn(),
            ),
            (
                "overwritten_derived_container_pointer_before_push_stays_non_safe",
                overwritten_derived_container_pointer_before_push_stays_non_safe as fn(),
            ),
            (
                "container_loaded_from_uncontracted_call_stays_non_safe",
                container_loaded_from_uncontracted_call_stays_non_safe as fn(),
            ),
            (
                "local_unattached_container_out_of_scope_stays_non_safe",
                local_unattached_container_out_of_scope_stays_non_safe as fn(),
            ),
            (
                "pointer_valued_global_container_stays_non_safe",
                pointer_valued_global_container_stays_non_safe as fn(),
            ),
            (
                "formal_container_released_in_body_stays_non_safe",
                formal_container_released_in_body_stays_non_safe as fn(),
            ),
            (
                "publication_into_unrebound_formal_container_certifies_safe",
                publication_into_unrebound_formal_container_certifies_safe as fn(),
            ),
            (
                "publication_into_unrebound_formal_member_and_derived_local_certifies_safe",
                publication_into_unrebound_formal_member_and_derived_local_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/container_root_reach_boundary.verdicts.lock"
    ));
}
