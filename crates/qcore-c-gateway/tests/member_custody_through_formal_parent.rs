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

//! Card `MEMBER-CUSTODY-THROUGH-FORMAL-PARENT`: fail-closed refusal to publish
//! a plain `Borrowed` summary when a local `static` helper mutates member
//! custody on a formal parent it keeps live.
//!
//! Negative fail-closed controls verify:
//! 1. A local `static` helper freeing `parent->child` while keeping `parent`
//!    live (directly or with a null check and clear) publishes no plain
//!    `Borrowed` summary, keeping a local-parent caller non-`Safe`.
//! 2. A local `static` helper passing `&parent->child` to a releasing callee
//!    while keeping `parent` live stays `Unknown` and keeps the caller
//!    non-`Safe`.
//! 3. A local `static` helper storing `q_alloc()` directly or via a local
//!    pointer into `parent->child` while keeping `parent` live stays `Unknown`
//!    and keeps the caller non-`Safe`.
//! 4. A local `static` helper storing another formal pointer into
//!    `parent->child` while keeping `parent` live publishes no plain
//!    `Borrowed` summary and keeps a local-parent caller non-`Safe`.
//! 5. A local `static` helper freeing `parent->child` twice while keeping
//!    `parent` live stays `Unknown` and keeps the caller non-`Safe`.
//!
//! Positive controls verify:
//! 1. A local `static` helper that only reads a scalar field `parent->count`
//!    publishes a validated `ContractTrust::InferredValidated` `Borrowed`
//!    summary and certifies a caller allocating and freeing `parent` as `Safe`.
//! 2. A local `static` destructor that releases `parent->child` and also
//!    releases `parent` afterwards (rule 5k P4) publishes a validated
//!    `Released` summary (never `Borrowed`) and certifies its caller `Safe`.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ContractTrust, LegacyProgramSummary, ResourceContracts,
    ResourceParameterMode, ResourceSummaryRecord, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_free_nonnull(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
void *q_alloc(__SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
void q_free_nonnull(void *p);\n\
struct q_parent { char *child; int count; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_custody_through_formal_parent.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent member-custody-through-formal-parent test: {reason}"
            );
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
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

fn program_summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected a program summary projection, got: {other:?}"),
    }
}

fn assert_caller_non_safe(label: &str, body: &str, helper: &str, helper_must_be_unknown: bool) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: kept-parent member-custody mutation must never certify unit Safe"
    );
    let summary = program_summary(&result);
    let helper_summary = summary
        .functions
        .get(helper)
        .unwrap_or_else(|| panic!("{label}: missing projection for helper `{helper}`"));
    if helper_must_be_unknown {
        assert_eq!(
            helper_summary.status,
            AnalysisStatus::Unknown,
            "{label}: helper `{helper}` must stay Unknown (fail-closed refusal)"
        );
    }
    let caller_summary = summary
        .functions
        .get("w")
        .unwrap_or_else(|| panic!("{label}: missing projection for caller `w`"));
    assert_ne!(
        caller_summary.status,
        AnalysisStatus::Safe,
        "{label}: caller `w` must stay non-Safe when `{helper}` mutates member custody on a kept formal parent"
    );
}

fn assert_safe_with_summary(label: &str, body: &str, helper: &str) -> Vec<ResourceSummaryRecord> {
    let result = analyze(body);
    let certificate = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate,
        other => panic!("{label}: expected Safe, got {other:?}\n{body}"),
    };
    check_legacy_safety_certificate(&certificate)
        .expect("a Safe result must carry a certificate that independently rechecks");
    let helper_summary = certificate
        .summary
        .functions
        .get(helper)
        .unwrap_or_else(|| panic!("{label}: missing projection for helper `{helper}`"));
    assert_eq!(
        helper_summary.status,
        AnalysisStatus::Safe,
        "{label}: helper `{helper}` must certify Safe"
    );
    assert!(
        helper_summary.diagnostics.is_empty(),
        "{label}: helper `{helper}` must have no diagnostics: {:?}",
        helper_summary.diagnostics
    );
    let caller_summary = certificate
        .summary
        .functions
        .get("w")
        .unwrap_or_else(|| panic!("{label}: missing projection for caller `w`"));
    assert_eq!(
        caller_summary.status,
        AnalysisStatus::Safe,
        "{label}: caller `w` must certify Safe"
    );
    assert!(
        caller_summary.diagnostics.is_empty(),
        "{label}: caller `w` must have no diagnostics: {:?}",
        caller_summary.diagnostics
    );
    certificate.summaries
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn kept_parent_member_release_stays_non_safe_for_caller() {
    assert_caller_non_safe(
        "helper frees `parent->child` while keeping `parent` live",
        "\
static void drop_child(struct q_parent *parent) {
    q_free(parent->child);
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    drop_child(parent);
    q_free(parent);
}",
        "drop_child",
        false,
    );
}

#[test]
fn kept_parent_member_release_and_clear_stays_non_safe_for_caller() {
    assert_caller_non_safe(
        "helper checks, frees, and clears `parent->child` while keeping `parent` live",
        "\
static void clear_child(struct q_parent *parent) {
    if (parent->child) {
        q_free(parent->child);
        parent->child = 0;
    }
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    clear_child(parent);
    q_free(parent);
}",
        "clear_child",
        false,
    );
}

#[test]
fn kept_parent_member_address_release_stays_non_safe() {
    assert_caller_non_safe(
        "helper passes `&parent->child` to a releasing callee while keeping `parent` live",
        "\
static void drop_child_addr(struct q_parent *parent) {
    q_free_nonnull(&parent->child);
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    drop_child_addr(parent);
    q_free(parent);
}",
        "drop_child_addr",
        true,
    );
}

#[test]
fn kept_parent_store_owned_allocation_stays_non_safe() {
    assert_caller_non_safe(
        "helper stores `q_alloc()` directly into `parent->child` while keeping `parent` live",
        "\
static void store_owned_child(struct q_parent *parent) {
    parent->child = q_alloc(8);
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    store_owned_child(parent);
    q_free(parent);
}",
        "store_owned_child",
        false,
    );
}

#[test]
fn kept_parent_store_owned_local_pointer_stays_non_safe() {
    assert_caller_non_safe(
        "helper allocates a local owned pointer and stores it into `parent->child` while keeping `parent` live",
        "\
static void store_local_child(struct q_parent *parent) {
    char *p = q_alloc(8);
    if (!p) {
        return;
    }
    parent->child = p;
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    store_local_child(parent);
    q_free(parent);
}",
        "store_local_child",
        false,
    );
}

#[test]
fn kept_parent_store_formal_pointer_stays_non_safe_for_local_caller() {
    assert_caller_non_safe(
        "helper stores another formal pointer into `parent->child` while keeping `parent` live",
        "\
static void store_formal_child(struct q_parent *parent, char *p) {
    parent->child = p;
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    char *buf = q_alloc(8);
    if (!parent || !buf) {
        q_free(parent);
        q_free(buf);
        return;
    }
    store_formal_child(parent, buf);
    q_free(buf);
    q_free(parent);
}",
        "store_formal_child",
        false,
    );
}

#[test]
fn kept_parent_double_member_release_stays_non_safe() {
    assert_caller_non_safe(
        "helper releases `parent->child` twice while keeping `parent` live",
        "\
static void drop_child_twice(struct q_parent *parent) {
    q_free(parent->child);
    q_free(parent->child);
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    drop_child_twice(parent);
    q_free(parent);
}",
        "drop_child_twice",
        true,
    );
}

// -- Positive controls --------------------------------------------------------

#[test]
fn scalar_reading_helper_publishes_borrowed_summary_and_certifies_caller_safe() {
    if !clang_available() {
        return;
    }
    let summaries = assert_safe_with_summary(
        "helper only reads scalar `parent->count`; caller allocates and frees `parent`",
        "\
static int read_count(struct q_parent *parent) {
    if (!parent) {
        return 0;
    }
    return parent->count;
}
int w(void) {
    struct q_parent *parent = q_alloc(16);
    int c;
    if (!parent) {
        return 0;
    }
    c = read_count(parent);
    q_free(parent);
    return c;
}",
        "read_count",
    );
    let record = summaries
        .iter()
        .find(|record| record.function == "read_count")
        .expect("pure scalar-reading helper must publish a validated summary record");
    assert_eq!(record.trust, ContractTrust::InferredValidated);
    assert_eq!(
        record.contract.parameters,
        vec![ResourceParameterMode::Borrowed]
    );
}

#[test]
fn destructor_releasing_member_and_parent_certifies_caller_safe() {
    if !clang_available() {
        return;
    }
    let summaries = assert_safe_with_summary(
        "destructor releases `parent->child` and releases `parent` afterwards (rule 5k P4)",
        "\
static void destroy_parent(struct q_parent *parent) {
    if (!parent) {
        return;
    }
    if (parent->child) {
        q_free(parent->child);
    }
    q_free(parent);
}
void w(void) {
    struct q_parent *parent = q_alloc(16);
    if (!parent) {
        return;
    }
    destroy_parent(parent);
}",
        "destroy_parent",
    );
    let record = summaries
        .iter()
        .find(|record| record.function == "destroy_parent")
        .expect("rule 5k P4 destructor must publish a validated summary record");
    assert_eq!(record.trust, ContractTrust::InferredValidated);
    assert_eq!(
        record.contract.parameters,
        vec![ResourceParameterMode::Released { nullable: true }]
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_custody_through_formal_parent.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_custody_through_formal_parent",
        "w",
        "member_custody_through_formal_parent",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_custody_through_formal_parent.qv",
            CONTRACTS,
        )]),
        &[
            (
                "kept_parent_member_release_stays_non_safe_for_caller",
                kept_parent_member_release_stays_non_safe_for_caller as fn(),
            ),
            (
                "kept_parent_member_release_and_clear_stays_non_safe_for_caller",
                kept_parent_member_release_and_clear_stays_non_safe_for_caller as fn(),
            ),
            (
                "kept_parent_member_address_release_stays_non_safe",
                kept_parent_member_address_release_stays_non_safe as fn(),
            ),
            (
                "kept_parent_store_owned_allocation_stays_non_safe",
                kept_parent_store_owned_allocation_stays_non_safe as fn(),
            ),
            (
                "kept_parent_store_owned_local_pointer_stays_non_safe",
                kept_parent_store_owned_local_pointer_stays_non_safe as fn(),
            ),
            (
                "kept_parent_store_formal_pointer_stays_non_safe_for_local_caller",
                kept_parent_store_formal_pointer_stays_non_safe_for_local_caller as fn(),
            ),
            (
                "kept_parent_double_member_release_stays_non_safe",
                kept_parent_double_member_release_stays_non_safe as fn(),
            ),
            (
                "scalar_reading_helper_publishes_borrowed_summary_and_certifies_caller_safe",
                scalar_reading_helper_publishes_borrowed_summary_and_certifies_caller_safe
                    as fn(),
            ),
            (
                "destructor_releasing_member_and_parent_certifies_caller_safe",
                destructor_releasing_member_and_parent_certifies_caller_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_custody_through_formal_parent.verdicts.lock"
    ));
}
