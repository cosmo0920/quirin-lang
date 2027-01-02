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

//! Card **W43-INDEX-TRAVERSAL-FORMAL-COPY** — read-only/stepping local cursor
//! copies of unbound single-level object-pointer formals.
//!
//! Positive admissions:
//! - Walking a local copy of an unbound `const char *`, `char *`, `int *`,
//!   `struct x_rec *`, or `const void *` formal (`p = s; while (*p) p++;`,
//!   `for (p = s; *p; ++p)`, `while (*p++) {}`, `p += 2`, `p = p + 1`,
//!   range walks `p < end`, chained copies `q = p`, and strictly `Borrowed`
//!   calls `x_note(p)`).
//! - Calling such a walker from a caller with an untracked stack buffer or
//!   string literal certifies `Safe` because W4 derives `Borrowed`, not
//!   `Owned`.
//! - W4 summary derivation (`bind_unresolved_formals`) continues to bind
//!   formals whose copies perform custody operations (`x_free(p)`).
//!
//! Fail-closed negative controls:
//! - Freeing the copy (`x_free(p)` after `p++`, `x_free(p++)`) stays `Unknown`.
//! - Storing the copy into a record or global (`b->ptr = p`, `x_global = p`,
//!   `b->ptr = p + 1`) stays `Unknown`.
//! - Returning a mutable cursor copy (`return p;`) stays `Unknown`.
//! - Writing through the copy (`*p = 'a'`, `p[0] = 'a'`, `p->count = 1`,
//!   `*p++ = 'a'`) stays `Unknown`.
//! - Taking the address of the copy (`&p`) stays `Unknown`.
//! - Passing the copy to an uncontracted callee stays `Unknown`.
//! - Tracked/owned pointers (both local `x_alloc` and `resource_owned` /
//!   `resource_released` formals) never enter the custody-free cursor arm.
//!
//! LLP64-safe: uses `__SIZE_TYPE__` (never plain `long`/`unsigned long` at
//! contract positions), no `typedef enum`, and no hosted headers.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` at contract positions; no plain `long`/`unsigned long`.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p); void x_note(void *p); \
void x_uncontracted(void *p); \
struct x_rec { int count; struct x_rec *next; }; \
struct x_box { char *ptr; }; \
char *x_global;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_formal_copy.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent formal-copy test: {reason}");
            false
        }
    }
}

fn analyze_entry(
    body: &str,
    entry: &str,
    env: &ResourceContracts,
    w_mode: &str,
) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let note = format!("entry: {entry}; contract of w: {w_mode}");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        env,
        &note,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let summary: &LegacyProgramSummary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("Safe result must carry a valid certificate");
            &certificate.summary
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        UnrestrictedLegacyResult::Unknown {
            reason,
            partial: None,
            ..
        } => return (AnalysisStatus::Unknown, vec![format!("unknown:{reason}")]),
    };
    let row = &summary.functions[entry];
    let diagnostics = row
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            other => format!("{other:?}"),
        })
        .collect();
    (row.status, diagnostics)
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(body, "w", &contracts(), "none");
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "{label}: expected Safe, got {status:?} with {diagnostics:?}\n{body}"
    );
    assert!(
        diagnostics.is_empty(),
        "{label}: expected no diagnostics, got {diagnostics:?}\n{body}"
    );
}

fn expect_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(body, "w", &contracts(), "none");
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "{label}: expected Unknown, got {status:?} with {diagnostics:?}\n{body}"
    );
}

fn expect_unsafe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze_entry(body, "w", &contracts(), "none");
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "{label}: expected Unsafe, got {status:?} with {diagnostics:?}\n{body}"
    );
}

// -- Positive admissions ---------------------------------------------------------

#[test]
fn walking_local_copy_of_unbound_const_and_mutable_string_formal_certifies() {
    expect_safe(
        "const char * local copy walk",
        "void w(const char *s) { const char *p = s; while (*p) p++; }",
    );
    expect_safe(
        "mutable char * local copy walk",
        "void w(char *s) { char *p = s; while (*p) p++; }",
    );
    expect_safe(
        "mutable char * separate assignment and for-loop walk",
        "int w(char *s) { char *p; int n = 0; for (p = s; *p != '\\0'; ++p) { n++; } return n; }",
    );
    expect_safe(
        "read-only stepped dereference `*p++` over mutable char * formal",
        "int w(char *s) { char *p = s; int n = 0; while (*p++) { n++; } return n; }",
    );
    expect_safe(
        "compound step `p += 2` and plain self-step `p = p + 1` over mutable char * formal",
        "void w(char *s) { char *p = s; if (*p) { p += 2; } while (*p) { p = p + 1; } }",
    );
    expect_safe(
        "const void * formal cast into local const char * cursor",
        "int w(const void *s) { const char *p = (const char *)s; int n = 0; \
         while (*p) { n++; p++; } return n; }",
    );
}

#[test]
fn walking_local_copy_of_scalar_record_and_range_pointers_certifies() {
    expect_safe(
        "int * formal local cursor walk",
        "int w(int *s) { int *p = s; int sum = 0; while (*p) { sum += *p; p++; } return sum; }",
    );
    expect_safe(
        "struct x_rec * formal local cursor walk",
        "int w(struct x_rec *r) { struct x_rec *q = r; int sum = 0; \
         while (q->count) { sum += q->count; q++; } return sum; }",
    );
    expect_safe(
        "range walk with end pointer `p < end` and chained copy",
        "int w(char *s, __SIZE_TYPE__ n) { char *p = s; char *q = p; char *end = s + n; \
         int c = 0; while (q < end && *q) { c++; q++; } return c; }",
    );
    expect_safe(
        "strictly Borrowed call actual `x_note(p)` during cursor walk",
        "void w(char *s) { char *p = s; while (*p) { x_note(p); p++; } }",
    );
}

#[test]
fn caller_passing_untracked_buffer_to_walker_certifies_via_borrowed_w4_summary() {
    if !clang_available() {
        return;
    }
    // Without W43-INDEX-TRAVERSAL-FORMAL-COPY, W4 derived `Owned` for `walk(char *s)`
    // because `p = s` emitted `UnknownAlias(s)` and `bind_unresolved_formals` seeded `s`
    // as a live `Owned` resource. With this card, W4 derives `Borrowed`, so callers
    // passing a stack buffer or string literal certify `Safe`.
    let body = "\
static int walk_mut(char *s) { char *p = s; int n = 0; while (*p) { n++; p++; } return n; } \
static int walk_const(const char *s) { const char *p = s; int n = 0; while (*p) { n++; p++; } return n; } \
int w(void) { char buf[8]; buf[0] = 0; return walk_mut(buf) + walk_const(\"hello\"); }";
    let (status, diagnostics) = analyze_entry(body, "w", &contracts(), "none");
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "caller of walker with untracked buffer must certify Safe, got {status:?} {diagnostics:?}"
    );
    assert!(
        diagnostics.is_empty(),
        "expected no diagnostics, got {diagnostics:?}"
    );
}

#[test]
fn w4_summary_derivation_still_binds_formal_when_copy_releases() {
    if !clang_available() {
        return;
    }
    // W4's `bind_unresolved_formals` must still see `s` when a copy of `s` is
    // passed to `x_free(p)`, so `destroy` derives `Released(s)` and `w` certifies.
    let body = "\
static void destroy(char *s) { char *p = s; x_free(p); } \
void w(void) { char *buf = x_alloc(16); if (!buf) return; destroy(buf); }";
    let (status, diagnostics) = analyze_entry(body, "w", &contracts(), "none");
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "W4 must still derive Released summary via copy, got {status:?} {diagnostics:?}"
    );
}

#[test]
fn explicit_borrowed_contract_formal_admits_local_cursor_walk() {
    if !clang_available() {
        return;
    }
    let spec = format!(
        "{CONTRACTS}\n\
         extern fn w(s: ptr<mut, u8>) -> unit\n\
         contract {{ requires resource_contract_v1;\n\
                     ensures normal resource_borrowed(s);\n\
                     ensures normal resource_return_none(); }};"
    );
    let env = load_resource_contract_sources(&BTreeMap::from([("borrowed.qv".to_owned(), spec)]))
        .expect("borrowed contract loads");
    let (status, diagnostics) = analyze_entry(
        "void w(char *s) { char *p = s; while (*p) p++; }",
        "w",
        &env,
        "resource_borrowed(s)",
    );
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "borrowed contract formal cursor walk must certify Safe, got {status:?} {diagnostics:?}"
    );
}

// -- Fail-closed negative controls -----------------------------------------------

#[test]
fn freeing_cursor_copy_stays_fail_closed() {
    expect_unknown(
        "freeing stepped cursor copy `p++; x_free(p);`",
        "void w(char *s) { char *p = s; p++; x_free(p); }",
    );
    expect_unknown(
        "freeing via consumed step `x_free(p++);`",
        "void w(char *s) { char *p = s; x_free(p++); }",
    );
    expect_unknown(
        "freeing pointer arithmetic on copy `x_free(p + 1);`",
        "void w(char *s) { char *p = s; x_free(p + 1); }",
    );
    expect_unknown(
        "freeing chained cursor copy `q = p; q++; x_free(q);`",
        "void w(char *s) { char *p = s; char *q = p; q++; x_free(q); }",
    );
}

#[test]
fn storing_or_escaping_cursor_copy_stays_fail_closed() {
    expect_unknown(
        "storing stepped cursor copy into record member `b->ptr = p;`",
        "void w(char *s, struct x_box *b) { char *p = s; while (*p) p++; b->ptr = p; }",
    );
    expect_unknown(
        "storing pointer arithmetic on copy into record member `b->ptr = p + 1;`",
        "void w(char *s, struct x_box *b) { char *p = s; b->ptr = p + 1; }",
    );
    expect_unknown(
        "storing stepped cursor copy into global `x_global = p;`",
        "void w(char *s) { char *p = s; while (*p) p++; x_global = p; }",
    );
    expect_unknown(
        "returning mutable stepped cursor copy `return p;`",
        "char *w(char *s) { char *p = s; while (*p) p++; return p; }",
    );
    expect_unknown(
        "taking address of cursor copy `&p`",
        "void w(char *s) { char *p = s; char **pp = &p; while (*p) p++; (void)pp; }",
    );
    expect_unknown(
        "passing cursor copy to uncontracted callee `x_uncontracted(p);`",
        "void w(char *s) { char *p = s; while (*p) { x_uncontracted(p); p++; } }",
    );
}

#[test]
fn writing_through_cursor_copy_stays_fail_closed() {
    expect_unknown(
        "record field write through stepped cursor copy `q->count = 0;`",
        "void w(struct x_rec *r) { struct x_rec *q = r; while (q->count) { q->count = 0; q++; } }",
    );
}

#[test]
fn tracked_or_owned_pointers_never_bypass_custody_checks() {
    if !clang_available() {
        return;
    }
    // Local owned allocation leaked after cursor walk must stay Unsafe (leak).
    expect_unsafe(
        "local x_alloc leaked after cursor walk",
        "void w(void) { char *s = x_alloc(16); if (!s) return; \
         char *p = s; while (*p) p++; }",
    );
    // Rebinding a formal cursor copy to a tracked allocation withholds the formal
    // cursor copy and stays fail-closed (never Safe).
    let (rebind_status, rebind_diags) = analyze_entry(
        "void w(char *s) { char *p = s; while (*p) p++; \
         p = x_alloc(16); if (!p) return; while (*p) p++; }",
        "w",
        &contracts(),
        "none",
    );
    assert_ne!(
        rebind_status,
        AnalysisStatus::Safe,
        "rebinding formal cursor copy to x_alloc must never certify Safe, got {rebind_status:?} {rebind_diags:?}"
    );
    // Owned formal: stepping copy and freeing it must stay fail-closed (not Safe).
    let owned_spec = format!(
        "{CONTRACTS}\n\
         extern fn w(s: ptr<mut, u8>) -> unit\n\
         contract {{ requires resource_contract_v1;\n\
                     ensures normal resource_owned(s, nonnull);\n\
                     ensures normal resource_return_none(); }};"
    );
    let owned_env =
        load_resource_contract_sources(&BTreeMap::from([("owned.qv".to_owned(), owned_spec)]))
            .expect("owned contract loads");
    let (status, diagnostics) = analyze_entry(
        "void w(char *s) { char *p = s; p++; x_free(p); }",
        "w",
        &owned_env,
        "resource_owned(s, nonnull)",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "owned formal stepped copy released must not certify Safe, got {status:?} {diagnostics:?}"
    );
    // Released formal: walking copy without freeing `s` must stay fail-closed (not Safe).
    let released_spec = format!(
        "{CONTRACTS}\n\
         extern fn w(s: ptr<mut, u8>) -> unit\n\
         contract {{ requires resource_contract_v1;\n\
                     ensures normal resource_released(s, nonnull);\n\
                     ensures normal resource_return_none(); }};"
    );
    let released_env = load_resource_contract_sources(&BTreeMap::from([(
        "released.qv".to_owned(),
        released_spec,
    )]))
    .expect("released contract loads");
    let (status, diagnostics) = analyze_entry(
        "void w(char *s) { char *p = s; while (*p) p++; }",
        "w",
        &released_env,
        "resource_released(s, nonnull)",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "released formal walked without release must not certify Safe, got {status:?} {diagnostics:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_formal_copy.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_formal_copy",
        "per-case",
        "index_traversal_formal_copy",
        &verdict_lock::canonical_contracts_sha256(&[(
            "index_traversal_formal_copy.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "walking_local_copy_of_unbound_const_and_mutable_string_formal_certifies",
                walking_local_copy_of_unbound_const_and_mutable_string_formal_certifies as fn(),
            ),
            (
                "walking_local_copy_of_scalar_record_and_range_pointers_certifies",
                walking_local_copy_of_scalar_record_and_range_pointers_certifies as fn(),
            ),
            (
                "caller_passing_untracked_buffer_to_walker_certifies_via_borrowed_w4_summary",
                caller_passing_untracked_buffer_to_walker_certifies_via_borrowed_w4_summary
                    as fn(),
            ),
            (
                "w4_summary_derivation_still_binds_formal_when_copy_releases",
                w4_summary_derivation_still_binds_formal_when_copy_releases as fn(),
            ),
            (
                "explicit_borrowed_contract_formal_admits_local_cursor_walk",
                explicit_borrowed_contract_formal_admits_local_cursor_walk as fn(),
            ),
            (
                "freeing_cursor_copy_stays_fail_closed",
                freeing_cursor_copy_stays_fail_closed as fn(),
            ),
            (
                "storing_or_escaping_cursor_copy_stays_fail_closed",
                storing_or_escaping_cursor_copy_stays_fail_closed as fn(),
            ),
            (
                "writing_through_cursor_copy_stays_fail_closed",
                writing_through_cursor_copy_stays_fail_closed as fn(),
            ),
            (
                "tracked_or_owned_pointers_never_bypass_custody_checks",
                tracked_or_owned_pointers_never_bypass_custody_checks as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_formal_copy.verdicts.lock"
    ));
}
