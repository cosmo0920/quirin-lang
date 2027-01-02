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

//! Card `W44-COLLECTION-ARRAYS-STILL-UNRESOLVED`:
//! `W44-COLLECTION-ALLOCATION` admits unevaluated `sizeof(*items)` operands so
//! `T **` array allocations bind their destination, while element operations
//! over `T **` arrays stay strictly fail-closed whenever the array owner or
//! element indexing does not resolve:
//!
//! - Negative fail-closed controls:
//!   1. Unguarded nullable `void **` array (`q_calloc(n, sizeof(*items))`
//!      without a null check) storing an owned allocation via `items[i++]`
//!      and freeing `items` stays `Unknown` (non-`Safe`).
//!   2. Unguarded nullable `void **` array storing via `items[i++]` and
//!      returning `items` stays `Unknown` (non-`Safe`).
//!   3. Unmodeled dynamic index store (`items[idx + 1] = q_alloc(8)`) followed
//!      by freeing `items` stays `Unknown` (non-`Safe`).
//!   4. Unmodeled dynamic index store (`items[idx + 1] = q_alloc(8)`) followed
//!      by returning `items` stays `Unknown` (non-`Safe`).
//!   5. Uncounted dynamic index store (`items[idx] = q_alloc(8)`) followed by
//!      returning `items` stays `Unknown` (non-`Safe`).
//!   6. Dynamically indexing into `items[idx]` to release a stored element
//!      stays `Unknown` (non-`Safe`).
//!   7. Dynamically indexing into `items[idx + 1]` to release a stored element
//!      stays `Unknown` (non-`Safe`).
//!   8. Storing an owned allocation into `items[0]` and freeing only `items`
//!      is caught as `Unsafe` with a `Leak` diagnostic (non-`Safe`).
//!   9. Storing owned allocations into `items[i]` in a counted loop and
//!      freeing only `items` is caught as `Unsafe` with a `Leak` diagnostic
//!      (non-`Safe`).
//!  10. Calling a same-TU helper that fills `items[0]` and returns `items`,
//!      then freeing only `items`, stays `Unknown` (non-`Safe`).
//! - Positive controls:
//!  11. Allocating a `void **` array with nullable `q_calloc(n, sizeof(*items))`,
//!      null-checking, and directly freeing it with `q_free(items)` certifies
//!      `Safe` with certificate recheck.
//!  12. Allocating a `void **` array with nullable `q_calloc(n, sizeof(*items))`,
//!      null-checking, and directly freeing it on all exit branches certifies
//!      `Safe` with certificate recheck.
//!  13. Allocating a `void **` array with nonnull `q_calloc_nonnull(n, sizeof(*items))`
//!      and directly freeing it without unmodeled element operations certifies
//!      `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_calloc(size_t count, size_t size);
void *q_calloc_nonnull(size_t count, size_t size);
void *q_alloc(size_t n);
void q_free(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_calloc(count: usize, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(count);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn q_calloc_nonnull(count: usize, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(count);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "collection_arrays_unresolved.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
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
            eprintln!("skipping Clang-dependent collection-arrays-unresolved test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }

    fn has_uncontracted_call(&self, callee: &str) -> bool {
        let expected = format!("call to uncontracted function `{callee}`");
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == &expected)
        })
    }
}

fn run_subject(source: &str) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
        "",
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
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        status: subject.status,
        diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: unguarded nullable `void **`, unmodeled
// dynamic element stores/releases, outer-only release with live elements,
// and filled-collection helper returns stay non-Safe
// ---------------------------------------------------------------------------

#[test]
fn unguarded_nullable_t_ptr_ptr_append_store_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_calloc(n, sizeof(*items));
    size_t i = 0;
    items[i++] = q_alloc(8);
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "element store on unguarded nullable `void **` must stay Unknown: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused element store on unguarded nullable `void **` must retain diagnostics: {run:?}"
    );
}

#[test]
fn unguarded_nullable_t_ptr_ptr_store_and_return_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void **subject(size_t n) {
    void **items = q_calloc(n, sizeof(*items));
    size_t i = 0;
    items[i++] = q_alloc(8);
    return items;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "returning unguarded nullable `void **` after element store must stay Unknown: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused return of unguarded nullable `void **` must retain diagnostics: {run:?}"
    );
}

#[test]
fn unmodeled_dynamic_index_store_and_free_outer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n, size_t idx) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return;
    }
    items[idx + 1] = q_alloc(8);
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "unmodeled dynamic index store `items[idx + 1]` must stay Unknown: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "unmodeled dynamic index store must retain refusal diagnostics: {run:?}"
    );
}

#[test]
fn unmodeled_dynamic_index_store_and_return_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void **subject(size_t n, size_t idx) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return 0;
    }
    items[idx + 1] = q_alloc(8);
    return items;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "returning `void **` after unmodeled dynamic index store must stay Unknown: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused dynamic index store before return must retain diagnostics: {run:?}"
    );
}

#[test]
fn uncounted_dynamic_index_store_and_free_outer_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n, size_t idx) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return;
    }
    items[idx] = q_alloc(8);
    q_free(items);
}
";
    let run = run_subject(source);
    assert!(
        run.status != AnalysisStatus::Safe,
        "freeing outer `void **` after uncounted dynamic index store `items[idx]` must stay non-Safe: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused uncounted dynamic index store must retain diagnostics: {run:?}"
    );
}

#[test]
fn dynamic_index_release_of_stored_element_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n, size_t idx) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return;
    }
    items[0] = q_alloc(8);
    q_free(items[idx]);
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "dynamically indexing into `items[idx]` to release an element must stay Unknown: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused dynamic index release must retain diagnostics: {run:?}"
    );
}

#[test]
fn dynamic_index_expression_release_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n, size_t idx) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return;
    }
    items[0] = q_alloc(8);
    q_free(items[idx + 1]);
    q_free(items);
}
";
    let run = run_subject(source);
    assert!(
        run.status != AnalysisStatus::Safe,
        "dynamically indexing into `items[idx + 1]` to release an element must stay non-Safe: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused dynamic expression release must retain diagnostics: {run:?}"
    );
}

#[test]
fn stored_owned_element_with_outer_only_free_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return;
    }
    items[0] = q_alloc(8);
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "freeing only `items` after storing an owned allocation into `items[0]` must be Unsafe: {run:?}"
    );
    assert!(
        run.has_leak(),
        "freeing only `items` with a live element must emit a Leak diagnostic: {run:?}"
    );
}

#[test]
fn counted_loop_stored_elements_with_outer_only_free_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_calloc(n, sizeof(*items));
    size_t i;
    if (!items) {
        return;
    }
    for (i = 0; i < n; i++) {
        items[i] = q_alloc(8);
    }
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "freeing only `items` after filling `items[i]` in a counted loop must be Unsafe: {run:?}"
    );
    assert!(
        run.has_leak(),
        "freeing only `items` with live loop elements must emit a Leak diagnostic: {run:?}"
    );
}

#[test]
fn caller_receiving_filled_t_ptr_ptr_from_helper_and_freeing_outer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void **make_items(size_t n) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return 0;
    }
    items[0] = q_alloc(8);
    return items;
}

void subject(size_t n) {
    void **items = make_items(n);
    if (!items) {
        return;
    }
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "caller receiving filled `void **` from helper without element discharge must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("make_items"),
        "filled-collection builder must not publish a plain summary: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: empty `void **` array allocated via `q_calloc` and
// directly freed on all paths without unmodeled element ops certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn empty_nullable_t_ptr_ptr_allocated_with_q_calloc_and_freed_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return;
    }
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "empty `void **` array allocated via `q_calloc(n, sizeof(*items))` and directly freed must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "empty `void **` direct-free positive control must emit no diagnostics: {run:?}"
    );
}

#[test]
fn empty_nullable_t_ptr_ptr_freed_on_both_branches_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(size_t n, int flag) {
    void **items = q_calloc(n, sizeof(*items));
    if (!items) {
        return -1;
    }
    if (flag) {
        q_free(items);
        return 1;
    }
    q_free(items);
    return 0;
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "empty `void **` array freed on all branches must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "empty `void **` multi-branch direct-free control must emit no diagnostics: {run:?}"
    );
}

#[test]
fn empty_nonnull_t_ptr_ptr_allocated_with_q_calloc_and_freed_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_calloc_nonnull(n, sizeof(*items));
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "empty `void **` array allocated via nonnull `q_calloc_nonnull(n, sizeof(*items))` and directly freed must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "nonnull `void **` direct-free control must emit no diagnostics: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/collection_arrays_unresolved.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "collection_arrays_unresolved",
        "subject",
        "collection_arrays_unresolved",
        &verdict_lock::canonical_contracts_sha256(&[(
            "collection_arrays_unresolved.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "unguarded_nullable_t_ptr_ptr_append_store_stays_unknown",
                unguarded_nullable_t_ptr_ptr_append_store_stays_unknown as fn(),
            ),
            (
                "unguarded_nullable_t_ptr_ptr_store_and_return_stays_unknown",
                unguarded_nullable_t_ptr_ptr_store_and_return_stays_unknown as fn(),
            ),
            (
                "unmodeled_dynamic_index_store_and_free_outer_stays_unknown",
                unmodeled_dynamic_index_store_and_free_outer_stays_unknown as fn(),
            ),
            (
                "unmodeled_dynamic_index_store_and_return_stays_unknown",
                unmodeled_dynamic_index_store_and_return_stays_unknown as fn(),
            ),
            (
                "uncounted_dynamic_index_store_and_free_outer_stays_non_safe",
                uncounted_dynamic_index_store_and_free_outer_stays_non_safe as fn(),
            ),
            (
                "dynamic_index_release_of_stored_element_stays_unknown",
                dynamic_index_release_of_stored_element_stays_unknown as fn(),
            ),
            (
                "dynamic_index_expression_release_stays_unknown",
                dynamic_index_expression_release_stays_unknown as fn(),
            ),
            (
                "stored_owned_element_with_outer_only_free_is_unsafe_leak",
                stored_owned_element_with_outer_only_free_is_unsafe_leak as fn(),
            ),
            (
                "counted_loop_stored_elements_with_outer_only_free_is_unsafe_leak",
                counted_loop_stored_elements_with_outer_only_free_is_unsafe_leak as fn(),
            ),
            (
                "caller_receiving_filled_t_ptr_ptr_from_helper_and_freeing_outer_stays_unknown",
                caller_receiving_filled_t_ptr_ptr_from_helper_and_freeing_outer_stays_unknown
                    as fn(),
            ),
            (
                "empty_nullable_t_ptr_ptr_allocated_with_q_calloc_and_freed_certifies_safe",
                empty_nullable_t_ptr_ptr_allocated_with_q_calloc_and_freed_certifies_safe as fn(),
            ),
            (
                "empty_nullable_t_ptr_ptr_freed_on_both_branches_certifies_safe",
                empty_nullable_t_ptr_ptr_freed_on_both_branches_certifies_safe as fn(),
            ),
            (
                "empty_nonnull_t_ptr_ptr_allocated_with_q_calloc_and_freed_certifies_safe",
                empty_nonnull_t_ptr_ptr_allocated_with_q_calloc_and_freed_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/collection_arrays_unresolved.verdicts.lock"
    ));
}
