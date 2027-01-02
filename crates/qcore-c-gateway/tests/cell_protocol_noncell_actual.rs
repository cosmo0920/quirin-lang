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

//! Card `CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD`: conformance boundary
//! for records carrying a declared cell protocol (`quant cell`) when a call
//! passes a non-protocol member or an unmodeled expression over the record.
//!
//! - Negative fail-closed controls:
//!   1. Passing a non-cell member `&r->other` to an uncontracted helper stays
//!      `Unknown` (non-`Safe`).
//!   2. Passing a non-cell member rooted at `r` (`r->evl`, `&r->other_event`)
//!      to a cell-bearing call before the guard test stays `Unknown`
//!      (non-`Safe`): rule 38c records `Fact::reached` and never silently
//!      clears or validates the protocol cell's state.
//!   3. Passing an unmodeled expression over the record (`(char *)r + 4`) to
//!      a helper stays `Unknown` (non-`Safe`).
//!   4. Skipping the declared cell guard before releasing protocol cells stays
//!      `Unknown` (non-`Safe`, `descriptor-cell-guard-undecided`).
//!   5. Releasing protocol cells without restoring the declared guard stays
//!      `Unknown` (non-`Safe`, `descriptor-cell-protocol-broken`).
//!   6. Calling an unframed helper with `&r->other` in the release window
//!      (after releasing protocol cells and before restoring the guard) stays
//!      `Unknown` (non-`Safe`, `descriptor-cell-protocol-broken`).
//! - Positive controls:
//!   7. Clean declared flag-guarded cell protocol teardown certifies `Safe`
//!   (with certificate recheck).
//!   8. Clean declared flag-guarded cell protocol teardown via complement
//!   early-return guard certifies `Safe` (with certificate recheck).
//!   9. Clean declared sentinel-guarded cell protocol teardown (`!= -1`)
//!   certifies `Safe` (with certificate recheck).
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

// Synthetic trusted test contracts declaring record-guard cell protocols over
// `struct proto_rec` (flag guard `== 1`) and `struct sent_rec` (sentinel guard
// `!= -1`), plus helper contracts.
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

extern fn sent_rec_protocol_host(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant cell #s: sent_rec.ch[0] |-> #fresh(descriptor) when #s.ch[0] != -1;
    quant cell #s: sent_rec.ch[1] |-> #fresh(descriptor) when #s.ch[0] != -1;
    quant cell #s: sent_rec.event.fd |-> #same(ch[0]) when #s.ch[0] != -1;
};

extern fn contracted_helper(p: ptr<mut, u8>) -> unit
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
    struct mk_event other_event;
};

struct sent_rec {
    int ch[2];
    struct mk_event event;
    struct mk_event_loop *evl;
    int other;
};

int close(int fd);
void contracted_helper(void *p);
void uncontracted_helper(void *p);
int mk_event_timeout_destroy(struct mk_event_loop *loop, void *data);
int mk_event_channel_destroy(struct mk_event_loop *loop, int r_fd, int w_fd, void *data);
"#;

fn contracts() -> ResourceContracts {
    let sources = BTreeMap::from([
        ("monkey/event_loop.qv".to_owned(), EVENT_LOOP.to_owned()),
        (
            "cell_protocol_noncell_actual.qv".to_owned(),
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
                "skipping Clang-dependent CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD test: {reason}"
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
fn noncell_member_to_uncontracted_helper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void noncell_uncontracted(struct proto_rec *r) {
    uncontracted_helper(&r->other);
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("noncell_uncontracted", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "passing non-cell member &r->other to uncontracted helper must stay Unknown, got {result:?}"
    );
}

#[test]
fn noncell_member_to_cell_bearing_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    // A cell-bearing call whose actuals are rooted at `r` (`r->evl`,
    // `&r->other_event`) conservatively records `Fact::reached` on `r` (rule
    // 38c), blocking subsequent guard refinement and never silently clearing
    // or validating the protocol cells.
    let body = r#"
void noncell_cell_bearing(struct proto_rec *r) {
    mk_event_timeout_destroy(r->evl, &r->other_event);
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("noncell_cell_bearing", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "passing non-cell member to cell-bearing call before guard must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "noncell_cell_bearing");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-guard-undecided")),
        "expected descriptor-cell-guard-undecided refusal, got {descriptions:?}"
    );
}

#[test]
fn unmodeled_record_expr_to_helper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void unmodeled_expr(struct proto_rec *r) {
    contracted_helper((char *)r + sizeof(int));
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("unmodeled_expr", body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "passing unmodeled expression over protocol record must stay non-Safe, got {result:?}"
    );
}

#[test]
fn skipping_cell_guard_before_release_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void unguarded_release(struct proto_rec *r) {
    mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
    r->flag = 0;
}
"#;
    let result = analyze("unguarded_release", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "skipping cell guard before releasing protocol cells must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "unguarded_release");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-guard-undecided")),
        "expected descriptor-cell-guard-undecided refusal, got {descriptions:?}"
    );
}

#[test]
fn unrestored_flag_after_release_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = r#"
void unrestored_flag(struct proto_rec *r) {
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
    }
}
"#;
    let result = analyze("unrestored_flag", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "releasing protocol cells without restoring flag must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "unrestored_flag");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-protocol-broken")),
        "expected descriptor-cell-protocol-broken refusal, got {descriptions:?}"
    );
}

#[test]
fn noncell_member_call_in_release_window_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Calling an unframed helper with `&r->other` while the protocol cells are
    // released and the guard flag has not yet been restored must stay Unknown.
    let body = r#"
void release_window_noncell_call(struct proto_rec *r) {
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        contracted_helper(&r->other);
        r->flag = 0;
    }
}
"#;
    let result = analyze("release_window_noncell_call", body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "calling unframed helper with &r->other in release window must stay Unknown, got {result:?}"
    );
    let descriptions = unsupported_descriptions(&result, "release_window_noncell_call");
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("descriptor-cell-protocol-broken")),
        "expected descriptor-cell-protocol-broken refusal, got {descriptions:?}"
    );
}

// --- Positive controls ---

#[test]
fn clean_declared_flag_protocol_teardown_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = r#"
void clean_flag_teardown(struct proto_rec *r) {
    if (r->flag == 1) {
        mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
        r->flag = 0;
    }
}
"#;
    let result = analyze("clean_flag_teardown", body);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("clean declared flag protocol teardown must certify Safe, got {result:?}");
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
    assert_eq!(
        certificate.summary.functions["clean_flag_teardown"].status,
        AnalysisStatus::Safe
    );
}

#[test]
fn clean_declared_complement_guard_teardown_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = r#"
void clean_complement_teardown(struct proto_rec *r) {
    if (r->flag != 1) {
        return;
    }
    mk_event_channel_destroy(r->evl, r->ch[0], r->ch[1], &r->event);
    r->flag = 0;
}
"#;
    let result = analyze("clean_complement_teardown", body);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("clean complement-guarded protocol teardown must certify Safe, got {result:?}");
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
    assert_eq!(
        certificate.summary.functions["clean_complement_teardown"].status,
        AnalysisStatus::Safe
    );
}

#[test]
fn clean_declared_sentinel_protocol_teardown_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = r#"
void clean_sentinel_teardown(struct sent_rec *s) {
    if (s->ch[0] != -1) {
        mk_event_channel_destroy(s->evl, s->ch[0], s->ch[1], &s->event);
        s->ch[0] = -1;
        s->ch[1] = -1;
    }
}
"#;
    let result = analyze("clean_sentinel_teardown", body);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("clean sentinel-guarded protocol teardown must certify Safe, got {result:?}");
    };
    check_legacy_safety_certificate(&certificate).expect("Safe certificate must recheck");
    assert_eq!(
        certificate.summary.functions["clean_sentinel_teardown"].status,
        AnalysisStatus::Safe
    );
}

/// Every case above, replayed and pinned by
/// `locks/cell_protocol_noncell_actual.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "cell_protocol_noncell_actual",
        "per-case",
        "cell_protocol_noncell_actual",
        &verdict_lock::canonical_contracts_sha256(&[
            ("monkey/event_loop.qv", EVENT_LOOP),
            ("cell_protocol_noncell_actual.qv", SYNTHETIC_CONTRACTS),
        ]),
        &[
            (
                "noncell_member_to_uncontracted_helper_stays_unknown",
                noncell_member_to_uncontracted_helper_stays_unknown as fn(),
            ),
            (
                "noncell_member_to_cell_bearing_call_stays_unknown",
                noncell_member_to_cell_bearing_call_stays_unknown as fn(),
            ),
            (
                "unmodeled_record_expr_to_helper_stays_unknown",
                unmodeled_record_expr_to_helper_stays_unknown as fn(),
            ),
            (
                "skipping_cell_guard_before_release_stays_unknown",
                skipping_cell_guard_before_release_stays_unknown as fn(),
            ),
            (
                "unrestored_flag_after_release_stays_unknown",
                unrestored_flag_after_release_stays_unknown as fn(),
            ),
            (
                "noncell_member_call_in_release_window_stays_unknown",
                noncell_member_call_in_release_window_stays_unknown as fn(),
            ),
            (
                "clean_declared_flag_protocol_teardown_certifies_safe",
                clean_declared_flag_protocol_teardown_certifies_safe as fn(),
            ),
            (
                "clean_declared_complement_guard_teardown_certifies_safe",
                clean_declared_complement_guard_teardown_certifies_safe as fn(),
            ),
            (
                "clean_declared_sentinel_protocol_teardown_certifies_safe",
                clean_declared_sentinel_protocol_teardown_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/cell_protocol_noncell_actual.verdicts.lock"
    ));
}
