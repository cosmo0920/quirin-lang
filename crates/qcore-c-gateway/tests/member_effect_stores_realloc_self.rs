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

//! Card `MEMBER-EFFECT-STORES-REALLOC-SELF` (rule 38k): fail-closed refusal
//! for nullable realloc self-assignment into a formal's member.
//!
//! Negative fail-closed controls verify:
//! 1. Direct nullable realloc self-assignment `s->buf = q_realloc(s->buf, n)`
//!    (the `rd_list_grow` / `rd_kafka_topic_partition_list_grow` shape) stays
//!    non-`Safe` (`Unknown`) because on `NULL` return the original `s->buf` is
//!    overwritten and leaked.
//! 2. Direct nullable realloc self-assignment into a nested embedded member
//!    `o->inner.buf = q_realloc(o->inner.buf, n)` stays non-`Safe` (`Unknown`).
//! 3. Direct realloc self-assignment even with a `nonnull` reallocation clause
//!    `s->buf = q_realloc_nonnull(s->buf, n)` stays non-`Safe` (`Unknown`)
//!    under rule 38k (`ValueKind::Reallocated` is never admitted).
//! 4. Unguarded temp-variable realloc stored into a formal's member
//!    (`void *tmp = q_realloc(s->buf, n); s->buf = tmp;`) stays non-`Safe`
//!    (`Unknown`).
//! 5. Guarded temp-variable realloc stored into a formal's member
//!    (`void *tmp = q_realloc(s->buf, n); if (!tmp) return -1; s->buf = tmp;`)
//!    stays non-`Safe` (`Unknown`) because `s->buf` is an untracked member read
//!    outside `#mes_store` / `#mes_null_test`.
//! 6. Direct local realloc self-assignment (`p = q_realloc(p, n);`) stays
//!    non-`Safe` (leaks the original block on `NULL` return).
//!
//! Positive controls verify:
//! 1. Local temp-variable guarded realloc
//!    (`void *tmp = q_realloc(p, n); if (!tmp) { q_free(p); return; } q_free(tmp);`)
//!    certifies `Safe` with an independently rechecked safety certificate.
//! 2. Local temp-variable guarded realloc after a nullable initial allocation
//!    (`void *p = q_alloc(n); if (!p) return; void *tmp = q_realloc(p, n); ...`)
//!    certifies `Safe`.
//! 3. Direct non-realloc owned member hand-off (`s->buf = q_alloc(n);`)
//!    certifies `Safe` under the stated `mes_caller_slot` premise.
//! 4. Rule-38k decision unit check (`member_handoff::decide`) refuses
//!    `ValueKind::Reallocated` with `Reason::ReallocSelf` when
//!    `nonnull_clause == false` and `Reason::ValueShape` when
//!    `nonnull_clause == true`.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::member_handoff::{self, Reason, ValueKind};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_alloc_nonnull(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn q_realloc(p: ptr<mut, u8>, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_owned(p, nonnull);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_reallocated(p, nullable);\n\
};\n\
extern fn q_realloc_nonnull(p: ptr<mut, u8>, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_owned(p, nonnull);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_reallocated(p, nonnull);\n\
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
void *q_alloc_nonnull(__SIZE_TYPE__ n);\n\
void *q_realloc(void *p, __SIZE_TYPE__ n);\n\
void *q_realloc_nonnull(void *p, __SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
struct q_buf { void *buf; __SIZE_TYPE__ cap; };\n\
struct q_outer { struct q_buf inner; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_effect_stores_realloc_self.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent member-effect realloc-self test: {reason}");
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

fn subject_summary(result: &UnrestrictedLegacyResult) -> &LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected a program summary projection, got: {other:?}"),
    };
    program
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("missing summary row for `subject`: {result:?}"))
}

fn assert_non_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: fixture must never certify Safe, got: {result:?}"
    );
    let summary = subject_summary(&result);
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "{label}: `subject` must stay non-Safe: {summary:?}"
    );
}

fn assert_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "{label}: fixture must refuse fail-closed as Unknown, got: {result:?}"
    );
    let summary = subject_summary(&result);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "{label}: `subject` must stay Unknown: {summary:?}"
    );
}

fn assert_safe(label: &str, body: &str) -> LegacyFunctionSummary {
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
    summary
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn direct_nullable_realloc_self_assignment_into_member_stays_unknown() {
    assert_unknown(
        "direct nullable realloc self-assignment `s->buf = q_realloc(s->buf, n)`",
        "\
void subject(struct q_buf *s, __SIZE_TYPE__ n) {
    s->buf = q_realloc(s->buf, n);
}",
    );
}

#[test]
fn direct_nullable_realloc_self_assignment_into_nested_member_stays_unknown() {
    assert_unknown(
        "direct nullable realloc self-assignment into nested member `o->inner.buf`",
        "\
void subject(struct q_outer *o, __SIZE_TYPE__ n) {
    o->inner.buf = q_realloc(o->inner.buf, n);
}",
    );
}

#[test]
fn direct_nonnull_realloc_self_assignment_into_member_stays_unknown() {
    assert_unknown(
        "direct realloc self-assignment with nonnull clause still refused under rule 38k",
        "\
void subject(struct q_buf *s, __SIZE_TYPE__ n) {
    s->buf = q_realloc_nonnull(s->buf, n);
}",
    );
}

#[test]
fn unguarded_temp_realloc_stored_into_member_stays_unknown() {
    assert_unknown(
        "unguarded temp realloc stored into formal member leaks original `s->buf` on NULL",
        "\
void subject(struct q_buf *s, __SIZE_TYPE__ n) {
    void *tmp = q_realloc(s->buf, n);
    s->buf = tmp;
}",
    );
}

#[test]
fn guarded_temp_realloc_stored_into_member_stays_unknown() {
    assert_unknown(
        "guarded temp realloc stored into formal member stays refused without member tracking",
        "\
int subject(struct q_buf *s, __SIZE_TYPE__ n) {
    void *tmp = q_realloc(s->buf, n);
    if (!tmp) {
        return -1;
    }
    s->buf = tmp;
    return 0;
}",
    );
}

#[test]
fn direct_local_nullable_realloc_self_assignment_stays_non_safe() {
    assert_non_safe(
        "direct local nullable realloc self-assignment `p = q_realloc(p, n)` leaks on NULL",
        "\
void subject(__SIZE_TYPE__ n) {
    void *p = q_alloc_nonnull(n);
    p = q_realloc(p, n);
    if (!p) {
        return;
    }
    q_free(p);
}",
    );
}

// -- Positive controls --------------------------------------------------------

#[test]
fn local_temp_guarded_realloc_after_nonnull_alloc_certifies_safe() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "local temp-variable guarded realloc frees original `p` on NULL and `tmp` on success",
        "\
void subject(__SIZE_TYPE__ n) {
    void *p = q_alloc_nonnull(n);
    void *tmp = q_realloc(p, n);
    if (!tmp) {
        q_free(p);
        return;
    }
    q_free(tmp);
}",
    );
}

#[test]
fn local_temp_guarded_realloc_after_nullable_alloc_certifies_safe() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "local temp-variable guarded realloc after guarded nullable allocation",
        "\
void subject(__SIZE_TYPE__ n) {
    void *p = q_alloc(n);
    if (!p) {
        return;
    }
    void *tmp = q_realloc(p, n);
    if (!tmp) {
        q_free(p);
        return;
    }
    q_free(tmp);
}",
    );
}

#[test]
fn owned_non_realloc_member_handoff_certifies_safe_under_premise() {
    if !clang_available() {
        return;
    }
    let summary = assert_safe(
        "non-realloc owned allocation stored into formal member admits under mes_caller_slot",
        "\
void subject(struct q_buf *s, __SIZE_TYPE__ n) {
    s->buf = q_alloc(n);
}",
    );
    assert!(
        member_handoff::premise_carried(&summary),
        "admitted member handoff must carry `mes_caller_slot`: {summary:?}"
    );
}

#[test]
fn rule_38k_decide_refuses_reallocated_value_kind_fail_closed() {
    let nullable_realloc = member_handoff::admitting(ValueKind::Reallocated);
    assert_eq!(
        member_handoff::decide(&nullable_realloc),
        Err(Reason::ReallocSelf)
    );
    assert_eq!(
        Reason::ReallocSelf.formula(),
        "(#mes_reallocates() && !#mes_nonnull_clause())"
    );

    let mut nonnull_realloc = member_handoff::admitting(ValueKind::Reallocated);
    nonnull_realloc.nonnull_clause = true;
    assert_eq!(
        member_handoff::decide(&nonnull_realloc),
        Err(Reason::ValueShape)
    );

    let owned = member_handoff::admitting(ValueKind::OwnedResult);
    assert_eq!(member_handoff::decide(&owned), Ok(()));
}

/// Every case above, replayed and pinned by
/// `locks/member_effect_stores_realloc_self.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_effect_stores_realloc_self",
        "subject",
        "member_effect_stores_realloc_self",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_effect_stores_realloc_self.qv",
            CONTRACTS,
        )]),
        &[
            (
                "direct_nullable_realloc_self_assignment_into_member_stays_unknown",
                direct_nullable_realloc_self_assignment_into_member_stays_unknown as fn(),
            ),
            (
                "direct_nullable_realloc_self_assignment_into_nested_member_stays_unknown",
                direct_nullable_realloc_self_assignment_into_nested_member_stays_unknown as fn(),
            ),
            (
                "direct_nonnull_realloc_self_assignment_into_member_stays_unknown",
                direct_nonnull_realloc_self_assignment_into_member_stays_unknown as fn(),
            ),
            (
                "unguarded_temp_realloc_stored_into_member_stays_unknown",
                unguarded_temp_realloc_stored_into_member_stays_unknown as fn(),
            ),
            (
                "guarded_temp_realloc_stored_into_member_stays_unknown",
                guarded_temp_realloc_stored_into_member_stays_unknown as fn(),
            ),
            (
                "direct_local_nullable_realloc_self_assignment_stays_non_safe",
                direct_local_nullable_realloc_self_assignment_stays_non_safe as fn(),
            ),
            (
                "local_temp_guarded_realloc_after_nonnull_alloc_certifies_safe",
                local_temp_guarded_realloc_after_nonnull_alloc_certifies_safe as fn(),
            ),
            (
                "local_temp_guarded_realloc_after_nullable_alloc_certifies_safe",
                local_temp_guarded_realloc_after_nullable_alloc_certifies_safe as fn(),
            ),
            (
                "owned_non_realloc_member_handoff_certifies_safe_under_premise",
                owned_non_realloc_member_handoff_certifies_safe_under_premise as fn(),
            ),
            (
                "rule_38k_decide_refuses_reallocated_value_kind_fail_closed",
                rule_38k_decide_refuses_reallocated_value_kind_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_effect_stores_realloc_self.verdicts.lock"
    ));
}
