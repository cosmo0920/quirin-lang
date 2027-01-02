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

//! Card W43-COLLECTION-ACCUSING-UNEXERCISED-IN-CORPUS — accusing-arm
//! conformance suite for indexed resource collections (`report_collection_violations`
//! and `report_collection_exit` in `legacy_transfer.rs`).
//!
//! Exercises all three collection element accusing arms with attributed
//! witnesses (`acquisition_line > 0`), plus kind-mismatched release, safe
//! controls, and fail-closed refused controls:
//! - Element `Leak`: freeing the container array without freeing stored
//!   elements, returning without freeing an owned array of owned elements,
//!   partial-cleanup error paths freeing only the container array, overwriting
//!   a live non-null element slot, and automatic pointer/descriptor arrays
//!   missing element releases.
//! - Element `DoubleRelease`: freeing `arr[i]` twice directly, across two
//!   counted loops, in automatic pointer and descriptor arrays, and via
//!   named-pointer stores; plus cross-kind mismatch (`KindMismatchedRelease`).
//! - Element `UseAfterRelease`: null/validity testing a released element
//!   directly, in a loop, or in automatic pointer/descriptor arrays, and
//!   performing element operations through a released (or branch-joined
//!   partially released) container array.
//! - Safe controls: heap and automatic arrays properly filled, guarded,
//!   overwritten after release, consumed/escaped, and released (`Safe` with
//!   rechecked certificates).
//! - Refused controls: overwriting a possibly-null live element, releasing an
//!   unfilled slot, divergent branch fill, and passing a released element to a
//!   borrowing callee (`Unknown`, never `Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). The synthetic `x_*` contracts
//! promote nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnostic, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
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
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_close(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_take(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_sopen(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable);\n\
           ensures normal resource_return_kind(stream); };\n\
extern fn x_sclose(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_kind(p, stream);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_open(s: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };\n\
extern fn x_fdclose(fd: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain `long`, no `typedef enum`.
const DECLARATIONS: &str = "\
void *x_alloc(__SIZE_TYPE__ n);\n\
char *x_fresh(__SIZE_TYPE__ n);\n\
char *x_dup(const char *s);\n\
void x_free(void *p);\n\
void x_close(void *p);\n\
void x_note(void *p);\n\
void x_take(void *p);\n\
void *x_sopen(__SIZE_TYPE__ n);\n\
void x_sclose(void *p);\n\
int x_open(const char *s);\n\
int x_fdclose(int fd);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "collection_accusing_arms.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent collection accusing-arms test: {reason}");
            false
        }
    }
}

fn analyze(source: &str) -> UnrestrictedLegacyResult {
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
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

fn outcome(source: &str) -> (&'static str, Vec<LegacyDiagnostic>) {
    let result = analyze(source);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let diagnostics = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .clone();
    (status, diagnostics)
}

fn assert_accuses_leak(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics) = outcome(&source);
    assert_eq!(
        status, "Unsafe",
        "{label}: expected Unsafe (element Leak), got {status} with {diagnostics:?}\n{source}"
    );
    assert!(
        diagnostics.iter().any(|d| matches!(
            d.kind,
            LegacyDiagnosticKind::Leak { acquisition_line } if acquisition_line > 0
        )),
        "{label}: expected attributed Leak diagnostic (acquisition_line > 0), got {diagnostics:?}\n{source}"
    );
}

fn assert_accuses_double_release(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics) = outcome(&source);
    assert_eq!(
        status, "Unsafe",
        "{label}: expected Unsafe (element DoubleRelease), got {status} with {diagnostics:?}\n{source}"
    );
    assert!(
        diagnostics.iter().any(|d| matches!(
            d.kind,
            LegacyDiagnosticKind::DoubleRelease { acquisition_line } if acquisition_line > 0
        )),
        "{label}: expected attributed DoubleRelease diagnostic (acquisition_line > 0), got {diagnostics:?}\n{source}"
    );
}

fn assert_accuses_use_after_release(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics) = outcome(&source);
    assert_eq!(
        status, "Unsafe",
        "{label}: expected Unsafe (element UseAfterRelease), got {status} with {diagnostics:?}\n{source}"
    );
    assert!(
        diagnostics.iter().any(|d| matches!(
            d.kind,
            LegacyDiagnosticKind::UseAfterRelease { acquisition_line } if acquisition_line > 0
        )),
        "{label}: expected attributed UseAfterRelease diagnostic (acquisition_line > 0), got {diagnostics:?}\n{source}"
    );
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics) = outcome(&source);
    assert_eq!(
        status, "Safe",
        "{label}: safe control must certify Safe, got {status} with {diagnostics:?}\n{source}"
    );
    assert!(
        diagnostics.is_empty(),
        "{label}: safe control must emit no diagnostics, got {diagnostics:?}\n{source}"
    );
}

fn assert_refused(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics) = outcome(&source);
    assert_eq!(
        status, "Unknown",
        "{label}: refused control must remain Unknown (never Safe or false Unsafe), got {status} with {diagnostics:?}\n{source}"
    );
}

// -- Accusing arm 1: Element Leak ---------------------------------------------

#[test]
fn element_leak_freeing_heap_array_without_releasing_loop_elements() {
    let body = "\
void w(const char *s, __SIZE_TYPE__ n) {\n\
    char **v;\n\
    __SIZE_TYPE__ i;\n\
    v = x_alloc(n * 8);\n\
    if (!v) return;\n\
    for (i = 0; i < n; i++) {\n\
        v[i] = x_dup(s);\n\
    }\n\
    x_free(v);\n\
}";
    assert_accuses_leak(
        "freeing container array without freeing its stored loop elements",
        body,
    );
}

#[test]
fn element_leak_returning_without_freeing_array_or_elements() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_fresh(8);\n\
    v[1] = x_fresh(8);\n\
}";
    assert_accuses_leak(
        "returning without freeing owned array or its owned elements",
        body,
    );
}

#[test]
fn element_leak_partial_cleanup_frees_only_container_array() {
    let body = "\
int w(const char *s, __SIZE_TYPE__ n) {\n\
    char **v;\n\
    __SIZE_TYPE__ i;\n\
    v = x_alloc(n * 8);\n\
    if (!v) return 0;\n\
    for (i = 0; i < n; i++) {\n\
        v[i] = x_dup(s);\n\
        if (!v[i]) {\n\
            x_free(v);\n\
            return 0;\n\
        }\n\
    }\n\
    for (i = 0; i < n; i++) {\n\
        x_free(v[i]);\n\
    }\n\
    x_free(v);\n\
    return 1;\n\
}";
    assert_accuses_leak(
        "error-path cleanup freeing container array but leaking prefix [0, i)",
        body,
    );
}

#[test]
fn element_leak_overwriting_nonnull_live_element_with_new_allocation() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_fresh(1);\n\
    v[0] = x_fresh(2);\n\
    x_close(v[0]);\n\
    x_free(v);\n\
}";
    assert_accuses_leak(
        "overwriting a provably live non-null element slot with another allocation",
        body,
    );
}

#[test]
fn element_leak_overwriting_nonnull_live_element_with_null() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_fresh(1);\n\
    v[0] = 0;\n\
    x_free(v);\n\
}";
    assert_accuses_leak(
        "overwriting a provably live non-null element slot with NULL",
        body,
    );
}

#[test]
fn element_leak_automatic_pointer_array_missing_element_release() {
    let body = "\
void w(const char *s) {\n\
    char *a[2];\n\
    a[0] = x_dup(s);\n\
    a[1] = x_dup(s);\n\
    x_free(a[0]);\n\
}";
    assert_accuses_leak(
        "automatic pointer array exiting with an unreleased live element",
        body,
    );
}

#[test]
fn element_leak_automatic_descriptor_array_missing_close() {
    let body = "\
void w(const char *s) {\n\
    int fds[2];\n\
    fds[0] = x_open(s);\n\
    fds[1] = x_open(s);\n\
    if (fds[0] >= 0) x_fdclose(fds[0]);\n\
}";
    assert_accuses_leak(
        "automatic descriptor array exiting with an unclosed descriptor",
        body,
    );
}

#[test]
fn element_leak_named_pointer_stored_without_element_release() {
    let body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    char *p;\n\
    if (!v) return;\n\
    p = x_dup(s);\n\
    v[0] = p;\n\
    x_free(v);\n\
}";
    assert_accuses_leak(
        "named pointer moved into collection slot and leaked when array is freed",
        body,
    );
}

// -- Accusing arm 2: Element DoubleRelease (and KindMismatchedRelease) --------

#[test]
fn element_double_release_direct_same_slot() {
    let body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_dup(s);\n\
    x_free(v[0]);\n\
    x_free(v[0]);\n\
    x_free(v);\n\
}";
    assert_accuses_double_release("freeing v[0] twice directly", body);
}

#[test]
fn element_double_release_across_two_counted_loops() {
    let body = "\
void w(const char *s, __SIZE_TYPE__ n) {\n\
    char **v;\n\
    __SIZE_TYPE__ i;\n\
    v = x_alloc(n * 8);\n\
    if (!v) return;\n\
    for (i = 0; i < n; i++) {\n\
        v[i] = x_dup(s);\n\
    }\n\
    for (i = 0; i < n; i++) {\n\
        x_free(v[i]);\n\
    }\n\
    for (i = 0; i < n; i++) {\n\
        x_free(v[i]);\n\
    }\n\
    x_free(v);\n\
}";
    assert_accuses_double_release("two release loops over the same filled prefix", body);
}

#[test]
fn element_double_release_automatic_pointer_array() {
    let body = "\
void w(void) {\n\
    char *a[2];\n\
    a[0] = x_fresh(4);\n\
    x_close(a[0]);\n\
    x_close(a[0]);\n\
}";
    assert_accuses_double_release("closing an automatic array element twice", body);
}

#[test]
fn element_double_release_automatic_descriptor_array() {
    let body = "\
void w(const char *s) {\n\
    int fds[2];\n\
    fds[0] = x_open(s);\n\
    if (fds[0] >= 0) {\n\
        x_fdclose(fds[0]);\n\
        x_fdclose(fds[0]);\n\
    }\n\
}";
    assert_accuses_double_release("closing an automatic descriptor array element twice", body);
}

#[test]
fn element_double_release_named_pointer_slot() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    char *p;\n\
    if (!v) return;\n\
    p = x_fresh(4);\n\
    v[0] = p;\n\
    x_close(v[0]);\n\
    x_close(v[0]);\n\
    x_free(v);\n\
}";
    assert_accuses_double_release("double release of element stored via named pointer", body);
}

#[test]
fn element_kind_mismatch_release_accuses_invalid_release_and_leak() {
    if !clang_available() {
        return;
    }
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_fresh(4);\n\
    x_sclose(v[0]);\n\
    x_free(v);\n\
}";
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics) = outcome(&source);
    assert_eq!(
        status, "Unsafe",
        "cross-kind release must be Unsafe, got {status} with {diagnostics:?}\n{source}"
    );
    assert!(
        diagnostics.iter().any(|d| matches!(
            d.kind,
            LegacyDiagnosticKind::KindMismatchedRelease { acquisition_line, .. }
                if acquisition_line > 0
        )),
        "expected attributed KindMismatchedRelease, got {diagnostics:?}\n{source}"
    );
    assert!(
        diagnostics.iter().any(|d| matches!(
            d.kind,
            LegacyDiagnosticKind::Leak { acquisition_line } if acquisition_line > 0
        )),
        "expected attributed Leak after mismatched release, got {diagnostics:?}\n{source}"
    );
}

// -- Accusing arm 3: Element UseAfterRelease ----------------------------------

#[test]
fn element_use_after_release_null_test_after_free() {
    let body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_dup(s);\n\
    x_free(v[0]);\n\
    if (v[0]) {\n\
        x_note(v);\n\
    }\n\
    x_free(v);\n\
}";
    assert_accuses_use_after_release("testing v[0] after freeing v[0]", body);
}

#[test]
fn element_use_after_release_automatic_array_null_test() {
    let body = "\
int w(void) {\n\
    char *a[2];\n\
    a[0] = x_fresh(4);\n\
    x_close(a[0]);\n\
    if (a[0]) {\n\
        return 1;\n\
    }\n\
    return 0;\n\
}";
    assert_accuses_use_after_release(
        "testing automatic pointer array element a[0] after releasing it",
        body,
    );
}

#[test]
fn element_use_after_release_descriptor_validity_test() {
    let body = "\
int w(const char *s) {\n\
    int fds[2];\n\
    fds[0] = x_open(s);\n\
    if (fds[0] < 0) return 0;\n\
    x_fdclose(fds[0]);\n\
    if (fds[0] >= 0) {\n\
        return 1;\n\
    }\n\
    return 0;\n\
}";
    assert_accuses_use_after_release(
        "testing descriptor array element fds[0] after closing it",
        body,
    );
}

#[test]
fn element_use_after_release_loop_test_after_release_loop() {
    let body = "\
int w(const char *s, __SIZE_TYPE__ n) {\n\
    char **v;\n\
    __SIZE_TYPE__ i;\n\
    v = x_alloc(n * 8);\n\
    if (!v) return 0;\n\
    for (i = 0; i < n; i++) {\n\
        v[i] = x_dup(s);\n\
    }\n\
    for (i = 0; i < n; i++) {\n\
        x_free(v[i]);\n\
    }\n\
    for (i = 0; i < n; i++) {\n\
        if (v[i]) {\n\
            x_free(v);\n\
            return 1;\n\
        }\n\
    }\n\
    x_free(v);\n\
    return 0;\n\
}";
    assert_accuses_use_after_release(
        "testing v[i] in a counted loop after releasing [0, n)",
        body,
    );
}

#[test]
fn element_use_after_release_release_through_released_array() {
    let body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_dup(s);\n\
    x_free(v);\n\
    x_free(v[0]);\n\
}";
    assert_accuses_use_after_release("releasing v[0] after container array v was freed", body);
}

#[test]
fn element_use_after_release_store_through_released_array() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    x_free(v);\n\
    v[0] = x_fresh(4);\n\
}";
    assert_accuses_use_after_release("storing into v[0] after container array v was freed", body);
}

#[test]
fn element_use_after_release_branch_joined_released_array() {
    let body = "\
void w(int c) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_fresh(4);\n\
    if (c) {\n\
        x_free(v);\n\
    }\n\
    x_close(v[0]);\n\
}";
    assert_accuses_use_after_release(
        "releasing v[0] after container array v was freed on one branch",
        body,
    );
}

// -- Safe controls ------------------------------------------------------------

#[test]
fn safe_control_heap_array_loop_fill_partial_cleanup_and_release() {
    let body = "\
int w(const char *s, __SIZE_TYPE__ n) {\n\
    char **v;\n\
    __SIZE_TYPE__ i;\n\
    __SIZE_TYPE__ j;\n\
    v = x_alloc(n * 8);\n\
    if (!v) return 0;\n\
    for (i = 0; i < n; i++) {\n\
        v[i] = x_dup(s);\n\
        if (!v[i]) {\n\
            for (j = 0; j < i; j++) {\n\
                x_free(v[j]);\n\
            }\n\
            x_free(v);\n\
            return 0;\n\
        }\n\
    }\n\
    for (i = 0; i < n; i++) {\n\
        x_close(v[i]);\n\
    }\n\
    x_free(v);\n\
    return 1;\n\
}";
    assert_safe(
        "heap array with counted fill, partial cleanup, and counted release",
        body,
    );
}

#[test]
fn safe_control_overwrite_after_release_then_release() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_fresh(1);\n\
    x_close(v[0]);\n\
    v[0] = x_fresh(2);\n\
    x_close(v[0]);\n\
    x_free(v);\n\
}";
    assert_safe(
        "re-storing a slot after releasing its prior element and releasing again",
        body,
    );
}

#[test]
fn safe_control_automatic_pointer_array_filled_and_released() {
    let body = "\
void w(void) {\n\
    char *a[2];\n\
    a[0] = x_fresh(1);\n\
    a[1] = x_fresh(2);\n\
    x_close(a[0]);\n\
    x_close(a[1]);\n\
}";
    assert_safe(
        "automatic pointer array with live elements cleanly released",
        body,
    );
}

#[test]
fn safe_control_automatic_descriptor_array_guarded_close() {
    let body = "\
void w(const char *s) {\n\
    int fds[3];\n\
    __SIZE_TYPE__ i;\n\
    for (i = 0; i < 3; i++) {\n\
        fds[i] = x_open(s);\n\
    }\n\
    for (i = 0; i < 3; i++) {\n\
        if (fds[i] >= 0) {\n\
            x_fdclose(fds[i]);\n\
        }\n\
    }\n\
}";
    assert_safe("automatic descriptor array with guarded close loop", body);
}

#[test]
fn safe_control_consumed_and_returned_collections() {
    let consumed_body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_dup(s);\n\
    x_take(v);\n\
}";
    assert_safe("collection handed to consuming callee", consumed_body);

    let returned_body = "\
char **w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return 0;\n\
    v[0] = x_fresh(1);\n\
    return v;\n\
}";
    assert_safe(
        "collection returned to caller with live elements",
        returned_body,
    );
}

// -- Refused controls (fail-closed, never Safe) -------------------------------

#[test]
fn refused_control_overwriting_nullable_live_element_does_not_accuse_leak() {
    let body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_dup(s);\n\
    v[0] = x_fresh(1);\n\
    x_close(v[0]);\n\
    x_free(v);\n\
}";
    assert_refused(
        "overwriting a possibly-null live element must refuse rather than falsely accuse",
        body,
    );
}

#[test]
fn refused_control_releasing_unfilled_element_does_not_accuse_double_release() {
    let body = "\
void w(void) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    x_free(v[0]);\n\
    x_free(v);\n\
}";
    assert_refused(
        "releasing an unfilled element must refuse rather than falsely accuse double release",
        body,
    );
}

#[test]
fn refused_control_divergent_branch_fill_refuses_at_exit() {
    let body = "\
void w(const char *s, int k) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    if (k) {\n\
        v[0] = x_dup(s);\n\
    }\n\
    x_free(v);\n\
}";
    assert_refused(
        "divergent branch fill must refuse at exit with undecided ranges",
        body,
    );
}

#[test]
fn refused_control_passing_released_element_to_borrowed_callee_fails_closed() {
    let body = "\
void w(const char *s) {\n\
    char **v = x_alloc(16);\n\
    if (!v) return;\n\
    v[0] = x_dup(s);\n\
    x_free(v[0]);\n\
    x_note(v[0]);\n\
    x_free(v);\n\
}";
    assert_refused(
        "passing a released collection element to a borrowed callee fails closed",
        body,
    );
}

/// Every case above, replayed and pinned by
/// `locks/collection_accusing_arms.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "collection_accusing_arms",
        "w",
        "collection_accusing_arms",
        &verdict_lock::canonical_contracts_sha256(&[("collection_accusing_arms.qcore", CONTRACTS)]),
        &[
            (
                "element_leak_freeing_heap_array_without_releasing_loop_elements",
                element_leak_freeing_heap_array_without_releasing_loop_elements as fn(),
            ),
            (
                "element_leak_returning_without_freeing_array_or_elements",
                element_leak_returning_without_freeing_array_or_elements as fn(),
            ),
            (
                "element_leak_partial_cleanup_frees_only_container_array",
                element_leak_partial_cleanup_frees_only_container_array as fn(),
            ),
            (
                "element_leak_overwriting_nonnull_live_element_with_new_allocation",
                element_leak_overwriting_nonnull_live_element_with_new_allocation as fn(),
            ),
            (
                "element_leak_overwriting_nonnull_live_element_with_null",
                element_leak_overwriting_nonnull_live_element_with_null as fn(),
            ),
            (
                "element_leak_automatic_pointer_array_missing_element_release",
                element_leak_automatic_pointer_array_missing_element_release as fn(),
            ),
            (
                "element_leak_automatic_descriptor_array_missing_close",
                element_leak_automatic_descriptor_array_missing_close as fn(),
            ),
            (
                "element_leak_named_pointer_stored_without_element_release",
                element_leak_named_pointer_stored_without_element_release as fn(),
            ),
            (
                "element_double_release_direct_same_slot",
                element_double_release_direct_same_slot as fn(),
            ),
            (
                "element_double_release_across_two_counted_loops",
                element_double_release_across_two_counted_loops as fn(),
            ),
            (
                "element_double_release_automatic_pointer_array",
                element_double_release_automatic_pointer_array as fn(),
            ),
            (
                "element_double_release_automatic_descriptor_array",
                element_double_release_automatic_descriptor_array as fn(),
            ),
            (
                "element_double_release_named_pointer_slot",
                element_double_release_named_pointer_slot as fn(),
            ),
            (
                "element_kind_mismatch_release_accuses_invalid_release_and_leak",
                element_kind_mismatch_release_accuses_invalid_release_and_leak as fn(),
            ),
            (
                "element_use_after_release_null_test_after_free",
                element_use_after_release_null_test_after_free as fn(),
            ),
            (
                "element_use_after_release_automatic_array_null_test",
                element_use_after_release_automatic_array_null_test as fn(),
            ),
            (
                "element_use_after_release_descriptor_validity_test",
                element_use_after_release_descriptor_validity_test as fn(),
            ),
            (
                "element_use_after_release_loop_test_after_release_loop",
                element_use_after_release_loop_test_after_release_loop as fn(),
            ),
            (
                "element_use_after_release_release_through_released_array",
                element_use_after_release_release_through_released_array as fn(),
            ),
            (
                "element_use_after_release_store_through_released_array",
                element_use_after_release_store_through_released_array as fn(),
            ),
            (
                "element_use_after_release_branch_joined_released_array",
                element_use_after_release_branch_joined_released_array as fn(),
            ),
            (
                "safe_control_heap_array_loop_fill_partial_cleanup_and_release",
                safe_control_heap_array_loop_fill_partial_cleanup_and_release as fn(),
            ),
            (
                "safe_control_overwrite_after_release_then_release",
                safe_control_overwrite_after_release_then_release as fn(),
            ),
            (
                "safe_control_automatic_pointer_array_filled_and_released",
                safe_control_automatic_pointer_array_filled_and_released as fn(),
            ),
            (
                "safe_control_automatic_descriptor_array_guarded_close",
                safe_control_automatic_descriptor_array_guarded_close as fn(),
            ),
            (
                "safe_control_consumed_and_returned_collections",
                safe_control_consumed_and_returned_collections as fn(),
            ),
            (
                "refused_control_overwriting_nullable_live_element_does_not_accuse_leak",
                refused_control_overwriting_nullable_live_element_does_not_accuse_leak as fn(),
            ),
            (
                "refused_control_releasing_unfilled_element_does_not_accuse_double_release",
                refused_control_releasing_unfilled_element_does_not_accuse_double_release as fn(),
            ),
            (
                "refused_control_divergent_branch_fill_refuses_at_exit",
                refused_control_divergent_branch_fill_refuses_at_exit as fn(),
            ),
            (
                "refused_control_passing_released_element_to_borrowed_callee_fails_closed",
                refused_control_passing_released_element_to_borrowed_callee_fails_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/collection_accusing_arms.verdicts.lock"));
}
