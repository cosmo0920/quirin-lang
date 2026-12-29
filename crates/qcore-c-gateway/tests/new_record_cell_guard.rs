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

//! Card **NEW-RECORD-CELL-GUARD-NOT-CHECKED** (gateway rule 38c):
//! a new record with a declared cell protocol that leaves its body (by return
//! or by a call to a typed callee) must have a dead guard, from zeroed memory
//! (when zero is a dead guard value) or from a store, on every path.
//!
//! Positive and fail-closed negative controls covering `malloc`, `calloc`,
//! `memset(t, 1, sizeof(*t))`, partial-path initialization, direct return,
//! untyped local return, embedded protocol records, typed constructors, and
//! guard tests on uninitialized new records.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const EVENT_LOOP: &str =
    include_str!("../../../providers/qcore-provider-libevent/contracts/monkey/event_loop.qv");

const CONTRACTS: &str = "\
module contract;\n\
extern fn malloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn calloc(nmemb: usize, size: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(nmemb);\n\
           ensures normal resource_borrowed(size);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn memset(p: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(p, nonnull); };\n\
extern fn ev_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn flag_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn make_chan() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn chan_protocols(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #s: chan.ch[0] |-> #fresh(descriptor) when #s.ch[0] != -1;\n\
           quant cell #s: chan.ch[1] |-> #fresh(descriptor) when #s.ch[0] != -1;\n\
           quant cell #s: chan.event.fd |-> #same(ch[0]) when #s.ch[0] != -1;\n\
           quant cell #f: flag_chan.n[0] |-> #fresh(descriptor) when #f.on == 1;\n\
           quant cell #f: flag_chan.n[1] |-> #fresh(descriptor) when #f.on == 1;\n\
           quant cell #p: pos_chan.e[0] |-> #fresh(descriptor) when #p.e[0] > 0; };";

const PRELUDE: &str = "\
struct mk_event_loop;
struct mk_event { int fd; int mask; };
struct chan { int ch[2]; struct mk_event_loop *evl; struct mk_event event; };
struct flag_chan { int n[2]; int on; int other; };
struct pos_chan { int e[2]; int other; };
struct chan_box { struct chan inner; int tag; };
struct flag_box { struct flag_chan inner; int tag; };
void *malloc(__SIZE_TYPE__ n) __attribute__((malloc));
void *calloc(__SIZE_TYPE__ nmemb, __SIZE_TYPE__ size) __attribute__((malloc));
void free(void *p);
void *memset(void *p, int c, __SIZE_TYPE__ n);
void ev_note(struct chan *s);
void flag_note(struct flag_chan *s);
struct chan *make_chan(void);
void chan_protocols(void *c);
int mk_event_channel_destroy(struct mk_event_loop *loop, int r_fd, int w_fd, void *data);
";

fn environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("protocols.qv".to_owned(), CONTRACTS.to_owned()),
        ("monkey/event_loop.qv".to_owned(), EVENT_LOOP.to_owned()),
    ]))
    .expect("the contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent NEW-RECORD-CELL-GUARD-NOT-CHECKED test: {reason}");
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

fn outcome(body: &str) -> (String, Vec<String>) {
    let text = format!("{PRELUDE}\n{body}\n");
    let entry = body
        .split('(')
        .next()
        .and_then(|head| head.split_whitespace().last())
        .expect("a definition")
        .trim_start_matches('*')
        .to_owned();
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        &entry,
        &environment(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&result).unwrap_or_else(|| panic!("no summary: {result:?}"));
    let row = &summary.functions[&entry];
    let mut diagnostics = row
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    diagnostics.sort();
    diagnostics.dedup();
    let status = format!("{:?}", row.status);
    verdict_lock::record_running_case(&text, &status, diagnostics.clone());
    (status, diagnostics)
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = outcome(body);
    assert_eq!(status, "Safe", "{label}: {diagnostics:?}\n{body}");
    assert!(diagnostics.is_empty(), "{label}: {diagnostics:?}\n{body}");
}

fn assert_unknown_with(label: &str, body: &str, needle: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = outcome(body);
    assert_eq!(status, "Unknown", "{label}: {diagnostics:?}\n{body}");
    assert!(
        diagnostics.iter().any(|d| d.contains(needle)),
        "{label}: expected `{needle}` in {diagnostics:?}\n{body}"
    );
}

// -- Fail-closed negative controls -------------------------------------------

#[test]
fn malloc_returned_without_setting_guard_refuses() {
    assert_unknown_with(
        "malloc chan returned directly",
        "struct chan *mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; return t; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "malloc flag_chan returned directly",
        "struct flag_chan *mk(void) { struct flag_chan *t = malloc(sizeof(*t)); if (!t) return 0; return t; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "malloc pos_chan returned directly",
        "struct pos_chan *mk(void) { struct pos_chan *t = malloc(sizeof(*t)); if (!t) return 0; return t; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "direct return of malloc",
        "struct chan *mk(void) { return malloc(sizeof(struct chan)); }",
        "descriptor-cell-protocol-broken",
    );
}

#[test]
fn calloc_returned_for_not_minus_one_sentinel_refuses() {
    // 0 != -1 says live over empty cells, so calloc never establishes a dead guard here.
    assert_unknown_with(
        "calloc chan returned without -1 store",
        "struct chan *mk(void) { struct chan *t = calloc(1, sizeof(*t)); if (!t) return 0; return t; }",
        "descriptor-cell-protocol-broken",
    );
}

#[test]
fn memset_nonzero_over_new_record_refuses_when_leaving() {
    assert_unknown_with(
        "malloc + memset(1) flag_chan returned",
        "struct flag_chan *mk(void) { struct flag_chan *t = malloc(sizeof(*t)); if (!t) return 0; memset(t, 1, sizeof(*t)); return t; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "calloc + memset(1) flag_chan returned",
        "struct flag_chan *mk(void) { struct flag_chan *t = calloc(1, sizeof(*t)); if (!t) return 0; memset(t, 1, sizeof(*t)); return t; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "malloc + memset(1) chan returned",
        "struct chan *mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; memset(t, 1, sizeof(*t)); return t; }",
        "descriptor-cell-protocol-broken",
    );
}

#[test]
fn partial_path_guard_initialization_refuses() {
    assert_unknown_with(
        "guard set on only one path",
        "struct chan *mk(int k) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; if (k) { t->ch[0] = -1; } return t; }",
        "descriptor-cell-protocol-broken",
    );
}

#[test]
fn uninitialized_new_record_handed_to_typed_callee_refuses() {
    assert_unknown_with(
        "malloc chan passed to typed callee",
        "int mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; ev_note(t); free(t); return 0; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "malloc + memset(1) flag_chan passed to typed callee",
        "int mk(void) { struct flag_chan *t = malloc(sizeof(*t)); if (!t) return 0; memset(t, 1, sizeof(*t)); flag_note(t); free(t); return 0; }",
        "descriptor-cell-protocol-broken",
    );
}

#[test]
fn untyped_local_and_embedded_new_records_refuse_without_dead_guard() {
    assert_unknown_with(
        "void* local returned as struct chan *",
        "struct chan *mk(void) { void *p = malloc(sizeof(struct chan)); if (!p) return 0; return p; }",
        "descriptor-cell-protocol-broken",
    );
    assert_unknown_with(
        "embedded chan allocated with malloc",
        "struct chan_box *mk(void) { struct chan_box *b = malloc(sizeof(*b)); if (!b) return 0; return b; }",
        "descriptor-cell-protocol-broken",
    );
}

#[test]
fn guard_test_on_uninitialized_new_record_does_not_introduce_phantom_descriptors() {
    assert_unknown_with(
        "guard test on fresh malloc does not decide destroy",
        "int mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; \
         if (t->ch[0] != -1) { mk_event_channel_destroy(t->evl, t->ch[0], t->ch[1], &t->event); t->ch[0] = -1; } \
         free(t); return 0; }",
        "descriptor-cell-protocol-broken",
    );
}

// -- Positive controls -------------------------------------------------------

#[test]
fn new_record_with_dead_guard_store_is_safe() {
    assert_safe(
        "malloc chan with -1 store",
        "struct chan *mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; t->ch[0] = -1; return t; }",
    );
    assert_safe(
        "malloc flag_chan with 0 store",
        "struct flag_chan *mk(void) { struct flag_chan *t = malloc(sizeof(*t)); if (!t) return 0; t->on = 0; return t; }",
    );
    assert_safe(
        "malloc pos_chan with 0 store",
        "struct pos_chan *mk(void) { struct pos_chan *t = malloc(sizeof(*t)); if (!t) return 0; t->e[0] = 0; return t; }",
    );
    assert_safe(
        "malloc + memset(0) + -1 store",
        "struct chan *mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; memset(t, 0, sizeof(*t)); t->ch[0] = -1; return t; }",
    );
    assert_safe(
        "malloc + -1 store + typed callee + free",
        "int mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; t->ch[0] = -1; ev_note(t); free(t); return 0; }",
    );
}

#[test]
fn calloc_is_safe_when_zero_is_a_dead_guard() {
    assert_safe(
        "calloc flag_chan returned",
        "struct flag_chan *mk(void) { struct flag_chan *t = calloc(1, sizeof(*t)); if (!t) return 0; return t; }",
    );
    assert_safe(
        "calloc pos_chan returned",
        "struct pos_chan *mk(void) { struct pos_chan *t = calloc(1, sizeof(*t)); if (!t) return 0; return t; }",
    );
    assert_safe(
        "calloc embedded flag_chan returned",
        "struct flag_box *mk(void) { struct flag_box *b = calloc(1, sizeof(*b)); if (!b) return 0; return b; }",
    );
}

#[test]
fn new_record_freed_without_leaving_or_from_typed_constructor_is_safe() {
    assert_safe(
        "malloc chan freed without leaving",
        "int mk(void) { struct chan *t = malloc(sizeof(*t)); if (!t) return 0; free(t); return 0; }",
    );
    assert_safe(
        "malloc + memset(1) flag_chan freed without leaving",
        "int mk(void) { struct flag_chan *t = malloc(sizeof(*t)); if (!t) return 0; memset(t, 1, sizeof(*t)); free(t); return 0; }",
    );
    assert_safe(
        "typed constructor returning struct chan *",
        "struct chan *mk(void) { struct chan *t = make_chan(); if (!t) return 0; return t; }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/new_record_cell_guard.verdicts.lock` (verdict, diagnostics, source
/// and contract digests). The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("protocols.qv", CONTRACTS),
        ("monkey/event_loop.qv", EVENT_LOOP),
    ]);
    let session = verdict_lock::replay_suite(
        "new_record_cell_guard",
        "new_record",
        "protocols+monkey/event_loop",
        &contracts_sha,
        &[
            (
                "malloc_returned_without_setting_guard_refuses",
                malloc_returned_without_setting_guard_refuses as fn(),
            ),
            (
                "calloc_returned_for_not_minus_one_sentinel_refuses",
                calloc_returned_for_not_minus_one_sentinel_refuses as fn(),
            ),
            (
                "memset_nonzero_over_new_record_refuses_when_leaving",
                memset_nonzero_over_new_record_refuses_when_leaving as fn(),
            ),
            (
                "partial_path_guard_initialization_refuses",
                partial_path_guard_initialization_refuses as fn(),
            ),
            (
                "uninitialized_new_record_handed_to_typed_callee_refuses",
                uninitialized_new_record_handed_to_typed_callee_refuses as fn(),
            ),
            (
                "untyped_local_and_embedded_new_records_refuse_without_dead_guard",
                untyped_local_and_embedded_new_records_refuse_without_dead_guard as fn(),
            ),
            (
                "guard_test_on_uninitialized_new_record_does_not_introduce_phantom_descriptors",
                guard_test_on_uninitialized_new_record_does_not_introduce_phantom_descriptors
                    as fn(),
            ),
            (
                "new_record_with_dead_guard_store_is_safe",
                new_record_with_dead_guard_store_is_safe as fn(),
            ),
            (
                "calloc_is_safe_when_zero_is_a_dead_guard",
                calloc_is_safe_when_zero_is_a_dead_guard as fn(),
            ),
            (
                "new_record_freed_without_leaving_or_from_typed_constructor_is_safe",
                new_record_freed_without_leaving_or_from_typed_constructor_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/new_record_cell_guard.verdicts.lock"));
}
