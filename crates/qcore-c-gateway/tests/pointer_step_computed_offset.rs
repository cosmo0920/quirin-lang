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

//! Card **W43-INDEX-TRAVERSAL-STEP-COMPUTED**: pointer steps whose offset is
//! a typed scalar access (`p += hdr->len`, `p += arr[i]`, `p = q + hdr->len`),
//! a contracted custody-free `ResourceReturnMode::None` scalar call with
//! borrowed actuals (`p += x_len(s)`, `p = q + x_measure(ctx)`), or
//! address-of-subscript formation (`end = &buf[len]`, C11 6.5.3.2p3).
//!
//! All fixtures use `__SIZE_TYPE__` (never plain `long`/`unsigned long` at
//! contract positions) for LP64/LLP64 portability.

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
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_measure(ctx: ptr<const, u8>, limit: usize) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(ctx);\n\
           ensures normal resource_borrowed(limit);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_hdr_fresh() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_hdr_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_hdr_free(h: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(h, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_free_and_len(s: ptr<mut, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_released(s, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_consume_and_len(s: ptr<mut, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(s, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); \
char *x_fresh(__SIZE_TYPE__ n); \
void x_free(void *p); \
__SIZE_TYPE__ x_len(const char *s); \
__SIZE_TYPE__ x_measure(const void *ctx, __SIZE_TYPE__ limit); \
struct x_hdr { __SIZE_TYPE__ len; int count; const char *buf; }; \
struct x_hdr *x_hdr_fresh(void); \
struct x_hdr *x_hdr_alloc(void); \
void x_hdr_free(struct x_hdr *h); \
__SIZE_TYPE__ x_free_and_len(char *s); \
__SIZE_TYPE__ x_consume_and_len(char *s); \
__SIZE_TYPE__ x_unknown_len(const char *s);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "pointer_step_computed_offset.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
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
    let (status, keys) = outcome(body);
    assert_eq!(
        (status, keys.as_slice()),
        ("Safe", &[][..]),
        "{label}\n{body}"
    );
}

// -- Positive controls: typed scalar access offsets ---------------------------

#[test]
fn pointer_step_with_member_access_offset_certifies() {
    expect_safe(
        "`p += hdr->len; p -= hdr->len;` over a tracked allocation copy",
        "void w(void) { char *buf = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         char *p = buf; p += hdr->len; p -= hdr->len; \
         x_hdr_free(hdr); x_free(buf); }",
    );
    expect_safe(
        "`char *p = q + hdr->len;` and `p = q - hdr->len;`",
        "void w(void) { char *q = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         char *p = q + hdr->len; p = q - hdr->len; \
         x_hdr_free(hdr); x_free(q); }",
    );
}

#[test]
fn pointer_step_with_subscript_offset_certifies() {
    expect_safe(
        "`p += arr[i];` and `p = q + arr[i];`",
        "void w(const __SIZE_TYPE__ *arr, __SIZE_TYPE__ i) { \
         char *q = x_fresh(64); char *p = q; p += arr[i]; p = q + arr[i]; x_free(q); }",
    );
}

// -- Positive controls: contracted custody-free scalar call offsets -----------

#[test]
fn pointer_step_with_neutral_call_offset_certifies() {
    expect_safe(
        "`p += x_len(s);` and `p += x_len(s) + 1;`",
        "void w(const char *s) { char *buf = x_fresh(64); char *p = buf; \
         p += x_len(s); p += x_len(s) + 1; x_free(buf); }",
    );
    expect_safe(
        "`p = q + x_measure(ctx, n);` with a live tracked ctx",
        "void w(__SIZE_TYPE__ n) { char *q = x_fresh(64); char *ctx = x_fresh(16); \
         char *p = q + x_measure(ctx, n); x_free(ctx); x_free(q); }",
    );
}

// -- Positive controls: address-of-subscript formation `&buf[E]` --------------

#[test]
fn address_of_subscript_formation_certifies() {
    expect_safe(
        "`end = &buf[len];` over a tracked allocation and over a stack array",
        "void w(__SIZE_TYPE__ len) { \
         char *buf = x_fresh(64); char *end; end = &buf[len]; \
         char *end2 = &buf[4]; \
         char local[32]; char *lend = &local[len]; \
         if (end == lend && end2 != buf) { } \
         x_free(buf); }",
    );
    expect_safe(
        "`end = &buf[hdr->len];` and `end = &buf[x_len(s)];`",
        "void w(const char *s) { \
         char *buf = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         char *e1 = &buf[hdr->len]; char *e2 = &buf[x_len(s)]; \
         if (e1 == e2) { } \
         x_hdr_free(hdr); x_free(buf); }",
    );
}

// -- Negative controls: fail-closed refusals and accusations ------------------

#[test]
fn uncontracted_call_in_offset_stays_refused() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(const char *s) { char *buf = x_fresh(64); char *p = buf; \
         p += x_unknown_len(s); x_free(buf); }",
        "void w(const char *s) { char *buf = x_fresh(64); \
         char *p = buf + x_unknown_len(s); x_free(buf); }",
        "void w(const char *s) { char *buf = x_fresh(64); \
         char *end = &buf[x_unknown_len(s)]; x_free(buf); }",
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            status, "Unknown",
            "uncontracted call must refuse: {body}\n{keys:?}"
        );
    }
}

#[test]
fn releasing_or_consuming_call_in_offset_stays_refused() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(void) { char *buf = x_fresh(64); char *s = x_fresh(16); char *p = buf; \
         p += x_free_and_len(s); x_free(buf); }",
        "void w(void) { char *buf = x_fresh(64); char *s = x_fresh(16); char *p = buf; \
         p += x_consume_and_len(s); x_free(buf); }",
        "void w(void) { char *buf = x_fresh(64); char *s = x_fresh(16); \
         char *p = buf + x_free_and_len(s); x_free(buf); }",
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            status, "Unknown",
            "custody-transferring call in offset must refuse: {body}\n{keys:?}"
        );
    }
}

#[test]
fn released_base_in_offset_is_accused_never_safe() {
    if !clang_available() {
        return;
    }
    // Released `hdr` in `p += hdr->len;`
    let (status, keys) = outcome(
        "void w(void) { char *buf = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         char *p = buf; x_hdr_free(hdr); p += hdr->len; x_free(buf); }",
    );
    assert_eq!(
        status, "Unsafe",
        "released hdr->len must be Unsafe: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "use_after_release"),
        "expected use_after_release, got {keys:?}"
    );

    // Released `s` in `p += x_len(s);`
    let (status, keys) = outcome(
        "void w(void) { char *buf = x_fresh(64); char *s = x_fresh(16); \
         char *p = buf; x_free(s); p += x_len(s); x_free(buf); }",
    );
    assert_ne!(
        status, "Safe",
        "released s in x_len(s) must never be Safe: {keys:?}"
    );
}

#[test]
fn unchecked_null_base_in_offset_is_never_safe() {
    if !clang_available() {
        return;
    }
    // Nullable `hdr` in `p += hdr->len;`
    let (status, keys) = outcome(
        "void w(void) { char *buf = x_fresh(64); struct x_hdr *hdr = x_hdr_alloc(); \
         char *p = buf; p += hdr->len; if (hdr) { x_hdr_free(hdr); } x_free(buf); }",
    );
    assert_ne!(
        status, "Safe",
        "unchecked NULL hdr->len must never be Safe: {keys:?}"
    );

    // Nullable `hdr` in `p += x_len(hdr->buf);`
    let (status, keys) = outcome(
        "void w(void) { char *buf = x_fresh(64); struct x_hdr *hdr = x_hdr_alloc(); \
         char *p = buf; p += x_len(hdr->buf); if (hdr) { x_hdr_free(hdr); } x_free(buf); }",
    );
    assert_ne!(
        status, "Safe",
        "unchecked NULL hdr->buf in x_len must never be Safe: {keys:?}"
    );
}

#[test]
fn stepping_a_released_pointer_is_never_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(void) { char *q = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         x_free(q); char *p = q + hdr->len; x_hdr_free(hdr); }",
        "void w(const char *s) { char *q = x_fresh(64); \
         x_free(q); char *p = q + x_len(s); }",
        "void w(__SIZE_TYPE__ len) { char *q = x_fresh(64); \
         x_free(q); char *end = &q[len]; }",
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            status, "Unsafe",
            "stepping released pointer q must be Unsafe: {body}\n{keys:?}"
        );
        assert!(
            keys.iter().any(|k| k == "use_after_release"),
            "expected use_after_release for {body}, got {keys:?}"
        );
    }
}

#[test]
fn freeing_a_stepped_pointer_is_unsafe_or_refused() {
    if !clang_available() {
        return;
    }
    // Forward literal `&buf[4]` -> definite interior pointer -> Unsafe (`invalid_release`)
    let (status, keys) =
        outcome("void w(void) { char *buf = x_fresh(64); char *end = &buf[4]; x_free(end); }");
    assert_eq!(status, "Unsafe", "freeing &buf[4] must be Unsafe: {keys:?}");
    assert!(
        keys.iter().any(|k| k == "invalid_release"),
        "expected invalid_release, got {keys:?}"
    );

    // Computed offset `buf + hdr->len`, `buf + x_len(s)`, `&buf[len]` -> Unknown (never Safe)
    for body in [
        "void w(void) { char *buf = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         char *p = buf + hdr->len; x_hdr_free(hdr); x_free(p); }",
        "void w(const char *s) { char *buf = x_fresh(64); \
         char *p = buf + x_len(s); x_free(p); }",
        "void w(__SIZE_TYPE__ len) { char *buf = x_fresh(64); \
         char *end = &buf[len]; x_free(end); }",
    ] {
        let (status, keys) = outcome(body);
        assert_ne!(
            status, "Safe",
            "freeing stepped interior pointer must never be Safe: {body}\n{keys:?}"
        );
    }
}

#[test]
fn stepping_only_identity_in_place_with_computed_offset_refuses() {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome(
        "void w(void) { char *p = x_fresh(64); struct x_hdr *hdr = x_hdr_fresh(); \
         p += hdr->len; x_hdr_free(hdr); }",
    );
    assert_eq!(
        status, "Unknown",
        "losing the only identity of a live allocation must refuse: {keys:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/pointer_step_computed_offset.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "pointer_step_computed_offset",
        "w",
        "pointer_step_computed_offset",
        &verdict_lock::canonical_contracts_sha256(&[(
            "pointer_step_computed_offset.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "pointer_step_with_member_access_offset_certifies",
                pointer_step_with_member_access_offset_certifies as fn(),
            ),
            (
                "pointer_step_with_subscript_offset_certifies",
                pointer_step_with_subscript_offset_certifies as fn(),
            ),
            (
                "pointer_step_with_neutral_call_offset_certifies",
                pointer_step_with_neutral_call_offset_certifies as fn(),
            ),
            (
                "address_of_subscript_formation_certifies",
                address_of_subscript_formation_certifies as fn(),
            ),
            (
                "uncontracted_call_in_offset_stays_refused",
                uncontracted_call_in_offset_stays_refused as fn(),
            ),
            (
                "releasing_or_consuming_call_in_offset_stays_refused",
                releasing_or_consuming_call_in_offset_stays_refused as fn(),
            ),
            (
                "released_base_in_offset_is_accused_never_safe",
                released_base_in_offset_is_accused_never_safe as fn(),
            ),
            (
                "unchecked_null_base_in_offset_is_never_safe",
                unchecked_null_base_in_offset_is_never_safe as fn(),
            ),
            (
                "stepping_a_released_pointer_is_never_safe",
                stepping_a_released_pointer_is_never_safe as fn(),
            ),
            (
                "freeing_a_stepped_pointer_is_unsafe_or_refused",
                freeing_a_stepped_pointer_is_unsafe_or_refused as fn(),
            ),
            (
                "stepping_only_identity_in_place_with_computed_offset_refuses",
                stepping_only_identity_in_place_with_computed_offset_refuses as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/pointer_step_computed_offset.verdicts.lock"
    ));
}
