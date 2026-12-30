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

//! Card **W44-CALL-RESULT-ONE-ARM-LINK**: an owned call result linked into a
//! returned record on one arm only, where the record is zero-allocated (or the
//! member is explicitly cleared to `NULL` on the other arm) and the arm's
//! condition is stable (`rd_kafka_ElectLeaders_new`).
//!
//! Positive controls must be `Safe` (with certificate recheck); every negative
//! control (non-zero-initialized record, reversed condition, re-assigned
//! condition, leak on non-returning arm, read through conditional link, loop)
//! must stay non-`Safe`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const ESCAPE_REFUSED: &str =
    "field-link escape: a linked child may still be live on a path the escape does not carry it";

const CONTRACTS: &str = "\
module contract;\n\
extern fn rd_calloc(nmemb: usize, size: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(nmemb);\n\
           ensures normal resource_borrowed(size); ensures normal resource_return_owned(nonnull); };\n\
extern fn calloc(nmemb: usize, size: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(nmemb);\n\
           ensures normal resource_borrowed(size); ensures normal resource_return_owned(nullable); };\n\
extern fn malloc(size: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(size);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn rec_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn rec_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn rec_touch(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(r);\n\
           ensures normal resource_return_none(); };\n\
extern fn list_copy(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn list_try(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn list_free(l: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(l, nullable);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef struct list_s { int cnt; int size; } list_t; \
struct rec_s { list_t *partitions; list_t *extra; int n; }; \
typedef struct rec_s rec_t; \
void *rd_calloc(__SIZE_TYPE__ nmemb, __SIZE_TYPE__ size); \
void *calloc(__SIZE_TYPE__ nmemb, __SIZE_TYPE__ size); \
void *malloc(__SIZE_TYPE__ size); \
rec_t *rec_new(void); \
void free(void *p); \
void rec_free(rec_t *r); \
void rec_touch(rec_t *r); \
list_t *list_copy(const list_t *s); \
list_t *list_try(const list_t *s); \
void list_free(list_t *l); \
int ext_flag(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_result_one_arm_link.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent one-arm-link test: {reason}");
            false
        }
    }
}

fn row(body: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let function = &summary.functions["w"];
    (
        function.status,
        function
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    )
}

fn assert_safe(body: &str) {
    assert_eq!(row(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
}

fn assert_escape_refused(body: &str) {
    let (status, diagnostics) = row(body);
    assert_eq!(status, AnalysisStatus::Unknown, "{body}: {diagnostics:?}");
    assert!(
        diagnostics.iter().any(|d| d == ESCAPE_REFUSED),
        "expected ESCAPE_REFUSED for {body}: {diagnostics:?}"
    );
}

#[test]
fn positive_one_arm_links_are_safe() {
    if !clang_available() {
        return;
    }
    // `rd_kafka_ElectLeaders_new` shape: `rd_calloc` (nonnull zeroing allocator)
    // and defining typedef alias member `list_t *partitions`.
    assert_safe(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (partitions) { r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
    // Standard `calloc` (nullable zeroing allocator) with null check.
    assert_safe(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = calloc(1, sizeof(*r)); \
             if (!r) return 0; \
             if (partitions) { r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
    // Non-zeroing `malloc` with explicit `NULL` store on the other arm.
    assert_safe(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = malloc(sizeof(*r)); \
             if (!r) return 0; \
             if (partitions) { r->partitions = list_copy(partitions); } else { r->partitions = 0; } \
             return r; \
         }",
    );
    // Multiple independent optional fields on a zero-allocated record.
    assert_safe(
        "rec_t *w(const list_t *a, const list_t *b) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (a) { r->partitions = list_copy(a); } \
             if (b) { r->extra = list_copy(b); } \
             return r; \
         }",
    );
    // Pure conjunction condition over stable frame-protected operands.
    assert_safe(
        "rec_t *w(int flag, const list_t *partitions) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag && partitions) { r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
    // Local variable allocated and linked inside the same stable arm.
    assert_safe(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (partitions) { list_t *c; c = list_copy(partitions); r->partitions = c; } \
             return r; \
         }",
    );
    // Nullable call result linked on one arm only.
    assert_safe(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (partitions) { r->partitions = list_try(partitions); } \
             return r; \
         }",
    );
    // Linking on the `else` arm while `then` writes an unrelated scalar field.
    assert_safe(
        "rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->n = 1; } else { r->partitions = list_copy(s); } \
             return r; \
         }",
    );
}

#[test]
fn non_zero_initialized_record_stays_refused() {
    if !clang_available() {
        return;
    }
    // `malloc` without `else { r->partitions = 0; }`: member is uninitialized on false arm.
    assert_escape_refused(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = malloc(sizeof(*r)); \
             if (!r) return 0; \
             if (partitions) { r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
    // Custom non-zeroing allocator `rec_new` without explicit null on false arm.
    assert_escape_refused(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = rec_new(); \
             if (partitions) { r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
    // Zero-allocated record passed to a callee before the branch (may have dirtied fields).
    assert_escape_refused(
        "rec_t *w(const list_t *partitions) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             rec_touch(r); \
             if (partitions) { r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
}

#[test]
fn reversed_condition_stays_refused() {
    if !clang_available() {
        return;
    }
    // Reversed condition between allocation and link: when `flag != 0`, `c` leaks.
    assert_escape_refused(
        "rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             list_t *c; \
             r = rd_calloc(1, sizeof(*r)); \
             c = 0; \
             if (flag) { c = list_copy(s); } \
             if (!flag) { r->partitions = c; } \
             return r; \
         }",
    );
    // Pre-allocated child linked on one arm only: false arm leaks `c`.
    assert_escape_refused(
        "rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             list_t *c; \
             r = rd_calloc(1, sizeof(*r)); \
             c = list_copy(s); \
             if (flag) { r->partitions = c; } \
             return r; \
         }",
    );
    // Reversed condition between link and release: leaks on `flag != 0`.
    let (status, diagnostics) = row("void w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); } \
             if (!flag) { list_free(r->partitions); } \
             free(r); \
         }");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn reassigned_condition_stays_refused() {
    if !clang_available() {
        return;
    }
    // Condition variable re-assigned inside the arm.
    assert_escape_refused(
        "rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { flag = 0; r->partitions = list_copy(s); } \
             return r; \
         }",
    );
    // Condition variable re-assigned after the arm.
    assert_escape_refused(
        "rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); } \
             flag = 0; \
             return r; \
         }",
    );
    // Pointer condition re-assigned inside the arm.
    assert_escape_refused(
        "rec_t *w(const list_t *partitions, const list_t *other) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (partitions) { partitions = other; r->partitions = list_copy(partitions); } \
             return r; \
         }",
    );
    // Volatile condition is not stable.
    assert_escape_refused(
        "rec_t *w(volatile int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); } \
             return r; \
         }",
    );
    // Unmodeled call in branch condition is not stable.
    let (status, diagnostics) = row("rec_t *w(const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (ext_flag()) { r->partitions = list_copy(s); } \
             return r; \
         }");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}

#[test]
fn leak_on_non_returning_arm_stays_caught() {
    if !clang_available() {
        return;
    }
    // Non-returning error arm calls raw `free(r)`: linked child leaks (`Unsafe`).
    let (status, diagnostics) = row("rec_t *w(int flag, int fail, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); } \
             if (fail) { free(r); return 0; } \
             return r; \
         }");
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");

    // Non-returning error arm calls plain destructor `rec_free(r)`: refused (`Unknown`, rule 124).
    let (status, diagnostics) = row("rec_t *w(int flag, int fail, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); } \
             if (fail) { rec_free(r); return 0; } \
             return r; \
         }");
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");

    // Linking arm returns `0` directly without escaping `r`: leaks `r` and child (`Unsafe`).
    let (status, diagnostics) = row("rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); return 0; } \
             return r; \
         }");
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");

    // Overwrite inside the arm leaks the first allocation (`Unsafe`).
    let (status, diagnostics) = row("rec_t *w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); r->partitions = list_copy(s); } \
             return r; \
         }");
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");
}

#[test]
fn read_and_loop_controls_stay_refused() {
    if !clang_available() {
        return;
    }
    // Bound read through a conditional link must still decline.
    let (status, diagnostics) = row("void w(int flag, const list_t *s) { \
             rec_t *r; \
             r = rd_calloc(1, sizeof(*r)); \
             if (flag) { r->partitions = list_copy(s); } \
             list_free(r->partitions); \
             free(r); \
         }");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");

    // One-arm link inside a loop must stay refused (not stably off-cycle).
    let (status, diagnostics) = row("rec_t *w(int flag, int n, const list_t *s) { \
             rec_t *r; \
             int i; \
             r = rd_calloc(1, sizeof(*r)); \
             for (i = 0; i < n; i++) { if (flag) { r->partitions = list_copy(s); } } \
             return r; \
         }");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
}
