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

//! Card `MEMBER-EFFECT-STORES` (gateway rule 38k) conformance boundary suite:
//! a store of a custody-carrying value into a member of an unrebound formal's
//! object discharges ownership only when all rule-38k hand-off preconditions
//! hold and the stated premise `mes_caller_slot` is carried on the row; its W4
//! summary is withheld from callers.
//!
//! - Negative fail-closed controls (all stay non-`Safe`):
//!   1. Storing a borrowed pointer (formal parameter or loaded member) into a
//!      formal's member (`s->slot = borrowed;` / `void *l = s->other; s->slot = l;`).
//!   2. Double-storing / overwriting a member slot in the same body
//!      (`s->slot = q_alloc(8); s->slot = q_alloc(8);`).
//!   3. Storing a released pointer into a formal's member
//!      (`void *p = q_alloc(8); q_free(p); s->slot = p;`).
//!   4. Storing an owned allocation through a non-formal root (local alias of
//!      formal, multi-hop pointer below formal, or rebound formal).
//!   5. Calling a hand-off callee from a caller (`fill_slot(s);`): the callee's
//!      W4 summary is withheld so the caller stays non-`Safe`.
//! - Positive controls:
//!   6. Clean single-hop owned hand-off (`s->slot = q_alloc(8);`) certifies
//!   `Safe` (with certificate recheck) and carries `mes_caller_slot`.
//!   7. Clean single-write local acquisition hand-off
//!   (`void *p = q_maybe_alloc(8); if (!p) return -1; s->slot = p;`)
//!   certifies `Safe` (with certificate recheck) and carries
//!   `mes_caller_slot`.
//!   8. Standalone `q_alloc(8)` / `q_free(p)` certifies `Safe` (with
//!   certificate recheck) without carrying `mes_caller_slot`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::member_handoff;
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; no plain `long` at contract positions, no
// `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Holder {
    void *slot;
    void *other;
    struct Holder *next;
};
void *q_alloc(size_t n);
void *q_maybe_alloc(size_t n);
void q_free(void *p);
void q_observe(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_maybe_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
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
        "member_effect_stores_boundary.qv".to_owned(),
        CONTRACTS_TEXT.to_owned(),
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
            eprintln!("skipping Clang-dependent member-effect-stores boundary test: {reason}");
            false
        }
    }
}

fn analyze_row(source: &str, function: &str) -> LegacyFunctionSummary {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        function,
        &contracts(),
        &format!("entry: {function}"),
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
    summary
        .and_then(|summary| summary.functions.get(function))
        .cloned()
        .unwrap_or_else(|| panic!("no row for `{function}`: {outcome:?}"))
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: invalid member-effect stores stay non-Safe
// ---------------------------------------------------------------------------

#[test]
fn storing_borrowed_pointer_into_formal_member_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(void *borrowed) { struct Holder *s = q_alloc(16); if (!s) return; s->slot = borrowed; q_free(s); }",
        "void subject(struct Holder *s) { void *l = s->other; s->slot = l; }",
    ] {
        let row = analyze_row(body, "subject");
        assert_ne!(row.status, AnalysisStatus::Safe, "{body}: {row:?}");
    }
}

#[test]
fn double_storing_overwriting_member_slot_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "void subject(struct Holder *s) { s->slot = q_alloc(8); s->slot = q_alloc(8); }";
    let row = analyze_row(body, "subject");
    assert_ne!(row.status, AnalysisStatus::Safe, "{body}: {row:?}");
}

#[test]
fn storing_released_pointer_into_formal_member_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "void subject(struct Holder *s) { void *p = q_alloc(8); q_free(p); s->slot = p; }";
    let row = analyze_row(body, "subject");
    assert_ne!(row.status, AnalysisStatus::Safe, "{body}: {row:?}");
}

#[test]
fn storing_through_non_formal_or_rebound_or_multihop_root_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(struct Holder *s) { struct Holder *m = s; m->slot = q_alloc(8); }",
        "void subject(struct Holder *s) { s->next->slot = q_alloc(8); }",
        "void subject(struct Holder *s, struct Holder *alt) { s = alt; s->slot = q_alloc(8); }",
    ] {
        let row = analyze_row(body, "subject");
        assert_ne!(row.status, AnalysisStatus::Safe, "{body}: {row:?}");
    }
}

#[test]
fn caller_of_handoff_callee_stays_non_safe_because_summary_is_withheld() {
    if !clang_available() {
        return;
    }
    let source = "\
void fill_slot(struct Holder *s) { s->slot = q_alloc(8); }
void subject(struct Holder *s) { fill_slot(s); }
";
    let callee = analyze_row(source, "fill_slot");
    assert_eq!(callee.status, AnalysisStatus::Safe, "{callee:?}");
    assert!(
        member_handoff::premise_carried(&callee),
        "handoff callee must carry mes_caller_slot: {callee:?}"
    );
    let caller = analyze_row(source, "subject");
    assert_ne!(caller.status, AnalysisStatus::Safe, "{caller:?}");
}

// ---------------------------------------------------------------------------
// Positive controls: sound single-hop hand-off under mes_caller_slot and
// standalone q_alloc/q_free
// ---------------------------------------------------------------------------

#[test]
fn clean_single_hop_owned_handoff_certifies_safe_under_mes_caller_slot() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(struct Holder *s) { s->slot = q_alloc(8); }",
        "int subject(struct Holder *s) { void *p = q_maybe_alloc(8); if (!p) return -1; s->slot = p; return 0; }",
    ] {
        let row = analyze_row(body, "subject");
        assert_eq!(row.status, AnalysisStatus::Safe, "{body}: {row:?}");
        assert!(
            member_handoff::premise_carried(&row),
            "admitted hand-off must carry mes_caller_slot: {body}: {row:?}"
        );
    }
}

#[test]
fn standalone_alloc_and_free_certifies_safe_without_mes_caller_slot() {
    if !clang_available() {
        return;
    }
    let body = "void subject(void) { void *p = q_alloc(8); q_observe(p); q_free(p); }";
    let row = analyze_row(body, "subject");
    assert_eq!(row.status, AnalysisStatus::Safe, "{body}: {row:?}");
    assert!(
        !member_handoff::premise_carried(&row),
        "standalone alloc/free should not carry mes_caller_slot: {row:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_effect_stores_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_effect_stores_boundary",
        "per-case",
        "member_effect_stores_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_effect_stores_boundary.qv",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "storing_borrowed_pointer_into_formal_member_stays_non_safe",
                storing_borrowed_pointer_into_formal_member_stays_non_safe as fn(),
            ),
            (
                "double_storing_overwriting_member_slot_stays_non_safe",
                double_storing_overwriting_member_slot_stays_non_safe as fn(),
            ),
            (
                "storing_released_pointer_into_formal_member_stays_non_safe",
                storing_released_pointer_into_formal_member_stays_non_safe as fn(),
            ),
            (
                "storing_through_non_formal_or_rebound_or_multihop_root_stays_non_safe",
                storing_through_non_formal_or_rebound_or_multihop_root_stays_non_safe as fn(),
            ),
            (
                "caller_of_handoff_callee_stays_non_safe_because_summary_is_withheld",
                caller_of_handoff_callee_stays_non_safe_because_summary_is_withheld as fn(),
            ),
            (
                "clean_single_hop_owned_handoff_certifies_safe_under_mes_caller_slot",
                clean_single_hop_owned_handoff_certifies_safe_under_mes_caller_slot as fn(),
            ),
            (
                "standalone_alloc_and_free_certifies_safe_without_mes_caller_slot",
                standalone_alloc_and_free_certifies_safe_without_mes_caller_slot as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_effect_stores_boundary.verdicts.lock"
    ));
}
