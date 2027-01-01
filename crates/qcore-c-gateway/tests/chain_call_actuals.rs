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

//! Card **W44-CHAIN-CALL** — bounded member chains in contracted call
//! statements (as `Borrowed` call actuals or custody-free scalar destinations
//! of a `ResourceReturnMode::None` call), with every intermediate link's
//! `W44-INDIRECT-CHAIN-ACCESS` obligation checked before the call.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`/`unsigned long` at contract
//! positions) so every test is LLP64-safe on Windows as well as Linux.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_use(n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_compute(n: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_cmp(a: ptr<const, u8>, b: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(a);\n\
           ensures normal resource_borrowed(b);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_take(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_own(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_owned(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_out(p: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_out(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_rec_maybe() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_rec_free_ret(r: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` instead of `unsigned long`.
const DECLARATIONS: &str = "\
void x_use(int n); int x_compute(int n); \
int x_cmp(const void *a, const void *b); void x_note(void *p); \
void *x_alloc(__SIZE_TYPE__ n); void x_free(void *p); \
void x_take(void *p); void x_own(void *p); int x_out(void **p); \
struct x_key { int id; }; \
struct x_elem { struct x_key key; int val; void *ptr; }; \
struct x_inner { int c; void *ptr; struct x_key key; volatile int vol; }; \
union x_uni { int a; int b; }; \
struct x_with_union { union x_uni u; int count; }; \
struct x_rec { \
    struct x_inner b; \
    struct x_rec *next; \
    struct x_elem elems[4]; \
    struct x_elem *dyn_elems; \
    int count; \
}; \
struct x_rec *x_rec_new(void); \
struct x_rec *x_rec_maybe(void); \
void x_rec_free(struct x_rec *r); \
int x_rec_free_ret(struct x_rec *r); \
void y_unknown(int n); \
int y_unknown_ret(int n); \
void y_unknown_ptr(const void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_call_actuals.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent chain_call_actuals test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&format!("{DECLARATIONS}\n{body}"), status, keys.clone());
    (status, keys)
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diags) = outcome(body);
    assert_eq!(
        (status, diags),
        ("Safe", Vec::<String>::new()),
        "{label}\n{body}"
    );
}

fn expect_status(label: &str, body: &str, expected: &str) {
    if !clang_available() {
        return;
    }
    let (status, diags) = outcome(body);
    assert_eq!(status, expected, "{label}\ndiags={diags:?}\n{body}");
}

// -- Positive cases ----------------------------------------------------------

#[test]
fn embedded_struct_chain_actual_certifies() {
    expect_safe(
        "`x = x_compute(a->b.c)` over an untracked formal",
        "int w(struct x_rec *a) { int x = x_compute(a->b.c); return x; }",
    );
    expect_safe(
        "`x_use(a->b.c)` over a tracked live record",
        "void w(void) { struct x_rec *a = x_rec_new(); x_use(a->b.c); x_rec_free(a); }",
    );
}

#[test]
fn pointer_link_chain_actual_certifies() {
    expect_safe(
        "`x_use(a->next->count)` over an untracked formal",
        "void w(struct x_rec *a) { x_use(a->next->count); }",
    );
    expect_safe(
        "`x_use(a->next->count)` over a tracked live record with a stored live child",
        "void w(void) { struct x_rec *a = x_rec_new(); struct x_rec *c = x_rec_new(); \
         a->next = c; x_use(a->next->count); a->next = 0; x_rec_free(c); x_rec_free(a); }",
    );
}

#[test]
fn subscripted_chain_actual_and_address_certify() {
    expect_safe(
        "`x_use(a->elems[i].val)` over an untracked formal",
        "void w(struct x_rec *a, int i) { x_use(a->elems[i].val); }",
    );
    expect_safe(
        "`r = x_cmp(&a->elems[i].key, k)` over an untracked formal",
        "int w(struct x_rec *a, int i, const void *k) { \
         int r = x_cmp(&a->elems[i].key, k); return r; }",
    );
    expect_safe(
        "`r = x_cmp(&a->elems[i].key, k)` over a tracked live record",
        "int w(int i, const void *k) { struct x_rec *a = x_rec_new(); \
         int r = x_cmp(&a->elems[i].key, k); x_rec_free(a); return r; }",
    );
    expect_safe(
        "`x_note(&a->b.key)` over a tracked live record",
        "void w(void) { struct x_rec *a = x_rec_new(); x_note(&a->b.key); x_rec_free(a); }",
    );
}

#[test]
fn pointer_member_chain_actual_certifies_for_untracked_formal() {
    expect_safe(
        "`x_note(a->b.ptr)` and `x_note(a->elems[i].ptr)` over an untracked formal",
        "void w(struct x_rec *a, int i) { x_note(a->b.ptr); x_note(a->elems[i].ptr); }",
    );
}

#[test]
fn scalar_chain_destination_of_return_none_call_certifies() {
    expect_safe(
        "`a->b.c = x_compute(x)` over an untracked formal",
        "void w(struct x_rec *a, int x) { a->b.c = x_compute(x); }",
    );
    expect_safe(
        "`a->b.c = x_compute(x)` over a tracked live record",
        "void w(int x) { struct x_rec *a = x_rec_new(); a->b.c = x_compute(x); x_rec_free(a); }",
    );
    expect_safe(
        "`a->next->count = x_compute(x)` over an untracked formal",
        "void w(struct x_rec *a, int x) { a->next->count = x_compute(x); }",
    );
    expect_safe(
        "`a->elems[i].val = x_compute(a->b.c)` combining destination and actual chains",
        "void w(struct x_rec *a, int i) { a->elems[i].val = x_compute(a->b.c); }",
    );
}

// -- Negative controls (fail-closed) -----------------------------------------

#[test]
fn uncontracted_callee_stays_refused() {
    expect_status(
        "`y_unknown(a->b.c)` stays Unknown",
        "void w(struct x_rec *a) { y_unknown(a->b.c); }",
        "Unknown",
    );
    expect_status(
        "`y_unknown_ptr(&a->elems[i].key)` stays Unknown",
        "void w(struct x_rec *a, int i) { y_unknown_ptr(&a->elems[i].key); }",
        "Unknown",
    );
    expect_status(
        "`a->b.c = y_unknown_ret(x)` stays Unknown",
        "void w(struct x_rec *a, int x) { a->b.c = y_unknown_ret(x); }",
        "Unknown",
    );
}

#[test]
fn released_root_is_accused() {
    expect_status(
        "`x_use(a->b.c)` after `x_rec_free(a)` is Unsafe",
        "void w(void) { struct x_rec *a = x_rec_new(); x_rec_free(a); x_use(a->b.c); }",
        "Unsafe",
    );
    expect_status(
        "`x_cmp(&a->elems[i].key, k)` after `x_rec_free(a)` is Unsafe",
        "void w(int i, const void *k) { struct x_rec *a = x_rec_new(); x_rec_free(a); \
         x_cmp(&a->elems[i].key, k); }",
        "Unsafe",
    );
    expect_status(
        "`a->b.c = x_compute(1)` after `x_rec_free(a)` is Unsafe",
        "void w(void) { struct x_rec *a = x_rec_new(); x_rec_free(a); a->b.c = x_compute(1); }",
        "Unsafe",
    );
    expect_status(
        "`a->b.c = x_rec_free_ret(a)` frees destination root during call -> Unsafe",
        "void w(void) { struct x_rec *a = x_rec_new(); a->b.c = x_rec_free_ret(a); }",
        "Unsafe",
    );
}

#[test]
fn unguarded_or_null_intermediate_link_stays_refused() {
    expect_status(
        "unstored `a->next` on tracked record refuses",
        "void w(void) { struct x_rec *a = x_rec_new(); x_use(a->next->count); x_rec_free(a); }",
        "Unknown",
    );
    expect_status(
        "NULL-stored intermediate link `a->next = 0` refuses",
        "void w(struct x_rec *a) { a->next = 0; x_use(a->next->count); }",
        "Unknown",
    );
    expect_status(
        "unguarded nullable intermediate link refuses",
        "void w(void) { struct x_rec *a = x_rec_new(); struct x_rec *c = x_rec_maybe(); \
         a->next = c; x_use(a->next->count); a->next = 0; if (c) x_rec_free(c); x_rec_free(a); }",
        "Unknown",
    );
    expect_status(
        "released intermediate link refuses",
        "void w(void) { struct x_rec *a = x_rec_new(); struct x_rec *c = x_rec_new(); \
         a->next = c; x_rec_free(c); x_use(a->next->count); a->next = 0; x_rec_free(a); }",
        "Unknown",
    );
}

#[test]
fn union_and_volatile_links_stay_refused() {
    expect_status(
        "union member address `x_note(&a->u.a)` stays Unknown",
        "void w(struct x_with_union *a) { x_note(&a->u.a); }",
        "Unknown",
    );
    expect_status(
        "volatile member chain `x_use(a->b.vol)` stays Unknown",
        "void w(struct x_rec *a) { x_use(a->b.vol); }",
        "Unknown",
    );
    expect_status(
        "volatile member address `x_note(&a->b.vol)` stays Unknown",
        "void w(struct x_rec *a) { x_note(&a->b.vol); }",
        "Unknown",
    );
    expect_status(
        "volatile scalar destination `a->b.vol = x_compute(1)` stays Unknown",
        "void w(struct x_rec *a) { a->b.vol = x_compute(1); }",
        "Unknown",
    );
}

#[test]
fn custody_taking_positions_and_pointer_addresses_stay_refused() {
    expect_status(
        "`Owned` parameter `x_own(a->b.ptr)` stays Unknown",
        "void w(struct x_rec *a) { x_own(a->b.ptr); }",
        "Unknown",
    );
    expect_status(
        "`Consumed` parameter `x_take(a->b.ptr)` stays Unknown",
        "void w(struct x_rec *a) { x_take(a->b.ptr); }",
        "Unknown",
    );
    expect_status(
        "`Out` parameter on tracked record `x_out(&a->next->b.ptr)` stays Unknown",
        "void w(void) { struct x_rec *a = x_rec_new(); x_out(&a->next->b.ptr); x_rec_free(a); }",
        "Unknown",
    );
    expect_status(
        "pointer member address `x_note(&a->b.ptr)` stays Unknown",
        "void w(struct x_rec *a) { x_note(&a->b.ptr); }",
        "Unknown",
    );
    expect_status(
        "chain beyond depth limit (5 selections) on tracked record stays Unknown",
        "void w(void) { struct x_rec *a = x_rec_new(); x_use(a->next->next->next->next->count); x_rec_free(a); }",
        "Unknown",
    );
    expect_status(
        "non-None return into scalar chain destination stays Unknown",
        "void w(struct x_rec *a) { a->b.c = (int)(__SIZE_TYPE__)x_alloc(8); }",
        "Unknown",
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_call_actuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_call_actuals",
        "w",
        "chain_call_actuals",
        &verdict_lock::canonical_contracts_sha256(&[("chain_call_actuals.qcore", CONTRACTS)]),
        &[
            (
                "embedded_struct_chain_actual_certifies",
                embedded_struct_chain_actual_certifies as fn(),
            ),
            (
                "pointer_link_chain_actual_certifies",
                pointer_link_chain_actual_certifies as fn(),
            ),
            (
                "subscripted_chain_actual_and_address_certify",
                subscripted_chain_actual_and_address_certify as fn(),
            ),
            (
                "pointer_member_chain_actual_certifies_for_untracked_formal",
                pointer_member_chain_actual_certifies_for_untracked_formal as fn(),
            ),
            (
                "scalar_chain_destination_of_return_none_call_certifies",
                scalar_chain_destination_of_return_none_call_certifies as fn(),
            ),
            (
                "uncontracted_callee_stays_refused",
                uncontracted_callee_stays_refused as fn(),
            ),
            ("released_root_is_accused", released_root_is_accused as fn()),
            (
                "unguarded_or_null_intermediate_link_stays_refused",
                unguarded_or_null_intermediate_link_stays_refused as fn(),
            ),
            (
                "union_and_volatile_links_stay_refused",
                union_and_volatile_links_stay_refused as fn(),
            ),
            (
                "custody_taking_positions_and_pointer_addresses_stay_refused",
                custody_taking_positions_and_pointer_addresses_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_call_actuals.verdicts.lock"));
}
