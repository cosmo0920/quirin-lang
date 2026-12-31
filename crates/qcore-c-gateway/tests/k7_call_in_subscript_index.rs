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

//! Card **K7-CALL-IN-SUBSCRIPT-INDEX**, end to end through the real gateway:
//! a single scalar-result call inside a subscript index in a scalar `return`
//! (`return hdr->counts[f(hdr, b, s)];`) is lowered once before the subscript
//! read when the callee is contracted or has a `Safe` same-unit summary with
//! `ReturnMode::None` and `Borrowed`-only formals; uncontracted, non-`Safe`,
//! custody-releasing, effectful, indirect, multiple/nested, base-position, and
//! non-scalar returns stay fail-closed, and UAF/null/leak controls are
//! preserved.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Windows LLP64 notice: use `long long` / `unsigned long long` and `__SIZE_TYPE__`
// at contract positions (never plain `long` / `unsigned long`).
const CONTRACTS: &str = "\
module contract;\n\
extern fn x_hdr_new_nonnull() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_hdr_new_nullable() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_ext_index(hdr: ptr<const, u8>, b: i32, s: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(hdr);\n\
           ensures normal resource_borrowed(b);\n\
           ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_ext_index_val(scale: i32, b: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(scale);\n\
           ensures normal resource_borrowed(b);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_release_and_index(hdr: ptr<mut, u8>, b: i32, s: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(hdr, nullable);\n\
           ensures normal resource_borrowed(b);\n\
           ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_retain_and_index(dst: ptr<mut, u8>, src: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(dst);\n\
           ensures normal resource_borrowed(src);\n\
           ensures normal resource_retained_by(src, dst);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_cb_and_index(ctx: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(ctx);\n\
           ensures normal resource_callback_registry_invoked(ctx);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_get_hdr(hdr: ptr<const, u8>) -> ptr<const, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(hdr);\n\
           ensures normal resource_return_borrowed_from(hdr, nonnull); };";

const DECLARATIONS: &str = "\
struct rd_hdr_histogram_s {\n\
    int unit_magnitude;\n\
    int sub_bucket_half_count_magnitude;\n\
    int scale;\n\
    long long *counts;\n\
    void **ptrs;\n\
};\n\
typedef struct rd_hdr_histogram_s rd_hdr_histogram_t;\n\
rd_hdr_histogram_t *x_hdr_new_nonnull(void);\n\
rd_hdr_histogram_t *x_hdr_new_nullable(void);\n\
void x_free(void *p);\n\
int x_ext_index(const rd_hdr_histogram_t *hdr, int b, int s);\n\
int x_ext_index_val(int scale, int b);\n\
int x_release_and_index(rd_hdr_histogram_t *hdr, int b, int s);\n\
int x_retain_and_index(rd_hdr_histogram_t *dst, const rd_hdr_histogram_t *src);\n\
int x_cb_and_index(rd_hdr_histogram_t *ctx);\n\
const rd_hdr_histogram_t *x_get_hdr(const rd_hdr_histogram_t *hdr);\n\
int y_uncontracted_index(const rd_hdr_histogram_t *hdr, int b, int s);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "k7_call_in_subscript_index.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent K7-CALL-IN-SUBSCRIPT-INDEX test: {reason}");
            false
        }
    }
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn outcome(entry: &str, body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("{entry} analysed"));
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        status,
        keys.clone(),
    );
    (status, keys)
}

#[test]
fn positive_controls_same_unit_and_contracted_subscript_index_calls_are_safe() {
    if !clang_available() {
        return;
    }

    // Exact `rd_hdr_getCountAtIndex` / `rd_hdr_countsIndex` pattern:
    // same-unit Safe callee with scalar result and Borrowed-only formals.
    let (status, diags) = outcome(
        "rd_hdr_getCountAtIndex",
        "static int rd_hdr_countsIndex(const rd_hdr_histogram_t *hdr, int bucketIdx, int subBucketIdx) {\n\
             int shift = hdr->sub_bucket_half_count_magnitude;\n\
             return (bucketIdx << shift) + subBucketIdx;\n\
         }\n\
         long long rd_hdr_getCountAtIndex(const rd_hdr_histogram_t *hdr, int bucketIdx, int subBucketIdx) {\n\
             return hdr->counts[rd_hdr_countsIndex(hdr, bucketIdx, subBucketIdx)];\n\
         }",
    );
    assert_eq!((status, diags), ("Safe", vec![]), "rd_hdr_getCountAtIndex");

    // Externally contracted scalar callee in subscript index.
    let (status, diags) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!((status, diags), ("Safe", vec![]), "contracted callee");

    // Subscript index with arithmetic around the call.
    let (status, diags) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_ext_index(hdr, b, s) + 1];\n\
         }",
    );
    assert_eq!((status, diags), ("Safe", vec![]), "call + 1 in index");

    // Call whose actual itself is an indirect member read (W44 actual access).
    let (status, diags) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b) {\n\
             return hdr->counts[x_ext_index_val(hdr->scale, b)];\n\
         }",
    );
    assert_eq!(
        (status, diags),
        ("Safe", vec![]),
        "call with indirect member actual"
    );

    // Explicit scalar cast around the subscript read.
    let (status, diags) = outcome(
        "w",
        "int w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return (int)hdr->counts[x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!((status, diags), ("Safe", vec![]), "scalar cast of read");
}

#[test]
fn soundness_controls_uaf_null_and_leak_are_preserved() {
    if !clang_available() {
        return;
    }

    // UAF on base (and call argument).
    let (status, diags) = outcome(
        "w",
        "long long w(int b, int s) {\n\
             rd_hdr_histogram_t *hdr = x_hdr_new_nonnull();\n\
             x_free(hdr);\n\
             return hdr->counts[x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Unsafe", "UAF on base must be Unsafe");
    assert!(
        diags.iter().any(|d| d == "use_after_release"),
        "expected use_after_release, got {diags:?}"
    );

    // Released heap pointer passed to Borrowed call arg distinct from live base:
    // proves call runs before read and refuses fail-closed (`unknown_alias:other`).
    let (status, diags) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             rd_hdr_histogram_t *other = x_hdr_new_nonnull();\n\
             x_free(other);\n\
             return hdr->counts[x_ext_index(other, b, s)];\n\
         }",
    );
    assert_eq!(
        status, "Unknown",
        "released heap call arg must refuse fail-closed: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d == "unknown_alias:other"),
        "expected unknown_alias:other on released call arg, got {diags:?}"
    );

    // Unchecked nullable allocation as base: must not be Safe.
    let (status, diags) = outcome(
        "w",
        "long long w(int b, int s) {\n\
             rd_hdr_histogram_t *hdr = x_hdr_new_nullable();\n\
             long long v = hdr ? hdr->counts[0] : 0;\n\
             (void)v;\n\
             return hdr->counts[x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_ne!(status, "Safe", "nullable base must not be Safe: {diags:?}");

    // Owned live allocation leaked at scalar return: scalar return escapes nothing.
    let (status, diags) = outcome(
        "w",
        "long long w(int b, int s) {\n\
             rd_hdr_histogram_t *hdr = x_hdr_new_nonnull();\n\
             return hdr->counts[x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Unsafe", "leaked owned base must be Unsafe");
    assert!(
        diags.iter().any(|d| d == "leak"),
        "expected leak diagnostic, got {diags:?}"
    );
}

#[test]
fn fail_closed_refusals_keep_unknown() {
    if !clang_available() {
        return;
    }

    // 1. Uncontracted external callee.
    let (status, _) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[y_uncontracted_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Unknown", "uncontracted callee must stay Unknown");

    // 2. Non-Safe (Unknown) same-unit callee.
    let (status, _) = outcome(
        "w",
        "static int bad_idx(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return y_uncontracted_index(hdr, b, s);\n\
         }\n\
         long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[bad_idx(hdr, b, s)];\n\
         }",
    );
    assert_eq!(
        status, "Unknown",
        "Unknown same-unit callee must stay Unknown"
    );

    // 3. Custody-releasing callee.
    let (status, _) = outcome(
        "w",
        "long long w(rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_release_and_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Unknown", "releasing callee must stay Unknown");

    // 4. Retaining (effectful) callee.
    let (status, _) = outcome(
        "w",
        "long long w(rd_hdr_histogram_t *hdr, const rd_hdr_histogram_t *other) {\n\
             return hdr->counts[x_retain_and_index(hdr, other)];\n\
         }",
    );
    assert_eq!(status, "Unknown", "retaining callee must stay Unknown");

    // 5. Callback-invoking (container-effect) callee.
    let (status, _) = outcome(
        "w",
        "long long w(rd_hdr_histogram_t *hdr) {\n\
             return hdr->counts[x_cb_and_index(hdr)];\n\
         }",
    );
    assert_eq!(status, "Unknown", "effectful callee must stay Unknown");

    // 6. Non-scalar (pointer-valued) return.
    let (status, _) = outcome(
        "w",
        "void *w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->ptrs[x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Unknown", "pointer-valued return must stay Unknown");

    // 7. Call in subscript base instead of index.
    let (status, _) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr) {\n\
             return x_get_hdr(hdr)->counts[0];\n\
         }",
    );
    assert_eq!(status, "Unknown", "call in base must stay Unknown");

    // 8. Two borrowing calls in the index of a returned scalar read: admitted
    // by card W43-RETURN-COMPOUND-CALL. An effectful callee stays refused (5).
    let (status, _) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_ext_index(hdr, b, s) + x_ext_index(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Safe", "two borrowing calls in a returned index");

    // 9. A borrowing call nested in another one's argument: likewise admitted.
    let (status, _) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_ext_index(hdr, x_ext_index(hdr, b, s), s)];\n\
         }",
    );
    assert_eq!(
        status, "Safe",
        "a nested borrowing call in a returned index"
    );
    // An effectful or uncontracted inner callee, and a null base, stay refused.
    for body in [
        "long long w(rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_ext_index(hdr, x_cb_and_index(hdr), s)];\n\
         }",
        "long long w(rd_hdr_histogram_t *hdr, int b, int s) {\n\
             return hdr->counts[x_ext_index(hdr, y_uncontracted_index(hdr, b, s), s)];\n\
         }",
        "long long w(int b, int s) { rd_hdr_histogram_t *hdr = 0;\n\
             return hdr->counts[x_ext_index(hdr, x_ext_index(hdr, b, s), s)];\n\
         }",
    ] {
        assert_eq!(outcome("w", body).0, "Unknown", "{body}");
    }

    // 10. Indirect call through function pointer in subscript index.
    let (status, _) = outcome(
        "w",
        "long long w(const rd_hdr_histogram_t *hdr, int (*fn_idx)(const rd_hdr_histogram_t *, int, int), int b, int s) {\n\
             return hdr->counts[fn_idx(hdr, b, s)];\n\
         }",
    );
    assert_eq!(status, "Unknown", "indirect call must stay Unknown");
}

/// Every case above, replayed and pinned by
/// `locks/k7_call_in_subscript_index.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "k7_call_in_subscript_index",
        "w",
        "k7_call_in_subscript_index",
        &verdict_lock::canonical_contracts_sha256(&[("k7_call_in_subscript_index.qv", CONTRACTS)]),
        &[
            (
                "positive_controls_same_unit_and_contracted_subscript_index_calls_are_safe",
                positive_controls_same_unit_and_contracted_subscript_index_calls_are_safe as fn(),
            ),
            (
                "soundness_controls_uaf_null_and_leak_are_preserved",
                soundness_controls_uaf_null_and_leak_are_preserved as fn(),
            ),
            (
                "fail_closed_refusals_keep_unknown",
                fail_closed_refusals_keep_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/k7_call_in_subscript_index.verdicts.lock"
    ));
}
