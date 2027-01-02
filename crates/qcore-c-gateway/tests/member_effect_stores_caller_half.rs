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

//! Card `MEMBER-EFFECT-STORES-CALLER-HALF` (rule 38k / rule 10v): fail-closed
//! caller-side handling when a local `static` helper hands off an owned
//! allocation into a formal's member (`parent->slot`).
//!
//! Negative fail-closed controls verify:
//! 1. Caller allocates `struct q_box *b = q_alloc(16)`, calls a local `static`
//!    helper `fill_box` that stores `b->item = q_alloc(8)`, and frees only `b`:
//!    even though `fill_box` admits its own body under `mes_caller_slot`, its
//!    summary is withheld and caller `subject` stays `Unknown` (never `Safe`).
//! 2. Caller allocates `struct q_box *b = q_alloc(16)`, calls a local `static`
//!    helper `fill_box_local` that allocates a local owned pointer and stores
//!    it into `b->item`, and frees only `b`: caller `subject` stays `Unknown`.
//! 3. Caller declares a stack-local `struct q_box b;`, calls `fill_box(&b)`,
//!    and returns without freeing `b.item`: caller `subject` stays `Unknown`.
//! 4. Caller passes its own formal parameter `struct q_box *b` to `fill_box(b)`
//!    (formal parent cascade): caller `subject` stays `Unknown`.
//! 5. Caller allocates `struct q_outer *o = q_alloc(32)`, calls a local
//!    `static` helper storing `o->inner.item = q_alloc(8)`, and frees only `o`:
//!    caller `subject` stays `Unknown`.
//!
//! Positive controls verify:
//! 1. Caller directly allocates both `struct q_box *b` and `void *item` and
//!    frees both on every path: certifies `Safe` with an independently
//!    rechecked safety certificate.
//! 2. Caller allocates `struct q_box *b`, calls a pure scalar-init helper
//!    `init_count(b)` (which writes only `b->count = 1` under a null guard),
//!    and frees `b`: certifies `Safe` with a validated `Borrowed` summary for
//!    `init_count`.
//! 3. The hand-off helper body alone (`b->item = q_alloc(8)`) certifies `Safe`
//!    under rule 38k's stated `mes_caller_slot` premise.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ContractTrust, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, ResourceParameterMode, ResourceSummaryRecord, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::member_handoff;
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
};\n";

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
void *q_alloc(__SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
struct q_box { void *item; int count; };\n\
struct q_outer { struct q_box inner; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_effect_stores_caller_half.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent member-effect caller-half test: {reason}");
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
        "subject",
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

fn assert_caller_stays_unknown(label: &str, body: &str, helper: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: caller of member-handoff helper must never certify unit Safe, got: {result:?}"
    );
    let summary = program_summary(&result);
    let helper_summary = summary
        .functions
        .get(helper)
        .unwrap_or_else(|| panic!("{label}: missing projection for helper `{helper}`"));
    assert!(
        member_handoff::premise_carried(helper_summary),
        "{label}: helper `{helper}` must carry rule 38k's `mes_caller_slot` premise: {helper_summary:?}"
    );
    let caller_summary = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("{label}: missing projection for caller `subject`"));
    assert_eq!(
        caller_summary.status,
        AnalysisStatus::Unknown,
        "{label}: caller `subject` must stay Unknown (never Safe) when `{helper}` hands off into a member: {caller_summary:?}"
    );
}

fn assert_safe_subject(
    label: &str,
    body: &str,
) -> (LegacyFunctionSummary, Vec<ResourceSummaryRecord>) {
    let result = analyze(body);
    let certificate = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate,
        other => panic!("{label}: expected Safe, got {other:?}\n{body}"),
    };
    check_legacy_safety_certificate(&certificate)
        .expect("a Safe result must carry a certificate that independently rechecks");
    let summary = certificate
        .summary
        .functions
        .get("subject")
        .cloned()
        .unwrap_or_else(|| panic!("{label}: missing projection for `subject`"));
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "{label}: `subject` must certify Safe: {summary:?}"
    );
    assert!(
        summary.diagnostics.is_empty(),
        "{label}: `subject` must have no diagnostics: {:?}",
        summary.diagnostics
    );
    (summary, certificate.summaries)
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn fresh_box_caller_calling_direct_handoff_helper_and_freeing_only_box_stays_unknown() {
    assert_caller_stays_unknown(
        "caller allocates `struct q_box *b`, calls `fill_box(b)` storing `b->item = q_alloc(8)`, and frees only `b`",
        "\
static void fill_box(struct q_box *b) {
    b->item = q_alloc(8);
}
void subject(void) {
    struct q_box *b = q_alloc(16);
    if (!b) {
        return;
    }
    fill_box(b);
    q_free(b);
}",
        "fill_box",
    );
}

#[test]
fn fresh_box_caller_calling_local_acq_handoff_helper_and_freeing_only_box_stays_unknown() {
    assert_caller_stays_unknown(
        "caller allocates `struct q_box *b`, calls `fill_box_local(b)` storing a local owned pointer into `b->item`, and frees only `b`",
        "\
static void fill_box_local(struct q_box *b) {
    void *p = q_alloc(8);
    b->item = p;
}
void subject(void) {
    struct q_box *b = q_alloc(16);
    if (!b) {
        return;
    }
    fill_box_local(b);
    q_free(b);
}",
        "fill_box_local",
    );
}

#[test]
fn stack_local_box_caller_calling_handoff_helper_without_freeing_item_stays_unknown() {
    assert_caller_stays_unknown(
        "caller passes stack-local `&b` to `fill_box` and returns without freeing `b.item`",
        "\
static void fill_box(struct q_box *b) {
    b->item = q_alloc(8);
}
void subject(void) {
    struct q_box b;
    b.item = 0;
    b.count = 0;
    fill_box(&b);
}",
        "fill_box",
    );
}

#[test]
fn formal_parent_caller_cascading_handoff_helper_stays_unknown() {
    assert_caller_stays_unknown(
        "caller forwards its own formal `struct q_box *b` to `fill_box(b)` (formal parent cascade)",
        "\
static void fill_box(struct q_box *b) {
    b->item = q_alloc(8);
}
void subject(struct q_box *b) {
    fill_box(b);
}",
        "fill_box",
    );
}

#[test]
fn nested_member_handoff_helper_caller_freeing_only_outer_stays_unknown() {
    assert_caller_stays_unknown(
        "caller allocates `struct q_outer *o`, calls `fill_outer(o)` storing `o->inner.item = q_alloc(8)`, and frees only `o`",
        "\
static void fill_outer(struct q_outer *o) {
    o->inner.item = q_alloc(8);
}
void subject(void) {
    struct q_outer *o = q_alloc(32);
    if (!o) {
        return;
    }
    fill_outer(o);
    q_free(o);
}",
        "fill_outer",
    );
}

// -- Positive controls --------------------------------------------------------

#[test]
fn caller_directly_allocating_and_freeing_both_item_and_box_certifies_safe() {
    if !clang_available() {
        return;
    }
    let _ = assert_safe_subject(
        "caller directly allocates and frees both `struct q_box *b` and `void *item`",
        "\
void subject(void) {
    struct q_box *b = q_alloc(16);
    if (!b) {
        return;
    }
    void *item = q_alloc(8);
    if (!item) {
        q_free(b);
        return;
    }
    q_free(item);
    q_free(b);
}",
    );
}

#[test]
fn caller_calling_pure_scalar_init_helper_and_freeing_box_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_summary, summaries) = assert_safe_subject(
        "caller allocates `struct q_box *b`, calls pure scalar-init helper `init_count(b)`, and frees `b`",
        "\
static void init_count(struct q_box *b) {
    if (!b) {
        return;
    }
    b->count = 1;
}
void subject(void) {
    struct q_box *b = q_alloc(16);
    if (!b) {
        return;
    }
    init_count(b);
    q_free(b);
}",
    );
    let record = summaries
        .iter()
        .find(|record| record.function == "init_count")
        .expect("pure scalar-init helper must publish a validated summary record");
    assert_eq!(record.trust, ContractTrust::InferredValidated);
    assert_eq!(
        record.contract.parameters,
        vec![ResourceParameterMode::Borrowed]
    );
}

#[test]
fn handoff_helper_body_alone_certifies_safe_under_mes_caller_slot_premise() {
    if !clang_available() {
        return;
    }
    let (summary, _summaries) = assert_safe_subject(
        "standalone rule-38k hand-off helper body admits under `mes_caller_slot`",
        "\
void subject(struct q_box *b) {
    b->item = q_alloc(8);
}",
    );
    assert!(
        member_handoff::premise_carried(&summary),
        "admitted member hand-off body must carry `mes_caller_slot`: {summary:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_effect_stores_caller_half.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_effect_stores_caller_half",
        "subject",
        "member_effect_stores_caller_half",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_effect_stores_caller_half.qv",
            CONTRACTS,
        )]),
        &[
            (
                "fresh_box_caller_calling_direct_handoff_helper_and_freeing_only_box_stays_unknown",
                fresh_box_caller_calling_direct_handoff_helper_and_freeing_only_box_stays_unknown
                    as fn(),
            ),
            (
                "fresh_box_caller_calling_local_acq_handoff_helper_and_freeing_only_box_stays_unknown",
                fresh_box_caller_calling_local_acq_handoff_helper_and_freeing_only_box_stays_unknown
                    as fn(),
            ),
            (
                "stack_local_box_caller_calling_handoff_helper_without_freeing_item_stays_unknown",
                stack_local_box_caller_calling_handoff_helper_without_freeing_item_stays_unknown
                    as fn(),
            ),
            (
                "formal_parent_caller_cascading_handoff_helper_stays_unknown",
                formal_parent_caller_cascading_handoff_helper_stays_unknown as fn(),
            ),
            (
                "nested_member_handoff_helper_caller_freeing_only_outer_stays_unknown",
                nested_member_handoff_helper_caller_freeing_only_outer_stays_unknown as fn(),
            ),
            (
                "caller_directly_allocating_and_freeing_both_item_and_box_certifies_safe",
                caller_directly_allocating_and_freeing_both_item_and_box_certifies_safe as fn(),
            ),
            (
                "caller_calling_pure_scalar_init_helper_and_freeing_box_certifies_safe",
                caller_calling_pure_scalar_init_helper_and_freeing_box_certifies_safe as fn(),
            ),
            (
                "handoff_helper_body_alone_certifies_safe_under_mes_caller_slot_premise",
                handoff_helper_body_alone_certifies_safe_under_mes_caller_slot_premise as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_effect_stores_caller_half.verdicts.lock"
    ));
}
