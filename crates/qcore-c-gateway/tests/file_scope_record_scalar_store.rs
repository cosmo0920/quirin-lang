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

//! Card **K6-FILE-SCOPE-RECORD-SCALAR-STORE** (gateway rule 12j amended under
//! rule 11h (3)-(4)): custody-free scalar stores into members (and scalar
//! array-member elements) of file-scope and block-scope `static` record objects.
//!
//! Fixture declarations use LLP64-safe spellings (`__SIZE_TYPE__`, `long long`,
//! `typedef unsigned int` for enumerations) so LP64 Linux and LLP64 Windows
//! read the same contract types.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_observe(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_open(path: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(path);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };\n\
extern fn k_close(fd: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor); ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
void *k_new(void);
void k_free(void *p);
void k_observe(void *p);
int k_open(const char *path);
int k_close(int fd);
int uncontracted_val(void);
typedef unsigned int kind_t;
enum { KIND_NONE = 0, KIND_INT = 1 };
struct Inner { int x; long long total; };
union ScalarUnion { int a; double d; };
union PtrUnion { int a; void *p; };
struct IdxHolder { int idx; };
struct S {
    int field;
    int v[4];
    kind_t kind;
    struct Inner inner;
    void *ptr;
    int *p_arr;
    struct S *next;
    volatile int vol_field;
    volatile int vol_arr[4];
    _Atomic int atom_field;
    _Atomic int atom_arr[4];
    union ScalarUnion su;
    union PtrUnion pu;
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "file_scope_record_scalar_store.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

fn analyze(unit: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{unit}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    if let Some(row) = summary.and_then(|summary| summary.functions.get("subject")) {
        verdict_lock::record_running_case(
            &source,
            &format!("{:?}", row.status),
            row.diagnostics
                .iter()
                .map(|diagnostic| format!("{:?}", diagnostic.kind))
                .collect(),
        );
    }
    result
}

fn assert_safe(unit: &str) {
    let result = analyze(unit);
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("expected Safe, got {result:?}\nunit: {unit}");
    };
    check_legacy_safety_certificate(&certificate).expect("certificate rechecks");
}

fn assert_refused(unit: &str) {
    let result = analyze(unit);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected refusal (not Safe), got Safe\nunit: {unit}"
    );
    let status = match &result {
        UnrestrictedLegacyResult::Safe(c) => c.summary.functions["subject"].status,
        UnrestrictedLegacyResult::Unsafe(s) => s.functions["subject"].status,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(s), ..
        } => s.functions["subject"].status,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "expected Unknown refusal, got {status:?}\nresult: {result:?}\nunit: {unit}"
    );
}

// --- Positive cases ---

#[test]
fn file_scope_record_scalar_and_array_element_stores_are_admitted() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "static struct S G;
         void subject(int n) {
             G.field = 0;
             G.v[0] = 0;
             G.v[1] = n + 1;
             G.kind = KIND_INT;
             G.inner.x = n * 2;
             G.inner.total = 42;
             G.field += 1;
         }",
    );
    assert_safe(
        "struct S G;
         void subject(int n) {
             k_observe(&G);
             G.field = n;
             G.v[0] = 0;
         }",
    );
}

#[test]
fn block_scope_static_record_scalar_and_array_element_stores_are_admitted() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "void subject(int n) {
             static struct S g;
             k_observe(&g);
             g.field = 0;
             g.v[0] = 0;
             g.v[2] = n;
             g.inner.x = 7;
         }",
    );
}

#[test]
fn resource_frame_is_preserved_across_static_record_scalar_store() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "static struct S G;
         void subject(void) {
             void *p = k_new();
             G.field = 0;
             G.v[0] = 1;
             k_free(p);
         }",
    );
    // Omitting `k_free(p)` still detects the leak (frame is not poisoned away).
    let result = analyze(
        "static struct S G;
         void subject(void) {
             void *p = k_new();
             G.field = 0;
             G.v[0] = 1;
         }",
    );
    let UnrestrictedLegacyResult::Unsafe(summary) = result else {
        panic!("expected Unsafe leak, got {result:?}");
    };
    assert!(
        summary.functions["subject"]
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic: {:?}",
        summary.functions["subject"].diagnostics
    );
}

#[test]
fn subscript_index_dereference_obligation_is_checked() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "static struct S G;
         void subject(void) {
             struct IdxHolder *h = (struct IdxHolder *)k_new();
             G.v[h->idx] = 0;
             k_free(h);
         }",
    );
    // Released pointer in subscript index must still be accused (Unsafe / UseAfterRelease).
    let result = analyze(
        "static struct S G;
         void subject(void) {
             struct IdxHolder *h = (struct IdxHolder *)k_new();
             k_free(h);
             G.v[h->idx] = 0;
         }",
    );
    let UnrestrictedLegacyResult::Unsafe(summary) = result else {
        panic!("expected Unsafe (UseAfterRelease), got {result:?}");
    };
    assert!(
        summary.functions["subject"]
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease diagnostic: {:?}",
        summary.functions["subject"].diagnostics
    );
}

// --- Negative controls (all must remain strictly refused fail-closed) ---

#[test]
fn descriptor_value_into_static_record_member_is_refused() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "static struct S G;
         void subject(void) {
             int fd = k_open(\"a\");
             G.field = fd;
             k_close(fd);
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             int fd = k_open(\"a\");
             G.v[0] = fd;
             k_close(fd);
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             int fd = k_open(\"a\");
             G.v[fd] = 0;
             k_close(fd);
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.field = k_open(\"a\");
         }",
    );
}

#[test]
fn pointer_member_and_tracked_identity_stores_are_refused() {
    if !clang_available() {
        return;
    }
    // Pointer member of static/file-scope struct.
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.ptr = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             void *p = k_new();
             G.ptr = p;
             k_free(p);
         }",
    );
    assert_refused(
        "void subject(void) {
             static struct S g;
             void *p = k_new();
             g.ptr = p;
             k_free(p);
         }",
    );
    // Tracked pointer cast to scalar integer.
    assert_refused(
        "static struct S G;
         void subject(void) {
             void *p = k_new();
             G.field = (int)(__SIZE_TYPE__)p;
             k_free(p);
         }",
    );
}

#[test]
fn volatile_and_atomic_members_and_roots_are_refused() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.vol_field = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.vol_arr[0] = 0;
         }",
    );
    assert_refused(
        "static volatile struct S V;
         void subject(void) {
             V.field = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.atom_field = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.atom_arr[0] = 0;
         }",
    );
}

#[test]
fn union_roots_and_union_members_are_refused() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "static union ScalarUnion U;
         void subject(void) {
             U.a = 0;
         }",
    );
    assert_refused(
        "static union PtrUnion U;
         void subject(void) {
             U.a = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.su.a = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.pu.a = 0;
         }",
    );
}

#[test]
fn uncontracted_call_and_pointer_hops_are_refused() {
    if !clang_available() {
        return;
    }
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.field = uncontracted_val();
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.v[uncontracted_val()] = 0;
         }",
    );
    assert_refused(
        "static struct S G;
         void subject(void) {
             G.next->field = 0;
         }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/file_scope_record_scalar_store.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "file_scope_record_scalar_store",
        "subject",
        "file_scope_record_scalar_store",
        &verdict_lock::canonical_contracts_sha256(&[(
            "file_scope_record_scalar_store.qv",
            CONTRACTS,
        )]),
        &[
            (
                "file_scope_record_scalar_and_array_element_stores_are_admitted",
                file_scope_record_scalar_and_array_element_stores_are_admitted as fn(),
            ),
            (
                "block_scope_static_record_scalar_and_array_element_stores_are_admitted",
                block_scope_static_record_scalar_and_array_element_stores_are_admitted as fn(),
            ),
            (
                "resource_frame_is_preserved_across_static_record_scalar_store",
                resource_frame_is_preserved_across_static_record_scalar_store as fn(),
            ),
            (
                "subscript_index_dereference_obligation_is_checked",
                subscript_index_dereference_obligation_is_checked as fn(),
            ),
            (
                "descriptor_value_into_static_record_member_is_refused",
                descriptor_value_into_static_record_member_is_refused as fn(),
            ),
            (
                "pointer_member_and_tracked_identity_stores_are_refused",
                pointer_member_and_tracked_identity_stores_are_refused as fn(),
            ),
            (
                "volatile_and_atomic_members_and_roots_are_refused",
                volatile_and_atomic_members_and_roots_are_refused as fn(),
            ),
            (
                "union_roots_and_union_members_are_refused",
                union_roots_and_union_members_are_refused as fn(),
            ),
            (
                "uncontracted_call_and_pointer_hops_are_refused",
                uncontracted_call_and_pointer_hops_are_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/file_scope_record_scalar_store.verdicts.lock"
    ));
}
