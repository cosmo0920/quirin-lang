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

//! Card `CELL-PROTOCOL-HOLDING-REACH-NARROWING`: conformance boundary for
//! reaching a record carrying a declared descriptor-cell protocol (`quant cell`)
//! outside versus inside its release window.
//!
//! - Negative fail-closed controls:
//!   1. Passing the protocol record `r` to a non-framed contracted call between
//!      the guard test and cell release invalidates the holding fact and stays
//!      `Unknown` (`descriptor-cell-guard-undecided`).
//!   2. Passing an unread actual (`&r->other`) to a non-framed contracted call
//!      between the guard test and cell release invalidates the holding fact
//!      and stays `Unknown` (`descriptor-cell-guard-undecided`).
//!   3. Calling an uncontracted helper inside the release window (after cell
//!      release and before restoring the guard) stays `Unknown`.
//!   4. Calling a non-framed contracted helper on a disjoint parameter `other`
//!      inside the release window stays `Unknown`
//!      (`descriptor-cell-protocol-broken`): holding-reach narrowing never
//!      applies inside the release window.
//! - Positive controls:
//!   5. Calling a contracted `Borrowed` helper on a disjoint unrelated
//!   parameter `other` before the guard-test/release sequence preserves the
//!   protocol and certifies `Safe` (with certificate recheck).
//!   6. Calling a contracted `Borrowed` helper on a disjoint unrelated
//!   parameter `other` between the guard test and cell release (outside the
//!   release window, while `r` is holding) preserves `r`'s holding cell
//!   state and certifies `Safe` (with certificate recheck).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions (plus Monkey's event-loop contract module), not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const EVENT_LOOP: &str =
    include_str!("../../../providers/qcore-provider-libevent/contracts/monkey/event_loop.qv");

// Synthetic trusted test contracts declaring a record-guard cell protocol over
// `struct proto_rec` (flag guard `== 1`) and a contracted `Borrowed` helper.
const SYNTHETIC_CONTRACTS: &str = "\
module contract;

extern fn proto_rec_protocol_host(r: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(r);
    ensures normal resource_return_none();
    quant cell #r: proto_rec.ch[0] |-> #fresh(descriptor) when #r.flag == 1;
    quant cell #r: proto_rec.ch[1] |-> #fresh(descriptor) when #r.flag == 1;
    quant cell #r: proto_rec.event.fd |-> #same(ch[0]) when #r.flag == 1;
};

extern fn borrowed_helper(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn close(fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(fd, valid);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_return_none();
};
";

// LLP64-safe C prelude: uses `__SIZE_TYPE__`, no plain `long` at contract
// positions, and no `typedef enum`.
const PRELUDE: &str = r#"
typedef __SIZE_TYPE__ size_t;
struct mk_event_loop;
struct mk_event { int fd; int type; int mask; int status; };

struct proto_rec {
    int flag;
    int ch[2];
    struct mk_event event;
    struct mk_event_loop *evl;
    int other;
};

struct other_rec {
    int value;
};

int close(int fd);
void borrowed_helper(void *p);
void uncontracted_helper(void *p);
int mk_event_channel_destroy(struct mk_event_loop *loop, int r_fd, int w_fd, void *data);
"#;

fn contracts() -> ResourceContracts {
    let sources = BTreeMap::from([
        ("monkey/event_loop.qv".to_owned(), EVENT_LOOP.to_owned()),
        (
            "cell_holding_reach_narrowing.qv".to_owned(),
            SYNTHETIC_CONTRACTS.to_owned(),
        ),
    ]);
    load_resource_contract_sources(&sources).expect("synthetic cell-protocol contracts load")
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
                "skipping Clang-dependent CELL-PROTOCOL-HOLDING-REACH-NARROWING test: {reason}"
            );
            false
        }
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn analyze(entry: &str, body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{PRELUDE}\n{body}\n");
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

fn unsupported_descriptions(outcome: &UnrestrictedLegacyResult, entry: &str) -> Vec<String> {
    let Some(summary) = summary_of(outcome) else {
        return Vec::new();
    };
    let Some(row) = summary.functions.get(entry) else {
        return Vec::new();
    };
    row.diagnostics
        .iter()
        .filter_map(|diag| match &diag.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

// --- Negative fail-closed controls ---

#[test]
fn passing_protocol_record_to_nonframed_call_between_guard_and_release_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void record_between_guard_and_release(struct proto_rec *r) {
    if (r->flag == 1) {
        borrowed_helper(r);
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("record_between_guard_and_release", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "passing protocol record r to non-framed call between guard and release must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "record_between_guard_and_release");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-guard-undecided")),
        "expected descriptor-cell-guard-undecided refusal, got {descriptions:?}"
    );
}

#[test]
fn passing_unread_actual_between_guard_and_release_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void unread_actual_between_guard_and_release(struct proto_rec *r) {
    if (r->flag == 1) {
        borrowed_helper(&r->other);
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("unread_actual_between_guard_and_release", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "passing unread actual &r->other between guard and release must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "unread_actual_between_guard_and_release");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-guard-undecided")),
        "expected descriptor-cell-guard-undecided refusal, got {descriptions:?}"
    );
}

#[test]
fn uncontracted_helper_inside_release_window_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void uncontracted_in_release_window(struct proto_rec *r, struct other_rec *other) {
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        uncontracted_helper(other);
        r->flag = 0;
    }
}
"#;
    let result = analyze("uncontracted_in_release_window", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "calling uncontracted helper inside release window must stay Unknown, got {result:?}"
    );
}

#[test]
fn disjoint_nonframed_call_inside_release_window_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Inside the release window, holding-reach narrowing does not apply: even
    // a contracted call on a disjoint parameter `other` without a callee frame
    // over `proto_rec` refuses with `descriptor-cell-protocol-broken`.
    let body = r#"
void disjoint_in_release_window(struct proto_rec *r, struct other_rec *other) {
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        borrowed_helper(other);
        r->flag = 0;
    }
}
"#;
    let result = analyze("disjoint_in_release_window", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "calling non-framed helper on disjoint parameter in release window must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "disjoint_in_release_window");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-protocol-broken")),
        "expected descriptor-cell-protocol-broken refusal, got {descriptions:?}"
    );
}

// --- Positive controls ---

#[test]
fn disjoint_borrowed_helper_before_guard_sequence_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = r#"
void disjoint_before_guard(struct proto_rec *r, struct other_rec *other) {
    borrowed_helper(other);
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("disjoint_before_guard", body);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!(
            "disjoint Borrowed helper before guard-test/release must certify Safe, got {result:?}"
        );
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
    assert_eq!(
        certificate.summary.functions["disjoint_before_guard"].status,
        AnalysisStatus::Safe
    );
}

#[test]
fn disjoint_borrowed_helper_while_holding_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = r#"
void disjoint_while_holding(struct proto_rec *r, struct other_rec *other) {
    if (r->flag == 1) {
        borrowed_helper(other);
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("disjoint_while_holding", body);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!(
            "disjoint Borrowed helper while holding outside release window must certify Safe, got {result:?}"
        );
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
    assert_eq!(
        certificate.summary.functions["disjoint_while_holding"].status,
        AnalysisStatus::Safe
    );
}

/// Every case above, replayed and pinned by
/// `locks/cell_holding_reach_narrowing.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "cell_holding_reach_narrowing",
        "per-case",
        "cell_holding_reach_narrowing",
        &verdict_lock::canonical_contracts_sha256(&[
            ("monkey/event_loop.qv", EVENT_LOOP),
            ("cell_holding_reach_narrowing.qv", SYNTHETIC_CONTRACTS),
        ]),
        &[
            (
                "passing_protocol_record_to_nonframed_call_between_guard_and_release_stays_unknown",
                passing_protocol_record_to_nonframed_call_between_guard_and_release_stays_unknown
                    as fn(),
            ),
            (
                "passing_unread_actual_between_guard_and_release_stays_unknown",
                passing_unread_actual_between_guard_and_release_stays_unknown as fn(),
            ),
            (
                "uncontracted_helper_inside_release_window_stays_unknown",
                uncontracted_helper_inside_release_window_stays_unknown as fn(),
            ),
            (
                "disjoint_nonframed_call_inside_release_window_stays_unknown",
                disjoint_nonframed_call_inside_release_window_stays_unknown as fn(),
            ),
            (
                "disjoint_borrowed_helper_before_guard_sequence_certifies_safe",
                disjoint_borrowed_helper_before_guard_sequence_certifies_safe as fn(),
            ),
            (
                "disjoint_borrowed_helper_while_holding_certifies_safe",
                disjoint_borrowed_helper_while_holding_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/cell_holding_reach_narrowing.verdicts.lock"
    ));
}
