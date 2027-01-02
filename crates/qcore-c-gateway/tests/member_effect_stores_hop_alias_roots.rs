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

//! Card `MEMBER-EFFECT-STORES-HOP-AND-ALIAS-ROOTS`: fail-closed refusal of
//! rule-38k member-effect hand-off stores past a pointer/indexed hop below
//! the formal (`!#mes_in(#mes_place,#mes_parent)`) or through a local alias
//! of the formal (`!#mes_formal_root()`).
//!
//! Negative fail-closed controls verify:
//! 1. Storing `q_alloc()` past a pointer hop below the formal
//!    (`p->inner->slot = q_alloc()`) stays non-`Safe` (`Unknown`).
//! 2. Storing a local acquisition past a pointer hop (`char *buf = q_alloc();
//!    p->inner->slot = buf;`) or past a multi-hop chain
//!    (`p->inner->nested->slot = q_alloc()`) stays non-`Safe`.
//! 3. Storing `q_alloc()` past an indexed element hop
//!    (`p->items[idx].slot = q_alloc()`, `rd_kafkap_Fetch_reply_tags_set_topic`
//!    shape) stays non-`Safe`.
//! 4. Storing `q_alloc()` or a local acquisition through a local alias of the
//!    formal (`struct S *a = p; a->slot = q_alloc()`) stays non-`Safe`.
//! 5. Storing through a cast local alias of a `void *` formal
//!    (`struct S *a = (struct S *)ctx; a->slot = q_alloc()`, `unpack_opts_unit`
//!    shape) stays non-`Safe`.
//! 6. Storing through a union member (`p->u.slot = q_alloc()`) stays non-`Safe`.
//! 7. Invoking a pure rule-70 setter with a local alias (`struct S *a = p;
//!    set_slot(a, q_alloc());`) or pointer hop (`set_slot(p->inner, q_alloc());`)
//!    stays non-`Safe`.
//! 8. Rule-38k's pure decision function `member_handoff::decide` and setter
//!    decision function `member_handoff::decide_setter` refuse `formal_root =
//!    false` (`Reason::LocalAliasOfFormal`) and `place_shape = false`
//!    (`Reason::PlaceShape`) fail-closed.
//!
//! Positive controls verify:
//! 1. Direct owned allocations released cleanly with `q_free` (non-null and
//!    nullable checked) certify `Safe` without needing `mes_caller_slot`, and
//!    their certificates independently recheck.
//! 2. Direct single-hop owned hand-offs on an unrebound formal
//!    (`p->slot = q_alloc()` and `p->embedded.slot = q_alloc()`) certify `Safe`
//!    under `mes_caller_slot`, and their certificates independently recheck.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::member_handoff::{
    self, Reason, SetterDecision, ValueKind, admitting, admitting_setter, decide, decide_setter,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn q_maybe_alloc(n: usize) -> ptr<mut, u8>\n\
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
char *q_alloc(__SIZE_TYPE__ n);\n\
char *q_maybe_alloc(__SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
struct Inner { char *slot; struct Inner *nested; };\n\
struct Embedded { char *slot; };\n\
struct Item { char *slot; };\n\
union SlotUnion { char *slot; int tag; };\n\
struct S {\n\
    char *slot;\n\
    struct Inner *inner;\n\
    struct Embedded embedded;\n\
    struct Item *items;\n\
    union SlotUnion u;\n\
};\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_effect_stores_hop_alias_roots.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent member-effect hop/alias test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
        &format!("entry: {entry}"),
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

fn assert_non_safe(label: &str, body: &str, entry: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body, entry);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: hop/alias hand-off fixture must never certify Safe"
    );
    let summary = program_summary(&result);
    let fn_summary = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("{label}: missing projection for `{entry}`"));
    assert_eq!(
        fn_summary.status,
        AnalysisStatus::Unknown,
        "{label}: `{entry}` must stay Unknown (fail-closed refusal)"
    );
}

fn assert_safe(label: &str, body: &str, entry: &str) -> LegacyFunctionSummary {
    let result = analyze(body, entry);
    let certificate = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate,
        other => panic!("{label}: expected Safe, got {other:?}\n{body}"),
    };
    check_legacy_safety_certificate(&certificate)
        .expect("a Safe result must carry a certificate that independently rechecks");
    let fn_summary = certificate
        .summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("{label}: missing projection for `{entry}`"))
        .clone();
    assert_eq!(
        fn_summary.status,
        AnalysisStatus::Safe,
        "{label}: `{entry}` must certify Safe"
    );
    assert!(
        fn_summary.diagnostics.is_empty(),
        "{label}: `{entry}` must have no diagnostics: {:?}",
        fn_summary.diagnostics
    );
    fn_summary
}

// -- Pure decision-table boundary checks --------------------------------------

#[test]
fn decision_table_refuses_hop_and_alias_roots_fail_closed() {
    assert_eq!(member_handoff::validated(), Ok(()));

    for value in [ValueKind::OwnedResult, ValueKind::LocalAcquisition] {
        let mut alias_facts = admitting(value);
        alias_facts.formal_root = false;
        assert_eq!(decide(&alias_facts), Err(Reason::LocalAliasOfFormal));
        assert_eq!(Reason::LocalAliasOfFormal.formula(), "!#mes_formal_root()");

        let mut hop_facts = admitting(value);
        hop_facts.place_shape = false;
        assert_eq!(decide(&hop_facts), Err(Reason::PlaceShape));
        assert_eq!(
            Reason::PlaceShape.formula(),
            "!#mes_in(#mes_place,#mes_parent)"
        );

        let mut setter_alias = admitting_setter(value);
        setter_alias.stores[0].formal_root = false;
        assert_eq!(decide_setter(&setter_alias), SetterDecision::Fallback);

        let mut setter_hop = admitting_setter(value);
        setter_hop.stores[0].place_shape = false;
        assert_eq!(decide_setter(&setter_hop), SetterDecision::Fallback);

        assert_eq!(decide(&admitting(value)), Ok(()));
    }
}

// -- Negative fail-closed controls: pointer hops below the formal -------------

#[test]
fn pointer_hop_direct_call_store_stays_non_safe() {
    assert_non_safe(
        "storing q_alloc() past a pointer hop `p->inner->slot = q_alloc(16)`",
        "void subject(struct S *p) { p->inner->slot = q_alloc(16); }",
        "subject",
    );
}

#[test]
fn pointer_hop_local_acquisition_store_stays_non_safe() {
    assert_non_safe(
        "storing local acquisition past a pointer hop `p->inner->slot = buf`",
        "\
void subject(struct S *p) {
    char *buf = q_alloc(16);
    p->inner->slot = buf;
}",
        "subject",
    );
}

#[test]
fn multi_pointer_hop_store_stays_non_safe() {
    assert_non_safe(
        "storing q_alloc() past two pointer hops `p->inner->nested->slot = q_alloc(16)`",
        "void subject(struct S *p) { p->inner->nested->slot = q_alloc(16); }",
        "subject",
    );
}

#[test]
fn indexed_element_hop_store_stays_non_safe() {
    assert_non_safe(
        "storing q_alloc() past an indexed element hop `p->items[idx].slot = q_alloc(16)`",
        "void subject(struct S *p, __SIZE_TYPE__ idx) { p->items[idx].slot = q_alloc(16); }",
        "subject",
    );
}

#[test]
fn union_member_store_stays_non_safe() {
    assert_non_safe(
        "storing q_alloc() into a union member `p->u.slot = q_alloc(16)`",
        "void subject(struct S *p) { p->u.slot = q_alloc(16); }",
        "subject",
    );
}

// -- Negative fail-closed controls: local aliases of the formal ---------------

#[test]
fn local_alias_of_formal_direct_call_store_stays_non_safe() {
    assert_non_safe(
        "storing q_alloc() through a local alias `struct S *a = p; a->slot = q_alloc(16)`",
        "\
void subject(struct S *p) {
    struct S *a = p;
    a->slot = q_alloc(16);
}",
        "subject",
    );
}

#[test]
fn local_alias_of_formal_local_acquisition_store_stays_non_safe() {
    assert_non_safe(
        "storing local acquisition through a local alias `struct S *a = p; a->slot = buf`",
        "\
void subject(struct S *p) {
    struct S *a = p;
    char *buf = q_alloc(16);
    a->slot = buf;
}",
        "subject",
    );
}

#[test]
fn cast_local_alias_of_void_formal_store_stays_non_safe() {
    assert_non_safe(
        "storing q_alloc() through a cast local alias of a void* formal (unpack_opts_unit shape)",
        "\
void subject(void *ctx) {
    struct S *a = (struct S *)ctx;
    a->slot = q_alloc(16);
}",
        "subject",
    );
}

// -- Negative fail-closed controls: rule-70 setter with hop or alias root -----

#[test]
fn setter_called_with_local_alias_or_pointer_hop_stays_non_safe() {
    assert_non_safe(
        "pure rule-70 setter called with a local alias `struct S *a = p; set_slot(a, q_alloc(16))`",
        "\
static void set_slot(struct S *s, char *buf) {
    s->slot = buf;
}
void subject(struct S *p) {
    struct S *a = p;
    set_slot(a, q_alloc(16));
}",
        "subject",
    );
    assert_non_safe(
        "pure rule-70 setter called with a pointer hop `set_inner_slot(p->inner, q_alloc(16))`",
        "\
static void set_inner_slot(struct Inner *in, char *buf) {
    in->slot = buf;
}
void subject(struct S *p) {
    set_inner_slot(p->inner, q_alloc(16));
}",
        "subject",
    );
}

// -- Positive controls --------------------------------------------------------

#[test]
fn direct_owned_allocation_released_cleanly_certifies_safe() {
    if !clang_available() {
        return;
    }
    let summary = assert_safe(
        "direct owned allocation released cleanly with q_free",
        "\
void subject(void) {
    char *buf = q_alloc(16);
    q_free(buf);
}",
        "subject",
    );
    assert!(
        !member_handoff::premise_carried(&summary),
        "direct owned release must not require mes_caller_slot"
    );

    let nullable_summary = assert_safe(
        "nullable direct owned allocation null-checked and released cleanly with q_free",
        "\
void subject(void) {
    char *buf = q_maybe_alloc(16);
    if (!buf) {
        return;
    }
    q_free(buf);
}",
        "subject",
    );
    assert!(
        !member_handoff::premise_carried(&nullable_summary),
        "nullable direct owned release must not require mes_caller_slot"
    );
}

#[test]
fn direct_single_hop_formal_handoff_certifies_safe_under_premise() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "direct single-hop formal hand-off `p->slot = q_alloc(16)`",
            "void subject(struct S *p) { p->slot = q_alloc(16); }",
        ),
        (
            "direct embedded-dot formal hand-off `p->embedded.slot = q_alloc(16)`",
            "void subject(struct S *p) { p->embedded.slot = q_alloc(16); }",
        ),
    ] {
        let summary = assert_safe(label, body, "subject");
        assert!(
            member_handoff::premise_carried(&summary),
            "{label}: admitted single-hop hand-off must list mes_caller_slot"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/member_effect_stores_hop_alias_roots.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_effect_stores_hop_alias_roots",
        "per-case",
        "member_effect_stores_hop_alias_roots",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_effect_stores_hop_alias_roots.qv",
            CONTRACTS,
        )]),
        &[
            (
                "decision_table_refuses_hop_and_alias_roots_fail_closed",
                decision_table_refuses_hop_and_alias_roots_fail_closed as fn(),
            ),
            (
                "pointer_hop_direct_call_store_stays_non_safe",
                pointer_hop_direct_call_store_stays_non_safe as fn(),
            ),
            (
                "pointer_hop_local_acquisition_store_stays_non_safe",
                pointer_hop_local_acquisition_store_stays_non_safe as fn(),
            ),
            (
                "multi_pointer_hop_store_stays_non_safe",
                multi_pointer_hop_store_stays_non_safe as fn(),
            ),
            (
                "indexed_element_hop_store_stays_non_safe",
                indexed_element_hop_store_stays_non_safe as fn(),
            ),
            (
                "union_member_store_stays_non_safe",
                union_member_store_stays_non_safe as fn(),
            ),
            (
                "local_alias_of_formal_direct_call_store_stays_non_safe",
                local_alias_of_formal_direct_call_store_stays_non_safe as fn(),
            ),
            (
                "local_alias_of_formal_local_acquisition_store_stays_non_safe",
                local_alias_of_formal_local_acquisition_store_stays_non_safe as fn(),
            ),
            (
                "cast_local_alias_of_void_formal_store_stays_non_safe",
                cast_local_alias_of_void_formal_store_stays_non_safe as fn(),
            ),
            (
                "setter_called_with_local_alias_or_pointer_hop_stays_non_safe",
                setter_called_with_local_alias_or_pointer_hop_stays_non_safe as fn(),
            ),
            (
                "direct_owned_allocation_released_cleanly_certifies_safe",
                direct_owned_allocation_released_cleanly_certifies_safe as fn(),
            ),
            (
                "direct_single_hop_formal_handoff_certifies_safe_under_premise",
                direct_single_hop_formal_handoff_certifies_safe_under_premise as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_effect_stores_hop_alias_roots.verdicts.lock"
    ));
}
